"""Unit tests for Fogona ACDB graph, calibration and GPR command packing."""
import hashlib
import os
import struct
import unittest
from pathlib import Path
from unittest import mock

import speaker_graph


FACTORY_ACDB = Path(os.environ.get(
    "FOGONA_FACTORY_ACDB",
    "/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/factory/"
    "fogona-speaker-size-next/runtime/vendor/etc/acdbdata/bengal_idp/IDP_acdb_cal.acdb",
))
FACTORY_ACF = Path(os.environ.get(
    "FOGONA_FACTORY_ACF",
    "/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/fogona-stock/audio-aw882xx_acf.bin",
))


def _unpack_gpr_stream(stream):
    packets = []
    pos = 0
    while pos < len(stream):
        pkt_len, = struct.unpack_from("<I", stream, pos)
        pos += 4
        pkt = stream[pos:pos + pkt_len]
        assert len(pkt) == pkt_len
        pos += pkt_len
        hdr = struct.unpack_from("<6I", pkt, 0)
        assert (hdr[0] >> 8) == pkt_len
        assert pkt_len % 4 == 0
        packets.append((hdr[2], hdr[3], hdr[4], hdr[5], pkt[24:]))
    assert pos == len(stream)
    return packets


def _unpack_param_tlvs(blob):
    out = []
    pos = 0
    while pos < len(blob):
        miid, pid, sz, err = struct.unpack_from("<4I", blob, pos)
        assert err == 0
        pos += 16
        assert pos + sz <= len(blob)
        out.append((miid, pid, blob[pos:pos + sz]))
        pos += sz + (-sz % 8)
    assert pos == len(blob)
    return out


