"""Read the primary MI2S speaker device graph from the XT2413-2 RETUS vendor ACDB."""
import hashlib
import struct

FACTORY_SHA256 = "64f819821c42aca205a6b874ee9ff7a2513ef56cb779ff700b89139041c758fa"


KEY_VALUES = {0xA1000000: 0xA1000001, 0xA2000000: 0xA2000001,
              0xAB000000: 1, 0xAC000000: 0xAC000002}


def words(*values):
    return struct.pack("<" + "I" * len(values), *values)


def parameter(instance, param_id, payload):
    return words(instance, param_id, len(payload), 0) + payload + bytes(-len(payload) % 8)


def apm_command(opcode, parameters, token):
    if opcode in (0x0100100c, 0x0100100d, 0x0400100a):
        dst = 0x4001 if opcode == 0x0400100a else 1
        return words(((24 + len(parameters)) << 8) | 0x60, 0x302, 0x2003, dst, token, opcode) + parameters
    src, dst = (7, 2) if opcode in (0x0100100f, 0x01001010) else (0x2003, 1)
    return words(((40 + len(parameters)) << 8) | 0x60, 0x302, src, dst, token,
                 opcode, 0, 0, 0, len(parameters)) + parameters


def graph_properties(database, target):
    if hashlib.sha256(database).hexdigest() != FACTORY_SHA256:
        raise ValueError("expected the XT2413-2 RETUS bengal_idp IDP_acdb_cal.acdb")
    chunks = {}
    pos = 12
    while pos < len(database):
        name, length = struct.unpack_from("<4sI", database, pos)
        chunks[name] = database[pos + 8:pos + 8 + length]
        pos += 8 + length
    keys, lookup, pool = (chunks[name] for name in (b"GKVT", b"GKVL", b"POOL"))
    pos = 4
    for _ in range(struct.unpack_from("<I", keys)[0]):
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
    total, graphs = struct.unpack_from("<2I", pool, props)
    pos = props + 8
    params = bytearray()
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
        while at < end:
            miid, pid, length = struct.unpack_from("<3I", pool, at)
            at += 12
            if miid != 1 or at + length > end:
                raise ValueError("invalid APM module parameter")
            params.extend(parameter(miid, pid, pool[at:at + length]))
            at += (length + 7) & ~7
        commands.append((0x01001000, bytes(params)))
        params.clear()
        pos = end
    if pos != props + 4 + total:
        raise ValueError("speaker graph length mismatch")

    if set(subgraphs) != set(selected):
        raise ValueError("incomplete device graph")
    return commands, subgraphs


