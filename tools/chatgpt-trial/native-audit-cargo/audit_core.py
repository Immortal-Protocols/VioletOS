"""Fixed QA fixture; never executes mutable output or changes another app."""
import hashlib
import json
import os
import time
import subprocess
import audit_config as config


def file_hash(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        while True:
            b = f.read(1024 * 1024)
            if not b:
                return h.hexdigest()
            h.update(b)


def audit(apps='/apps'):
    # Keep the original Native Audit result fields and prefix diagnostic.
    result = {}
    for name in ['qacnext', 'qarustnext']:
        with open(apps + '/' + name + '/project.json') as f:
            meta = json.load(f)
        with open(apps + '/' + name + '/program', 'rb') as f:
            b = f.read()
        source = meta.get('source', '')
        v = {'expected': meta.get('program_sha256'),
             'actual': hashlib.sha256(b).hexdigest(), 'length': len(b),
             'source_bytes': len(source.encode()),
             'source_sha256': hashlib.sha256(source.encode()).hexdigest(),
             'uses_std_fs': ('std::fs' in source or 'use std::{fs' in source),
             'no_std': ('#![no_std]' in source)}
        if name == 'qacnext':
            v['matching_prefix_lengths'] = [n for n in range(max(1, len(b)-4096), len(b)+1)
                if hashlib.sha256(b[:n]).hexdigest() == v['expected']]
        result[name] = v
    print('NATIVEAUDIT ' + json.dumps(result, sort_keys=True), flush=True)
    return result


def rustflags():
    t = config.TOOLS
    crt = t + '/lib/rustlib/aarch64-unknown-linux-musl/lib/self-contained'
    flags = ['--sysroot', t, '-Cpanic=abort', '-Copt-level=1',
             '-Coverflow-checks=no', '-Ccodegen-units=1', '-Crelocation-model=pic',
             '-Clink-self-contained=no', '-Clinker-flavor=ld.lld',
             '-Cstrip=symbols', '-Clink-arg=--threads=1', '-Clinker='+t+'/bin/rust-lld']
    return flags + ['-Clink-arg='+v for v in [
        '-pie', '--no-dynamic-linker', '-static', '-z', 'text', '-z', 'relro',
        crt+'/rcrt1.o', crt+'/crti.o', crt+'/crtbeginS.o', '-L'+crt,
        t+'/lib/relro-seal.o', crt+'/crtendS.o', crt+'/crtn.o',
        '-T'+t+'/lib/no-unwind.ld', '-lc']]


def fixture():
    return {
        'Cargo.toml': '[package]\nname="cargo-local-probe"\nversion="0.1.0"\nedition="2021"\n[dependencies]\nprobe-math={path="math"}\n[profile.release]\npanic="abort"\n',
        '.cargo/config.toml': '[target.aarch64-unknown-linux-musl]\nrustflags='+json.dumps(rustflags())+'\n',
        'src/main.rs': 'fn main(){assert_eq!(probe_math::answer(),42);println!("CARGO-LOCAL-DEP-PASS {}",probe_math::answer());}\n',
        'math/Cargo.toml': '[package]\nname="probe-math"\nversion="0.1.0"\nedition="2021"\n',
        'math/src/lib.rs': 'pub fn answer()->u32 {40+2}\n',
    }


def build():
    """One fresh fixed offline build. Errors preserve the logs; no existing files removed."""
    if not config.CARGO.startswith('/bin/'):
        raise ValueError('QA Cargo must be configured as a read-only /bin asset')
    if file_hash(config.CARGO) != config.CARGO_SHA256:
        raise RuntimeError('Cargo asset hash mismatch; install the matching QA image')
    for rel in ['bin/rustc', 'bin/rust-lld', 'lib/relro-seal.o', 'lib/no-unwind.ld',
                'lib/rustlib/aarch64-unknown-linux-musl/lib/self-contained/rcrt1.o']:
        if not os.path.isfile(config.TOOLS+'/'+rel):
            raise RuntimeError('Missing native-tools asset: '+rel)
    os.makedirs(config.ROOT, exist_ok=True)
    run = config.ROOT + '/cargo-' + str(time.time_ns())
    os.mkdir(run)
    project = run + '/project'
    for name, source in fixture().items():
        path = project + '/' + name
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, 'w') as f:
            f.write(source)
    for name in ['home', 'cargo-home', 'target', 'tmp']:
        os.mkdir(run+'/'+name)
    env = {'PATH': '/bin:'+config.TOOLS+'/bin', 'LD_LIBRARY_PATH': config.TOOLS+'/lib',
           'HOME': run+'/home', 'CARGO_HOME': run+'/cargo-home',
           'CARGO_TARGET_DIR': run+'/target', 'CARGO_BUILD_JOBS': '1',
           'RUSTC': config.TOOLS+'/bin/rustc', 'TMPDIR': run+'/tmp',
           'RUST_BACKTRACE': '0', 'TERM': 'dumb'}
    start = time.monotonic()
    # Files avoid pipe drain bugs and keep stdout/stderr memory bounded.
    with open(run+'/stdout.log', 'wb') as out, open(run+'/stderr.log', 'wb') as err:
        try:
            p = subprocess.run([config.CARGO, 'build', '--offline', '--release'],
                cwd=project, env=env, stdin=subprocess.DEVNULL,
                stdout=out, stderr=err, timeout=240)
            rc = p.returncode
        except subprocess.TimeoutExpired:
            rc = 'timeout'
        except OSError as e:
            rc = 'oserror:'+str(e.errno)
    receipt = {'version': 1, 'fixture': 'offline-path-dependency',
               'cargo_sha256': config.CARGO_SHA256, 'returncode': rc,
               'seconds': round(time.monotonic()-start, 3), 'run': run,
               'source_sha256': {k: hashlib.sha256(v.encode()).hexdigest() for k,v in fixture().items()},
               'stdout_sha256': file_hash(run+'/stdout.log'), 'stderr_sha256': file_hash(run+'/stderr.log'),
               'executed_mutable_output': False, 'installed': False}
    output = run+'/target/release/cargo-local-probe'
    if rc == 0:
        with open(output, 'rb') as f:
            if f.read(4) != b'\x7fELF':
                raise RuntimeError('Cargo succeeded without an ELF output')
        receipt.update(output=output, output_bytes=os.stat(output).st_size,
                       output_sha256=file_hash(output))
    with open(run+'/receipt.json', 'w') as f:
        json.dump(receipt, f, sort_keys=True)
    if rc == 0:
        import audit_bundle
        files = {}
        for name in audit_bundle.AUDIT_FILES:
            with open(config.INSTALLED+'/'+name, 'rb') as f:
                files[name] = f.read()
        with open(output, 'rb') as f:
            files['cargo-proof'] = f.read()
        files['cargo-proof.json'] = json.dumps(receipt, sort_keys=True).encode()
        bundle = audit_bundle.pack(files)
        candidate = run+'/'+config.APP_ID+'.vbdl'
        with open(candidate,'wb') as f:
            f.write(bundle)
        receipt.update(candidate=candidate, candidate_bytes=len(bundle),
                       candidate_sha256=hashlib.sha256(bundle).hexdigest(),
                       candidate_app_id=config.APP_ID, candidate_entry='main.py',
                       candidate_caps=[])
        with open(run+'/receipt.json','w') as f:
            json.dump(receipt,f,sort_keys=True)
    print('NATIVEAUDIT-CARGO '+json.dumps(receipt, sort_keys=True), flush=True)
    return receipt


def run_installed_proof():
    # A same-ID normal installer update must seal this asset first. No /data exec.
    with open(config.INSTALLED+'/cargo-proof.json') as f:
        receipt = json.load(f)
    path = config.INSTALLED+'/cargo-proof'
    if receipt.get('returncode') != 0 or file_hash(path) != receipt.get('output_sha256'):
        raise RuntimeError('Installed proof does not match the successful build receipt')
    p = subprocess.run([path], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                       stderr=subprocess.PIPE, timeout=30,
                       env={'PATH':'/bin', 'HOME':config.ROOT, 'TMPDIR':config.ROOT})
    if p.returncode != 0 or p.stdout.strip() != b'CARGO-LOCAL-DEP-PASS 42':
        raise RuntimeError('Installed proof failed: '+str(p.returncode))
    print('NATIVEAUDIT-CARGO-RUN CARGO-LOCAL-DEP-PASS 42', flush=True)
    return 'CARGO-LOCAL-DEP-PASS 42'
