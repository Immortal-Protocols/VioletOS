// Measurement images only (VIOLET_MEASURE_RT, targets/qemu64/stack.py):
// several Open Runtimes at once, to measure what one more costs
// (docs/open-runtime-instances.md). Included by supervisor.c.
//
// Runtime 0 is the shipped one (procs[OPEN_RT]). Runtime k > 0 is the same
// package started again in a process of its own: its own VSpace, CSpace,
// TCB, stack, data and bss pages, IPC buffer, kernel memory and fault
// endpoint, and its own badge (0x100 + k) on the process manager, the file
// and network bridges, the Sentinel and Display. It shares runtime 0's code
// pages (read-only copies of the same frames) and the /apps image (QEMU's
// read-only window). The process manager maps its heap and two screen
// surfaces from the pool (system/procmgr/process.rs `clients`).
//
// Everything the supervisor makes for runtime k comes from one arena
// untyped (`ram` points at it while k is built): counted by kind here
// (memory.h mrt_count), and given back by one revoke when k stops.
//
// The host harness (tools/measure_rt) reads and writes three groups of
// guest RAM pages: each runtime's config page (runtime/open/measure.rs),
// each extra runtime's log page, and this supervisor's control page.
//
// Shortcuts (each is listed in the report): no touch, Bluetooth, USB, camera,
// audio, hot-swap or emulator ring for k > 0; Display answers them DENIED, so
// nothing of theirs is shown; Runtime (component 3) sees them with runtime
// 0's badge; none of the split's permission rules is enforced.
#pragma once
#ifdef CONFIG_KERNEL_MCS
#error "measure_rt.h configures threads without MCS (the AArch64 kernel's configuration)"
#endif

enum {
  MRT_MAX = 16,
  // Guest RAM pages the harness reads (tools/run.py loads the control page's
  // first words at boot): config pages, extra runtimes' logs, control.
  MRT_CFG_PA = 0x49310000, MRT_LOG_PA = 0x49320000, MRT_CTL_PA = 0x49330000, MRT_CTL_PAGES = 4,
  // Where the supervisor sees them.
  MRT_ROOT_VA = 0x0f000000,
  // In each runtime.
  MRT_CONFIG_VA = 0x091f0000,
  // Faults of runtime k arrive with badge MRT_FAULT_BADGE + k (beyond TOTAL).
  MRT_FAULT_BADGE = 16 + 96,
  MRT_CLIENT_BADGE = 0x100, MRT_SUP_BADGE = 0x1ff,
  // Each extra runtime's arena.
  MRT_ARENA_BITS = 22,
  // The services' windows for runtime k: 0x0c000000 + k * 0x20000 (and + 0x10000).
  MRT_SERVICE_WINDOW = 0x0c000000,
  MRT_CODE_MAX = 512, MRT_IMAGE_MAX = 64,
  // supervisor.c OPEN_OWN_KERNEL_BITS's kernel memory.
};
// What the supervisor made for a runtime, in bytes, by kind (mrt_count).
enum {
  K_TCB, K_CNODE, K_VSPACE, K_TABLES, K_DATA, K_STACK, K_IPC, K_WINDOWS, K_KERNEL, K_IPCOBJ, K_TIMER, K_OTHER,
  K_KINDS
};
// The control page's words (tools/measure_rt/harness.py reads the same).
enum {
  C_MAGIC = 0,      // "MRTQ" from the harness: measure at all
  C_BOOT = 1,       // runtimes to run from boot (1 = runtime 0 only)
  C_EXTRA_HOME = 2, // 1: extra runtimes start Home too (unused by default)
  C_SEQ = 4, C_CMD = 5, C_ARG = 6, C_ACK = 7, C_RESULT = 8,
  C_STATE = 16,     // "MRTS" once the supervisor is up
  C_FREQ = 17, C_TICKS = 18, C_RUNNING = 20, C_SLOTS_FREE = 21, C_ROOT_SLOT = 22, C_LIMIT = 23,
  C_KERNEL_FREE = 24, // the largest spare kernel untyped, as bits (0 none)
  C_PER = 64,       // runtime k's record from C_PER + k * 32
  // A record: kinds (K_KINDS words, bytes), then:
  R_STATE = 16, R_BUILD_T0 = 18, R_BUILD_T1 = 20, R_START_T = 22, R_STOP_T0 = 24, R_STOP_T1 = 26,
  R_RETURNED = 28, R_TABLES_KEPT = 29, R_FAULTS = 30, R_SLOTS = 31,
  CMD_START = 1, CMD_STOP = 2, CMD_INFO = 3,
};
enum { MRT_REC = 32 };

