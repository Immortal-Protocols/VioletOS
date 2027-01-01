/* Mbed TLS's configuration for Radio (services/radio/build_mbedtls.py): one
 * TLS 1.2 client at a time, for the HTTPS test (services/radio/tls.c) and
 * for 802.1X (targets/moto-g-pure/eap_tls_mbedtls.c). Suites: ECDHE with
 * ECDSA or RSA certificates and AES-GCM records (violet_crypto_config.h). No CBC,
 * no RSA key exchange, no SHA-1 in certificates (the verification profiles
 * in those files), no renegotiation, no session tickets, no server. */
#pragma once
#define MBEDTLS_CONFIG_VERSION 0x04000000

#define MBEDTLS_SSL_TLS_C
#define MBEDTLS_SSL_CLI_C
#define MBEDTLS_SSL_PROTO_TLS1_2
#define MBEDTLS_KEY_EXCHANGE_ECDHE_ECDSA_ENABLED
#define MBEDTLS_KEY_EXCHANGE_ECDHE_RSA_ENABLED
#define MBEDTLS_SSL_EXTENDED_MASTER_SECRET
#define MBEDTLS_SSL_SERVER_NAME_INDICATION
#define MBEDTLS_SSL_ALPN
#define MBEDTLS_SSL_KEYING_MATERIAL_EXPORT
#define MBEDTLS_SSL_IN_CONTENT_LEN 16384
#define MBEDTLS_SSL_OUT_CONTENT_LEN 4096
#define MBEDTLS_SSL_MAX_FRAGMENT_LENGTH

#define MBEDTLS_X509_USE_C
#define MBEDTLS_X509_CRT_PARSE_C
#define MBEDTLS_X509_RSASSA_PSS_SUPPORT
#define MBEDTLS_X509_REMOVE_INFO
#define MBEDTLS_X509_MAX_INTERMEDIATE_CA 4
