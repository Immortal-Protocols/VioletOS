"""Read Motorola's XT2413-2 RETUS speaker, post-processing and IV-sense graphs from ACDB."""
import hashlib
import struct

FACTORY_SHA256 = "64f819821c42aca205a6b874ee9ff7a2513ef56cb779ff700b89139041c758fa"

KEY_VALUES = {0xA1000000: 0xA1000001, 0xA2000000: 0xA2000001,
              0xAB000000: 1, 0xAC000000: 0xAC000002}
VI_KEY_VALUES = {0xA3000000: 0xA3000009}
STREAM_MEDIA_KEYS = {0xA5000000: 48000, 0xA6000000: 16, 0xA9000000: 2}
CAL_IOVA_LSW = 0x10020000
CAL_IOVA_MSW = 1

SPEAKER_SUBGRAPHS = [0xb0000002, 0xb0000008, 0xb000001c, 0xb0000001]
VI_SUBGRAPH = 0xb00000d5


def words(*values):
    """Pack unsigned 32-bit little-endian words."""
    return struct.pack("<" + "I" * len(values), *values)


def parameter(instance, param_id, payload):
    """Pack one 8-byte-aligned APM module parameter record."""
    return words(instance, param_id, len(payload), 0) + payload + bytes(-len(payload) % 8)


def apm_command(opcode, parameters, token, oob=None):
    """Frame an APM or PRM GPR command packet (in-band or OOB)."""
    if oob is not None:
        addr_lsw, addr_msw, size = oob
        return words((40 << 8) | 0x60, 0x302, 0x2003, 1, token,
                     opcode, addr_lsw, addr_msw, 0, size)
    if opcode in (0x0100100c, 0x0100100d, 0x0400100a):
        dst = 0x4001 if opcode == 0x0400100a else 1
        return words(((24 + len(parameters)) << 8) | 0x60, 0x302, 0x2003, dst, token, opcode) + parameters
    src, dst = (7, 2) if opcode in (0x0100100f, 0x01001010) else (0x2003, 1)
    return words(((40 + len(parameters)) << 8) | 0x60, 0x302, src, dst, token,
                 opcode, 0, 0, 0, len(parameters)) + parameters


def parse_acdb(database):
    """Validate and split a Bengal IDP ACDB blob into named chunks."""
    if isinstance(database, dict):
        return database
    if hashlib.sha256(database).hexdigest() != FACTORY_SHA256:
        raise ValueError("expected the XT2413-2 RETUS bengal_idp IDP_acdb_cal.acdb")
    if len(database) < 12:
        raise ValueError("truncated ACDB header")
    chunks = {}
    pos = 12
    while pos + 8 <= len(database):
        name, length = struct.unpack_from("<4sI", database, pos)
        if pos + 8 + length > len(database):
            raise ValueError("truncated ACDB chunk payload")
        chunks[name.decode()] = database[pos + 8:pos + 8 + length]
        pos += 8 + length
    if pos != len(database):
        raise ValueError("truncated ACDB chunk table")
    return chunks


def _key_vector(chunks, koff):
    """Read an ACDB key-ID vector from CAKT at offset koff."""
    cakt = chunks["CAKT"]
    count, = struct.unpack_from("<I", cakt, koff)
    return struct.unpack_from("<" + "I" * count, cakt, koff + 4) if count else ()


def _decode_params(chunks, de_name, do_name, de_off, do_off):
    """Decode (miid, pid, bytes) entries from CDDE/CDDO or MTDE/MTDO."""
    de, do, pool = chunks[de_name], chunks[do_name], chunks["POOL"]
    n_de, = struct.unpack_from("<I", de, de_off)
    n_do, = struct.unpack_from("<I", do, do_off)
    if n_de != n_do:
        raise ValueError(f"{de_name}/{do_name} parameter count mismatch ({n_de} != {n_do})")
    poffs = struct.unpack_from("<" + "I" * n_do, do, do_off + 4)
    out = []
    for i, poff in enumerate(poffs):
        miid, pid = struct.unpack_from("<2I", de, de_off + 4 + 8 * i)
        sz, = struct.unpack_from("<I", pool, poff)
        out.append((miid, pid, pool[poff + 4:poff + 4 + sz]))
    return out