struct mrt {
  struct task t;
  seL4_CPtr arena, wake, tk_frame;
  unsigned client;      // timekeeper client number (0: none)
  bool built, running;
};
static struct mrt mrts[MRT_MAX];
// (mrt_code and mrt_image, runtime 0's code and /apps image frames, are
// declared in supervisor.c, which fills them in prepare_process and open_runtime.)
enum { LOG_VA_OPEN = 0x09000000 };
static seL4_CPtr mrt_cfg_frame[MRT_MAX], mrt_log_frame[MRT_MAX];
static seL4_CPtr mrt_pm_ep;       // the process manager's endpoint, badged MRT_SUP_BADGE
static volatile unsigned *mrt_ctl;
static bool mrt_on, mrt_mapped, mrt_rt0_started;
static unsigned mrt_want;         // runtimes to start once runtime 0 is ready
static unsigned mrt_next;         // the next of them, started once the one before is ready
static unsigned long long mrt_next_at;

static volatile unsigned *mrt_cfg(unsigned k) { return (volatile unsigned *)(uintptr_t)(MRT_ROOT_VA + 0x0000 + k * PAGE); }
static volatile unsigned *mrt_rec(unsigned k) { return mrt_ctl + C_PER + k * MRT_REC; }
static void mrt_put64(volatile unsigned *w, unsigned long long v) { w[0] = (unsigned)v; w[1] = (unsigned)(v >> 32); }

// After `report` and before the catalogs (device untypeds are taken in
// ascending order): the guest RAM pages the harness shares.
static void mrt_map_pages(void) {
  mrt_mapped = false;
  for (unsigned k = 0; k < MRT_MAX; k++) {
    device(0, MRT_CFG_PA + k * PAGE, MRT_ROOT_VA + k * PAGE, 12);
    mrt_cfg_frame[k] = WINDOW_FIRST;
  }
  for (unsigned k = 0; k < MRT_MAX; k++) {
    device(0, MRT_LOG_PA + k * PAGE, MRT_ROOT_VA + 0x10000 + k * PAGE, 12);
    mrt_log_frame[k] = WINDOW_FIRST;
  }
  for (unsigned i = 0; i < MRT_CTL_PAGES; i++) device(0, MRT_CTL_PA + i * PAGE, MRT_ROOT_VA + 0x20000 + i * PAGE, 12);
  mrt_ctl = (volatile unsigned *)(uintptr_t)(MRT_ROOT_VA + 0x20000);
  mrt_on = mrt_ctl[C_MAGIC] == 0x5154524d; // "MRTQ"
  mrt_mapped = true;
}

static unsigned long mrt_size(unsigned type, unsigned bits) {
  switch (type) {
  case seL4_TCBObject: return 1ul << seL4_TCBBits;
  case seL4_EndpointObject: return 1ul << seL4_EndpointBits;
  case seL4_NotificationObject: return 1ul << seL4_NotificationBits;
  case seL4_CapTableObject: return 1ul << (bits + seL4_SlotBits);
  case seL4_UntypedObject: return 1ul << bits;
  case seL4_ARM_SmallPageObject: return 1ul << seL4_PageBits;
  case seL4_ARM_LargePageObject: return 1ul << seL4_LargePageBits;
  case seL4_ARM_PageTableObject: return 1ul << seL4_PageTableBits;
  case VM_VSPACE_OBJECT: return 1ul << seL4_VSpaceBits;
  default: return 0;
  }
}
// memory.h allocate(): every object made while a runtime is built.
static void mrt_count(unsigned type, unsigned bits) {
  if (!mrt_counting) return;
  unsigned kind = type == seL4_TCBObject ? K_TCB : type == seL4_CapTableObject ? K_CNODE
                  : type == VM_VSPACE_OBJECT ? K_VSPACE : type == seL4_ARM_PageTableObject ? K_TABLES
                  : type == seL4_UntypedObject ? K_KERNEL
                  : type == seL4_EndpointObject || type == seL4_NotificationObject ? K_IPCOBJ : mrt_kind;
  volatile unsigned *r = mrt_rec(mrt_counting - 1);
  r[kind] += (unsigned)mrt_size(type, bits);
}

