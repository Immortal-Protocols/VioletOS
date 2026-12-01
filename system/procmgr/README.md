# Process manager

Component 27. Every open app's memory, in an address space of its own: the app pool's pages, the apps' page directories, CNodes and kernel memory, the frame ledger and the ELF loader. The [Open Runtime](../../runtime/open/README.md) (component 24) runs the apps' system calls and asks this process for everything that touches their memory.

## What it holds, and what the Open Runtime no longer holds

The supervisor ([supervisor.c](../supervisor/supervisor.c) `procmgr_setup`) gives this process the app pool's untypeds (384 MiB in QEMU, 256 MiB on the handset), the ASID pool, the 8 MiB of kernel memory the apps' objects are made from, the Open Runtime's fault endpoint (each app thread faults to a badged copy of it, minted into the app's CNode here), the Open Runtime's CSpace (to place its copies of app threads) and its VSpace (to map its heap, its /apps image and the screen surfaces), the receive side of one endpoint only the Open Runtime holds, a 64 KiB window both map, and a status page only this process writes.

The Open Runtime keeps its own CSpace of 2^14 slots, 1 MiB of kernel memory for its endpoints, Reply objects and threads, and the TCB capabilities of app threads (copies this process places in its CSpace), which it needs to answer calls, deliver signals and set priorities and cores. It holds no capability to any pool page, page directory, page table, app CNode, ASID pool or app kernel memory.

So the Open Runtime:

- cannot map a page into an app: `MAP` takes only one of that app's own screen-surface pages, and every mapping is checked against the frame ledger ([frames.rs](frames.rs)): an app page, held by no other address space;
- sees, of the pool, its own heap (the first 48 MiB), its unpacked /apps image (the top pages, handset) and each app's screen surface (2 x 720 x 1600 x 4 bytes), which it shares with that app on purpose: no other app page is mapped in it;
- reaches app memory only by asking for a copy (`READ`, `WRITE`, `POKE`, `READ_STRING`), which this process checks against that app's own regions and rights, the whole range on every 64 KiB piece: a read of a guard page (`PROT_NONE`) or of memory outside a region is `EFAULT`, and so is a write to code or read-only data (a read of code is allowed, as Linux's `write(fd, code, n)` needs);
- cannot add executable memory to an app: `ADD` and `PROTECT` follow the W^X policy ([procmgr.rs](procmgr.rs) `refuses`, [vma.rs](../../runtime/open/vma.rs)); only the program loader places code, `LOAD` is taken only by a new space (`NEW`, nothing added or loaded since: never a running app's, nor a forked child's) and makes one plan, so the layout is set once, and the trampoline region is added once, after that load;
- cannot make an app's regions fill this process's heap: an app has at most 8,192 (`vma.rs` `MAX_REGIONS`), so `ADD`, `PROTECT`, `REMOVE` and `BRK` refuse (`ENOMEM`, the break unmoved) what would pass it. Twelve apps at the bound hold about 2.4 MiB of regions in the 8 MiB heap; a closed app's space keeps only its family's count.

What it does not do: a compromised Open Runtime still answers every system call, supplies the bytes of every program it starts (this process loads what it is sent), may ask for copies of any app's memory within that app's own regions (nothing here knows whether a call of that app is being served), and holds the app threads' TCBs, so it can set their registers. The split takes away its plain loads and stores into app memory and its power to map or join pages; it does not make it harmless to the apps it serves.

## The requests

[proto.rs](proto.rs) defines them; [server.rs](server.rs) answers; the Open Runtime's side is [runtime/open/memory.rs](../../runtime/open/memory.rs), which keeps the method names procmgr.rs gave the same calls when the process manager was compiled into the Open Runtime. One `Message` per request: `key` is the app slot, `value`, `arg` and four 64-bit words carry the arguments, bulk data goes through the window.

