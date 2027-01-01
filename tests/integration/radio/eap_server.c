/* The TLS server end of the software access point's EAP server
 * (tests/integration/radio/ap.rs): BearSSL's server engine with one
 * certificate and key, records in and out of byte queues, as the client
 * adapter (targets/moto-g-pure/eap_tls_bearssl.c) does on the phone's side.
 * With `ca`, the server asks for a client certificate and refuses a client
 * whose certificate does not chain to it (EAP-TLS). Test code only. */
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "bearssl.h"

#define OUT_MAX 16384
#define APP_MAX 4096
#define DN_MAX 512

struct eap_srv {
	br_ssl_server_context sc;
	br_x509_minimal_context xc;
	br_x509_certificate chain[1];
	br_skey_decoder_context key;
	br_x509_trust_anchor anchor;
	unsigned char dn[DN_MAX];
	size_t dn_len;
	unsigned char anchor_key[520];
	unsigned char out[OUT_MAX];
	size_t out_len;
	unsigned char app[APP_MAX];
	size_t app_len;
	int up, dead;
	unsigned char io[BR_SSL_BUFSIZE_BIDI];
};

size_t eap_srv_size(void) { return sizeof(struct eap_srv); }

static void dn_append(void *ctx, const void *buf, size_t len)
{
	struct eap_srv *t = ctx;
	if (len <= DN_MAX - t->dn_len) {
		memcpy(t->dn + t->dn_len, buf, len);
		t->dn_len += len;
	}
}

static void drain(struct eap_srv *t)
{
	br_ssl_engine_context *e = &t->sc.eng;
	for (;;) {
		unsigned st = br_ssl_engine_current_state(e);
		unsigned char *b;
		size_t n;
		if (st == BR_SSL_CLOSED) {
			t->dead = 1;
			return;
		}
		if (st & BR_SSL_SENDAPP)
			t->up = 1;
		if (st & BR_SSL_SENDREC) {
			b = br_ssl_engine_sendrec_buf(e, &n);
			if (n > OUT_MAX - t->out_len) {
				t->dead = 1;
				return;
			}
			memcpy(t->out + t->out_len, b, n);
			t->out_len += n;
			br_ssl_engine_sendrec_ack(e, n);
			continue;
		}
		if (st & BR_SSL_RECVAPP) {
			b = br_ssl_engine_recvapp_buf(e, &n);
			if (n > APP_MAX - t->app_len) {
				t->dead = 1;
				return;
			}
			memcpy(t->app + t->app_len, b, n);
			t->app_len += n;
			br_ssl_engine_recvapp_ack(e, n);
			continue;
		}
		return;
	}
}

/* The next session offers only CBC suites (a RADIUS server older clients
 * still meet), when `on`: the phone's client must refuse it. */
static int cbc_only;
void eap_srv_cbc_only(int on)
{
	cbc_only = on;
}

