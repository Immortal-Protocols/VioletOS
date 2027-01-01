/* A trust anchor from a CA certificate (DER), for the DNS over TLS tests
 * (tests/integration/scenarios/dot.rs), which hand the phone's client
 * (targets/moto-g-pure/ip/dot.c) the test PKI's authority in place of the
 * resolvers' roots. Test code only. */
#include <stddef.h>
#include <string.h>
#include "bearssl.h"

struct dot_test_anchor {
	br_x509_trust_anchor ta;
	unsigned char dn[512];
	size_t dn_len;
	unsigned char key[600];
	unsigned char e[8];
};

size_t dot_test_anchor_size(void) { return sizeof(struct dot_test_anchor); }

static void dn_append(void *ctx, const void *buf, size_t len)
{
	struct dot_test_anchor *a = ctx;
	if (len <= sizeof a->dn - a->dn_len) {
		memcpy(a->dn + a->dn_len, buf, len);
		a->dn_len += len;
	}
}

/* The anchor, in `mem`; NULL when `der` is not a CA certificate with a key this can hold. */
const br_x509_trust_anchor *dot_test_anchor(const unsigned char *der, size_t len, void *mem, size_t cap)
{
	struct dot_test_anchor *a = mem;
	br_x509_decoder_context dc;
	const br_x509_pkey *pk;

	if (cap < sizeof *a)
		return NULL;
	memset(a, 0, sizeof *a);
	br_x509_decoder_init(&dc, dn_append, a);
	br_x509_decoder_push(&dc, der, len);
	pk = br_x509_decoder_get_pkey(&dc);
	if (!pk || !br_x509_decoder_isCA(&dc))
		return NULL;
	a->ta.dn.data = a->dn;
	a->ta.dn.len = a->dn_len;
	a->ta.flags = BR_X509_TA_CA;
	a->ta.pkey.key_type = pk->key_type;
	if (pk->key_type == BR_KEYTYPE_EC && pk->key.ec.qlen <= sizeof a->key) {
		memcpy(a->key, pk->key.ec.q, pk->key.ec.qlen);
		a->ta.pkey.key.ec.curve = pk->key.ec.curve;
		a->ta.pkey.key.ec.q = a->key;
		a->ta.pkey.key.ec.qlen = pk->key.ec.qlen;
	} else if (pk->key_type == BR_KEYTYPE_RSA && pk->key.rsa.nlen <= sizeof a->key && pk->key.rsa.elen <= sizeof a->e) {
		memcpy(a->key, pk->key.rsa.n, pk->key.rsa.nlen);
		memcpy(a->e, pk->key.rsa.e, pk->key.rsa.elen);
		a->ta.pkey.key.rsa.n = a->key;
		a->ta.pkey.key.rsa.nlen = pk->key.rsa.nlen;
		a->ta.pkey.key.rsa.e = a->e;
		a->ta.pkey.key.rsa.elen = pk->key.rsa.elen;
	} else {
		return NULL;
	}
	return &a->ta;
}
