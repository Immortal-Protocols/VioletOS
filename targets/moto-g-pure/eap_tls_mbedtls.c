/* The TLS session under EAP-TLS and PEAP (eap.rs `Tls`), on Mbed TLS 4.1
 * (services/radio/build_mbedtls.py).
 *
 * One TLS 1.2 client whose records travel inside EAP packets instead of a
 * socket. The server is authenticated against ONE certificate authority the
 * network's profile names and a server name it must present; there is no
 * "accept any certificate" mode, because a supplicant that skips this check
 * hands the user's password hash to any access point with the right name.
 *
 * TLS 1.2 only, ECDHE key exchange with RSA or ECDSA certificates, AES-GCM
 * records: no CBC (and so no CBC with SHA-1) and no RSA key exchange, which
 * has no forward secrecy. Certificates signed with SHA-256 or stronger, by
 * RSA keys of 2048 bits or more or on P-256 or P-384
 * (mbedtls_x509_crt_profile_next): no SHA-1. A RADIUS server that offers
 * only what this leaves out is refused (services/radio/README.md).
 *
 * No allocation of its own: the caller supplies eap_tls_size() bytes for this
 * session's state; what Mbed TLS allocates comes from its arena
 * (services/radio/mbedtls/platform.c) and goes back in eap_tls_close. In Radio
 * that is the memory the HTTPS test's TLS client uses between its requests
 * (services/radio/tls.c radio_tls_memory): one join never runs during that
 * test. Radio links this file (targets/moto-g-pure/join.rs); the host tests
 * (tests/integration and test_eap.sh hostap) run exactly it.
 */
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "mbedtls/pk.h"
#include "mbedtls/ssl.h"
#include "mbedtls/x509_crt.h"
#include "psa/crypto.h"

extern int radio_tls_init(void);
/* The time certificates are checked at (services/radio/mbedtls/platform.c). */
extern void violet_tls_set_time(unsigned long long unix);

#define IN_MAX 20480
#define OUT_MAX 20480

struct eap_tls {
	mbedtls_ssl_context ssl;
	mbedtls_ssl_config conf;
	mbedtls_x509_crt ca;
	mbedtls_x509_crt own;
	mbedtls_pk_context key;
	/* TLS bytes from the server not yet taken by Mbed TLS, and ours not yet
	 * handed to EAP. */
	unsigned char in[IN_MAX];
	size_t in_len, in_at;
	unsigned char out[OUT_MAX];
	size_t out_len;
	int up;
	int dead;
	int error;
	int with_key;
	int opened;
};

/* Radio lends this session the HTTPS test's memory (services/radio/tls.c
 * RADIO_TLS_MEMORY, 48 KiB). */
_Static_assert(sizeof(struct eap_tls) <= 48 * 1024, "the 802.1X session must fit in radio_tls_memory");

size_t eap_tls_size(void)
{
	return sizeof(struct eap_tls);
}

static int send_out(void *ctx, const unsigned char *buf, size_t len)
{
	struct eap_tls *t = ctx;

	if (len > OUT_MAX - t->out_len)
		return MBEDTLS_ERR_SSL_WANT_WRITE;
	memcpy(t->out + t->out_len, buf, len);
	t->out_len += len;
	return (int)len;
}

static int recv_in(void *ctx, unsigned char *buf, size_t len)
{
	struct eap_tls *t = ctx;
	size_t n = t->in_len - t->in_at;

	if (!n)
		return MBEDTLS_ERR_SSL_WANT_READ;
	if (n > len)
		n = len;
	memcpy(buf, t->in + t->in_at, n);
	t->in_at += n;
	if (t->in_at == t->in_len)
		t->in_at = t->in_len = 0;
	return (int)n;
}

/* Take the handshake as far as the bytes that have come allow. */
static void advance(struct eap_tls *t)
{
	if (t->dead || t->up)
		return;
	int rc = mbedtls_ssl_handshake(&t->ssl);
	if (rc == 0)
		t->up = 1;
	else if (rc != MBEDTLS_ERR_SSL_WANT_READ && rc != MBEDTLS_ERR_SSL_WANT_WRITE)
		t->dead = 1, t->error = rc;
}