| Request | Does |
| --- | --- |
| `BOOT`, `IMAGE`, `SEAL` | At start: cut the pool and map the Open Runtime's heap; the pool's top pages for its unpacked image; boot is over (the ledger's range is set, no `IMAGE` after). |
| `NEW`, `DROP`, `DESTROY` | An address space with its CNode in a slot (one app's share of the pool at most, seven eighths); free the slot (its kernel memory revoked, which deletes every thread, table and the Open Runtime's copies of them, its pages and surface back to the pool); its pages only. |
| `THREAD` | A thread made from the slot's kernel memory, its fault endpoint badged in the app's CNode (the badge must be `proto::fault_badge` of the slot and thread; minted with `FAULT_EP_RIGHTS`, send and grant-reply only, so the app cannot receive on the Open Runtime's endpoint or pass it capabilities), configured with the app's spaces, and copied into a slot of the Open Runtime's CSpace it names (only its dynamic slots, never one in use). |
| `FAULT`, `HOLDS`, `RESOLVE`, `STUB`, `GATE64`, `CLOCK64` | Page faults; whether a page is mapped; a page for the runtime's own writes; a thread's trampoline; the AArch64 signal gate with the vDSO and its clock data before it (runtime/arch/vdso64.rs); new clock data for an app's vDSO when the wall clock is set (only into a vDSO page `GATE64` wrote). |
| `READ`, `WRITE`, `POKE`, `READ_STRING` | Copies for system calls, in window pieces. |
| `ADD`, `REMOVE`, `PROTECT`, `BRK`, `SYNC_CODE`, `REGIONS` | Regions (mmap, munmap, mprotect, brk); the regions, break and layout, which the Open Runtime keeps a copy of (`REGIONS` from a given region on, as many as the window holds, asked again until all are read). |
| `FORK`, `JOIN` | fork's copy of every page, into a new space only; execve's new space counted with its family. |
| `LOAD` | A program in steps: its first window and its loader's (planned here from them, `elf::plan_head`), the layout, every segment's bytes, argv and envp, then the stack. |
| `SURFACE`, `MAP` | A screen surface the app and the Open Runtime share; one of its pages mapped into the app. |

The status page gives what the lifecycle polls without a request: pool pages free, the cap, refused give-backs, and per slot the pages owned, page tables and the family's pages.

## Faults

A fault here is handled by the supervisor as for any component: the whole system is rebuilt (and at the fifth fault before a healthy run it stops). It is never restarted alone. A fault in the Open Runtime is contained as before ([contain.rs](../../runtime/open/contain.rs)): the runtime restarts, the app it was serving is closed, and the slots it was building are dropped here (`DROP` also ends a load part way); the apps' memory, which lives here, is not touched by the runtime's fault. A refused request is answered with its error, never a fault here.

## Tests

`make test-unit` runs [tests/integration/scenarios/procmgr.rs](../../tests/integration/scenarios/procmgr.rs): the shipped server and the shipped `memory.rs` joined through an in-memory link, over the fake kernel and pool. They check that the runtime sees no app page but the surfaces it is given (and none after the app goes), cannot map a page it was not given (another app's, a free one, another app's surface page, its own twice), cannot place a thread copy over a slot of the supervisor's or one in use, that a request reads and writes one app's own memory only and nothing outside its regions or into its code, that no executable region can be added, that the runtime's copy of the regions matches this process's after mmap, munmap, mprotect and brk, that fork copies and DROP gives every page back, that a running app or a forked child is never loaded into again (its code, layout and memory unchanged) and a trampoline is not taken before a load, that a fault of the Open Runtime in the middle of a `LOAD` (headers, plan and a segment's piece sent) leaves nothing behind once contain.rs `recover` drops the slot (every page back, the load gone, the slot's kernel memory revoked, the slot free for the next app, the other app untouched), and that an app's regions stop at `MAX_REGIONS` (a split at the bound is `ENOMEM` too) while the runtime's copy and a forked child still get every one of them, more than one window holds. procmgr.rs itself keeps its host tests (runtime/open/tests/memprot_host.rs, paging_host.rs) and the integration suite's memory scenarios. In QEMU, `make test-system` and `make test-system32` run every app through it (Home, Settings, signals, fork, execve, posix_spawn, the dynamic loader, W^X on real page tables).
