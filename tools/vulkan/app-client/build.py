#!/usr/bin/env python3
"""Experimental locally signed app shaders; cross-compile only, never deploy."""
import argparse
import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
HERE = Path(__file__).resolve().parent

def sha(data):
    return hashlib.sha256(data).hexdigest()

def snapshot(source, target):
    if source.is_symlink() or not source.is_dir():
        raise ValueError('App source must be a local directory')
    files = []
    total = 0
    for path in source.rglob('*'):
        if path.is_symlink():
            raise ValueError('Source symlinks are unsupported')
        if path.is_file() and path.suffix in ('.c', '.h', '.frag', '.json'):
            total += path.stat().st_size
            files.append(path)
    if total > 16 * 1024 * 1024:
        raise ValueError('App source exceeds 16 MiB')
    for name in ('game.c', 'scene.frag'):
        if not (source / name).is_file():
            raise ValueError('App source needs game.c and scene.frag')
    for path in files:
        dest = target / path.relative_to(source)
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, dest)
    return {str(p.relative_to(target)): sha(p.read_bytes()) for p in target.rglob('*') if p.is_file()}

def build(source, output, tamper=False):
    output = output.absolute()
    if output.exists():
        raise ValueError('Output already exists; choose a fresh output folder')
    source = source.resolve()
    for tool in (ROOT / 'tools/vulkan/app-shader/build.py', ROOT / 'tools/vulkan/app-trust/sign.py'):
        if not tool.is_file():
            raise ValueError('Required trusted local AOT tool missing: ' + str(tool))
    output.parent.mkdir(parents=True, exist_ok=True)
    start = time.monotonic()
    with tempfile.TemporaryDirectory(prefix='.vulkan-app-', dir=output.parent) as temp:
        stage = Path(temp)
        copied = stage / 'source'
        copied.mkdir()
        sources = snapshot(source, copied)
        capture = stage / 'capture'
        subprocess.run([sys.executable, str(ROOT / 'tools/vulkan/app-shader/build.py'),
                        '--source', str(copied), '--out', str(capture)], check=True, stdout=sys.stderr)
        captured = time.monotonic()
        signed = stage / 'app.vks'
        subprocess.run([sys.executable, str(ROOT / 'tools/vulkan/app-trust/sign.py'),
                        str(capture), str(signed)], check=True, stdout=sys.stderr)
        original_program = signed.read_bytes()
        if not original_program or len(original_program) > 65536:
            raise ValueError('Signed app program exceeds GPU upload limit')
        program = bytearray(original_program)
        if tamper:
            program[-1] ^= 1
        signed.write_bytes(program)
        driver = stage / 'driver'
        driver.mkdir()
        (driver / 'program.h').write_text('static const unsigned char app_program[]={' +
                                        ','.join(str(v) for v in program) + '};\n')
        subprocess.run([sys.executable, str(HERE / 'build_driver.py'), '--capture', str(capture),
                        '--out', str(driver)], check=True, stdout=sys.stderr)
        driver_done = time.monotonic()
        sys.path.insert(0, str(ROOT / 'tools/vulkan'))
        import repo_paths
        repo_paths.add_tools_path(ROOT)
        import build_initfs, vbundle, elf_check
        clang, flags, link, tail = build_initfs.c_toolchain('aarch64')
        app_id = ('vkbad' if tamper else 'vkapp') + sha(str(source).encode())[:12]
        binary = stage / app_id
        play = ROOT / 'tools/vulkan/play'
        runtime = repo_paths.vulkan_cross_dir(ROOT) / 'runtime/mbuild/lib'
        archive = driver / 'libturnip-game.a'
        vulkan_include = repo_paths.vulkan_include_dir(ROOT)
        musl_lib = repo_paths.musl_sysroot('aarch64', ROOT) / 'lib'
        extra_lib = ['-L' + str(musl_lib)] if (musl_lib / 'libz.a').is_file() else []
        cmd = [str(clang), *map(str, flags), '-O2', '-std=c11', '-DFULL_TURNIP', '-DPLAY_LIBRARY',
               '-DPIPELINE_ID=5', '-I' + str(ROOT / 'apps/lib/violet/include'),
               '-I' + str(vulkan_include), '-I' + str(play),
               '-I' + str(capture), '-I' + str(copied), *map(str, link),
               str(ROOT / 'tools/vulkan/play-phone/main.c'), str(play / 'main.c'),
               str(copied / 'game.c'), str(ROOT / 'tools/vulkan/cross/entry.c'),
               '-Wl,--build-id=sha1', '-Wl,--gc-sections', '-Wl,--start-group',
               '-Wl,--whole-archive', str(archive), '-Wl,--no-whole-archive',
               str(runtime / 'libc++.a'), str(runtime / 'libc++abi.a'), str(runtime / 'libunwind.a'),
               *map(str, tail), *extra_lib, '-lz', '-Wl,--end-group', '-o', str(binary)]
        subprocess.run(cmd, check=True, stdout=sys.stderr)
        data = binary.read_bytes()
        problems = elf_check.problems(elf_check.inspect(data))
        if problems:
            raise ValueError('Violet loader refused: ' + str(problems))
        result = stage / 'result'
        result.mkdir()
        shutil.copy2(binary, result / app_id)
        bundle_dir = stage / 'bundle'
        bundle_dir.mkdir()
        (bundle_dir / 'main').write_bytes(data)
        (bundle_dir / 'main').chmod(0o755)
        bundle = vbundle.pack_bundle(bundle_dir, 'main', '')
        (result / (app_id + '.vbdl')).write_bytes(bundle)
        for src, name in [(signed, 'app.vks'), (capture / 'game.json', 'capture.json'),
                          (capture / 'scene.frag.spv', 'scene.frag.spv')]:
            shutil.copy2(src, result / name)
        record = dict(ok=True, experimental=True, app_id=app_id, pipeline=5, source=str(source),
                      sources=sources, tampered_signature=tamper, program_sha256=sha(program),
                      signed_program_sha256=sha(original_program), archive_sha256=sha(archive.read_bytes()),
                      path=str(output / (app_id + '.vbdl')), sha256=sha(bundle), bytes=len(data),
                      seconds=round(time.monotonic() - start, 4),
                      capture_seconds=round(captured-start, 4),
                      driver_and_sign_seconds=round(driver_done-captured, 4),
                      user_game_executed_on_host=False, deployed=False)
        (result / 'build.json').write_text(json.dumps(record, indent=2) + '\n')
        if output.exists():
            raise ValueError('Output appeared during build; refusing to replace it')
        result.rename(output)
    return record

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--tamper-signature', action='store_true', help='Negative test only: corrupt signed upload in a separate build')
    args = parser.parse_args()
    try:
        print(json.dumps(build(args.source, args.output, args.tamper_signature)))
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error))
