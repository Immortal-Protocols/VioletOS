# Large files in an app's `/data`

An installed app can keep files of hundreds of megabytes in its own part of `/data`, such as audiobooks downloaded for offline listening. This note gives the design. The code is in [writeback.rs](../services/storage/writeback.rs) (`Saver::write_through` and the functions after it), [data.rs](../runtime/open/data.rs) (`write_at`, `resize`, `rename`, `statfs`) and the file bridge's [server.rs](../services/files/server.rs).

## Before

On AArch64, `/data` belongs to the file bridge (component 29), which has a 12 MiB heap. Since November 2026 a file over 64 KiB was kept on the volume only once committed: it was loaded at boot as metadata and read from Storage piece by piece. Writing still went through memory, though. A write, `ftruncate` or rename of such a file first read the whole file into the heap (`materialize`). A new file grew in the heap until its first save, up to the 16 MiB per-file bound (`vma::resize_file`) and whatever the heap had left. That save was a whole-file replacement (`PUT`), so the volume needed room for the old and new copies at once. A 300 MB download could not be written. On the G Pure, a 16 MiB `data-push` stopped at about 12 MiB.

## The design: big files are written straight to the volume

Storage's filesystem server already had everything needed: in-place `WRITE` at an offset, `TRUNCATE`, `RENAME` and `STATFS`, with per-app quotas and permission checks. The bridge now uses them for big app files instead of holding those files in its heap.

- **Which files.** A file is *streamed* once it is larger than 64 KiB (`writeback::KEEP`, the size above which files were already evicted after commit), if it belongs to an app: the first part of its path names the app, as in `/data/NAME/...` or `/data/NAME.KEY`. The system's files never stream: the dot names, `networks`, `relay`, and the update staging pieces (`*.ota-staging`). They keep the old whole-file replacement.
- **Writing.** When a write would take a file past 64 KiB, the bridge first *spills* it: the bytes it holds go to Storage as a new file (`MKDIR` with `FORCE` for its folders, then `WRITE` with `CREATE|TRUNC`), and the heap copy is dropped. That write, and every later write to the file, goes to Storage in pieces of up to 56 KiB at the offset asked. `ftruncate` becomes `TRUNCATE`, and renaming a streamed file within `/data` becomes `RENAME`. The bridge keeps only the file's name, size and time. Nothing of a streamed file is in the bridge's heap, so its size is bounded only by the app's quota and the volume. VioletFS takes files up to 4 TiB.
- **Reading.** As before: up to 56 KiB per request, read from Storage.
- **Uninstall.** Unchanged. Uninstalling an app removes `/data/NAME` and `/data/NAME.*` (manifest.rs `forget_app`), streamed files included. The write-back sends the removals and Storage frees the blocks, which an app owner releases once it holds nothing.

### Quota and free space

Storage charges every block of a file to the app its path names (vfs.rs `owner_key`), whoever writes it. The default limit is:

| Where | Data volume | One app may use |
| --- | --- | --- |
| Moto G Pure, userdata claimed | 1 GiB | the whole volume, less the system's reserve of 1/16 |
| Moto G Play 2024, VioletOS-only install | the rest of `userdata` (about 51 GiB on a 64 GB unit) | the whole volume, less the reserve |
| Moto G Play 2024, dual-boot `violetdata` | what is left of 500 MiB after installed apps | the whole volume, less the reserve |
| Preview and `make emulator` with a 1 GiB disk | 128 MiB | a quarter of it, about 30 MiB |
| `make emulator` with the 16 MiB disk | 2 MiB | a quarter of it |

An app asks how much it may still write with `statvfs` (or `statfs`, `fstatfs`) on any path in its own `/data`. `f_bavail × f_frsize` is the number of bytes it may still store: the smaller of what its quota leaves and the volume's free space above the reserve. `f_blocks` and `f_files` describe the volume. These calls used to report an empty file system.

### A full disk

A write to a streamed file is made on the volume before `write` returns, so `write` reports the problem itself. It returns `EDQUOT` when the app is at its quota and `ENOSPC` when the volume is down to the reserve. What fitted before that point stays in the file. Small files keep their old behaviour: they report a full disk from `fsync`, and the write-back retries them.

### Crash and power-loss safety

VioletFS writes file data copy-on-write and commits it with its metadata in one checksummed journal record. After a power cut, a streamed file is as its last commit left it, plus at most a prefix of the writes made since then, in order. Each 56 KiB piece is all-or-nothing. The power-cut sweep in Storage's tests checks this against every point at which the disk could lose power. A commit happens on the app's `fsync`, `fdatasync` or `sync`, which wait for it. It also happens in the background: on the next pass of the runtime's loop when no small file is waiting to be saved, and otherwise within 64 passes.

What changes for big files is that their writes are not one atomic replacement any more. A power cut can leave a download half written. To make a large file appear complete or not at all, write it under a temporary name, `fsync` it, and then rename it. Writes to streamed files and the queued saves of small files may reach the volume in a different order. Only `fsync` orders them.

A fault in the bridge loses nothing of a streamed file. Its writes are already in Storage, and the bridge reads its metadata again when it restarts. Uncommitted writes are lost only on a power cut.

### Keeping apps apart

Nothing new is reachable. Every streamed request comes from the bridge, which first checks the policy's path rule (decide.rs `path_rule`) for the app named, as for any other file. Another app's names are `ENOENT`, and a rename onto them is refused. Storage then charges the blocks to the owner named by the path and refuses a rename between two owners (`EXDEV`). `statfs` reports the asking app's own quota, whatever path inside its `/data` it names. Storage's own per-app check (`who` in vfsproto.rs) is still not filled in by the bridge, as before.

### Preview and the handset

The code is the same on both. Only the volume and the quota differ, as in the table above. Preview's 1 GiB disk has a 128 MiB data volume, so an app there can keep about 30 MiB: a short book, not a long one. The disk's layout is fixed when its volume is first made (extent.rs), so changing it would mean erasing Preview's storage. On the handset the eMMC driver writes about 12 MB/s, so a 300 MB book needs about 25 s of disk time. The download itself is usually slower than that.

While Storage writes a piece of a streamed file, the Open Runtime waits for it, and so do other apps' system calls. That is a few milliseconds per 56 KiB on the handset.

## Not done

- AArch32 (`moto32`, `qemu32-image`) is unchanged: there the Open Runtime holds `/data` itself and loads every file whole.
- `mmap` with `MAP_SHARED` of a `/data` file is still not written back.
- Renaming a big file between `/data` and `/tmp` copies it through the Open Runtime's memory.
- Nothing here has run on a handset or in QEMU yet. The tests are host tests: Storage's [writeback_tests.rs](../services/storage/tests/writeback_tests.rs) and the integration test [filebridge.rs](../tests/integration/scenarios/filebridge.rs).
