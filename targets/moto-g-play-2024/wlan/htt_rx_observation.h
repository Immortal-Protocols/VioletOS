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
#define FG_RX_CCMP (6u << 28)
#define FG_RX_NATIVE_WIFI (1u << 8)

static inline int fg_rx_normal_indication(unsigned info, unsigned vdev)
{
    // In-order RX indications use different processing for offload and fragments.
    return vdev == 0 && !(info & ((1u << 5) | (1u << 6)));
}

// Numeric observation only. Cipher and original Protected come from the
// first MSDU, while the final error status comes from the last. Classify
// only when the same completed descriptor supplies both.
static inline int fg_rx_ccmp_confirmed(uint32_t attention, uint32_t mpdu_info0,
                                       uint32_t msdu_info1, uint32_t end_info0)
{
    const uint32_t peer_errors = (1u << 3) | (1u << 4); // peer index invalid/timeout
    const uint32_t incomplete = (1u << 13) | (1u << 16) | (1u << 17) |
                                (1u << 26) | (1u << 27); // fragment, overflow, length
    // Hardware reports encryption required, MIC failure, decryption failure or FCS failure.
    const uint32_t crypto_errors = (1u << 24) | (1u << 28) | (1u << 29) | (1u << 30);
    return (attention & (FG_RX_MSDU_DONE | peer_errors | incomplete | crypto_errors)) == FG_RX_MSDU_DONE &&
           (end_info0 & (FG_RX_FIRST_MSDU | FG_RX_LAST_MSDU | (1u << 18))) == (FG_RX_FIRST_MSDU | FG_RX_LAST_MSDU) &&
           (msdu_info1 & (3u << 8)) == FG_RX_NATIVE_WIFI &&
           (mpdu_info0 & (FG_RX_ORIGINAL_PROTECTED | (15u << 28))) == (FG_RX_ORIGINAL_PROTECTED | FG_RX_CCMP);
}