// A zeroed (or filled) private page of runtime k at `va`.
static seL4_CPtr mrt_page(struct task *t, unsigned va, const unsigned char *data, unsigned n, bool exec) {
  seL4_CPtr frame = create(ram, seL4_ARM_SmallPageObject);
  if (n) fill_frame(frame, data, n);
  check(seL4_ARM_Page_Map(frame, t->pd, va, seL4_CapRights_new(0, 0, 1, !exec),
                          seL4_ARM_Default_VMAttributes | (exec ? 0 : seL4_ARM_ExecuteNever)));
  return frame;
}
// A copy of `frame` mapped in `t` (the frame is someone else's).
static void mrt_share(seL4_CPtr frame, struct task *t, seL4_Word va, seL4_CapRights_t rights, seL4_ARM_VMAttributes attrs) {
  seL4_CPtr copy = next_slot++;
  check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH, seL4_CapInitThreadCNode, frame, SEL4_DEPTH, rights));
  check(seL4_ARM_Page_Map(copy, t->pd, va, rights, attrs));
}
static void mrt_give(struct task *t, unsigned slot, seL4_CPtr cap, seL4_CapRights_t rights) {
  check(seL4_CNode_Copy(t->caps, slot, OPEN_BITS, seL4_CapInitThreadCNode, cap, SEL4_DEPTH, rights));
}
// The process manager's slots for runtime k's CSpace, VSpace and fault endpoint
// (system/procmgr/sys.rs client_slots).
static unsigned mrt_pm_slot(unsigned k, unsigned which) { return 64 + 3 * (k - 1) + which; }

// The timekeeper: runtime k as a client of its own, on a number no process uses.
static bool mrt_tk_attach(struct mrt *m, seL4_CPtr wake) {
  struct task *t = &m->t;
  if (!tk_ready) return false;
  unsigned client = 0;
  // Above every process's identity (TK_CLIENTS is 59 in measurement images).
  for (unsigned c = TOTAL; c < TK_CLIENTS && !client; c++)
    if (!tk.c[c].page) client = c;
  if (!client) return false;
  seL4_CPtr frame = create(ram, seL4_ARM_SmallPageObject);
  seL4_CPtr copy = next_slot++;
  check(seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, SEL4_DEPTH, seL4_CapInitThreadCNode, frame, SEL4_DEPTH, seL4_AllRights));
  check(seL4_ARM_Page_Map(frame, t->pd, TK_PAGE, seL4_AllRights, seL4_ARM_Default_VMAttributes | seL4_ARM_ExecuteNever));
  unsigned va = TK_ROOT_VA + client * PAGE;
  check(seL4_ARM_Page_Map(copy, bootstrap.pd, va, seL4_AllRights, seL4_ARM_Default_VMAttributes | seL4_ARM_ExecuteNever));
  seL4_CPtr badged = next_slot++;
  check(seL4_CNode_Mint(seL4_CapInitThreadCNode, badged, SEL4_DEPTH, seL4_CapInitThreadCNode, wake, SEL4_DEPTH,
                        seL4_AllRights, OPEN_TIMER_BADGE));
  check(seL4_CNode_Mint(t->caps, OPEN_SLOT_TIMER, OPEN_BITS, seL4_CapInitThreadCNode, tk_ntfn, SEL4_DEPTH,
                        seL4_CapRights_new(0, 0, 0, 1), (tk_mask)1 << client));
  check(seL4_CNode_Mint(t->caps, TK_KICK_SLOT, OPEN_BITS, seL4_CapInitThreadCNode, tk_ntfn, SEL4_DEPTH,
                        seL4_CapRights_new(0, 0, 0, 1), (tk_mask)1 << client));
  mrt_give(t, OPEN_SLOT_WAKE, wake, seL4_AllRights);
  mrt_give(t, TK_WAIT_SLOT, wake, seL4_AllRights);
  check(seL4_TCB_BindNotification(t->thread, wake));
  memset((void *)(uintptr_t)va, 0, PAGE);
  tk_notify[client] = badged;
  __sync_synchronize();
  tk.c[client].page = (struct tk_page *)(uintptr_t)va;
  m->client = client;
  m->tk_frame = frame;
  return true;
}

