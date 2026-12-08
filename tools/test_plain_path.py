"""tools/plain_path.py: a checkout under a folder with a space builds.

make splits a DESTDIR with a space into two targets (musl's install then
tries to build lib/libc.so), so the build hands make a link without one.
"""
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from plain_path import needs_alias, plain


def check(ok, what):
    if not ok:
        raise SystemExit(f"FAIL: {what}")


def main():
    check(plain("/usr/bin") == Path("/usr/bin"), "a path without spaces is kept")
    with tempfile.TemporaryDirectory() as tmp:
        spaced = Path(tmp) / "CLAUDE CODE" / "sysroot"
        spaced.mkdir(parents=True)
        link = plain(spaced)
        check(not needs_alias(link), f"{link} has no spaces")
        check(link.resolve() == spaced.resolve(), "the link leads to the folder")
        check(plain(spaced) == link, "the same path gets the same link")
        check(plain(link) == link, "a link is already plain")
        # The make rule musl's install uses: $(DESTDIR)$(libdir)/libc.a as a target.
        (Path(tmp) / "Makefile").write_text("install: $(DESTDIR)/lib/libc.a\n"
                                            "$(DESTDIR)/lib/%.a:\n\tmkdir -p $(dir $@) && touch $@\n")
        subprocess.run(["make", "-s", f"DESTDIR={link}", "install"], cwd=tmp, check=True)
        check((spaced / "lib/libc.a").is_file(), "make installs through the link")
        link.unlink()
    print("plain_path: ok")


if __name__ == "__main__":
    main()
