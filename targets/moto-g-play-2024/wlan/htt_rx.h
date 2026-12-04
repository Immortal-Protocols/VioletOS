#pragma once
#include <stdint.h>

/* Copy completed HTT payloads out of uncached DMA before returning the
   descriptor. Use naturally aligned device reads, including at either end.
   The cached Ethernet queue destination can have a different alignment. */
static inline void fg_htt_copy_rx(uint8_t *dst, const volatile uint8_t *src, unsigned len)
{
    typedef uint32_t dma_word __attribute__((__may_alias__));
    while (len && ((uintptr_t)src & (sizeof(dma_word) - 1))) {
        *dst++ = *src++;
        --len;
    }
    while (len >= sizeof(dma_word)) {
        dma_word word = *(const volatile dma_word *)src;
        if (((uintptr_t)dst & (sizeof(word) - 1)) == 0)
            *(dma_word *)dst = word;
        else
            __builtin_memcpy(dst, &word, sizeof(word));
        src += sizeof(word);
        dst += sizeof(word);
        len -= sizeof(word);
    }
    while (len) {
        *dst++ = *src++;
        --len;
    }
}
