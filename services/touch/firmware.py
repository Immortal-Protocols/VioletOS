"""Extract partition tables from the locally saved panel firmware (two DJN NT36525B revisions)."""
from pathlib import Path
import hashlib,struct,os
def partition(data):
    word=lambda pos: struct.unpack_from('<I',data,pos)[0]
    parts=[]
    for i in range(2):
        offset,addr,last=struct.unpack_from('<3I',data,i*12)
        parts.append((addr,offset,last+1,word(24+4*i)))
    assert data[32]&2==0 and data[40]&16==0
    for p in range(48,word(0),16):
        addr,last,offset,crc=struct.unpack_from('<4I',data,p)
        if last: parts.append((addr,offset,last+1,crc))
    for addr,offset,size,_ in parts:
        assert offset+size<=len(data) and addr+size<=0x30000
    return parts
def prepare(out, variant, stock_dir):
    alt=None
    if variant=="qemu":
        # Deterministic test bytes for the modeled controller. Keep several
        # transfer sizes and the two CRC banks used by the protocol tests.
        fw=out/"touch-fixture.bin"
        fw.write_bytes(bytes(range(256))*8)
        parts=[(0,0,1536,0x12345678),(0x27600,1536,512,0x87654321)]
    else:
        # Stock S3RHS32.20-42-13-2-3-2 firmware for the two DJN NT36525B panel revisions.
        # The first is the default; touch switches to the second when the loader reports
        # panel mipi_mot_vid_djn_nt36525b_hdp_652.
        touch=stock_dir/"touch/firmware"
        fw=Path(os.environ.get("VIOLET_TOUCH_FW",touch/"djn_nt36525b_a_novatek_ts_fw.bin")).resolve()
        alt=(touch/"djn_nt36525b_novatek_ts_fw.bin").resolve()
        images = []
        for path,digest in ((fw,'7269992be538e72af63699947b545511cfe7cff482edabbd662c7e45cfe7e544'),
                            (alt,'5ee88aa50aa4d0262fb826f37dabef662233d943e9321c9595d0189de6ef07c3')):
            if not path.is_file():
                raise SystemExit(f"Missing {path.name}: copy the DJN NT36525B panel firmware (see README).")
            data = path.read_bytes()
            if hashlib.sha256(data).hexdigest()!=digest:
                raise ValueError(f'unexpected panel firmware {path.name}')
            images.append(data)
        primary, alternate = images
        parts = partition(primary)
    rows=',\n'.join('{'+','.join(map(hex,p))+'}' for p in parts)
    (out/'firmware.h').write_text('static const struct { unsigned addr,offset,size,crc; } parts[]={\n'+rows+'\n};\n')
    import json
    table=lambda p: "&[" + ",".join(map(str,p)) + "]"
    if alt:
        # Contiguous slot-owned, read-only bytes. The VPK signs their combined digest.
        if len(primary) + len(alternate) > 0x80000:
            raise ValueError("Touch firmware exceeds read-only window below IPC buffer")
        (out / "touch-assets.bin").write_bytes(primary + alternate)
        (out / "firmware.rs").write_text(
            f"const PRIMARY_BYTES: usize = {len(primary)};\n"
            f"const ALT_BYTES: usize = {len(alternate)};\n"
            f"const PARTS: &[Part] = {table(parts)};\n"
            f"const ALT_PARTS: &[Part] = {table(partition(alternate))};\n")
    else:
        # QEMU's SPI fixture also reads this exported symbol.
        (out / "firmware.rs").write_text(
            f"#[no_mangle] static touch_firmware: [u8;{fw.stat().st_size}] = "
            f"*include_bytes!({json.dumps(str(fw))});\n"
            f"const PARTS: &[Part] = {table(parts)};\n")


def asset_assembly():
    return ('.balign 4\n.global touch_assets, touch_assets_end\n'
            'touch_assets: .incbin "touch-assets.bin"\ntouch_assets_end:\n')
