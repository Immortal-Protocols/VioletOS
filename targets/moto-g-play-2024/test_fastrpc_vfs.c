/* Host unit tests for fogona FastRPC reverse-RPC (apps_remotectl + apps_std) VFS. */
#include <assert.h>
#include <stdio.h>
#include <string.h>

#include "fastrpc_vfs.h"

static void w32(uint8_t *p, uint32_t v)
{
    p[0] = (uint8_t)(v & 0xffu);
    p[1] = (uint8_t)((v >> 8) & 0xffu);
    p[2] = (uint8_t)((v >> 16) & 0xffu);
    p[3] = (uint8_t)((v >> 24) & 0xffu);
}

static uint32_t r32(const uint8_t *p)
{
    return (uint32_t)p[0]
         | ((uint32_t)p[1] << 8)
         | ((uint32_t)p[2] << 16)
         | ((uint32_t)p[3] << 24);
}

static uint64_t r64(const uint8_t *p)
{
    return (uint64_t)r32(p) | ((uint64_t)r32(p + 4) << 32);
}

static uint32_t pack_inbufs(uint8_t *buf, uint32_t sc,
                            const void *const *in_ptrs, const uint32_t *in_lens,
                            const uint32_t *out_lens)
{
    unsigned nin = (sc >> 16) & 0xffu;
    unsigned nout = (sc >> 8) & 0xffu;
    uint32_t pos = 0u;
    for (unsigned i = 0; i < nin; ++i) {
        w32(buf + pos, in_lens[i]);
        pos += 4u;
        if (in_lens[i]) {
            uint32_t al = (pos + 7u) & ~7u;
            while (pos < al) buf[pos++] = 0u;
            memcpy(buf + pos, in_ptrs[i], in_lens[i]);
            pos += in_lens[i];
        }
    }
    for (unsigned j = 0; j < nout; ++j) {
        w32(buf + pos, out_lens[j]);
        pos += 4u;
    }
    return pos;
}

static void unpack_outbufs(const uint8_t *buf, uint32_t sc,
                           const uint8_t **out_ptrs, uint32_t *out_lens)
{
    unsigned nout = (sc >> 8) & 0xffu;
    uint32_t pos = 0u;
    for (unsigned j = 0; j < nout; ++j) {
        out_lens[j] = r32(buf + pos);
        pos += 4u;
        if (out_lens[j]) {
            pos = (pos + 7u) & ~7u;
            out_ptrs[j] = buf + pos;
            pos += out_lens[j];
        } else {
            out_ptrs[j] = NULL;
        }
    }
}

static int invoke(struct fastrpc_vfs *vfs, uint32_t h, uint32_t sc,
                  const void *const *in_ptrs, const uint32_t *in_lens,
                  const uint32_t *out_lens, const uint8_t **out_ptrs)
{
    static uint8_t ibuf[8192];
    static uint8_t obuf[8192];
    uint32_t ilen = pack_inbufs(ibuf, sc, in_ptrs, in_lens, out_lens);
    uint32_t oused = 0u;
    int rc = fastrpc_vfs_handle(vfs, h, sc, ibuf, ilen, obuf, sizeof(obuf), &oused);
    uint32_t got_lens[FASTRPC_MAX_ARGS];
    if (rc == 0 && out_ptrs) {
        unpack_outbufs(obuf, sc, out_ptrs, got_lens);
        unsigned nout = (sc >> 8) & 0xffu;
        for (unsigned j = 0; j < nout; ++j) assert(got_lens[j] == out_lens[j]);
    }
    return rc;
}

static void test_remotectl_exact_41_bytes(struct fastrpc_vfs *vfs)
{
    static const char mod_std[] = "apps_std"; /* 9 bytes */
    uint32_t in0[2] = { 9u, 255u };
    const void *ptrs[2] = { in0, mod_std };
    uint32_t ilens[2] = { 8u, 9u };
    uint32_t olens[2] = { 8u, 255u };
    uint8_t raw_in[128];
    uint8_t raw_out[512];
    uint32_t ilen = pack_inbufs(raw_in, 0x00020200u, ptrs, ilens, olens);
    /* Matches observed task-1378 inbufsLen = 0x29 (41 bytes) for apps_std open! */
    assert(ilen == 41u);

    uint32_t oused = 0u;
    int rc = fastrpc_vfs_handle(vfs, FASTRPC_HANDLE_REMOTECTL, 0x00020200u,
                                raw_in, ilen, raw_out, sizeof(raw_out), &oused);
    assert(rc == 0);
    const uint8_t *optrs[2] = { 0 };
    uint32_t glens[2] = { 0 };
    unpack_outbufs(raw_out, 0x00020200u, optrs, glens);
    assert(r32(optrs[0]) == FASTRPC_HANDLE_APPS_STD);
    assert(r32(optrs[0] + 4u) == 0u);

    /* Unknown module returns dlerr != 0 */
    static const char missing[] = "nope_mod";
    in0[0] = sizeof(missing);
    ptrs[1] = missing;
    ilens[1] = sizeof(missing);
    assert(invoke(vfs, 0u, 0x00020200u, ptrs, ilens, olens, optrs) == 0);
    assert(r32(optrs[0]) == 0u);
    assert(r32(optrs[0] + 4u) != 0u);

    /* Close handle cleanly */
    uint32_t cin0[2] = { FASTRPC_HANDLE_APPS_STD, 64u };
    const void *cptrs[1] = { cin0 };
    uint32_t cilens[1] = { 8u };
    uint32_t colens[2] = { 4u, 64u };
    assert(invoke(vfs, 0u, 0x01010200u, cptrs, cilens, colens, optrs) == 0);
}

