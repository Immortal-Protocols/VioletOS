/* QMI LOC over the existing modem QRTR endpoint. Radio owns this state on
 * one thread. Only the dedicated LOC client receives position indications.
 * Wire definitions: libqmi data/qmi-service-loc.json. */
#include <stdint.h>

enum { LOC_SERVICE = 0x10, LOC_CLIENT = 0x7003, LOC_REGISTER = 0x21,
       LOC_START = 0x22, LOC_STOP = 0x23, LOC_POSITION = 0x24 };

struct LocState {
    unsigned port, owner, active_owner, txn, waiting, registered, active;
    uint8_t session, valid, fix[16];
    unsigned long expires, retry, fix_time;
};

static struct LocState loc;

static unsigned loc_u16(const uint8_t *p) { return p[0] | ((unsigned)p[1] << 8); }
static uint64_t loc_bits(const uint8_t *p, unsigned len)
{
    uint64_t v = 0;
    for (unsigned i = 0; i < len; ++i) v |= (uint64_t)p[i] << (i * 8);
    return v;
}

static void loc_clear_fix(void)
{
    loc.valid = 0;
    for (unsigned i = 0; i < sizeof(loc.fix); ++i) loc.fix[i] = 0;
}

/* The caller renews a short lease while it is visible. A new foreground
 * session must never receive the previous session's last point. */
static int loc_query(unsigned owner, uint8_t *out, unsigned long now, unsigned long hz)
{
    if (owner != loc.owner) loc_clear_fix();
    loc.owner = owner;
    loc.expires = owner ? now + 5 * hz : 0;
    if (!owner || !loc.port) return -1;
    if (!loc.valid || loc.active_owner != owner || now - loc.fix_time > 5 * hz) return 0;
    for (unsigned i = 0; i < sizeof(loc.fix); ++i) out[i] = loc.fix[i];
    return 1;
}

static unsigned loc_request(uint8_t *p, unsigned long now)
{
    if (loc.owner && now >= loc.expires) {
        loc.owner = 0;
        loc_clear_fix();
    }
    if (!loc.port || now < loc.retry) return 0;
    unsigned op = 0;
    if (loc.active && loc.active_owner != loc.owner) op = LOC_STOP;
    else if (loc.owner && !loc.registered) op = LOC_REGISTER;
    else if (loc.owner && !loc.active) op = LOC_START;
    /* Retry the same transaction until the modem answers. */
    else if (loc.waiting) op = loc.waiting;
    if (!op) return 0;
    unsigned txn = op == loc.waiting ? loc.txn : (loc.txn + 1) & 0xffff;
    p[0] = 0; p[1] = txn; p[2] = txn >> 8; p[3] = op; p[4] = 0;
    p[7] = 1; p[9] = 0;
    unsigned len;
    if (op == LOC_REGISTER) {
        p[8] = 8; p[10] = 1; /* Position Report event. */
        for (unsigned i = 11; i < 18; ++i) p[i] = 0;
        len = 18;
    } else {
        p[8] = 1;
        p[10] = op == LOC_START && !loc.active ? (uint8_t)(loc.session % 255 + 1) : loc.session;
        len = 11;
        if (op == LOC_START) {
            /* Periodic fixes, with a one-second minimum interval. */
            const uint8_t options[] = {0x10,4,0,1,0,0,0, 0x13,4,0,0xe8,3,0,0};
            for (unsigned i = 0; i < sizeof(options); ++i) p[len++] = options[i];
        }
    }
    p[5] = len - 7; p[6] = 0;
    return len;
}

static void loc_sent(const uint8_t *p, unsigned long now, unsigned long hz)
{
    loc.waiting = p[3];
    loc.txn = loc_u16(p + 1);
    loc.retry = now + hz;
    if (p[3] == LOC_START && !loc.active) {
        loc.session = p[10]; loc.active_owner = loc.owner; loc.active = 1;
        loc_clear_fix();
    }
}

static void loc_receive(const uint8_t *p, unsigned n, unsigned long now)
{
    if (n < 7 || loc_u16(p + 5) != n - 7) return;
    unsigned msg = loc_u16(p + 3);
    int reply = p[0] == 2 && msg == loc.waiting && loc_u16(p+1) == loc.txn;
    int position = p[0] == 4 && msg == LOC_POSITION && loc.active && loc.owner &&
                   loc.active_owner == loc.owner && now < loc.expires;
    if (!reply && !position) return;
    const uint8_t *lat = 0, *lon = 0;
    unsigned result = ~0u, status = ~0u, session = 0, satellite = 1;
    unsigned off = 7;
    while (off < n) {
        if (n - off < 3) return;
        unsigned tag = p[off], len = loc_u16(p + off + 1);
        off += 3;
        if (len > n - off) return;
        const uint8_t *value = p + off;
        if (reply && tag == 2 && len == 4) result = loc_u16(value);
        if (position) {
            if (tag == 1 && len == 4) status = (unsigned)loc_bits(value, 4);
            if (tag == 2 && len == 1) session = value[0];
            if (tag == 0x10 && len == 8) lat = value;
            if (tag == 0x11 && len == 8) lon = value;
            if (tag == 0x23 && len == 4) satellite = value[0] & 1;
        }
        off += len;
    }
    if (reply && result != ~0u) {
        loc.waiting = 0;
        if (msg == LOC_REGISTER) loc.registered = !result;
        if ((msg == LOC_STOP && !result) || (msg == LOC_START && result)) {
            loc.active = 0; loc.active_owner = 0; loc_clear_fix();
        }
        if (!result) loc.retry = now;
        return;
    }
    if (!position || status || session != loc.session || !lat || !lon || !satellite) return;
    /* Binary64 absolute limits (90°, 180°) also reject infinities and NaNs.
     * Leave the modem/Radio process free of floating-point registers. */
    const uint64_t absolute = UINT64_MAX >> 1;
    if ((loc_bits(lat, 8) & absolute) > UINT64_C(0x4056800000000000) ||
        (loc_bits(lon, 8) & absolute) > UINT64_C(0x4066800000000000)) return;
    for (unsigned i = 0; i < 8; ++i) { loc.fix[i] = lat[i]; loc.fix[i + 8] = lon[i]; }
    loc.valid = 1; loc.fix_time = now;
}
