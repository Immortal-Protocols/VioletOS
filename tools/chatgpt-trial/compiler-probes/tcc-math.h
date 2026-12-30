/* Force-include for TinyCC builds linked with the Violet musl sysroot. */
#if defined(__TINYC__) && !defined(VIOLET_TCC_MATH_H)
#define VIOLET_TCC_MATH_H
#include <math.h>
#ifndef __builtin_fabsf
#define __builtin_fabsf fabsf
#endif
#ifndef __builtin_sqrtf
#define __builtin_sqrtf sqrtf
#endif
#endif
