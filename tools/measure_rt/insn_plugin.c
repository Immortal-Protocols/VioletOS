/* A QEMU TCG plugin for the runtime-overhead measurement
 * (docs/open-runtime-instances.md): deterministic counts, per address space.
 *
 * With -icount shift=0,align=off,sleep=off QEMU's guest time advances one
 * nanosecond per instruction (and jumps over idle), so these numbers do not
 * depend on how busy the Mac is. Counted, per vCPU and per address space
 * (the TTBR0_EL1 base the kernel last wrote with MSR):
 *   - instructions at EL0 and at EL1 (the kernel, on that space's behalf),
 *   - address-space switches (an MSR TTBR0_EL1 that changes the base),
 *   - interrupts and exceptions (system calls and faults) taken,
 *   - WFI executed (the kernel's idle thread going to sleep: a wakeup each).
 * An address space is named by what is at 0x091f0000 when it first runs at
 * EL0: an Open Runtime's config page there says "MRT1" and its instance
 * (runtime/open/measure.rs); otherwise the first 16 bytes of its code at
 * 0x100000 (every service's, matched to its package by the harness) or, for
 * an app, its first PC.
 *
 * Arguments: out=PATH (JSON lines), trigger=PATH (a file whose content, a
 * number, asks for a dump each time it changes). A dump is also written at exit.
 */
#include <glib.h>
#include <inttypes.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <qemu-plugin.h>

QEMU_PLUGIN_EXPORT int qemu_plugin_version = QEMU_PLUGIN_VERSION;

enum { MAX_VCPUS = 16, MAX_SPACES = 1024 };
struct space {
  uint64_t base;
  int named;
  char tag[64];
  uint64_t user[MAX_VCPUS], kernel[MAX_VCPUS], in[MAX_VCPUS];
};
struct vcpu {
  int cur;            /* index into spaces */
  uint64_t user, kernel, wfi, irq, exc, switches;
  struct qemu_plugin_register *x[31];
};
static struct space spaces[MAX_SPACES];
static int nspaces = 1; /* 0: before the first MSR */
static struct vcpu vcpus[MAX_VCPUS];
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static char out_path[512], trigger_path[512];
static long last_seq = -1;
static unsigned idle_ticks;
static int dumps;

static int space_of(uint64_t base) {
  for (int i = 1; i < nspaces; i++)
    if (spaces[i].base == base) return i;
  pthread_mutex_lock(&lock);
  int i = nspaces < MAX_SPACES ? nspaces++ : MAX_SPACES - 1;
  if (!spaces[i].base) {
    spaces[i].base = base;
    snprintf(spaces[i].tag, sizeof spaces[i].tag, "space-%d", i);
  }
  pthread_mutex_unlock(&lock);
  return i;
}

static void name_space(unsigned vcpu, struct space *s, uint64_t pc) {
  s->named = 1;
  GByteArray *b = g_byte_array_new();
  /* An app's code is above 4 GiB (vma::Layout64): decided by the pc first. */
  if (pc >= 0x10000000) {
    snprintf(s->tag, sizeof s->tag, "app-pc:%" PRIx64, pc);
  } else if (qemu_plugin_read_memory_vaddr(0x091f0000, b, 8) && b->len == 8 && memcmp(b->data, "MRT1", 4) == 0) {
    uint32_t k;
    memcpy(&k, b->data + 4, 4);
    snprintf(s->tag, sizeof s->tag, "open-runtime-%u", k);
  } else {
    g_byte_array_set_size(b, 0);
    if (qemu_plugin_read_memory_vaddr(0x100000, b, 16) && b->len == 16) {
      char *t = s->tag + snprintf(s->tag, sizeof s->tag, "code:");
      for (int i = 0; i < 16; i++) t += sprintf(t, "%02x", b->data[i]);
    } else {
      snprintf(s->tag, sizeof s->tag, "app-pc:%" PRIx64, pc);
    }
  }
  g_byte_array_free(b, TRUE);
  (void)vcpu;
}

static void dump(const char *why) {
  FILE *f = fopen(out_path, "a");
  if (!f) return;
  fprintf(f, "{\"why\":\"%s\",\"dump\":%d,\"vcpus\":[", why, dumps++);
  int n = qemu_plugin_num_vcpus();
  for (int v = 0; v < n && v < MAX_VCPUS; v++)
    fprintf(f, "%s{\"user\":%" PRIu64 ",\"kernel\":%" PRIu64 ",\"wfi\":%" PRIu64 ",\"irq\":%" PRIu64 ",\"exc\":%" PRIu64 ",\"switches\":%" PRIu64 "}",
            v ? "," : "", vcpus[v].user, vcpus[v].kernel, vcpus[v].wfi, vcpus[v].irq, vcpus[v].exc, vcpus[v].switches);
  fprintf(f, "],\"spaces\":[");
  for (int i = 0; i < nspaces; i++) {
    uint64_t u = 0, k = 0, in = 0;
    for (int v = 0; v < MAX_VCPUS; v++) u += spaces[i].user[v], k += spaces[i].kernel[v], in += spaces[i].in[v];
    fprintf(f, "%s{\"base\":\"%" PRIx64 "\",\"tag\":\"%s\",\"user\":%" PRIu64 ",\"kernel\":%" PRIu64 ",\"in\":%" PRIu64 "}",
            i ? "," : "", spaces[i].base, spaces[i].tag, u, k, in);
  }
  fprintf(f, "]}\n");
  fclose(f);
}