def graph_properties(database, target):
    """Look up the POOL property offset for a graph key vector."""
    chunks = parse_acdb(database)
    keys, lookup, pool = chunks["GKVT"], chunks["GKVL"], chunks["POOL"]
    key_count, = struct.unpack_from("<I", keys, 0)
    pos = 4
    for _ in range(key_count):
        count, rows = struct.unpack_from("<II", keys, pos)
        pos += 8
        for _ in range(rows):
            *vector, offset = struct.unpack_from("<" + "I" * (count + 1), keys, pos)
            pos += 4 * (count + 1)
            if set(vector) != target.keys():
                continue
            dimension, entries = struct.unpack_from("<II", lookup, offset)
            if dimension != count:
                raise ValueError("graph key dimensions differ")
            for row in range(entries):
                *values, _, props = struct.unpack_from("<" + "I" * (count + 2), lookup,
                                                       offset + 8 + 4 * (count + 2) * row)
                if values == [target[k] for k in vector]:
                    return pool, props
    raise ValueError(f"device graph missing for {target}")


def open_graphs(pool, props, selected):
    """Build APM_CMD_GRAPH_OPEN payloads for selected subgraphs in POOL order."""
    total, graphs = struct.unpack_from("<2I", pool, props)
    pos = props + 8
    commands = []
    subgraphs = []
    for _ in range(graphs):
        sg, size, driver = struct.unpack_from("<3I", pool, pos)
        if sg not in selected:
            pos += 8 + size
            continue
        subgraphs.append(sg)
        spf = pos + 12 + driver
        length, = struct.unpack_from("<I", pool, spf)
        at, end = spf + 4, spf + 4 + length
        if end != pos + 8 + size:
            raise ValueError("invalid subgraph property extent")
        params = bytearray()
        while at < end:
            miid, pid, plen = struct.unpack_from("<3I", pool, at)
            at += 12
            if miid != 1 or at + plen > end:
                raise ValueError("invalid APM module parameter")
            params.extend(parameter(miid, pid, pool[at:at + plen]))
            at += (plen + 7) & ~7
        commands.append((0x01001000, bytes(params)))
        pos = end
    if pos != props + 4 + total:
        raise ValueError("speaker graph length mismatch")
    if set(subgraphs) != set(selected):
        raise ValueError(f"incomplete device graph: got {[hex(s) for s in subgraphs]}")
    return commands, subgraphs


def subgraph_edges(database, pairs):
    """Extract inter-subgraph data edges (src_miid, src_port, dst_miid, dst_port) from SCLU."""
    chunks = parse_acdb(database)
    sclu, scde, scdo, pool = chunks["SCLU"], chunks["SCDE"], chunks["SCDO"], chunks["POOL"]
    n_sclu, = struct.unpack_from("<I", sclu, 0)
    by_pair = {}
    for i in range(n_sclu):
        src_sg, dst_sg, de_off, do_off = struct.unpack_from("<4I", sclu, 4 + 16 * i)
        if (src_sg, dst_sg) not in pairs:
            continue
        np, = struct.unpack_from("<I", scde, de_off)
        no, = struct.unpack_from("<I", scdo, do_off)
        if np != no:
            raise ValueError(f"SCDE/SCDO count mismatch for {src_sg:#x}->{dst_sg:#x}")
        pids = struct.unpack_from("<" + "I" * np, scde, de_off + 4)
        poffs = struct.unpack_from("<" + "I" * no, scdo, do_off + 4)
        for pid, poff in zip(pids, poffs):
            if pid != 1:
                continue
            sz, = struct.unpack_from("<I", pool, poff)
            data = pool[poff + 4:poff + 4 + sz]
            count, = struct.unpack_from("<I", data, 0)
            by_pair[(src_sg, dst_sg)] = [struct.unpack_from("<4I", data, 4 + 16 * j) for j in range(count)]
    edges = []
    for pair in pairs:
        if pair not in by_pair:
            raise ValueError(f"missing SCLU edge {pair[0]:#x} -> {pair[1]:#x}")
        edges.extend(by_pair[pair])
    return edges