static unsigned long long mrt_ticks(void) { return vm_counter(); }

// Ask the process manager (as the supervisor) about runtime k.
static seL4_MessageInfo_t mrt_pm(unsigned op, unsigned k) {
  for (unsigned i = 0; i < 14; i++) seL4_SetMR(i, 0);
  seL4_SetMR(0, op);
  seL4_SetMR(1, k);
  return seL4_Call(mrt_pm_ep, seL4_MessageInfo_new(0, 0, 0, 14));
}

// Build runtime k > 0 and start it. False, with C_LIMIT naming what ran out.
static bool mrt_build(unsigned k) {
  struct mrt *m = &mrts[k];
  const struct package *pkg = procs[OPEN_RT].package;
  struct task *pm = &procs[PROCMGR].task;
  if (!pkg || !pm->pd || k == 0 || k >= MRT_MAX || m->built) return false;
  volatile unsigned *r = mrt_rec(k);
  for (unsigned i = 0; i < MRT_REC; i++) if (i != R_FAULTS) r[i] = 0;
  mrt_put64(r + R_BUILD_T0, mrt_ticks());
  // A spare untyped, else the shared one (as every other process's objects).
  if (!m->arena) m->arena = spare_ram(seL4_UntypedObject, MRT_ARENA_BITS);
  if (!m->arena) {
    mrt_ctl[C_LIMIT] = 1; // no kernel memory for the arena
    return false;
  }
  if (boot->empty.end - next_slot < 1200) {
    mrt_ctl[C_LIMIT] = 2; // the supervisor's own CNode is nearly full
    return false;
  }
  unsigned slot0 = next_slot;
  seL4_CPtr saved = ram;
  ram = m->arena;
  mrt_counting = k + 1;
  struct task *t = &m->t;
  memset(t, 0, sizeof *t);
  // Largest first, so nothing is lost to alignment: its kernel memory, its CSpace.
  mrt_kind = K_KERNEL;
  seL4_CPtr own_kernel = allocate(ram, seL4_UntypedObject, OPEN_OWN_KERNEL_BITS);
  t->cap_bits = OPEN_BITS;
  t->caps = allocate(ram, seL4_CapTableObject, OPEN_BITS);
  t->pd = create(ram, VM_VSPACE_OBJECT);
  if (seL4_ARM_ASIDPool_Assign(seL4_CapInitThreadASIDPool, t->pd)) {
    ram = saved;
    mrt_counting = 0;
    mrt_ctl[C_LIMIT] = 3; // ASIDs
    seL4_CNode_Revoke(seL4_CapInitThreadCNode, m->arena, SEL4_DEPTH);
    return false;
  }
  t->thread = create(ram, seL4_TCBObject);
  // Code: runtime 0's frames, read-only. Data and bss: private.
  for (unsigned off = 0, i = 0; off < image_bytes(pkg); off += PAGE) {
    bool code = off < code_bytes(pkg);
    if (code && i < mrt_code_n) {
      mrt_share(mrt_code[i++], t, BASE + off, seL4_CapRights_new(0, 0, 1, 0), seL4_ARM_Default_VMAttributes);
      continue;
    }
    mrt_kind = K_DATA;
    unsigned from = code ? off : off - code_padding(pkg);
    unsigned n = (code ? code_bytes(pkg) - code_padding(pkg) : pkg->size) - from;
    mrt_page(t, BASE + off, pkg->bytes + from, n > PAGE ? PAGE : n, code);
  }
  mrt_kind = K_DATA;
  for (unsigned i = 0, at = (image_bytes(pkg) + PAGE - 1) & ~(PAGE - 1u); i < blank_pages(pkg); i++)
    mrt_page(t, BASE + at + i * PAGE, 0, 0, false);
  mrt_kind = K_STACK;
  for (unsigned i = 1; i <= OPEN_STACK_PAGES; i++) mrt_page(t, OPEN_STACK_TOP - i * PAGE, 0, 0, false);
  mrt_kind = K_IPC;
  t->ipc = mrt_page(t, IPC_BUFFER, 0, 0, false);
  grant(t, FAULT_SLOT, life, MRT_FAULT_BADGE + k, false);
  seL4_Word guard = seL4_CNode_CapData_new(0, SEL4_DEPTH - t->cap_bits).words[0];
  check(seL4_TCB_Configure(t->thread, FAULT_SLOT, t->caps, guard, t->pd, 0, IPC_BUFFER, t->ipc));
  check(seL4_TCB_SetPriority(t->thread, seL4_CapInitThreadTCB, 100));
#ifdef CONFIG_ENABLE_SMP_SUPPORT
  unsigned core = service_core(SERVICE_CORE_RUNTIME, (unsigned)boot->numNodes);
  if (core) (void)seL4_TCB_SetAffinity(t->thread, core);
#endif
  check(seL4_TCB_SetMCPriority(t->thread, seL4_CapInitThreadTCB, OPEN_EVENT_PRIORITY));
  mrt_give(t, OPEN_SLOT_CNODE, t->caps, seL4_AllRights);
  mrt_give(t, OPEN_SLOT_PD, t->pd, seL4_AllRights);
  mrt_give(t, OPEN_SLOT_AUTHORITY, t->thread, seL4_AllRights);
  check(seL4_CNode_Move(t->caps, OPEN_SLOT_KERNEL, OPEN_BITS, seL4_CapInitThreadCNode, own_kernel, SEL4_DEPTH));
  // The process manager: its endpoint under k's badge, k's spaces and fault endpoint, a window and a status page.
  seL4_CPtr fault_ep = create(ram, seL4_EndpointObject);
  check(seL4_CNode_Copy(t->caps, OPEN_SLOT_FAULT_EP, OPEN_BITS, seL4_CapInitThreadCNode, fault_ep, SEL4_DEPTH,
                        seL4_CapRights_new(1, 0, 1, 1)));
  check(seL4_CNode_Copy(pm->caps, mrt_pm_slot(k, 2), PROCMGR_BITS, seL4_CapInitThreadCNode, fault_ep, SEL4_DEPTH,
                        seL4_CapRights_new(1, 0, 0, 1)));
  check(seL4_CNode_Copy(pm->caps, mrt_pm_slot(k, 0), PROCMGR_BITS, seL4_CapInitThreadCNode, t->caps, SEL4_DEPTH, seL4_AllRights));
  check(seL4_CNode_Copy(pm->caps, mrt_pm_slot(k, 1), PROCMGR_BITS, seL4_CapInitThreadCNode, t->pd, SEL4_DEPTH, seL4_AllRights));
  grant(t, OPEN_SLOT_PROCMGR, procs[PROCMGR].ep, MRT_CLIENT_BADGE + k, false);
  mrt_kind = K_WINDOWS;
  unsigned window = MRT_SERVICE_WINDOW + k * 0x20000;
  for (unsigned i = 0; i < PM_WINDOW_PAGES; i++) {
    seL4_CPtr frame = create(ram, seL4_ARM_SmallPageObject);
    map_shared(frame, pm, window + i * PAGE, seL4_AllRights);
    map_shared(frame, t, OPEN_PM_WINDOW + i * PAGE, seL4_AllRights);
  }
  seL4_CPtr status = create(ram, seL4_ARM_SmallPageObject);
  map_shared(status, pm, window + 0x10000, seL4_AllRights);
  map_shared(status, t, OPEN_PM_STATUS, seL4_CanRead);
  // The file and network bridges and the Sentinel: k's badge, k's windows.
  if (procs[FILES].task.pd) {
    grant(t, OPEN_SLOT_FILES, procs[FILES].ep, MRT_CLIENT_BADGE + k, false);
    for (unsigned i = 0; i < FILES_WINDOW_PAGES; i++) {
      seL4_CPtr frame = create(ram, seL4_ARM_SmallPageObject);
      map_shared(frame, &procs[FILES].task, window + i * PAGE, seL4_AllRights);
      map_shared(frame, t, OPEN_FILES_WINDOW + i * PAGE, seL4_AllRights);
    }
  }
  if (procs[NET].task.pd) {
    grant(t, OPEN_SLOT_NET, procs[NET].ep, MRT_CLIENT_BADGE + k, false);
    for (unsigned i = 0; i < NET_WINDOW_PAGES; i++) {
      seL4_CPtr frame = create(ram, seL4_ARM_SmallPageObject);
      map_shared(frame, &procs[NET].task, window + i * PAGE, seL4_AllRights);
      map_shared(frame, t, OPEN_NET_WINDOW + i * PAGE, seL4_AllRights);
    }
  }
  if (procs[SENTINEL].task.pd) {
    grant(t, OPEN_SLOT_SENTINEL, procs[SENTINEL].ep, MRT_CLIENT_BADGE + k, false);
    for (unsigned i = 0; i < SENTINEL_WINDOW_PAGES; i++) {
      seL4_CPtr request = create(ram, seL4_ARM_SmallPageObject);
      map_shared(request, t, OPEN_SENTINEL_REQUEST + i * PAGE, seL4_AllRights);
      map_shared(request, &procs[SENTINEL].task, window + i * PAGE, seL4_CanRead);
      seL4_CPtr reply = create(ram, seL4_ARM_SmallPageObject);
      map_shared(reply, &procs[SENTINEL].task, window + 0x10000 + i * PAGE, seL4_AllRights);
      map_shared(reply, t, OPEN_SENTINEL_REPLY + i * PAGE, seL4_CanRead);
    }
  }
  grant(t, OPEN_SLOT_RUNTIME, procs[RUNTIME].ep, OPEN_RUNTIME_BADGE, false);
  grant(t, OPEN_SLOT_DISPLAY, procs[DISPLAY].ep, MRT_CLIENT_BADGE + k, false);
  mrt_kind = K_OTHER;
  seL4_CPtr seed_frame = create(ram, seL4_ARM_SmallPageObject);
  seed_page(seed_frame, OPEN_RT);
  map_shared(seed_frame, t, OPEN_SEED, seL4_AllRights);
  // The /apps image and the shared pages (frames that are not the arena's).
  for (unsigned i = 0; i < mrt_image_n; i++)
    mrt_share(mrt_image[i], t, 0x10000000 + (seL4_Word)i * 0x200000, seL4_CanRead, seL4_ARM_PageCacheable | seL4_ARM_ExecuteNever);
  mrt_share(mrt_cfg_frame[k], t, MRT_CONFIG_VA, seL4_AllRights, seL4_ARM_Default_VMAttributes | seL4_ARM_ExecuteNever);
  mrt_share(mrt_log_frame[k], t, LOG_VA_OPEN, seL4_AllRights, seL4_ARM_Default_VMAttributes | seL4_ARM_ExecuteNever);
  // Its alarm clock, as runtime 0's.
  mrt_kind = K_TIMER;
  m->wake = create(ram, seL4_NotificationObject);
  bool timer = mrt_tk_attach(m, m->wake);
  ram = saved;
  mrt_counting = 0;
  r[R_SLOTS] = next_slot - slot0;
  // The page the runtime reads first (runtime/open/measure.rs).
  volatile unsigned *cfg = mrt_cfg(k);
  for (unsigned i = 16; i < 48; i++) cfg[i] = 0;
  cfg[1] = k;
  cfg[2] = mrt_want;
  cfg[3] = 0;
  cfg[4] = BASE + code_bytes(pkg);
  cfg[5] = BASE + ((image_bytes(pkg) + PAGE - 1) & ~(PAGE - 1u));
  cfg[6] = cfg[5] + blank_pages(pkg) * PAGE;
  cfg[7] = OPEN_STACK_TOP;
  cfg[8] = OPEN_STACK_PAGES;
  __sync_synchronize();
  cfg[0] = 0x3154524d; // "MRT1"
  m->built = true;
  mrt_put64(r + R_BUILD_T1, mrt_ticks());
  seL4_UserContext regs = {.pc = BASE, .sp = OPEN_STACK_TOP, .VM_ARG0 = OPEN_RT, .VM_ARG1 = timer ? TK_LIVE : 0};
  check(seL4_TCB_WriteRegisters(t->thread, 1, 0, sizeof(regs) / sizeof(seL4_Word), &regs));
  m->running = true;
  mrt_put64(r + R_START_T, mrt_ticks());
  r[R_STATE] = 1;
  return true;
}

