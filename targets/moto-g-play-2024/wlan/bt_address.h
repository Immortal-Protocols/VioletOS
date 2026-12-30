#pragma once
/* This phone's Bluetooth address, as Motorola's bootloader states it in the
 * device tree (/chosen mmi,bootconfig: "androidboot.btmacaddr=AA:BB:..."). The
 * controller's own is the same on every unit (its NVM's). Host-tested by
 * test_bt_address.c. */
#include <stdint.h>

static int bt_hex(uint8_t c)
{
    return c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10
         : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
}

/* The first well-formed address after the key in `text`, first byte first. A
 * group address, all zeros and anything but six pairs are no address. */
static int bt_find_address(const uint8_t *text, unsigned long size, uint8_t out[6])
{
    static const char key[] = "androidboot.btmacaddr";
    enum { KEY = sizeof(key) - 1, PAIRS = 17 };
    for (unsigned long at = 0; size >= KEY + 1 + PAIRS && at <= size - KEY - 1 - PAIRS; ++at) {
        unsigned n = 0;
        while (n < KEY && text[at + n] == (uint8_t)key[n]) ++n;
        if (n != KEY) continue;
        const uint8_t *p = text + at + KEY, *end = text + size;
        while (p < end && (*p == ' ' || *p == '=' || *p == '"')) ++p;
        if (end - p < PAIRS) continue;
        uint8_t any = 0;
        unsigned k = 0;
        for (; k < 6; ++k, p += 3) {
            int high = bt_hex(p[0]), low = bt_hex(p[1]);
            if (high < 0 || low < 0 || (k < 5 && p[2] != ':')) break;
            out[k] = (uint8_t)(high << 4 | low);
            any |= out[k];
        }
        if (k == 6 && any && !(out[0] & 1)) return 1;
    }
    return 0;
}
