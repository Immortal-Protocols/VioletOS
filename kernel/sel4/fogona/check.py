"""The Moto G Play's kernel against upstream seL4, by the rules of ../delta.py.

targets/moto-g-play-2024/build.py builds it: upstream's pinned archive with two
patches of the AArch64 kernel (../aarch64) and two of its own. delta.json here
names every changed and added file, every source, every option and the only
functions that may contain an SMC instruction. build.py enforces it on every
build; targets/moto-g-play-2024/test_fogona_kernel.py does so in CI.

    python3 kernel/sel4/fogona/check.py            compare the repository with delta.json (no build)
    python3 kernel/sel4/fogona/check.py --update   record the current source hashes
"""
import argparse
import hashlib
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))
import delta

MANIFEST = HERE / "delta.json"
SHARED = HERE.parent / "aarch64/delta.json"
NAME = "kernel/sel4/fogona/delta.json"


def load():
    """delta.json, with each source hash written as "shared" taken from ../aarch64/delta.json."""
    manifest = json.loads(MANIFEST.read_text())
    shared = json.loads(SHARED.read_text())["sources"]
    for path, digest in manifest["sources"].items():
        if digest == "shared":
            manifest["sources"][path] = shared.get(path, "not in kernel/sel4/aarch64/delta.json")
    return manifest


def source_errors(manifest, repo=ROOT):
    """Does the repository still match what delta.json records?"""
    errors = delta.entry_errors(manifest, repo)
    if manifest["upstream"] != json.loads(SHARED.read_text())["upstream"]:
        errors.append("the G Play kernel does not pin the same upstream archive as the AArch64 one")
    return errors


def option_errors(manifest, options):
    """Are `options`, {name: value} as build.py passes them to CMake, the listed ones?
    A build variant (the core count) may have another value than the listed one."""
    listed = {name: entry["value"] for name, entry in manifest["options"].items()}
    errors = [f"kernel build option {name} is not listed" for name in sorted(set(options) - set(listed))]
    errors += [f"kernel build option {name} is listed but not set" for name in sorted(set(listed) - set(options))]
    for name in sorted(set(options) & set(listed) - set(manifest["nearest_verified"]["build_variants"])):
        if options[name] != listed[name]:
            errors.append(f"kernel build option {name} is {options[name]} in build.py, {listed[name]} in delta.json")
    return errors


def stop(errors, hint=""):
    if errors:
        sys.exit(f"Kernel delta check failed ({NAME}):\n  " + "\n  ".join(errors) + hint)


def enforce_tree(src, archive, options, generated):
    """Stop the build unless the prepared tree is upstream plus exactly what
    delta.json lists. `generated`: {path: bytes} of files build.py writes itself."""
    manifest = load()
    if hashlib.sha256(Path(archive).read_bytes()).hexdigest() != manifest["upstream"]["sha256"]:
        stop([f"{archive} is not the upstream archive delta.json pins"])
    derived = {path: hashlib.sha256(data).hexdigest() for path, data in generated.items()}
    stop(source_errors(manifest) + option_errors(manifest, options)
         + delta.tree_errors(manifest, delta.archive_hashes(archive), delta.tree_hashes(src),
                             delta.expected_hashes(manifest, archive, derived=derived)),
         f"\n  (a stale tree? delete {Path(src).parent} and build again)")


def configuration_errors(manifest, cache_text, archive):
    return delta.configuration_errors(manifest, delta.nearest_verified_settings(manifest, archive), delta.cache_settings(cache_text))


def enforce_configuration(cache_text, archive):
    """Stop the build unless the effective configuration, defaults included, is
    the nearest verified one with exactly the listed differences."""
    stop(configuration_errors(load(), cache_text, archive))


def enforce_smc(disassembly):
    """Stop the build when anything but the listed functions makes a secure-monitor call."""
    stop(delta.smc_errors(load(), disassembly))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--update", action="store_true", help="record the current SHA-256 of every listed source")
    if parser.parse_args().update:
        manifest = json.loads(MANIFEST.read_text())
        for path, digest in manifest["sources"].items():
            if digest != "shared":
                manifest["sources"][path] = hashlib.sha256((ROOT / path).read_bytes()).hexdigest()
        MANIFEST.write_text(json.dumps(manifest, indent=2) + "\n")
    stop(source_errors(load()))
    print(f"{NAME} matches the repository")


if __name__ == "__main__":
    main()