// Stop runtime k and give everything back: the process manager's pages
// (its apps, heap and surfaces), then the arena (one revoke).
static bool mrt_stop(unsigned k) {
  struct mrt *m = &mrts[k];
  if (k == 0 || k >= MRT_MAX || !m->built) return false;
  volatile unsigned *r = mrt_rec(k);
  mrt_put64(r + R_STOP_T0, mrt_ticks());
  check(seL4_TCB_Suspend(m->t.thread));
  // The timekeeper forgets it before its page goes.
  if (m->client) {
    tk.c[m->client].page = 0;
    tk_notify[m->client] = 0;
    __sync_synchronize();
    unsigned long long until = mrt_ticks() + 20ull * ticks_per_ms;
    while (mrt_ticks() < until) seL4_Yield();
  }
  seL4_MessageInfo_t a = mrt_pm(46 /* CLIENT_END */, k);
  r[R_RETURNED] = seL4_MessageInfo_get_length(a) > 2 ? (unsigned)seL4_GetMR(2) : 0;
  r[R_TABLES_KEPT] = seL4_MessageInfo_get_length(a) > 3 ? (unsigned)seL4_GetMR(3) : 0;
  check(seL4_CNode_Revoke(seL4_CapInitThreadCNode, m->arena, SEL4_DEPTH));
  m->client = 0;
  mrt_cfg(k)[0] = 0;
  m->built = m->running = false;
  mrt_put64(r + R_STOP_T1, mrt_ticks());
  r[R_STATE] = 2;
  return true;
}

