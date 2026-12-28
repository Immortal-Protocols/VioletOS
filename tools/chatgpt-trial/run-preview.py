#!/usr/bin/env python3
"""Run the private direct-chat image with the matching 1.5 GiB emulator memory."""
import argparse
import os
from pathlib import Path
import signal
import sys

ROOT = Path(__file__).resolve().parents[2]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--disk', type=Path, default=ROOT/'build/violet-direct-chat.disk')
    parser.add_argument('--image', type=Path, default=ROOT/'build/direct-preview')
    parser.add_argument('--bundle', type=Path, help='Install the verified Violet Sign In bundle on this disk')
    parser.add_argument('--viewer', type=Path, default=ROOT/'build/sel4/viewer')
    args = parser.parse_args()
    for path in [args.image/'qemu64.bin', args.viewer]:
        if not path.is_file():
            parser.error(f'Missing {path}. Build the private image and viewer first.')
    os.environ['VIOLET_ARCH'] = 'aarch64'
    os.environ['VIOLET_EMULATOR_DISK'] = str(args.disk.resolve())
    if args.bundle:
        os.environ['VIOLET_EMULATOR_BUNDLE'] = 'violet-auth:Violet Sign In=' + str(args.bundle.resolve())
    else:
        os.environ.pop('VIOLET_EMULATOR_BUNDLE', None)
    path = ROOT/'tools/run.py'
    source = path.read_text()
    for before, after in [('RAM_SIZE = 1024**3', 'RAM_SIZE = 1536*1024**2'),
                          ('"-m", "1G"', '"-m", "1536M"'),
                          ('id=ram,size=1G', 'id=ram,size=1536M')]:
        if source.count(before) != 1:
            parser.error('The emulator memory settings changed. Review preview.patch before running.')
        source = source.replace(before, after)
    sys.path.insert(0, str(ROOT/'tools'))
    namespace = {'__file__':str(path), '__name__':'violet_direct_preview'}
    exec(compile(source,str(path),'exec'),namespace)
    namespace['IMAGES']['aarch64'] = args.image.resolve()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    return namespace['main'](args.viewer.resolve())

if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except KeyboardInterrupt:
        pass
