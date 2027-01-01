/* Speed of the Open Runtime as one app sees it (tools/measure_rt,
 * docs/open-runtime-instances.md): system call and IPC round trips, page
 * faults, fork, and file and network throughput. Each result is one line
 * "rtbench: name=value unit" in the runtime's log; then it waits for ever,
 * as rtidle does. Every test repeats and reports its median and spread. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <netdb.h>
#include <poll.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int64_t now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return (int64_t)t.tv_sec * 1000000000LL + t.tv_nsec;
}
static int cmp(const void *a, const void *b) {
  int64_t x = *(const int64_t *)a, y = *(const int64_t *)b;
  return x < y ? -1 : x > y;
}
/* Median, minimum and maximum of n samples. */
static void report(const char *name, int64_t *s, int n, double scale, const char *unit) {
  qsort(s, n, sizeof *s, cmp);
  printf("rtbench: %s median=%.3f min=%.3f max=%.3f n=%d %s\n", name, s[n / 2] * scale, s[0] * scale, s[n - 1] * scale, n, unit);
  fflush(stdout);
}

static int ping[2], pong[2];
static void *echo(void *arg) {
  (void)arg;
  char c;
  while (read(ping[0], &c, 1) == 1)
    if (write(pong[1], &c, 1) != 1) break;
  return 0;
}

static char buf[1 << 20];

int main(void) {
  printf("rtbench: main mono_ns=%lld\n", (long long)now());
  fflush(stdout);
  enum { RUNS = 7 };
  int64_t s[RUNS];
  /* A system call the runtime answers at once. */
  for (int r = 0; r < RUNS; r++) {
    int64_t t = now();
    for (int i = 0; i < 5000; i++) getppid();
    s[r] = (now() - t) / 5000;
  }
  report("syscall_ns", s, RUNS, 1, "ns");
  /* IPC: a byte to another thread over a pipe and back (two wakeups). */
  if (pipe(ping) == 0 && pipe(pong) == 0) {
    pthread_t th;
    pthread_create(&th, 0, echo, 0);
    char c = 'x';
    for (int r = 0; r < RUNS; r++) {
      int64_t t = now();
      for (int i = 0; i < 500; i++) {
        if (write(ping[1], &c, 1) != 1 || read(pong[0], &c, 1) != 1) break;
      }
      s[r] = (now() - t) / 500;
    }
    report("pipe_roundtrip_us", s, RUNS, 1e-3, "us");
  }
  /* Page faults: 16 MiB of fresh anonymous memory, one write a page. */
  for (int r = 0; r < RUNS; r++) {
    size_t n = 16 << 20;
    char *p = mmap(0, n, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (p == MAP_FAILED) break;
    int64_t t = now();
    for (size_t o = 0; o < n; o += 4096) p[o] = 1;
    s[r] = (now() - t) / (n / 4096);
    munmap(p, n);
  }
  report("page_fault_us", s, RUNS, 1e-3, "us");
  /* fork, the child exits at once, wait. A refused fork (no free app slot,
   * EAGAIN) is reported, not timed. */
  int forked = 0;
  for (int r = 0; r < RUNS; r++) {
    int64_t t = now();
    pid_t pid = fork();
    if (pid == 0) _exit(0);
    if (pid < 0) {
      printf("rtbench: fork failed errno=%d\n", errno);
      fflush(stdout);
      break;
    }
    int status;
    waitpid(pid, &status, 0);
    s[forked++] = now() - t;
  }
  if (forked) report("fork_exit_wait_ms", s, forked, 1e-6, "ms");
  memset(buf, 0x5a, sizeof buf);
  /* /tmp (the runtime's own memory) and /data (the file bridge and Storage). */
  char tmp_path[64], data_path[64];
  /* A name of its own: several runtimes share /data (and their pids overlap).
   * (In the measurement, no name but the original rtbench.bin could be made
   * in /data: the /data readings under contention are left out.) */
  snprintf(tmp_path, sizeof tmp_path, "/tmp/rtbench-%lld.bin", (long long)now());
  snprintf(data_path, sizeof data_path, "/data/rtbench-%lld.bin", (long long)now());
  const char *where[] = {tmp_path, data_path};
  const char *names[][2] = {{"tmp_write_mib_s", "tmp_read_mib_s"}, {"data_write_mib_s", "data_read_mib_s"}};
  for (int w = 0; w < 2; w++) {
    int mib = w ? 4 : 8;
    int64_t sw[RUNS], sr[RUNS];
    int ok = 1;
    for (int r = 0; r < 5 && ok; r++) {
      int fd = open(where[w], O_CREAT | O_TRUNC | O_WRONLY, 0600);
      if (fd < 0) { ok = 0; break; }
      int64_t t = now();
      for (int i = 0; i < mib; i++) if (write(fd, buf, sizeof buf) != (ssize_t)sizeof buf) ok = 0;
      if (w) fsync(fd);
      close(fd);
      sw[r] = now() - t;
      fd = open(where[w], O_RDONLY);
      if (fd < 0) { ok = 0; break; }
      t = now();
      ssize_t got;
      while ((got = read(fd, buf, sizeof buf)) > 0) {}
      close(fd);
      sr[r] = now() - t;
    }
    unlink(where[w]);
    if (!ok) {
      printf("rtbench: %s failed errno=%d\n", names[w][0], errno);
      continue;
    }
    for (int r = 0; r < 5; r++) sw[r] = (int64_t)(mib * 1e9 * 1000 / (double)sw[r]), sr[r] = (int64_t)(mib * 1e9 * 1000 / (double)sr[r]);
    report(names[w][0], sw, 5, 1e-3, "MiB/s");
    report(names[w][1], sr, 5, 1e-3, "MiB/s");
  }
  /* TCP to the harness (tools/measure_rt/harness.py, VIOLET_NET_HOSTS): it
   * sends 4 MiB to each connection and reads what it is sent. */
  {
    int64_t sd[5], su[5];
    int n = 0;
    for (int r = 0; r < 5; r++) {
      struct addrinfo hints = {.ai_family = AF_INET, .ai_socktype = SOCK_STREAM}, *ai = 0;
      if (getaddrinfo("bench.local", "18555", &hints, &ai) != 0) break;
      int fd = socket(AF_INET, SOCK_STREAM, 0);
      if (fd < 0 || connect(fd, ai->ai_addr, ai->ai_addrlen) != 0) {
        freeaddrinfo(ai);
        if (fd >= 0) close(fd);
        break;
      }
      freeaddrinfo(ai);
      int64_t t = now();
      long total = 0;
      ssize_t got;
      while (total < (4 << 20) && (got = read(fd, buf, sizeof buf)) > 0) total += got;
      sd[n] = (int64_t)(total / 1048576.0 * 1e9 * 1000 / (double)(now() - t));
      t = now();
      long sent = 0;
      while (sent < (2 << 20)) {
        ssize_t put = write(fd, buf, sizeof buf);
        if (put <= 0) break;
        sent += put;
      }
      shutdown(fd, SHUT_WR);
      while (read(fd, buf, sizeof buf) > 0) {}
      su[n] = (int64_t)(sent / 1048576.0 * 1e9 * 1000 / (double)(now() - t));
      close(fd);
      n++;
    }
    if (n) {
      report("net_down_mib_s", sd, n, 1e-3, "MiB/s");
      report("net_up_mib_s", su, n, 1e-3, "MiB/s");
    } else {
      printf("rtbench: net failed errno=%d\n", errno);
    }
  }
  printf("rtbench: done\n");
  fflush(stdout);
  for (;;) poll(0, 0, -1);
}