static const int suites[] = {
	MBEDTLS_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
	MBEDTLS_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
	MBEDTLS_TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
	MBEDTLS_TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
	0,
};

/* Start a session in `mem` (eap_tls_size() bytes, suitably aligned).
 * ca: the authority's certificate (DER). name: what the server's certificate
 * must say (a DNS name). cert/key: the client's certificate and private key
 * (DER; EC P-256 or RSA) for EAP-TLS, or NULL for PEAP. entropy: at least 32
 * fresh random bytes (Mbed TLS draws its own from Radio's source, so these
 * only have to be there). days/seconds: now, as days since 1 January of year
 * 0 and seconds in the day, for the certificates' validity dates.
 * 0, or -1 with nothing usable left in `mem`. */
void eap_tls_close(void *mem);

static int open_session(struct eap_tls *t, const unsigned char *ca, size_t ca_len, const char *name,
			const unsigned char *cert, size_t cert_len, const unsigned char *key, size_t key_len,
			const unsigned char *entropy, size_t entropy_len, uint32_t days, uint32_t seconds)
{
	t->dead = 1;
	if (!ca || !name || !name[0] || !entropy || entropy_len < 32 || days < 719528 || !radio_tls_init())
		return -1;
	if (cert && !key)
		return -1;
	violet_tls_set_time((unsigned long long)(days - 719528) * 86400 + seconds);
	mbedtls_ssl_init(&t->ssl);
	mbedtls_ssl_config_init(&t->conf);
	mbedtls_x509_crt_init(&t->ca);
	mbedtls_x509_crt_init(&t->own);
	mbedtls_pk_init(&t->key);
	t->opened = 1;
	/* The one authority, which must be a CA. */
	if (mbedtls_x509_crt_parse_der(&t->ca, ca, ca_len) != 0 || mbedtls_x509_crt_get_ca_istrue(&t->ca) != 1)
		return -1;
	if (mbedtls_ssl_config_defaults(&t->conf, MBEDTLS_SSL_IS_CLIENT, MBEDTLS_SSL_TRANSPORT_STREAM,
					MBEDTLS_SSL_PRESET_DEFAULT) != 0)
		return -1;
	mbedtls_ssl_conf_min_tls_version(&t->conf, MBEDTLS_SSL_VERSION_TLS1_2);
	mbedtls_ssl_conf_max_tls_version(&t->conf, MBEDTLS_SSL_VERSION_TLS1_2);
	mbedtls_ssl_conf_ciphersuites(&t->conf, suites);
	mbedtls_ssl_conf_cert_profile(&t->conf, &mbedtls_x509_crt_profile_next);
	mbedtls_ssl_conf_authmode(&t->conf, MBEDTLS_SSL_VERIFY_REQUIRED);
	mbedtls_ssl_conf_ca_chain(&t->conf, &t->ca, 0);
	if (cert) {
		if (mbedtls_x509_crt_parse_der(&t->own, cert, cert_len) != 0 ||
		    mbedtls_pk_parse_key(&t->key, key, key_len, 0, 0) != 0 ||
		    mbedtls_ssl_conf_own_cert(&t->conf, &t->own, &t->key) != 0)
			return -1;
		t->with_key = 1;
	}
	if (mbedtls_ssl_setup(&t->ssl, &t->conf) != 0 || mbedtls_ssl_set_hostname(&t->ssl, name) != 0)
		return -1;
	mbedtls_ssl_set_bio(&t->ssl, t, send_out, recv_in, 0);
	t->dead = 0;
	advance(t);
	return t->dead ? -1 : 0;
}