int eap_srv_open(void *mem, const unsigned char *cert, size_t cert_len, const unsigned char *key, size_t key_len,
		 const unsigned char *ca, size_t ca_len, const unsigned char *entropy, size_t entropy_len)
{
	struct eap_srv *t = mem;
	int kind;

	memset(t, 0, sizeof *t);
	t->dead = 1;
	br_skey_decoder_init(&t->key);
	br_skey_decoder_push(&t->key, key, key_len);
	if (br_skey_decoder_last_error(&t->key) != 0)
		return -1;
	t->chain[0].data = (unsigned char *)cert;
	t->chain[0].data_len = cert_len;
	kind = br_skey_decoder_key_type(&t->key);
	if (kind == BR_KEYTYPE_RSA)
		br_ssl_server_init_full_rsa(&t->sc, t->chain, 1, br_skey_decoder_get_rsa(&t->key));
	else if (kind == BR_KEYTYPE_EC)
		br_ssl_server_init_full_ec(&t->sc, t->chain, 1, BR_KEYTYPE_EC, br_skey_decoder_get_ec(&t->key));
	else
		return -1;
	br_ssl_engine_set_versions(&t->sc.eng, BR_TLS12, BR_TLS12);
	if (cbc_only) {
		static const uint16_t cbc[] = {
			BR_TLS_ECDHE_ECDSA_WITH_AES_128_CBC_SHA256, BR_TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA256,
			BR_TLS_ECDHE_ECDSA_WITH_AES_128_CBC_SHA, BR_TLS_ECDHE_RSA_WITH_AES_128_CBC_SHA,
			BR_TLS_RSA_WITH_AES_128_CBC_SHA,
		};
		br_ssl_engine_set_suites(&t->sc.eng, cbc, sizeof cbc / sizeof cbc[0]);
	}
	if (ca) {
		br_x509_decoder_context dc;
		br_x509_pkey *pk;

		br_x509_decoder_init(&dc, dn_append, t);
		br_x509_decoder_push(&dc, ca, ca_len);
		pk = br_x509_decoder_get_pkey(&dc);
		if (!pk || pk->key_type != BR_KEYTYPE_EC || pk->key.ec.qlen > sizeof t->anchor_key)
			return -1;
		memcpy(t->anchor_key, pk->key.ec.q, pk->key.ec.qlen);
		t->anchor.dn.data = t->dn;
		t->anchor.dn.len = t->dn_len;
		t->anchor.flags = BR_X509_TA_CA;
		t->anchor.pkey.key_type = BR_KEYTYPE_EC;
		t->anchor.pkey.key.ec.curve = pk->key.ec.curve;
		t->anchor.pkey.key.ec.q = t->anchor_key;
		t->anchor.pkey.key.ec.qlen = pk->key.ec.qlen;
		br_x509_minimal_init_full(&t->xc, &t->anchor, 1);
		br_ssl_server_set_trust_anchor_names_alt(&t->sc, &t->anchor, 1);
		br_ssl_engine_set_default_ec(&t->sc.eng);
		br_ssl_engine_set_default_ecdsa(&t->sc.eng);
		br_ssl_engine_set_default_rsavrfy(&t->sc.eng);
		br_ssl_engine_set_x509(&t->sc.eng, &t->xc.vtable);
	}
	br_ssl_engine_set_buffer(&t->sc.eng, t->io, sizeof t->io, 1);
	br_ssl_engine_inject_entropy(&t->sc.eng, entropy, entropy_len);
	if (!br_ssl_server_reset(&t->sc))
		return -1;
	t->dead = 0;
	drain(t);
	return t->dead ? -1 : 0;
}

int eap_srv_input(void *mem, const unsigned char *data, size_t len)
{
	struct eap_srv *t = mem;
	br_ssl_engine_context *e = &t->sc.eng;
	while (len && !t->dead) {
		unsigned char *b;
		size_t n;
		drain(t);
		if (t->dead || !(br_ssl_engine_current_state(e) & BR_SSL_RECVREC)) {
			t->dead = 1;
			break;
		}
		b = br_ssl_engine_recvrec_buf(e, &n);
		if (n > len)
			n = len;
		memcpy(b, data, n);
		br_ssl_engine_recvrec_ack(e, n);
		data += n;
		len -= n;
	}
	if (!t->dead)
		drain(t);
	return !t->dead;
}

size_t eap_srv_output(void *mem, unsigned char *out, size_t max)
{
	struct eap_srv *t = mem;
	size_t n = t->out_len < max ? t->out_len : max;
	memcpy(out, t->out, n);
	memmove(t->out, t->out + n, t->out_len - n);
	t->out_len -= n;
	return n;
}

int eap_srv_established(void *mem)
{
	struct eap_srv *t = mem;
	return t->up && !t->dead;
}

int eap_srv_export(void *mem, unsigned char *out, size_t len)
{
	struct eap_srv *t = mem;
	return eap_srv_established(t) && br_ssl_key_export(&t->sc.eng, out, len, "client EAP encryption", NULL, 0);
}

int eap_srv_write(void *mem, const unsigned char *data, size_t len)
{
	struct eap_srv *t = mem;
	br_ssl_engine_context *e = &t->sc.eng;
	unsigned char *b;
	size_t n;
	if (!eap_srv_established(t))
		return 0;
	b = br_ssl_engine_sendapp_buf(e, &n);
	if (len > n)
		return 0;
	memcpy(b, data, len);
	br_ssl_engine_sendapp_ack(e, len);
	br_ssl_engine_flush(e, 0);
	drain(t);
	return !t->dead;
}

size_t eap_srv_read(void *mem, unsigned char *out, size_t max)
{
	struct eap_srv *t = mem;
	size_t n = t->app_len < max ? t->app_len : max;
	memcpy(out, t->app, n);
	memmove(t->app, t->app + n, t->app_len - n);
	t->app_len -= n;
	return n;
}

/* HMAC-SHA-256, for the SAE access point's confirm (IEEE 802.11-2020 J.10). */
void test_hmac_sha256(const unsigned char *key, size_t key_len, const unsigned char *data, size_t len, unsigned char out[32])
{
	br_hmac_key_context kc;
	br_hmac_context hc;
	br_hmac_key_init(&kc, &br_sha256_vtable, key, key_len);
	br_hmac_init(&hc, &kc, 0);
	br_hmac_update(&hc, data, len);
	br_hmac_out(&hc, out);
}