// After wire(): runtime 0's config page, and the plan for the others.
static void mrt_setup(void) {
  if (!mrt_mapped) return;
  mrt_ctl[C_STATE] = 0;
  mrt_ctl[C_FREQ] = vm_counter_frequency();
  mrt_want = mrt_on ? mrt_ctl[C_BOOT] : 1;
  if (mrt_want < 1) mrt_want = 1;
  if (mrt_want > MRT_MAX) mrt_want = MRT_MAX;
  mrt_rt0_started = false;
  mrt_next = 0;
  for (unsigned k = 0; k < MRT_MAX; k++) mrts[k].built = mrts[k].running = false;
  // The services' page tables for every extra runtime's windows
  // (0x0c000000-0x0c1fffff): made now from the shared untyped, so that one
  // runtime's arena, revoked when it stops, never holds another's tables.
  struct task *served[] = {&procs[PROCMGR].task, &procs[FILES].task, &procs[NET].task, &procs[SENTINEL].task};
  for (unsigned i = 0; i < sizeof served / sizeof *served; i++)
    if (served[i]->pd) map_shared(create(ram, seL4_ARM_SmallPageObject), served[i], MRT_SERVICE_WINDOW + 0x1ff000, seL4_AllRights);
  // The process manager, for CLIENT_END.
  if (procs[PROCMGR].ep) {
    mrt_pm_ep = next_slot++;
    check(seL4_CNode_Mint(seL4_CapInitThreadCNode, mrt_pm_ep, SEL4_DEPTH, seL4_CapInitThreadCNode, procs[PROCMGR].ep,
                          SEL4_DEPTH, seL4_CapRights_new(1, 0, 0, 1), MRT_SUP_BADGE));
  }
  const struct package *pkg = procs[OPEN_RT].package;
  volatile unsigned *cfg = mrt_cfg(0);
  for (unsigned i = 16; i < 48; i++) cfg[i] = 0;
  cfg[1] = 0;
  cfg[2] = mrt_want;
  cfg[3] = 1; // F_HOME
  if (pkg) {
    cfg[4] = BASE + code_bytes(pkg);
    cfg[5] = BASE + ((image_bytes(pkg) + PAGE - 1) & ~(PAGE - 1u));
    cfg[6] = cfg[5] + blank_pages(pkg) * PAGE;
  }
  cfg[7] = OPEN_STACK_TOP;
  cfg[8] = OPEN_STACK_PAGES;
  __sync_synchronize();
  cfg[0] = 0x3154524d;
  if (procs[OPEN_RT].task.pd)
    mrt_share(mrt_cfg_frame[0], &procs[OPEN_RT].task, MRT_CONFIG_VA, seL4_AllRights,
              seL4_ARM_Default_VMAttributes | seL4_ARM_ExecuteNever);
  mrt_ctl[C_ROOT_SLOT] = next_slot;
  __sync_synchronize();
  mrt_ctl[C_STATE] = 0x5354524d; // "MRTS"
}

