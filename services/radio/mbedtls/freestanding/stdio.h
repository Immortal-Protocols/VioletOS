/* No C library and no files: FILE is only named, never used. */
#pragma once
#include <stddef.h>
#include <stdarg.h>
typedef struct violet_no_file FILE;
int violet_mbedtls_snprintf(char *, size_t, const char *, ...);
int violet_mbedtls_vsnprintf(char *, size_t, const char *, va_list);
int violet_mbedtls_printf(const char *, ...);
int violet_mbedtls_fprintf(FILE *, const char *, ...);