static void test_rom_files_and_dirs(struct fastrpc_vfs *vfs)
{
    uint32_t h = FASTRPC_HANDLE_APPS_STD;
    const uint8_t *optrs[4] = { 0 };

    /* fopen("/vendor/etc/sensors/./sns_reg_config", "r") */
    static const char reg_cfg[] = "/vendor/etc/sensors/./sns_reg_config";
    static const char rmode[] = "r";
    uint32_t open_hdr[2] = { sizeof(reg_cfg), sizeof(rmode) };
    const void *fptrs[3] = { open_hdr, reg_cfg, rmode };
    uint32_t filens[3] = { 8u, sizeof(reg_cfg), sizeof(rmode) };
    uint32_t folens[1] = { 4u };
    assert(invoke(vfs, h, 0x00030100u, fptrs, filens, folens, optrs) == 0);
    uint32_t sin = r32(optrs[0]);
    assert(sin > 0u);

    /* flen(sin) == 599 */
    const void *sptrs[1] = { &sin };
    uint32_t silens[1] = { 4u };
    uint32_t flolens[1] = { 8u };
    assert(invoke(vfs, h, 0x0a010100u, sptrs, silens, flolens, optrs) == 0);
    assert(r64(optrs[0]) == 599ull);

    /* fgets first line == "version=11\n" */
    uint32_t fg_hdr[2] = { sin, 64u };
    const void *fgptrs[1] = { fg_hdr };
    uint32_t fgilens[1] = { 8u };
    uint32_t fgolens[2] = { 4u, 64u };
    assert(invoke(vfs, h, 0x14010200u, fgptrs, fgilens, fgolens, optrs) == 0);
    assert(r32(optrs[0]) == 0u);
    assert(strcmp((const char *)optrs[1], "version=11\n") == 0);

    /* fseek(sin, 0, SET) + fread(1024) -> 599 written, bEOF = 1 */
    uint32_t sk_hdr[3] = { sin, 0u, 0u };
    const void *skptrs[1] = { sk_hdr };
    uint32_t skilens[1] = { 12u };
    assert(invoke(vfs, h, 0x09010000u, skptrs, skilens, NULL, NULL) == 0);

    uint32_t rd_hdr[2] = { sin, 1024u };
    const void *rdptrs[1] = { rd_hdr };
    uint32_t rdilens[1] = { 8u };
    uint32_t rdolens[2] = { 8u, 1024u };
    assert(invoke(vfs, h, 0x04010200u, rdptrs, rdilens, rdolens, optrs) == 0);
    assert(r32(optrs[0]) == 599u);
    assert(r32(optrs[0] + 4u) == 1u);
    assert(memcmp(optrs[1], "version=11", 10u) == 0);

    /* fclose(sin) */
    assert(invoke(vfs, h, 0x03010000u, sptrs, silens, NULL, NULL) == 0);

    /* fileExists & stat (ext=35) on stk83xx_0.json & soc_id */
    static const char stk[] = "/vendor/etc/sensors/config/stk83xx_0.json";
    uint32_t ex_hdr[1] = { sizeof(stk) };
    const void *exptrs[2] = { ex_hdr, stk };
    uint32_t exilens[2] = { 4u, sizeof(stk) };
    uint32_t exolens[1] = { 1u };
    assert(invoke(vfs, h, 0x16020100u, exptrs, exilens, exolens, optrs) == 0);
    assert(optrs[0][0] == 1u);

    uint32_t st_hdr[2] = { 31u, sizeof(stk) };
    const void *stptrs[2] = { st_hdr, stk };
    uint32_t stilens[2] = { 8u, sizeof(stk) };
    uint32_t stolens[1] = { 96u };
    assert(invoke(vfs, h, 0x1f020100u, stptrs, stilens, stolens, optrs) == 0);
    assert(r64(optrs[0] + 0x28u) == 2868ull);

    /* opendir + readdir("/vendor/etc/sensors/config") sees bengal_default_sensors.json & stk83xx_0.json */
    static const char cfgdir[] = "/vendor/etc/sensors/config";
    uint32_t od_hdr[1] = { sizeof(cfgdir) };
    const void *odptrs[2] = { od_hdr, cfgdir };
    uint32_t odilens[2] = { 4u, sizeof(cfgdir) };
    uint32_t odolens[1] = { 8u };
    assert(invoke(vfs, h, 0x1a020100u, odptrs, odilens, odolens, optrs) == 0);
    uint64_t dh = r64(optrs[0]);
    assert(dh > 0ull);

    int saw_bengal = 0, saw_stk = 0, total = 0;
    for (;;) {
        const void *rdir_ptrs[1] = { &dh };
        uint32_t rdir_ilens[1] = { 8u };
        uint32_t rdir_olens[1] = { 264u };
        assert(invoke(vfs, h, 0x1c010100u, rdir_ptrs, rdir_ilens, rdir_olens, optrs) == 0);
        if (r32(optrs[0] + 260u) != 0u) break;
        const char *name = (const char *)(optrs[0] + 4u);
        if (strcmp(name, "bengal_default_sensors.json") == 0) saw_bengal = 1;
        if (strcmp(name, "stk83xx_0.json") == 0) saw_stk = 1;
        ++total;
    }
    assert(saw_bengal && saw_stk && total >= 44);
    const void *cdir_ptrs[1] = { &dh };
    uint32_t cdir_ilens[1] = { 8u };
    assert(invoke(vfs, h, 0x1b010000u, cdir_ptrs, cdir_ilens, NULL, NULL) == 0);
}