static void maybe_dump(void) {
  if (!trigger_path[0]) return;
  FILE *f = fopen(trigger_path, "r");
  if (!f) return;
  long seq = -1;
  if (fscanf(f, "%ld", &seq) != 1) seq = -1;
  fclose(f);
  if (seq >= 0 && seq != last_seq) {
    last_seq = seq;
    pthread_mutex_lock(&lock);
    dump("trigger");
    pthread_mutex_unlock(&lock);
  }
}

struct tbinfo {
  uint64_t n, pc;
};
static void tb_user(unsigned vcpu, void *u) {
  struct tbinfo *t = u;
  struct vcpu *c = &vcpus[vcpu];
  c->user += t->n;
  struct space *s = &spaces[c->cur];
  s->user[vcpu] += t->n;
  if (!s->named && c->cur) name_space(vcpu, s, t->pc);
}
static void tb_kernel(unsigned vcpu, void *n) {
  struct vcpu *c = &vcpus[vcpu];
  c->kernel += (uintptr_t)n;
  spaces[c->cur].kernel[vcpu] += (uintptr_t)n;
}
static void wfi(unsigned vcpu, void *u) {
  (void)u;
  vcpus[vcpu].wfi++;
  if (vcpu == 0 && (++idle_ticks & 63) == 0) maybe_dump();
}
static void msr_ttbr0(unsigned vcpu, void *rt) {
  struct vcpu *c = &vcpus[vcpu];
  unsigned r = (uintptr_t)rt;
  if (r >= 31 || !c->x[r]) return;
  GByteArray *b = g_byte_array_new();
  uint64_t v = 0;
  if (qemu_plugin_read_register(c->x[r], b) && b->len >= 8) memcpy(&v, b->data, 8);
  g_byte_array_free(b, TRUE);
  uint64_t base = v & 0x0000fffffffffffeull;
  int i = space_of(base);
  if (i != c->cur) {
    c->switches++;
    spaces[i].in[vcpu]++;
    c->cur = i;
  }
}
static void discon(unsigned vcpu, enum qemu_plugin_discon_type type, uint64_t from, uint64_t to, void *u) {
  (void)from; (void)to; (void)u;
  if (type == QEMU_PLUGIN_DISCON_INTERRUPT) vcpus[vcpu].irq++;
  else if (type == QEMU_PLUGIN_DISCON_EXCEPTION) vcpus[vcpu].exc++;
  if (vcpu == 0 && type == QEMU_PLUGIN_DISCON_INTERRUPT && (++idle_ticks & 255) == 0) maybe_dump();
}

static void trans(struct qemu_plugin_tb *tb, void *u) {
  (void)u;
  size_t n = qemu_plugin_tb_n_insns(tb);
  uint64_t pc = qemu_plugin_tb_vaddr(tb);
  int kernel = pc >> 63;
  if (kernel) {
    qemu_plugin_register_vcpu_tb_exec_cb(tb, tb_kernel, QEMU_PLUGIN_CB_NO_REGS, (void *)(uintptr_t)n);
  } else {
    struct tbinfo *t = malloc(sizeof *t); /* kept for the TB's life (never freed: a few MB at most) */
    t->n = n;
    t->pc = pc;
    qemu_plugin_register_vcpu_tb_exec_cb(tb, tb_user, QEMU_PLUGIN_CB_NO_REGS, t);
  }
  for (size_t i = 0; i < n; i++) {
    struct qemu_plugin_insn *insn = qemu_plugin_tb_get_insn(tb, i);
    uint32_t op = 0;
    if (qemu_plugin_insn_data(insn, &op, 4) != 4) continue;
    if (op == 0xd503207f) /* WFI */
      qemu_plugin_register_vcpu_insn_exec_cb(insn, wfi, QEMU_PLUGIN_CB_NO_REGS, 0);
    else if ((op & 0xffffffe0) == 0xd5182000) /* MSR TTBR0_EL1, Xt */
      qemu_plugin_register_vcpu_insn_exec_cb(insn, msr_ttbr0, QEMU_PLUGIN_CB_R_REGS, (void *)(uintptr_t)(op & 31));
  }
}

static void vcpu_init(unsigned vcpu, void *u) {
  (void)u;
  if (vcpu >= MAX_VCPUS) return;
  GArray *regs = qemu_plugin_get_registers();
  for (guint i = 0; i < regs->len; i++) {
    qemu_plugin_reg_descriptor *d = &g_array_index(regs, qemu_plugin_reg_descriptor, i);
    if (d->name[0] == 'x') {
      int r = atoi(d->name + 1);
      if (r >= 0 && r < 31 && d->name[1]) vcpus[vcpu].x[r] = d->handle;
    }
  }
  g_array_free(regs, TRUE);
}

static void at_exit(void *u) {
  (void)u;
  dump("exit");
}

QEMU_PLUGIN_EXPORT int qemu_plugin_install(qemu_plugin_id_t id, const qemu_info_t *info, int argc, char **argv) {
  (void)info;
  for (int i = 0; i < argc; i++) {
    if (!strncmp(argv[i], "out=", 4)) snprintf(out_path, sizeof out_path, "%s", argv[i] + 4);
    if (!strncmp(argv[i], "trigger=", 8)) snprintf(trigger_path, sizeof trigger_path, "%s", argv[i] + 8);
  }
  if (!out_path[0]) return -1;
  qemu_plugin_register_vcpu_init_cb(id, vcpu_init, 0);
  qemu_plugin_register_vcpu_tb_trans_cb(id, trans, 0);
  qemu_plugin_register_vcpu_discon_cb(id, QEMU_PLUGIN_DISCON_INTERRUPT | QEMU_PLUGIN_DISCON_EXCEPTION, discon, 0);
  qemu_plugin_register_atexit_cb(id, at_exit, 0);
  return 0;
}