def _build_synthetic_acdb():
    """Construct a minimal, self-contained ACDB exercising every chunk parser."""
    pool = bytearray()

    def add_pool(data):
        off = len(pool)
        pool.extend(struct.pack("<I", len(data)))
        pool.extend(data)
        pool.extend(bytes(-len(data) % 4))
        return off

    def sg_entry(sg_id, miid_params):
        spf = bytearray()
        for pid, payload in miid_params:
            spf.extend(struct.pack("<3I", 1, pid, len(payload)))
            spf.extend(payload)
            spf.extend(bytes(-len(payload) % 8))
        blk = struct.pack("<3I", sg_id, 12 + len(spf), 4) + struct.pack("<I", sg_id)
        blk += struct.pack("<I", len(spf)) + spf
        return blk

    def props_block(entries):
        body = bytearray()
        for sg_id, miid_params in entries:
            body.extend(sg_entry(sg_id, miid_params))
        return struct.pack("<2I", 4 + len(body), len(entries)) + body

    spk_props = len(pool)
    pool.extend(props_block([
        (0xb0000002, [(0x08001061, b"\x01\x00\x00\x00")]),
        (0xb0000008, [(0x08001001, b"\x09\x00\x00\xe0")]),
        (0xb000001c, [(0x08001001, b"\x24\x00\x00\xe0")]),
        (0xb0000001, [(0x08001000, b"\x01\x00\x00\x00")]),
    ]))
    vi_props = len(pool)
    pool.extend(props_block([(0xb00000d5, [(0x08001001, b"\x22\x01\x00\xe0")])]))
    hp_props = len(pool)
    pool.extend(props_block([(0xb0000014, [(0x08001001, b"\x14\x00\x00\xe0")])]))
    mic_props = len(pool)
    pool.extend(props_block([(0xb00000ce, [(0x08001000, b"\xce\x00\x00\xb0")]),
                             (0xb0000039, [(0x08001000, b"\x39\x00\x00\xb0")])]))

    # Edge payloads (pid=1 in SCDE)
    e1_po = add_pool(struct.pack("<5I", 1, 0x4163, 1, 0x40b6, 2))
    e2_po = add_pool(struct.pack("<5I", 1, 0x40b6, 1, 0x4062, 6))
    e3_po = add_pool(struct.pack("<5I", 1, 0x4707, 1, 0x4012, 2))
    scde = bytearray()
    scdo = bytearray()
    sclu_rows = []
    for src, dst, po in ((0xb0000001, 0xb000001c, e1_po),
                         (0xb000001c, 0xb0000008, e2_po),
                         (0xb0000008, 0xb0000002, e3_po)):
        de_o, do_o = len(scde), len(scdo)
        scde.extend(struct.pack("<2I", 1, 1))
        scdo.extend(struct.pack("<2I", 1, po))
        sclu_rows.append((src, dst, de_o, do_o))
    sclu = struct.pack("<I", len(sclu_rows)) + b"".join(struct.pack("<4I", *r) for r in sclu_rows)

    # CAKT key vectors
    cakt = bytearray()
    def add_cakt(keys):
        off = len(cakt)
        cakt.extend(struct.pack("<I", len(keys)))
        if keys:
            cakt.extend(struct.pack("<" + "I" * len(keys), *keys))
        return off

    k_empty = add_cakt(())
    k_d0 = add_cakt((0xD0000000,))
    k_d2 = add_cakt((0xD2000000,))
    k_e8 = add_cakt((0xE8000000,))
    k_bf = add_cakt((0xBF000000,))

    cdde = bytearray()
    cddo = bytearray()
    cdlu = bytearray()
    def add_cal_table(rows):
        coff = len(cdlu)
        nkc = len(rows[0][0])
        cdlu.extend(struct.pack("<2I", nkc, len(rows)))
        for vals, kvs in rows:
            if nkc:
                cdlu.extend(struct.pack("<" + "I" * nkc, *vals))
            de_o, do_o = len(cdde), len(cddo)
            cdde.extend(struct.pack("<I", len(kvs)))
            cddo.extend(struct.pack("<I", len(kvs)))
            for miid, pid, blob in kvs:
                cdde.extend(struct.pack("<2I", miid, pid))
                cddo.extend(struct.pack("<I", add_pool(blob)))
            cdlu.extend(struct.pack("<3I", de_o, do_o, 0))
        return coff

    c_01 = add_cal_table([((), [(0x4163, 0x0800113a, b"\x00\x00\x00\x00")])])
    c_1c = add_cal_table([((), [(0x40b6, 0x08001024, b"\xff" * 8)])])
    c_08_d = add_cal_table([((), [(0x4707, 0x10013d25, b"\xaa" * 64), (0x401d, 0x08001024, b"\xff" * 8)])])
    c_08_r = add_cal_table([([0], [(0x45b3, 0x08001026, struct.pack("<I", 0))]),
                            ([1], [(0x45b3, 0x08001026, struct.pack("<I", 1))])])
    c_08_g = add_cal_table([([0], [(0x4017, 0x08001026, struct.pack("<I", 0))]),
                            ([12], [(0x4017, 0x08001026, struct.pack("<I", 1))])])
    c_02_d = add_cal_table([((), [(0x4490, 0x10013d25, b"\x11" * 64),
                                  (0x43b1, 0x08001019, struct.pack("<IIHH", 0, 0, 1, 1))])])
    c_02_e = add_cal_table([([0], [(0x4490, 0x10013d25, b"\x22" * 64)]),
                            ([1], [(0x4490, 0x10013d25, b"\x33" * 64)])])
    c_d5_d = add_cal_table([((), [(0x449a, 0x10013d13, struct.pack("<I", 1)),
                                  (0x449b, 0x08001019, struct.pack("<IIHH", 0, 0, 1, 1))])])
    c_d5_v = add_cal_table([([2], [(0x449b, 0x08001019, struct.pack("<IIHH", 3, 0, 2, 1))])])

    cslu_entries = [
        (0xb0000001, [(k_empty, c_01)]),
        (0xb000001c, [(k_empty, c_1c)]),
        (0xb0000008, [(k_d0, c_08_r), (k_d2, c_08_g), (k_empty, c_08_d)]),
        (0xb0000002, [(k_e8, c_02_e), (k_empty, c_02_d)]),
        (0xb00000d5, [(k_bf, c_d5_v), (k_empty, c_d5_d)]),
    ]
    cslu = bytearray(struct.pack("<I", len(cslu_entries)))
    for sg_id, lst in cslu_entries:
        cslu.extend(struct.pack("<2I", sg_id, len(lst)))
        for k_o, c_o in lst:
            cslu.extend(struct.pack("<2I", k_o, c_o))

    # MTKL / MTKT / MTLU / MTDE / MTDO
    mtk_pool = add_pool(struct.pack("<4I", 3, 0xA5000000, 0xA6000000, 0xA9000000))
    mtkl = struct.pack("<I", 2) + struct.pack("<4I", 0xC0000011, mtk_pool, 0xC0000019, mtk_pool)
    mtde = bytearray()
    mtdo = bytearray()
    mtlu = bytearray()
    def add_mtlu(miid, pid, blob):
        mo = len(mtlu)
        mtlu.extend(struct.pack("<2I", 3, 1))
        mtlu.extend(struct.pack("<3I", 48000, 16, 2))
        de_o, do_o = len(mtde), len(mtdo)
        mtde.extend(struct.pack("<3I", 1, miid, pid))
        mtdo.extend(struct.pack("<2I", 1, add_pool(blob)))
        mtlu.extend(struct.pack("<2I", de_o, do_o))
        return mo

    m19 = add_mtlu(0x40b6, 0x08001024, struct.pack("<3I", 48000, 0x20010, 0x20001))
    m11 = add_mtlu(0x401d, 0x08001024, struct.pack("<3I", 48000, 0x20010, 0x20001))
    mtkt = struct.pack("<I", 2) + struct.pack("<6I", 0xb000001c, 0xC0000019, m19, 0xb0000008, 0xC0000011, m11)

    # GKVL / GKVT
    gkvl = bytearray()
    gkvt_groups = []
    def add_gkv(kv, props_off):
        ks = sorted(kv)
        l_off = len(gkvl)
        gkvl.extend(struct.pack("<2I", len(ks), 1))
        gkvl.extend(struct.pack("<" + "I" * (len(ks) + 2), *[kv[k] for k in ks], 0, props_off))
        gkvt_groups.append((ks, l_off))

    add_gkv(speaker_graph.KEY_VALUES, spk_props)
    add_gkv(speaker_graph.VI_KEY_VALUES, vi_props)
    hp_kv = dict(speaker_graph.KEY_VALUES)
    hp_kv[0xa2000000] = 0xa2000002
    add_gkv(hp_kv, hp_props)
    add_gkv({0xa3000000: 0xa3000004, 0xb1000000: 0xb1000009}, mic_props)
    gkvt = bytearray(struct.pack("<I", len(gkvt_groups)))
    for ks, l_off in gkvt_groups:
        gkvt.extend(struct.pack("<2I", len(ks), 1))
        gkvt.extend(struct.pack("<" + "I" * (len(ks) + 1), *ks, l_off))

    ordered = [
        ("GKVT", gkvt), ("GKVL", gkvl), ("CSLU", cslu), ("CAKT", cakt),
        ("CDLU", cdlu), ("CDDE", cdde), ("CDDO", cddo), ("SCLU", sclu),
        ("SCDE", scde), ("SCDO", scdo), ("MTKT", mtkt), ("MTKL", mtkl),
        ("MTLU", mtlu), ("MTDE", mtde), ("MTDO", mtdo), ("POOL", pool),
    ]
    out = bytearray(b"ACDB\x01\x00\x00\x00\x00\x00\x00\x00")
    for name, body in ordered:
        out.extend(struct.pack("<4sI", name.encode(), len(body)))
        out.extend(body)
    return bytes(out)


