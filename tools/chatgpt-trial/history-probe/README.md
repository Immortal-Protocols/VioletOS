# Local history on VioletOS

Hardware feasibility test on a Moto G Play 2024, AArch64, temporary boot. No sign-in or Git network transport was used. The QA runtime included local Git 2.56.1, TinyCC, libc.a and CPython's subprocess.py. The normal phone image lacks these tools.

## History

Git created a bare SHA-1 repository and stored two versions of main.py. A stale update-ref failed as expected. The probe checked the second version after a fresh temporary boot of the same image. It committed the original tree on top of that version, compared the restored bytes and ran git fsck. All three commit IDs matched desktop Git with fixed timestamps. From this directory, run `bash reference.sh | diff - expected.txt` to reproduce the reference.

The probe saved 100 synthetic 4 KiB files using fast-import in 0.43 seconds, then read and checked them with ls-tree and cat-file --batch in 0.73 seconds. Repeating the same dataset after reboot took 0.23 seconds to save and 0.73 seconds to read. The files are highly compressible. These timings exclude the integrity check and do not predict performance for large games.

The 31 installed-app slots were full. The first test therefore ran from a temporary image that substituted a built-in tile. Follow-up tests use an existing disposable benchmark app slot. No slot was flashed.

## Follow-up on the same physical phone

The next temporary image uses 75f5a8a7, including upstream 99c37e25, plus the QA tools above. The normal built-in tiles are intact. The Rust compiler arrived as a 366,084,096-byte test bundle. The existing PythonBench QA slot was used for each test in succession.

* Native rustc 1.98 compiled a no_std smoke program in 5.37 seconds, and TinyCC linked it in 0.07 seconds. The phone computed the same SHA-256 as the emulator for both C and Rust. The Mac verified and installed the matching emulator artifacts via USB. On the handset the Rust program printed RUST-GUEST-EXECUTION-OK and exited 37. C also exited 37. See the sibling compiler-probes directory for source and digests. This still leaves fully on-device native packaging, Cargo, larger builds and SDK support open.
* Pocket Tally ran a Python source file from local Git on the phone. Tapping Add 1 saved one. The edit changed the source to Add 5 and switched the button color. Tapping it saved six. Restore committed the original tree, read it back, ran git fsck and recompiled it. The next tap added one, yielding seven. Reinstalling the same harness and reopening loaded the restore commit and seven. These edits and button actions were scripted, without ChatGPT. The earlier Git test separately covered reboot.

## Downloaded Git and Shield

For a Git executable installed at `/apps/<package>/bin/git`, keep its repository under `/data/<package>/`. Use the same bare repository path for initialization, reads and writes. The package is the owner of the executable, even when Agent starts the process.

The hardware probe originally used `/data/pysgl3.lab28git/`. Violet recognizes a dotted suffix for a direct file only. Nested objects and refs under that directory counted as cross-app reads and tripped Shield 6. Both commit-tree and fast-import failed. With `/data/pysgl3/probe28.git` the same downloaded Git binary saved three versions of menu.h, read each back, ran commit-tree and passed fsck. No Shield configuration or policy changes were needed.

After a temporary reboot into the same test image, Git read the original menu through `refs/heads/game~2:menu.h`, recorded a restore commit and passed fsck again. All four commit IDs matched desktop Git. This test covered history for the edited file only.
