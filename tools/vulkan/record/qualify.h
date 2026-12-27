/* Development boot only. Two build-time hash-pinned Turnip command images.
 * Runs after the existing loader's 3D smoke test and before any client starts.
 * No runtime input, command API or changes to the translation tables. */
extern const uint32_t vk_probe[], vk_probe_end[], vk_dynamic[], vk_dynamic_end[];

static int turnip_check(struct GpuRing *rb, int graphics,
                        void (*logx)(const char *, uint64_t)) {
    const uint32_t surface = 0xf2c00000u;
    const uint32_t code = 0xf1100000u;
    const uint32_t *data = graphics ? vk_dynamic : vk_probe;
    uintptr_t end = (uintptr_t)(graphics ? vk_dynamic_end : vk_probe_end);
    uint32_t seq = graphics ? 8 : 7;
    if (!rb_wait_idle(rb, 100000u) ||
        r64(FG_GPU_SMMU_CB0_PA + 0x20u) != ((0x100ull << 48) | GPU_PT_L1_PA) ||
        (r32(FG_GPU_SMMU_CB0_PA + 0x58u) & 0x1feu) ||
        end - (uintptr_t)data != (graphics ? 11856u : 6984u)) return 0;
    mem_zero_words(code, 0x20000u);
    mem_zero_words(surface, 0x24000u);
    for (const uint32_t *p = data; (uintptr_t)p < end; p += 2) {
        if ((p[0] & 3u) || (p[0] - surface >= 0x24000u && p[0] - code >= 0x20000u))
            return 0;
        w32(p[0], p[1]);
    }
    __asm__ volatile("dsb sy" ::: "memory");
    for (const uint32_t *p = data; (uintptr_t)p < end; p += 2)
        if (r32(p[0]) != p[1]) return 0;
    // A new result must replace this marker, even on repeated warm boots.
    uint32_t dst = surface + (graphics ? 0x14000u : 0xc000u);
    w32(dst, 0xdeadbeefu);
    w32(GPU_TS6_PA, 0);
    logx("vk: dispatch     ", seq);
    rb_emit(rb, fg_pm4_pkt7(CP_EVENT_WRITE, 1));
    rb_emit(rb, 0x31u);
    rb_emit(rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
    rb_emit(rb, fg_pm4_pkt7(CP_INDIRECT_BUFFER, 3));
    rb_emit(rb, surface + (graphics ? 0x18000u : 0x14000u));
    rb_emit(rb, 0);
    rb_emit(rb, graphics ? 992u / 4 : 692u / 4);
    rb_emit(rb, fg_pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
    rb_emit(rb, fg_pm4_pkt7(CP_EVENT_WRITE, 4));
    rb_emit(rb, 0x04u);
    rb_emit(rb, GPU_TS6_PA);
    rb_emit(rb, 0);
    rb_emit(rb, seq);
    rb_kick(rb);
    if (!rb_wait_mem32(GPU_TS6_PA, seq, 350000u) || !rb_wait_idle(rb, 100000u)
        || (r32(FG_GPU_SMMU_CB0_PA + 0x58u) & 0x1feu)) return 0;
    __asm__ volatile("dsb sy" ::: "memory");
    int ok = 1;
    if (graphics) {
        static const uint32_t pos[] = {2+2*64,62+62*64,20+20*64,44+20*64,32+40*64};
        static const uint32_t rgba[] = {0xff000000,0xff000000,0xff0000ff,0xff00ff00,0xffff0000};
        for (unsigned i = 0; i < 5; i++) {
            uint32_t px = r32(dst + 4u * pos[i]);
            logx("vk: rgba         ", ((uint64_t)pos[i] << 32) | px);
            if (px != rgba[i]) ok = 0;
        }
    } else {
        uint32_t value = r32(dst);
        logx("vk: compute      ", value);
        ok = value == 0xff3366cc;
    }
    mem_zero_words(code, 0x20000u);
    mem_zero_words(surface, 0x24000u);
    __asm__ volatile("dsb sy" ::: "memory");
    logx("vk: passed       ", ok ? seq : 0);
    return ok;
}