// Every health check (100 ms): start the boot set once runtime 0 is ready,
// carry out the harness's command, publish.
static void mrt_poll(void) {
  if (!mrt_mapped) return;
  unsigned long long now = mrt_ticks();
  mrt_put64(mrt_ctl + C_TICKS, now);
  // One at a time, each once the one before it is ready (or 60 s on), as the
  // split would start them: started together on runtime 0's core, their
  // start-up (above all the random generator's jitter loop) can hold runtime
  // 0 off it long enough for the stall check to stop it.
  if (!mrt_rt0_started && mrt_cfg(0)[16] >= 3) {
    mrt_rt0_started = true;
    mrt_next = 1;
    mrt_next_at = now;
  }
  if (mrt_rt0_started && mrt_next < mrt_want) {
    unsigned prev = mrt_next - 1;
    bool ready = prev == 0 || mrt_cfg(prev)[16] >= 3 || !mrts[prev].running ||
                 now - mrt_next_at > 60ull * vm_counter_frequency();
    if (ready) {
      mrt_next_at = now;
      mrt_next = mrt_build(mrt_next) ? mrt_next + 1 : mrt_want;
    }
  }
  unsigned seq = mrt_ctl[C_SEQ];
  if (seq != mrt_ctl[C_ACK]) {
    unsigned cmd = mrt_ctl[C_CMD], arg = mrt_ctl[C_ARG], result = 0;
    if (cmd == CMD_START) result = mrt_build(arg);
    else if (cmd == CMD_STOP) result = mrt_stop(arg);
    else if (cmd == CMD_INFO && arg < MRT_MAX) {
      seL4_MessageInfo_t a = mrt_pm(47 /* CLIENT_INFO */, arg);
      // value, arg, then four 64-bit words (process.rs CLIENT_INFO), at words 32-41.
      if (seL4_MessageInfo_get_length(a) >= 12)
        for (unsigned i = 0; i < 10; i++) mrt_ctl[32 + i] = (unsigned)seL4_GetMR(2 + i);
      result = 1;
    }
    mrt_ctl[C_RESULT] = result;
    __sync_synchronize();
    mrt_ctl[C_ACK] = seq;
  }
  unsigned running = 0;
  for (unsigned k = 1; k < MRT_MAX; k++) running |= (unsigned)mrts[k].running << k;
  mrt_ctl[C_RUNNING] = running | 1;
  mrt_ctl[C_SLOTS_FREE] = boot->empty.end - next_slot;
}

// A fault of runtime k: kept and the runtime stopped where it is (not the
// group's restart); the harness reads it.
static bool mrt_fault(seL4_Word badge, seL4_MessageInfo_t msg) {
  if (badge < MRT_FAULT_BADGE + 1 || badge >= MRT_FAULT_BADGE + MRT_MAX) return false;
  unsigned k = (unsigned)(badge - MRT_FAULT_BADGE);
  volatile unsigned *r = mrt_rec(k);
  r[R_FAULTS]++;
  volatile unsigned *cfg = mrt_cfg(k);
  cfg[100] = seL4_MessageInfo_get_label(msg);
  for (unsigned i = 0; i < 4 && i < seL4_MessageInfo_get_length(msg); i++) {
    seL4_Word w = seL4_GetMR(i);
    cfg[101 + 2 * i] = (unsigned)w;
    cfg[102 + 2 * i] = (unsigned)(w >> 32);
  }
  if (mrts[k].built) seL4_TCB_Suspend(mrts[k].t.thread);
  mrts[k].running = false;
  r[R_STATE] = 3;
  return true;
}