class SpeakerGraphTests(unittest.TestCase):
    def test_rejects_bad_sha_and_truncation(self):
        with self.assertRaises(ValueError):
            speaker_graph.parse_acdb(b"not-an-acdb")
        with mock.patch.object(speaker_graph, "FACTORY_SHA256",
                               hashlib.sha256(b"ACDB12345678X").hexdigest()):
            with self.assertRaises(ValueError):
                speaker_graph.parse_acdb(b"ACDB12345678X")

    def test_synthetic_end_to_end(self):
        acdb = _build_synthetic_acdb()
        sha = hashlib.sha256(acdb).hexdigest()
        with mock.patch.object(speaker_graph, "FACTORY_SHA256", sha):
            for daily in (False, True):
                cmds, cal = speaker_graph.speaker_artifacts(acdb, daily_audio=daily)
                self._assert_valid_artifacts(cmds, cal, daily)
                self.assertEqual(speaker_graph.speaker_parameters(acdb, daily_audio=daily), cmds)

    @unittest.skipUnless(FACTORY_ACDB.is_file(), "factory ACDB not present on build host")
    def test_factory_acdb_artifacts(self):
        db = FACTORY_ACDB.read_bytes()
        for daily in (False, True):
            cmds, cal = speaker_graph.speaker_artifacts(db, daily_audio=daily)
            self._assert_valid_artifacts(cmds, cal, daily, expect_factory=True)

    @unittest.skipUnless(FACTORY_ACF.is_file(), "factory AW88261 ACF not present on build host")
    def test_factory_aw88261_music_profiles_tx_enabled(self):
        ch0, ch1 = speaker_graph.music_profiles(FACTORY_ACF.read_bytes())
        for expected_tx, raw in ((0x76, ch0), (0x77, ch1)):
            regs = dict(struct.unpack_from("<HH", raw, 4 * i) for i in range(len(raw) // 4))
            self.assertEqual(regs[0x08] & 0x40, 0x40)
            self.assertEqual(regs[0x08], expected_tx)

    def _assert_valid_artifacts(self, cmds, cal, daily, expect_factory=False):
        self.assertEqual(len(cal) % 4096, 0)
        self.assertGreater(len(cal), 0)
        pkts = _unpack_gpr_stream(cmds)
        tokens = [p[2] for p in pkts]
        self.assertEqual(tokens, list(range(1, len(pkts) + 1)))

        maps = [p for p in pkts if p[3] == 0x0100100c]
        self.assertEqual(len(maps), 2)
        cal_map, pcm_map = maps[0][4], maps[1][4]
        self.assertEqual(struct.unpack_from("<5I", cal_map), (0x10003, 0, 0x10020000, 1, len(cal)))
        pcm_vals = struct.unpack_from("<5I", pcm_map)
        self.assertEqual(pcm_vals[:4], (0x10003, 0, 0x10000000, 1))
        self.assertEqual(pcm_vals[4], 65536 + (4096 if daily else 0))

        # Check every OOB SET_CFG points inside cal at disjoint 64B cache-line-aligned offsets.
        all_params = {}
        oob_blocks = []
        prev_line_end = 0
        for _, _, _, op, body in pkts:
            if op == 0x01001006:
                lsw, msw, mh, psz = struct.unpack_from("<4I", body, 0)
                if lsw != 0:
                    self.assertEqual(len(body), 16)
                    self.assertEqual(msw, 1)
                    self.assertEqual(mh, 0)
                    self.assertEqual(lsw % 64, 0)
                    off = lsw - 0x10020000
                    self.assertGreaterEqual(off, prev_line_end)
                    self.assertLessEqual(off + psz, len(cal))
                    prev_line_end = (off + psz + 63) & ~63
                    tlvs = _unpack_param_tlvs(cal[off:off + psz])
                    oob_blocks.append(tlvs)
                    for m, pid, d in tlvs:
                        all_params[(m, pid)] = d

        self.assertEqual(len(oob_blocks), 5)
        self.assertEqual(all_params[(0x4017, 0x08001026)], b"\x01\x00\x00\x00")  # MBDRC on
        self.assertFalse(any(m == 0x45b3 for m, _ in all_params))  # dynamic CFCM.so.1 pruned
        self.assertEqual(all_params[(0x449a, 0x10013d13)], b"\x01\x00\x00\x00")  # AW TX enabled
        self.assertEqual(struct.unpack_from("<IIHH", all_params[(0x43b1, 0x08001019)]), (3, 0, 1, 1))
        self.assertEqual(struct.unpack_from("<IIHH", all_params[(0x449b, 0x08001019)]), (3, 0, 2, 1))
        self.assertEqual(struct.unpack_from("<3I", all_params[(0x40b6, 0x08001024)]), (48000, 0x20010, 0x20001))
        self.assertEqual(struct.unpack_from("<3I", all_params[(0x401d, 0x08001024)]), (48000, 0x20010, 0x20001))
        self.assertEqual(struct.unpack_from("<IHHHH", all_params[(0x4174, 0x08001024)]), (48000, 32, 2, 1, 2))
        self.assertEqual(all_params[(0x4163, 0x0800115b)], bytes(44))
        if expect_factory:
            # Verify 0xb0000008 GRAPH_OPEN spliced 0x401d:1 -> 0x40e5:2 without 0x45b3.
            sg08_open = pkts[3][4][16:]
            sg08_tlvs = {pid: data for _, pid, data in _unpack_param_tlvs(sg08_open)}
            conns_n = struct.unpack_from("<I", sg08_tlvs[0x08001004], 0)[0]
            conns = [struct.unpack_from("<4I", sg08_tlvs[0x08001004], 4 + 16 * j) for j in range(conns_n)]
            self.assertIn((0x401d, 1, 0x40e5, 2), conns)
            self.assertFalse(any(0x45b3 in (c[0], c[2]) for c in conns))

        # Check 4490 uses E8=1 override (value 0xfff00000 vs default 0x100000).
        blob_4490 = all_params[(0x4490, 0x10013d25)]
        blob_4707 = all_params[(0x4707, 0x10013d25)]
        if expect_factory:
            self.assertEqual(len(blob_4490), 16416)
            self.assertEqual(len(blob_4707), 16416)
            self.assertEqual(struct.unpack_from("<I", blob_4490, 0x1a38)[0], 1)  # IV feedback ON
            self.assertEqual(struct.unpack_from("<I", blob_4490, 0x00fc)[0], 0)  # pre-PA stages off in 4490
            self.assertEqual(struct.unpack_from("<I", blob_4707, 0x1a38)[0], 0)
            self.assertEqual(struct.unpack_from("<I", blob_4707, 0x00fc)[0], 1)  # pre-PA stages on in 4707
            self.assertEqual(all_params[(0x4490, 0x10013d30)], struct.pack("<2I", 0, 0))
            self.assertEqual(all_params[(0x4707, 0x10013d30)], struct.pack("<2I", 0xf4240, 0x77359400))
            self.assertEqual(len(all_params[(0x4017, 0x08001028)]), 688)
        else:
            self.assertEqual(blob_4490, b"\x33" * 64)

        # Verify calibration unmap sits before PCM PREPARE/START and START keeps 0xb0000002 first.
        cal_unmap_idx = next(i for i, p in enumerate(pkts) if p[3] == 0x0100100d)
        spk_start_idx = next(
            i for i, p in enumerate(pkts)
            if p[3] == 0x01001002 and struct.unpack_from("<2I", p[4], 32)[1] == 0xb0000002
        )
        self.assertLess(cal_unmap_idx, spk_start_idx)
        sel = _unpack_param_tlvs(pkts[spk_start_idx][4][16:])[0][2]
        sgs = struct.unpack_from("<" + "I" * struct.unpack_from("<I", sel, 0)[0], sel, 4)
        self.assertEqual(sgs, (0xb0000002, 0xb0000008, 0xb000001c, 0xb0000001, 0xb00000d5))


if __name__ == "__main__":
    unittest.main()
