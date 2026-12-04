#pragma once
#include <stdint.h>

// The same dword offsets are sent in htt_rx_ring_rx_desc_offsets. Fields
// within those blocks follow Linux ath10k htt_rx_desc_v2 for WCN3990.
enum {
    FG_RX_ATTENTION = 1, FG_RX_MPDU_START = 4, FG_RX_MSDU_START = 7,
    FG_RX_MSDU_END = 12, FG_RX_PAYLOAD = 90
};

#define FG_RX_MSDU_DONE (1u << 31)
#define FG_RX_FIRST_MSDU (1u << 14)
#define FG_RX_LAST_MSDU (1u << 15)
#define FG_RX_ORIGINAL_PROTECTED (1u << 13)
enum { FG_RX_CIPHER_CCMP = 6, FG_RX_CIPHER_NONE = 7, FG_RX_LAST_KNOWN_CIPHER = 10 };
#define FG_RX_CCMP ((uint32_t)FG_RX_CIPHER_CCMP << 28)
#define FG_RX_NATIVE_WIFI (1u << 8)

static inline int fg_rx_normal_indication(unsigned info, unsigned vdev)
{
    // Only TID bits are defined for ordinary in-order data on the station VDEV.
    return vdev == 0 && !(info & ~0x1fu);
}

enum FgRxProtection {
    FG_RX_UNCLASSIFIED,
    FG_RX_CONFIRMED,
    FG_RX_REJECTED
};

// Use only completed, ordinary native-Wi-Fi descriptors whose first-MSDU
// crypto information and last-MSDU integrity status describe the same MPDU.
static inline enum FgRxProtection fg_rx_protection(int normal_indication, uint32_t attention,
                                                    uint32_t mpdu_info0, uint32_t msdu_info1,
                                                    uint32_t end_info0)
{
    const uint32_t peer_errors = (1u << 3) | (1u << 4);
    const uint32_t non_data = (1u << 7) | (1u << 8) | (1u << 9); // null, management or control
    const uint32_t incomplete = (1u << 13) | (1u << 16) | (1u << 17) |
                                (1u << 26) | (1u << 27) | (1u << 30); // fragment, length, overflow or FCS
    const uint32_t whole = FG_RX_FIRST_MSDU | FG_RX_LAST_MSDU;
    if (!normal_indication || (attention & (FG_RX_MSDU_DONE | peer_errors | non_data | incomplete)) != FG_RX_MSDU_DONE ||
        (end_info0 & (whole | (1u << 18))) != whole || (msdu_info1 & (3u << 8)) != FG_RX_NATIVE_WIFI)
        return FG_RX_UNCLASSIFIED;

    // ath10k rx_desc.h defines encrypt_type values 0..10, with 7 meaning no cipher.
    // A secured Fogona association negotiates CCMP-128 for both unicast and group data.
    unsigned cipher = mpdu_info0 >> 28;
    if (cipher > FG_RX_LAST_KNOWN_CIPHER) return FG_RX_UNCLASSIFIED;
    int original_protected = (mpdu_info0 & FG_RX_ORIGINAL_PROTECTED) != 0;
    int encryption_required = (attention & (1u << 24)) != 0; // firmware observed clear data
    if (!original_protected)
        return (cipher == FG_RX_CIPHER_NONE || encryption_required) ? FG_RX_REJECTED : FG_RX_UNCLASSIFIED;
    if (encryption_required || cipher == FG_RX_CIPHER_NONE)
        return FG_RX_UNCLASSIFIED; // contradictory origin/cipher reports
    if (cipher != FG_RX_CIPHER_CCMP || (attention & (1u << 29)))
        return FG_RX_REJECTED; // different documented cipher or failed decryption
    if (attention & (1u << 28)) return FG_RX_UNCLASSIFIED; // TKIP-only MIC status on CCMP
    return FG_RX_CONFIRMED;
}