def subgraph_calibration(database, sg, ckv=None):
    """Collect default and matching CKV calibration blobs from CSLU for a subgraph."""
    chunks = parse_acdb(database)
    cslu, cdlu = chunks["CSLU"], chunks["CDLU"]
    ckv = ckv or {}
    merged = {}
    n_sg, = struct.unpack_from("<I", cslu, 0)
    pos = 4
    found_sg = False
    for _ in range(n_sg):
        cur_sg, count = struct.unpack_from("<2I", cslu, pos)
        pos += 8
        entries = [struct.unpack_from("<2I", cslu, pos + 8 * i) for i in range(count)]
        pos += 8 * count
        if cur_sg != sg:
            continue
        found_sg = True
        # Apply unkeyed default table first, then any CKV-matched tables cleanly.
        entries_with_keys = [(_key_vector(chunks, koff), coff) for koff, coff in entries]
        for keys, coff in sorted(entries_with_keys, key=lambda kv: len(kv[0])):
            if any(k not in ckv for k in keys):
                continue
            nkc, nrc = struct.unpack_from("<2I", cdlu, coff)
            if nkc != len(keys):
                raise ValueError(f"CDLU key dimension mismatch for {sg:#x}")
            wanted = [ckv[k] for k in keys]
            q = coff + 8
            matched = False
            for _ in range(nrc):
                vals = list(struct.unpack_from("<" + "I" * nkc, cdlu, q)) if nkc else []
                q += 4 * nkc
                de_off, do_off, _ = struct.unpack_from("<3I", cdlu, q)
                q += 12
                if vals == wanted:
                    for miid, pid, payload in _decode_params(chunks, "CDDE", "CDDO", de_off, do_off):
                        merged[(miid, pid)] = payload
                    matched = True
                    break
            if keys and not matched:
                raise ValueError(f"missing CKV row {ckv} for {sg:#x}")
    if not found_sg:
        raise ValueError(f"CSLU calibration missing for subgraph {sg:#x}")
    return merged


def tag_parameters(database, sg, tag, tkv):
    """Resolve tag runtime parameters from MTKL/MTKT/MTLU for a subgraph tag."""
    chunks = parse_acdb(database)
    mtkt, mtlu, mtkl, pool = chunks["MTKT"], chunks["MTLU"], chunks["MTKL"], chunks["POOL"]
    tag_keys = None
    n_mtkl, = struct.unpack_from("<I", mtkl, 0)
    for i in range(n_mtkl):
        cur_tag, poff = struct.unpack_from("<2I", mtkl, 4 + 8 * i)
        if cur_tag == tag:
            sz, n_k = struct.unpack_from("<2I", pool, poff)
            if sz != 4 + 4 * n_k:
                raise ValueError(f"invalid MTKL key vector size for {tag:#x}")
            tag_keys = struct.unpack_from("<" + "I" * n_k, pool, poff + 8)
            break
    if tag_keys is None:
        raise ValueError(f"tag {tag:#x} missing from MTKL")
    n_mtkt, = struct.unpack_from("<I", mtkt, 0)
    for i in range(n_mtkt):
        cur_sg, cur_tag, mtlu_off = struct.unpack_from("<3I", mtkt, 4 + 12 * i)
        if cur_sg != sg or cur_tag != tag:
            continue
        nk, nr = struct.unpack_from("<2I", mtlu, mtlu_off)
        if nk != len(tag_keys):
            raise ValueError(f"MTLU key count mismatch for {sg:#x}/{tag:#x}")
        wanted = [tkv[k] for k in tag_keys]
        q = mtlu_off + 8
        for _ in range(nr):
            vals = list(struct.unpack_from("<" + "I" * nk, mtlu, q)) if nk else []
            q += 4 * nk
            mde_off, mdo_off = struct.unpack_from("<2I", mtlu, q)
            q += 8
            if vals == wanted:
                return _decode_params(chunks, "MTDE", "MTDO", mde_off, mdo_off)
        raise ValueError(f"no MTLU row matching {tkv} for {sg:#x}/{tag:#x}")
    raise ValueError(f"MTKT entry missing for {sg:#x}/{tag:#x}")


