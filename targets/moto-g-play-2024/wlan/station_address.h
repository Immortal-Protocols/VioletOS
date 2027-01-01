#pragma once
/* The station's interface (VDEV 0) under the address Radio chose for the
 * network (targets/moto-g-pure/address.rs): the WMI commands that delete it
 * and make it again with another address. The firmware gives an interface
 * its address only when it is made, so a join of a network whose address is
 * not the interface's deletes it (once its link is down and no scan runs)
 * and makes it again, as Linux's ath10k does for a new interface address.
 * Tags and command IDs are ath10k's wmi-tlv.h: VDEV_CREATE 0x5001 with
 * TLV 0x56, VDEV_DELETE 0x5002 with TLV 0x57, and VDEV_DELETE_RESP 0x5006,
 * the event the firmware answers a delete with. */
#include <stdint.h>

enum { FG_VDEV_CREATE_WORDS = 7, FG_VDEV_DELETE_WORDS = 3, FG_VDEV_DELETE_RESP = 0x5006 };

/* WMI_VDEV_CREATE_CMDID: VDEV 0, a station (type 2, no subtype), `mac`. */
static inline unsigned fg_vdev_create(unsigned words[FG_VDEV_CREATE_WORDS], const uint8_t mac[6])
{
    for (unsigned i = 0; i < FG_VDEV_CREATE_WORDS; ++i) words[i] = 0;
    words[0] = 0x5001;
    words[1] = (0x56u << 16) | 20;
    words[3] = 2;
    for (unsigned i = 0; i < 6; ++i) words[5 + i / 4] |= (unsigned)mac[i] << ((i % 4) * 8);
    return FG_VDEV_CREATE_WORDS;
}

/* WMI_VDEV_DELETE_CMDID: VDEV 0. */
static inline unsigned fg_vdev_delete(unsigned words[FG_VDEV_DELETE_WORDS])
{
    words[0] = 0x5002;
    words[1] = (0x57u << 16) | 4;
    words[2] = 0;
    return FG_VDEV_DELETE_WORDS;
}

/* Whether the interface must be made again for `wanted`: it exists and has
 * another address. */
static inline int fg_vdev_readdress(int created, const uint8_t have[6], const uint8_t wanted[6])
{
    if (!created) return 0;
    for (unsigned i = 0; i < 6; ++i)
        if (have[i] != wanted[i]) return 1;
    return 0;
}