static void test_ram_write_grow_rename_and_env(struct fastrpc_vfs *vfs)
{
    uint32_t h = FASTRPC_HANDLE_APPS_STD;
    const uint8_t *optrs[4] = { 0 };

    static const char tmp[] = "/mnt/vendor/persist/sensors/registry/registry/temp.json";
    static const char dst[] = "/mnt/vendor/persist/sensors/registry/registry/sensors_list.txt";
    static const char wmode[] = "w";
    static const char rmode[] = "r";

    uint32_t ohdr[2] = { sizeof(tmp), sizeof(wmode) };
    const void *fptrs[3] = { ohdr, tmp, wmode };
    uint32_t filens[3] = { 8u, sizeof(tmp), sizeof(wmode) };
    uint32_t folens[1] = { 4u };
    assert(invoke(vfs, h, 0x00030100u, fptrs, filens, folens, optrs) == 0);
    uint32_t sin = r32(optrs[0]);

    /* Write > 2 KiB across two chunks to test vfs_ram_grow. */
    uint8_t chunk[2500];
    memset(chunk, 'A', sizeof(chunk));
    chunk[2499] = 'Z';
    uint32_t whdr[2] = { sin, sizeof(chunk) };
    const void *wptrs[2] = { whdr, chunk };
    uint32_t wilens[2] = { 8u, sizeof(chunk) };
    uint32_t wolens[1] = { 8u };
    assert(invoke(vfs, h, 0x05020100u, wptrs, wilens, wolens, optrs) == 0);
    assert(r32(optrs[0]) == sizeof(chunk));

    const void *sptrs[1] = { &sin };
    uint32_t silens[1] = { 4u };
    assert(invoke(vfs, h, 0x03010000u, sptrs, silens, NULL, NULL) == 0);

    /* frename (ext=33) tmp -> dst */
    uint32_t rhdr[3] = { 33u, sizeof(tmp), sizeof(dst) };
    const void *rptrs[3] = { rhdr, tmp, dst };
    uint32_t rilens[3] = { 12u, sizeof(tmp), sizeof(dst) };
    assert(invoke(vfs, h, 0x1f030000u, rptrs, rilens, NULL, NULL) == 0);

    /* Read back renamed file and verify tail byte */
    uint32_t ohdr2[2] = { sizeof(dst), sizeof(rmode) };
    const void *fptrs2[3] = { ohdr2, dst, rmode };
    uint32_t filens2[3] = { 8u, sizeof(dst), sizeof(rmode) };
    assert(invoke(vfs, h, 0x00030100u, fptrs2, filens2, folens, optrs) == 0);
    uint32_t sin2 = r32(optrs[0]);

    uint32_t rdhdr[2] = { sin2, sizeof(chunk) };
    const void *rdptrs[1] = { rdhdr };
    uint32_t rdilens[1] = { 8u };
    uint32_t rdolens[2] = { 8u, sizeof(chunk) };
    assert(invoke(vfs, h, 0x04010200u, rdptrs, rdilens, rdolens, optrs) == 0);
    assert(r32(optrs[0]) == sizeof(chunk));
    assert(optrs[1][0] == 'A' && optrs[1][2499] == 'Z');
    assert(invoke(vfs, h, 0x03010000u, &((const void *){&sin2}), silens, NULL, NULL) == 0);

    /* getenv + fopen_with_env */
    static const char envk[] = "ADSP_LIBRARY_PATH";
    static const char delim[] = ";";
    static const char fname[] = "stk83xx_0.json";
    uint32_t gehdr[2] = { sizeof(envk), 128u };
    const void *geptrs[2] = { gehdr, envk };
    uint32_t geilens[2] = { 8u, sizeof(envk) };
    uint32_t geolens[2] = { 4u, 128u };
    assert(invoke(vfs, h, 0x10020200u, geptrs, geilens, geolens, optrs) == 0);
    assert(strstr((const char *)optrs[1], "/vendor/etc/sensors/config") != NULL);

    uint32_t feh[4] = { sizeof(envk), sizeof(delim), sizeof(fname), sizeof(rmode) };
    const void *feptrs[5] = { feh, envk, delim, fname, rmode };
    uint32_t feilens[5] = { 16u, sizeof(envk), sizeof(delim), sizeof(fname), sizeof(rmode) };
    assert(invoke(vfs, h, 0x13050100u, feptrs, feilens, folens, optrs) == 0);
    uint32_t sin3 = r32(optrs[0]);
    assert(invoke(vfs, h, 0x03010000u, &((const void *){&sin3}), silens, NULL, NULL) == 0);

    /* Create, write, close, and rename 120 registry files to verify scaling past 64. */
    for (int i = 0; i < 120; ++i) {
        char p_tmp[96], p_dst[96];
        int nt = snprintf(p_tmp, sizeof(p_tmp), "/mnt/vendor/persist/sensors/registry/registry/tmp_%d", i);
        int nd = snprintf(p_dst, sizeof(p_dst), "/mnt/vendor/persist/sensors/registry/registry/grp_%d", i);
        uint32_t h1[2] = { (uint32_t)nt + 1u, sizeof(wmode) };
        const void *p1[3] = { h1, p_tmp, wmode };
        uint32_t l1[3] = { 8u, (uint32_t)nt + 1u, sizeof(wmode) };
        assert(invoke(vfs, h, 0x00030100u, p1, l1, folens, optrs) == 0);
        uint32_t fs = r32(optrs[0]);
        uint8_t payload[16] = { (uint8_t)i, 0x55u };
        uint32_t wh[2] = { fs, sizeof(payload) };
        const void *wp[2] = { wh, payload };
        uint32_t wl[2] = { 8u, sizeof(payload) };
        assert(invoke(vfs, h, 0x05020100u, wp, wl, wolens, optrs) == 0);
        assert(invoke(vfs, h, 0x03010000u, &((const void *){&fs}), silens, NULL, NULL) == 0);
        uint32_t rnh[3] = { 33u, (uint32_t)nt + 1u, (uint32_t)nd + 1u };
        const void *rnp[3] = { rnh, p_tmp, p_dst };
        uint32_t rnl[3] = { 12u, (uint32_t)nt + 1u, (uint32_t)nd + 1u };
        assert(invoke(vfs, h, 0x1f030000u, rnp, rnl, NULL, NULL) == 0);
    }
    /* Verify remove & rename-overwrite recycle arena cleanly without leaking slots. */
    assert(vfs->ram_count == 121u);
    for (int i = 0; i < 60; ++i) {
        char p_dst[96];
        int nd = snprintf(p_dst, sizeof(p_dst), "/mnt/vendor/persist/sensors/registry/registry/grp_%d", i);
        uint32_t rmh[1] = { (uint32_t)nd + 1u };
        const void *rmp[2] = { rmh, p_dst };
        uint32_t rml[2] = { 4u, (uint32_t)nd + 1u };
        assert(invoke(vfs, h, 0x18020000u, rmp, rml, NULL, NULL) == 0);
    }
    assert(vfs->ram_count == 61u);
}

int main(void)
{
    static struct fastrpc_vfs vfs;
    static uint8_t arena[192u * 1024u];
    fastrpc_vfs_init(&vfs, arena, sizeof(arena));

    test_remotectl_exact_41_bytes(&vfs);
    test_rom_files_and_dirs(&vfs);
    test_ram_write_grow_rename_and_env(&vfs);

    printf("fastrpc_vfs: ok (rev=%u fopen=%u opendir=%u readdir=%u fwrite=%u rename=%u)\n",
           vfs.rev_calls, vfs.fopen_calls, vfs.opendir_calls,
           vfs.readdir_calls, vfs.fwrite_calls, vfs.rename_calls);
    return 0;
}