int eap_tls_open(void *mem, const unsigned char *ca, size_t ca_len, const char *name,
		 const unsigned char *cert, size_t cert_len, const unsigned char *key, size_t key_len,
		 const unsigned char *entropy, size_t entropy_len, uint32_t days, uint32_t seconds)
{
	struct eap_tls *t = mem;

	memset(t, 0, sizeof(*t));
	if (open_session(t, ca, ca_len, name, cert, cert_len, key, key_len, entropy, entropy_len, days, seconds) == 0)
		return 0;
	/* Nothing of a session that did not start stays allocated. */
	if (t->opened)
		eap_tls_close(t);
	memset(t, 0, sizeof(*t));
	t->dead = 1;
	return -1;
}

/* 1, or 0 once the session is dead. */
int eap_tls_input(void *mem, const unsigned char *data, size_t len)
{
	struct eap_tls *t = mem;

	if (t->dead)
		return 0;
	if (len > IN_MAX - t->in_len) {
		t->dead = 1;
		return 0;
	}
	memcpy(t->in + t->in_len, data, len);
	t->in_len += len;
	advance(t);
	return !t->dead;
}

size_t eap_tls_output(void *mem, unsigned char *out, size_t max)
{
	struct eap_tls *t = mem;
	size_t n = t->out_len < max ? t->out_len : max;

	memcpy(out, t->out, n);
	memmove(t->out, t->out + n, t->out_len - n);
	t->out_len -= n;
	return n;
}

int eap_tls_established(void *mem)
{
	struct eap_tls *t = mem;

	return t->up && !t->dead;
}

/* What ended the session, for the log and join.rs: 256 plus the alert for a
 * fatal alert the server sent (join.rs RECEIVED_ALERT), else Mbed TLS's
 * error (a negative MBEDTLS_ERR_* or PSA_ERROR_*); 0 if none. */
int eap_tls_error(void *mem)
{
	struct eap_tls *t = mem;

	if (t->error == MBEDTLS_ERR_SSL_FATAL_ALERT_MESSAGE)
		return 256 + mbedtls_ssl_get_fatal_alert(&t->ssl);
	return t->error;
}

/* The TLS exporter (RFC 5705) without a context: what EAP-TLS and PEAP take
 * their keys from ("client EAP encryption", RFC 5216 and the PEAP draft). */
int eap_tls_export(void *mem, const unsigned char *label, size_t label_len, unsigned char *out, size_t len)
{
	struct eap_tls *t = mem;

	if (!eap_tls_established(t))
		return 0;
	return mbedtls_ssl_export_keying_material(&t->ssl, out, len, (const char *)label, label_len, 0, 0, 0) == 0;
}

int eap_tls_write(void *mem, const unsigned char *data, size_t len)
{
	struct eap_tls *t = mem;

	if (!eap_tls_established(t))
		return 0;
	int rc = mbedtls_ssl_write(&t->ssl, data, len);
	if (rc != (int)len) {
		t->dead = 1, t->error = rc < 0 ? rc : 0;
		return 0;
	}
	return 1;
}

/* One record's plaintext (all of it that fits in `out`), or 0 if none is
 * there yet. */
size_t eap_tls_read(void *mem, unsigned char *out, size_t max)
{
	struct eap_tls *t = mem;

	if (!eap_tls_established(t) || !max)
		return 0;
	int rc = mbedtls_ssl_read(&t->ssl, out, max);
	if (rc > 0)
		return (size_t)rc;
	if (rc != MBEDTLS_ERR_SSL_WANT_READ && rc != MBEDTLS_ERR_SSL_WANT_WRITE)
		t->dead = 1, t->error = rc;
	return 0;
}

/* End the session: its keys, the server's certificate and ours, and the
 * arena go, and PSA's key slots are free for the next one. The caller then
 * wipes `mem` (join.rs `Drop`). */
void eap_tls_close(void *mem)
{
	struct eap_tls *t = mem;

	if (!t->opened)
		return;
	t->opened = 0;
	mbedtls_ssl_free(&t->ssl);
	mbedtls_ssl_config_free(&t->conf);
	mbedtls_x509_crt_free(&t->ca);
	mbedtls_x509_crt_free(&t->own);
	mbedtls_pk_free(&t->key);
	violet_tls_set_time(0);
}