def _pack_calibration_blocks(blocks):
    """Lay out 64-byte-aligned OOB SET_CFG blocks inside a 4 KiB-multiple buffer."""
    buf = bytearray()
    layout = []
    for name, payload in blocks:
        buf.extend(bytes(-len(buf) % 64))
        offset = len(buf)
        buf.extend(payload)
        layout.append((name, offset, len(payload)))
    buf.extend(bytes((-len(buf)) % 4096))
    return bytes(buf), layout


def _bypass_module(open_payload, target_miid):
    """Remove a disabled dynamic-AMDB module from GRAPH_OPEN and splice its data path."""
    out = bytearray()
    pos = 0
    while pos < len(open_payload):
        miid, pid, sz, err = struct.unpack_from("<4I", open_payload, pos)
        data = open_payload[pos + 16:pos + 16 + sz]
        pos += 16 + sz + (-sz % 8)
        if pid == 0x08001002:  # APM_PARAM_ID_MODULE_LIST
            n_lists, = struct.unpack_from("<I", data, 0)
            q = 4
            rebuilt = bytearray(words(n_lists))
            for _ in range(n_lists):
                sg, cont, n_mods = struct.unpack_from("<3I", data, q)
                q += 12
                mods = [struct.unpack_from("<2I", data, q + 8 * j) for j in range(n_mods)]
                q += 8 * n_mods
                kept = [(m, i) for m, i in mods if i != target_miid]
                rebuilt.extend(words(sg, cont, len(kept)))
                for m, i in kept:
                    rebuilt.extend(words(m, i))
            data = bytes(rebuilt)
        elif pid == 0x08001003:  # APM_PARAM_ID_MODULE_PROP
            n_mods, = struct.unpack_from("<I", data, 0)
            q = 4
            kept_chunks = []
            for _ in range(n_mods):
                start = q
                inst, n_props = struct.unpack_from("<2I", data, q)
                q += 8
                for _ in range(n_props):
                    _, pr_sz = struct.unpack_from("<2I", data, q)
                    q += 8 + ((pr_sz + 3) & ~3)
                if inst != target_miid:
                    kept_chunks.append(data[start:q])
            data = words(len(kept_chunks)) + b"".join(kept_chunks)
        elif pid == 0x08001004:  # APM_PARAM_ID_MODULE_CONN
            n_conns, = struct.unpack_from("<I", data, 0)
            conns = [struct.unpack_from("<4I", data, 4 + 16 * j) for j in range(n_conns)]
            in_edge = [c for c in conns if c[2] == target_miid]
            out_edge = [c for c in conns if c[0] == target_miid]
            kept = [c for c in conns if c[0] != target_miid and c[2] != target_miid]
            if len(in_edge) == 1 and len(out_edge) == 1:
                kept.append((in_edge[0][0], in_edge[0][1], out_edge[0][2], out_edge[0][3]))
            elif in_edge or out_edge:
                raise ValueError(f"cannot bypass multi-port module {target_miid:#x}")
            data = words(len(kept)) + b"".join(words(*c) for c in kept)
        out.extend(parameter(miid, pid, data))
    return bytes(out)


