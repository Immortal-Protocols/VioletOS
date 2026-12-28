#include "bt_address.h"
#include <assert.h>
#include <string.h>
#include <stdio.h>

static int find(const char *text, uint8_t out[6])
{
    memset(out, 0xaa, 6);
    return bt_find_address((const uint8_t *)text, strlen(text), out);
}
int main(void)
{
    uint8_t a[6];
    const uint8_t want[6] = {0x02, 0x11, 0x22, 0xab, 0xcd, 0xef};
    assert(find("androidboot.bootdevice=4804000.ufshc\nandroidboot.btmacaddr=02:11:22:AB:cd:EF\nandroidboot.x=1", a));
    assert(!memcmp(a, want, 6));
    assert(find("androidboot.btmacaddr = \"02:11:22:ab:cd:ef\"", a) && !memcmp(a, want, 6));
    assert(find("androidboot.btmacaddr=02:11:22:ab:cd:ef", a) && !memcmp(a, want, 6)); /* at the very end */
    /* a bad one is passed over for a good one */
    assert(find("androidboot.btmacaddr=zz:11:22:ab:cd:ef androidboot.btmacaddr=02:11:22:ab:cd:ef", a) && !memcmp(a, want, 6));
    assert(!find("", a));
    assert(!find("androidboot.btmacaddr=", a));
    assert(!find("androidboot.btmacaddr=02:11:22:ab:cd:e", a));
    assert(!find("androidboot.btmacaddr=021122abcdef0000000", a));
    assert(!find("androidboot.btmacaddr=00:00:00:00:00:00", a));
    assert(!find("androidboot.btmacaddr=ff:ff:ff:ff:ff:ff", a));
    assert(!find("androidboot.wifimacaddr=02:11:22:ab:cd:ef", a));
    puts("bt_address: ok");
    return 0;
}
