/* TF-PSA-Crypto's configuration for Radio (services/radio/build_mbedtls.py):
 * what the Wi-Fi TLS clients (services/radio/tls.c, targets/moto-g-pure/
 * eap_tls_mbedtls.c) and the G Play's random generator use, and nothing
 * else. No operating system: no files, no threads, no clock but the one
 * Radio has (radio_unix_time), entropy from Radio (radio_entropy), and the
 * memory the session lends (mbedtls_memory_buffer_alloc_init). */
#pragma once
#define TF_PSA_CRYPTO_CONFIG_VERSION 0x01000000

/* Hashes: SHA-256, SHA-384 and SHA-512 only. No SHA-1 or MD5: no
 * certificate signed with them is accepted, and no suite uses them. */
#define PSA_WANT_ALG_SHA_256 1
#define PSA_WANT_ALG_SHA_384 1
#define PSA_WANT_ALG_SHA_512 1
#define PSA_WANT_ALG_HMAC 1
#define PSA_WANT_ALG_TLS12_PRF 1
/* Records: AES-GCM (AEAD) only. No CBC, no stream ciphers. */
#define PSA_WANT_ALG_GCM 1
#define PSA_WANT_KEY_TYPE_AES 1
/* Key exchange and signatures: ECDHE on P-256 and P-384, ECDSA, and RSA
 * signatures (PKCS#1 v1.5 and PSS) for RSA certificates. */
#define PSA_WANT_ALG_ECDH 1
#define PSA_WANT_ALG_ECDSA 1
#define PSA_WANT_ALG_RSA_PKCS1V15_SIGN 1
#define PSA_WANT_ALG_RSA_PSS 1
#define PSA_WANT_ECC_SECP_R1_256 1
#define PSA_WANT_ECC_SECP_R1_384 1
#define PSA_WANT_KEY_TYPE_DERIVE 1
#define PSA_WANT_KEY_TYPE_HMAC 1
#define PSA_WANT_KEY_TYPE_RAW_DATA 1
#define PSA_WANT_KEY_TYPE_ECC_PUBLIC_KEY 1
#define PSA_WANT_KEY_TYPE_ECC_KEY_PAIR_BASIC 1
#define PSA_WANT_KEY_TYPE_ECC_KEY_PAIR_IMPORT 1
#define PSA_WANT_KEY_TYPE_ECC_KEY_PAIR_EXPORT 1
#define PSA_WANT_KEY_TYPE_ECC_KEY_PAIR_GENERATE 1
#define PSA_WANT_KEY_TYPE_RSA_PUBLIC_KEY 1
#define PSA_WANT_KEY_TYPE_RSA_KEY_PAIR_BASIC 1
#define PSA_WANT_KEY_TYPE_RSA_KEY_PAIR_IMPORT 1

/* No operating system. */
#define MBEDTLS_PLATFORM_C
#define MBEDTLS_PLATFORM_MEMORY
#define MBEDTLS_PLATFORM_NO_STD_FUNCTIONS
#define MBEDTLS_MEMORY_BUFFER_ALLOC_C
#define MBEDTLS_MEMORY_ALIGN_MULTIPLE 8
#define MBEDTLS_HAVE_TIME
#define MBEDTLS_HAVE_TIME_DATE
#define MBEDTLS_PLATFORM_TIME_MACRO violet_mbedtls_time
#define MBEDTLS_PLATFORM_TIME_TYPE_MACRO long long
#define MBEDTLS_PLATFORM_MS_TIME_ALT
#define MBEDTLS_PLATFORM_GMTIME_R_ALT
#define MBEDTLS_PLATFORM_ZEROIZE_ALT
/* Formatting and exit, Radio's own (platform.c). */
#define MBEDTLS_PLATFORM_SNPRINTF_MACRO violet_mbedtls_snprintf
#define MBEDTLS_PLATFORM_VSNPRINTF_MACRO violet_mbedtls_vsnprintf
#define MBEDTLS_PLATFORM_EXIT_MACRO violet_mbedtls_exit
#define MBEDTLS_PLATFORM_PRINTF_MACRO violet_mbedtls_printf
#define MBEDTLS_PLATFORM_FPRINTF_MACRO violet_mbedtls_fprintf
#ifndef __ASSEMBLER__
#include <stdarg.h>
#include <stddef.h>
int violet_mbedtls_snprintf(char *, size_t, const char *, ...);
int violet_mbedtls_vsnprintf(char *, size_t, const char *, va_list);
int violet_mbedtls_printf(const char *, ...);
void violet_mbedtls_exit(int);
long long violet_mbedtls_time(long long *);
#endif
#define MBEDTLS_PSA_CRYPTO_C
#define MBEDTLS_PSA_DRIVER_GET_ENTROPY
#define MBEDTLS_HMAC_DRBG_C
#define MBEDTLS_PSA_CRYPTO_RNG_HASH PSA_ALG_SHA_256
/* The Moto G Play has one seed from its loader and no source after it
 * (targets/moto-g-play-2024/wlan/radio_platform.c): its generator is seeded
 * once and never asks again, as BearSSL's HMAC-DRBG did. */
#ifdef VIOLET_TLS_NO_RESEED
#define MBEDTLS_PSA_RNG_RESEED_INTERVAL 0x7fffffff
#endif
#define MBEDTLS_PSA_STATIC_KEY_SLOTS
#define MBEDTLS_PSA_KEY_SLOT_COUNT 16
#define MBEDTLS_PSA_STATIC_KEY_SLOT_BUFFER_SIZE 1232

/* What X.509 and TLS need of the rest. */
#define MBEDTLS_MD_C
#define MBEDTLS_PK_C
#define MBEDTLS_PK_PARSE_C
#define MBEDTLS_ASN1_PARSE_C
#define MBEDTLS_ASN1_WRITE_C
#define MBEDTLS_ECP_NIST_OPTIM
#define MBEDTLS_HAVE_ASM
#define MBEDTLS_AES_FEWER_TABLES
#define MBEDTLS_SHA256_SMALLER
#define MBEDTLS_SHA512_SMALLER
#define MBEDTLS_MPI_MAX_SIZE 512