def _strip_param(open_payload, drop_pid):
    """Drop all occurrences of drop_pid from an APM_CMD_GRAPH_OPEN payload."""
    out = bytearray()
    pos = 0
    while pos < len(open_payload):
        miid, pid, sz, _ = struct.unpack_from("<4I", open_payload, pos)
        data = open_payload[pos + 16:pos + 16 + sz]
        pos += 16 + sz + (-sz % 8)
        if pid != drop_pid:
            out.extend(parameter(miid, pid, data))
    return bytes(out)


def _merged_sg_payload(chunks, sg, ckv=None, extra=None, skip_miids=()):
    """Combine CSLU defaults/CKV with explicit parameter overrides into one SET_CFG payload."""
    merged = subgraph_calibration(chunks, sg, ckv)
    if extra:
        merged.update(extra)
    out = bytearray()
    for (miid, pid), payload in merged.items():
        if miid in skip_miids:
            continue
        out.extend(parameter(miid, pid, payload))
    return bytes(out)


def speaker_artifacts(database, daily_audio=False):
    """Build (gpr_command_stream, oob_calibration_pages) for Fogona ADSP audio."""
    chunks = parse_acdb(database)
    spk_open, spk_sgs = open_graphs(*graph_properties(chunks, KEY_VALUES), SPEAKER_SUBGRAPHS)
    if spk_sgs != SPEAKER_SUBGRAPHS:
        raise ValueError(f"unexpected speaker subgraphs: {[hex(s) for s in spk_sgs]}")
    vi_open, vi_sgs = open_graphs(*graph_properties(chunks, VI_KEY_VALUES), [VI_SUBGRAPH])
    if vi_sgs != [VI_SUBGRAPH]:
        raise ValueError(f"unexpected VI feedback subgraphs: {[hex(s) for s in vi_sgs]}")

    spk_by_sg = dict(zip(spk_sgs, spk_open))
    edges = subgraph_edges(chunks, [(0xb0000001, 0xb000001c),
                                    (0xb000001c, 0xb0000008),
                                    (0xb0000008, 0xb0000002)])
    if len(edges) != 3 or edges[0][:2] != (0x4163, 1):
        raise ValueError(f"unexpected speaker SCLU topology: {edges}")

    # Build per-subgraph OOB calibration payloads so 16 KB Awinic Smart-PA and
    # 6-band MBDRC blobs stay well within GLINK intent limits.
    def _tag_dict(sg, tag, tkv):
        return {(m, p): d for m, p, d in tag_parameters(chunks, sg, tag, tkv)}

    cal_blocks = [
        # Disable SPR AVSync (enable=0) so 0x4163 renders immediately to both headphone
        # port 1 and speaker port 3 without AGM configure_spr path-delay registration.
        (0xb0000001, _merged_sg_payload(chunks, 0xb0000001,
                                        extra={(0x4163, 0x0800115b): bytes(44)})),
        (0xb000001c, _merged_sg_payload(chunks, 0xb000001c,
                                        extra=_tag_dict(0xb000001c, 0xC0000019, STREAM_MEDIA_KEYS))),
        # 0x45b3 (0x0700105b, CFCM.so.1 / RAS) is disabled on RETUS (RAS_SWITCH=0) and
        # requires dynamic AMDB loading over FastRPC, which is not running in the loader.
        # 0x401d converts down to 16-bit Q15 for MBDRC (0x4017); 0x4174 (TAG_MFC_SPEAKER_SWAP)
        # converts back to 32-bit stereo before Awinic Smart-PA (0x4707/0x4490) and I2S RX (0x43b1).
        (0xb0000008, _merged_sg_payload(chunks, 0xb0000008,
                                        ckv={0xD2000000: 12},
                                        extra={
                                            **_tag_dict(0xb0000008, 0xC0000011, STREAM_MEDIA_KEYS),
                                            (0x4174, 0x08001024): struct.pack("<IHHHH", 48000, 32, 2, 1, 2),
                                        },
                                        skip_miids=(0x45b3,))),
        (0xb0000002, _merged_sg_payload(chunks, 0xb0000002,
                                        ckv={0xE8000000: 1},
                                        extra={
                                            (0x43b1, 0x08001019): struct.pack("<IIHH", 3, 0, 1, 1),
                                            (0x43b1, 0x08001017): struct.pack("<IHHI", 48000, 32, 2, 1),
                                            (0x43b1, 0x08001018): words(1),
                                        })),
        (0xb00000d5, _merged_sg_payload(chunks, 0xb00000d5, ckv={0xBF000000: 2})),
    ]
    calibration_bytes, cal_layout = _pack_calibration_blocks(cal_blocks)

    subgraphs = spk_sgs + vi_sgs
    selection = parameter(1, 0x08001005, words(len(subgraphs), *subgraphs))
    # RETUS codec-ext-clk-src 11 votes for DCODEC plus its companion resource.
    core = parameter(2, 0x08001032, words(2, 0)) + parameter(2, 0x0800131d, b"")
    bit_clock = parameter(2, 0x0800102c, words(1, 0x100, 48000 * 2 * 32, 1, 0, 0))
    release_clock = parameter(2, 0x0800102c, words(1, 0x100))

    pcm = struct.pack("<IHBB4H2B", 48000, 16, 1, 1, 16, 15, 1, 2, 1, 2)
    runtime_cfg = parameter(0x4001, 0x0800100C, words(1, 0x09001000, len(pcm)) + pcm)
    decoder = struct.pack("<8h2B", 32, 1, 32, 31, 1, 3, 0, 2, 1, 2)
    runtime_cfg += parameter(0x4003, 0x08001008, words(1, 0x09001000, len(decoder)) + decoder)

    # Open VI_TX alongside 0xb0000002 so 0x4490 <-> 0x449a IMCL (0x08001061)
    # sees both endpoints together inside the same GRAPH_OPEN (keep one copy of 0x08001061).
    open_cmds = [
        (0x01001000, _strip_param(vi_open[0][1], 0x08001061) + spk_by_sg[0xb0000002][1]),
        (0x01001000, _bypass_module(spk_by_sg[0xb0000008][1], 0x45b3)),
        spk_by_sg[0xb000001c],
        spk_by_sg[0xb0000001],
    ]
    if daily_audio:
        hp_sg = 0xb0000014
        hp_keys = dict(KEY_VALUES)
        hp_keys[0xa2000000] = 0xa2000002
        hp_open, _ = open_graphs(*graph_properties(chunks, hp_keys), [hp_sg])
        open_cmds += hp_open
        # Give headphones port 1 and route speaker chain off port 3 of 0x4163.
        spk_entry = (edges[0][0], 3, edges[0][2], edges[0][3])
        all_edges = [(0x4163, 1, 0x408b, 4), spk_entry, edges[1], edges[2]]
    else:
        all_edges = edges
    flat_edges = [w for edge in all_edges for w in edge]
    link_cmd = (0x01001000, parameter(1, 0x08001004, words(len(all_edges), *flat_edges)))

    cal_cmds = [
        (0x0100100c, words(0x10003, 0, CAL_IOVA_LSW, CAL_IOVA_MSW, len(calibration_bytes))),
        *[
            (0x01001006, (CAL_IOVA_LSW + offset, CAL_IOVA_MSW, size))
            for _, offset, size in cal_layout
        ],
        (0x0100100d, words(0)),
    ]

    commands = [
        (0x0100100f, core),
        (0x0100100f, bit_clock),
        *open_cmds,
        link_cmd,
        *cal_cmds,
        (0x01001006, runtime_cfg),
    ]

    if daily_audio:
        clocks = [(0x30c, 19200000), (0x30d, 19200000), (0x30e, 22579200),
                  (0x30f, 22579200), (0x307, 19200000), (0x308, 19200000)]
        # The last clock grant initializes the physical codec and SoundWire.
        # Complete that step before preparing the codec DMA device graph.
        commands += [(0x0100100f, parameter(2, 0x0800102c, words(1, i, hz, 1, 0)))
                     for i, hz in clocks]
        hp_sg = 0xb0000014
        commands += [
            (0x01001006, parameter(0x43b2, 0x08001063, words(1, 1, 3))),
            (0x01001006, parameter(0x43b2, 0x08001017, struct.pack("<IHHI", 48000, 32, 2, 1))),
            (0x01001006, parameter(0x43b2, 0x08001233, words(0))),
            (0x01001001, parameter(1, 0x08001005, words(1, hp_sg))),
            (0x01001002, parameter(1, 0x08001005, words(1, hp_sg))),
        ]

    commands += [
        (0x01001001, selection),
        (0x01001002, selection),
        (0x01001006, parameter(0x4019, 0x0800102f, b"")),
    ]

    if daily_audio:
        mic_sg = 0xb0000039
        mic_keys = {0xa3000000: 0xa3000004, 0xb1000000: 0xb1000009}
        capture = 0xb00000ce
        mic_open, _ = open_graphs(*graph_properties(chunks, mic_keys), [capture, mic_sg])
        encode = struct.pack("<8hB", 16, 1, 16, 15, 1, 1, 0, 1, 3)
        commands += mic_open + [
            (0x01001006, parameter(0x43af, 0x08001063, words(1, 4, 1))),
            (0x01001006, parameter(0x43af, 0x08001017, struct.pack("<IHHI", 16000, 16, 1, 1))),
            (0x01001000, parameter(1, 0x08001004, words(1, 0x4167, 1, 0x4549, 2))),
            (0x01001006, parameter(0x4545, 0x08001008, words(1, 0x09001000, len(encode)) + encode)),
            (0x01001006, parameter(0x4547, 0x08001007, words(0, 0))),
            (0x01001001, parameter(1, 0x08001005, words(2, mic_sg, capture))),
            (0x0100100c, words(0x10003, 0, 0x10000000, 1, 65536 + 4096)),
        ]
    else:
        commands += [
            (0x0100100c, words(0x10003, 0, 0x10000000, 1, 65536)),
            (0x0400100a, words(0x10000000, 1, 0, 65536, 0, 0, 0x10, 0, 0, 0, 0)),
            (0x0100100d, words(0)),
            (0x01001003, selection),
            (0x01001004, selection),
            (0x01001010, release_clock),
            (0x01001010, core),
        ]

    result = bytearray()
    for token, (opcode, payload) in enumerate(commands, 1):
        oob = payload if isinstance(payload, tuple) else None
        packet = apm_command(opcode, b"" if oob is not None else payload, token, oob=oob)
        result.extend(words(len(packet)) + packet)
    return bytes(result), calibration_bytes


def speaker_parameters(database, daily_audio=False):
    """Return only the framed GPR command stream for Fogona ADSP audio."""
    return speaker_artifacts(database, daily_audio)[0]


def music_profiles(database):
    """Extract the two register lists from the RETUS Awinic configuration."""
    if hashlib.sha256(database).hexdigest() != "3037898d8ed756c4587d848f06ada6b0075ef0831f2ab575fbda28c32d2ba09b":
        raise ValueError("expected the XT2413-2 RETUS aw882xx_acf.bin")
    count, start = struct.unpack_from("<II", database, 56)
    channels = {}
    for i in range(count):
        at = start + 64 * i
        channel, _, _, profile = struct.unpack_from("<4H", database, at + 20)
        if profile == 0:
            size, offset = struct.unpack_from("<II", database, at + 32)
            registers = database[offset + 64:offset + size]
            if len(registers) != 57 * 4 or channel in channels:
                raise ValueError("invalid AW88261 Music profile")
            channels[channel] = registers
    return channels[0], channels[1]