def speaker_parameters(database, daily_audio=False):
    output = 0xb0000002
    commands, subgraphs = open_graphs(*graph_properties(database, KEY_VALUES), [output, 0xb0000001])
    if subgraphs != [output, 0xb0000001]:
        raise ValueError("speaker output subgraph missing")
    # Diagnostic stream uses the standard render output and the same protected device input.
    commands.append((0x01001000, parameter(1, 0x08001004, words(1, 0x4163, 1, 0x4012, 2))))
    pcm = struct.pack("<IHBB4H2B", 48000, 16, 1, 1, 16, 15, 1, 2, 1, 2)
    cfg = parameter(0x4001, 0x0800100C, words(1, 0x09001000, len(pcm)) + pcm)
    decoder = struct.pack("<8h2B", 32, 1, 32, 31, 1, 3, 0, 2, 1, 2)
    cfg += parameter(0x4003, 0x08001008, words(1, 0x09001000, len(decoder)) + decoder)
    cfg += parameter(0x43b1, 0x08001019, struct.pack("<IIHH", 3, 0, 1, 1))
    cfg += parameter(0x43b1, 0x08001017, struct.pack("<IHHI", 48000, 32, 2, 1))
    cfg += parameter(0x43b1, 0x08001018, words(1))
    selection = parameter(1, 0x08001005, words(len(subgraphs), *subgraphs))
    # RETUS codec-ext-clk-src 11 votes for DCODEC plus its companion resource.
    core = parameter(2, 0x08001032, words(2, 0)) + parameter(2, 0x0800131d, b"")
    bit_clock = parameter(2, 0x0800102c, words(1, 0x100, 48000 * 2 * 32, 1, 0, 0))
    release_clock = parameter(2, 0x0800102c, words(1, 0x100))
    commands += [(0x0100100f, core), (0x0100100f, bit_clock), (0x01001006, cfg), (0x01001001, selection),
                (0x01001002, selection), (0x01001006, parameter(0x4019, 0x0800102f, b"")),
                (0x0100100c, words(0x10003, 0, 0x10000000, 1, 65536)),
                (0x0400100a, words(0x10000000, 1, 0, 65536, 0, 0, 0x10, 0, 0, 0, 0)),
                (0x0100100d, words(0)), (0x01001003, selection), (0x01001004, selection),
                 (0x01001010, release_clock), (0x01001010, core)]
    if daily_audio:
        clocks = [(0x30c, 19200000), (0x30d, 19200000), (0x30e, 22579200),
                  (0x30f, 22579200), (0x307, 19200000), (0x308, 19200000)]
        # The last clock grant initializes the physical codec and SoundWire.
        # Complete that step before preparing the codec DMA device graph.
        pos = next(i for i, (op, _) in enumerate(commands) if op == 0x01001001)
        commands[pos:pos] = [(0x0100100f, parameter(2, 0x0800102c, words(1, i, hz, 1, 0)))
                             for i, hz in clocks]
        hp_sg = 0xb0000014
        hp_keys = dict(KEY_VALUES)
        hp_keys[0xa2000000] = 0xa2000002
        hp_open, _ = open_graphs(*graph_properties(database, hp_keys), [hp_sg])
        # Give the headphone path the primary render port before either
        # endpoint starts. Connect the speaker on a separate render port.
        commands[2:3] = hp_open + [
            (0x01001000, parameter(1, 0x08001004, words(2, 0x4163, 1, 0x408b, 4,
                                                       0x4163, 3, 0x4012, 2)))]
        pos = next(i for i, (op, _) in enumerate(commands) if op == 0x01001001)
        commands[pos:pos] = [
            (0x01001006, parameter(0x43b2, 0x08001063, words(1, 1, 3))),
            (0x01001006, parameter(0x43b2, 0x08001017, struct.pack("<IHHI", 48000, 32, 2, 1))),
            (0x01001006, parameter(0x43b2, 0x08001233, words(0))),
            (0x01001001, parameter(1, 0x08001005, words(1, hp_sg))),
            (0x01001002, parameter(1, 0x08001005, words(1, hp_sg)))]
        mic_sg = 0xb0000039
        mic_keys = {0xa3000000: 0xa3000004, 0xb1000000: 0xb1000009}
        capture = 0xb00000ce
        mic_open, _ = open_graphs(*graph_properties(database, mic_keys), [capture, mic_sg])
        encode = struct.pack("<8hB", 16, 1, 16, 15, 1, 1, 0, 1, 3)
        pos = next(i for i, (op, _) in enumerate(commands) if op == 0x0100100c)
        commands[pos:pos] = mic_open + [
            (0x01001006, parameter(0x43af, 0x08001063, words(1, 4, 1))),
            (0x01001006, parameter(0x43af, 0x08001017, struct.pack("<IHHI", 16000, 16, 1, 1))),
            (0x01001000, parameter(1, 0x08001004, words(1, 0x4167, 1, 0x4549, 2))),
            (0x01001006, parameter(0x4545, 0x08001008, words(1, 0x09001000, len(encode)) + encode)),
            (0x01001006, parameter(0x4547, 0x08001007, words(0, 0))),
            (0x01001001, parameter(1, 0x08001005, words(2, mic_sg, capture)))]
        pos = next(i for i, (op, _) in enumerate(commands) if op == 0x0100100c)
        commands[pos] = (0x0100100c, words(0x10003, 0, 0x10000000, 1, 65536 + 4096))
    result = bytearray()
    for token, (opcode, payload) in enumerate(commands, 1):
        packet = apm_command(opcode, payload, token)
        result.extend(words(len(packet)) + packet)
    return bytes(result)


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
