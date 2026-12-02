"""Install a bundle (or push a file) into the running AArch64 emulator.

The handset takes `moto-package bundle-push=NAME < FILE.vbdl` over USB: USB
Diagnostics fills a 64 KiB window and a control page, and the Open Runtime
appends each block (runtime/open/mod.rs `usb_installs`). In QEMU the same
window is guest memory at 0x49100000 (system/supervisor/supervisor.c, the
device table), and tools/run.py shares the guest's RAM with the Mac, so this
writes the window itself:

    word 0  commit serial (written here)
    word 1  done serial (the Open Runtime: the block was taken)
    word 2  result (0: ok)
    byte 16 file offset, byte 20 length, byte 24 the name, NUL ended
    0x1000  the block, up to 64 KiB

Names are the handset's: "bundle/NAME" or "bundle/NAME\\tTITLE" for a VBDL1
bundle (an empty block at the end commits it), "data/REL" for a file in
/data.
"""
import mmap
import struct
import sys
import time

WINDOW = 0x49100000 - 0x40000000
BLOCK = 65536


def _wait(m, serial, timeout):
    end = time.time() + timeout
    while time.time() < end:
        done, result = struct.unpack_from("<II", m, 4)
        if done == serial:
            return result == 0
        time.sleep(0.002)
    raise TimeoutError("the Open Runtime did not take the block")


def push(ram_path, name, data, progress=None, first_timeout=600):
    """Send `data` (bytes) under `name`, block by block. True on success."""
    encoded = name.encode()
    if len(encoded) >= 192:
        raise ValueError("name too long")
    with open(ram_path, "r+b") as f:
        m = mmap.mmap(f.fileno(), 0x11000, offset=WINDOW)
        try:
            offset, blocks = 0, [data[i:i + BLOCK] for i in range(0, len(data), BLOCK)]
            # A bundle ends with an empty block (the commit); a /data file too.
            blocks.append(b"")
            for n, block in enumerate(blocks):
                m[0x1000:0x1000 + len(block)] = block
                header = struct.pack("<II", offset, len(block)) + encoded + b"\0"
                m[16:16 + 200] = header.ljust(200, b"\0")
                # The guest's CPUs are other threads on this Mac, whose stores
                # can be seen out of order: the block and header must be there
                # before the serial says so (msync, then a moment).
                m.flush()
                time.sleep(0.001)
                serial = (struct.unpack_from("<I", m, 0)[0] + 1) & 0xFFFFFFFF
                struct.pack_into("<I", m, 0, serial)
                # The first block waits for the system to be up.
                if not _wait(m, serial, first_timeout if n == 0 else 60):
                    return False
                offset += len(block)
                if progress:
                    progress(offset, len(data))
            return True
        finally:
            m.close()


def main():
    if len(sys.argv) != 4:
        sys.exit("usage: emulator_push.py GUEST_RAM NAME FILE  (NAME: bundle/APP[\\tTITLE] or data/REL)")
    ram, name, path = sys.argv[1:]
    data = open(path, "rb").read()
    ok = push(ram, name.replace("\\t", "\t"), data,
              lambda done, total: print(f"\r{done >> 20} of {total >> 20} MiB", end="", file=sys.stderr))
    print("\ninstalled" if ok else "\nrefused (see the open log)", file=sys.stderr)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
