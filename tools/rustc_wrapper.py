#!/usr/bin/env python3
"""Cargo RUSTC_WRAPPER for checkout-independent path remapping and local crate metadata.

Cargo hashes RUSTFLAGS and absolute paths of out-of-workspace path dependencies
into `-C metadata`, shifting Rust v0 symbol disambiguators and LLVM LTO symbol
ordering across checkout paths. Injecting `--remap-path-prefix` here keeps it out
of Cargo's fingerprint hash while normalizing `-C metadata` for specified local
crates (leaving `-C extra-filename` intact so Cargo's `--extern` paths match).
"""
import os
import sys


def _flag_values(args, flag):
    vals = []
    i = 0
    while i < len(args):
        arg = args[i]
        if arg == flag and i + 1 < len(args):
            vals.append(args[i + 1])
            i += 2
        elif arg.startswith(flag + "="):
            vals.append(arg.split("=", 1)[1])
            i += 1
        else:
            i += 1
    return vals


def rewrite_args(args, remaps=(), canonical_crates=()):
    """Return `args` rewritten for deterministic compilation of non-probe rustc calls."""
    crates = _flag_values(args, "--crate-name")
    crate = crates[-1] if crates else None
    if not crate or crate == "___":
        return list(args)

    out = list(args)
    if crate in canonical_crates:
        targets = _flag_values(out, "--target")
        target = targets[-1] if targets else "host"
        ctypes = "+".join(sorted(_flag_values(out, "--crate-type")) or ["bin"])
        canonical = f"metadata=violet-{crate}-{target}-{ctypes}"
        rewritten = []
        skip = False
        for idx, arg in enumerate(out):
            if skip:
                skip = False
                continue
            if arg == "-C" and idx + 1 < len(out) and out[idx + 1].startswith("metadata="):
                rewritten.extend(["-C", canonical])
                skip = True
            elif arg.startswith("-Cmetadata="):
                rewritten.append(f"-C{canonical}")
            else:
                rewritten.append(arg)
        out = rewritten

    if remaps:
        out.extend(flag for flag in remaps if flag)
    return out


def main():
    dyld = os.environ.get("VIOLET_RUSTC_DYLD")
    if dyld:
        os.environ["DYLD_FALLBACK_LIBRARY_PATH"] = dyld
    remaps = [x for x in os.environ.get("VIOLET_RUSTC_REMAP", "").split("\x1f") if x]
    canonical_crates = {c for c in os.environ.get("VIOLET_RUSTC_CANONICAL_CRATES", "").split(",") if c}
    rustc_args = rewrite_args(sys.argv[1:], remaps=remaps, canonical_crates=canonical_crates)
    os.execv(rustc_args[0], rustc_args)


if __name__ == "__main__":
    main()
