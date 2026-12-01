/* A load shaped like a multi-process browser, for the Open Runtime's serve
 * loop (tools/loop_bench.py). Eight processes and about ninety threads: the
 * parent ("UI") sends a request to each of seven children over a socket pair
 * and waits for the answer; in each child an I/O thread waits in ppoll,
 * takes the request with recvmsg and hands it to a worker through a
 * condition variable (futexes); the worker answers with sendmsg. Most
 * threads only wait (timed condition waits, as a browser's timers do), and
 * one per child spins on sched_yield for a moment now and then.
 *
 * A probe thread in the parent times one cheap call (getppid) every 2 ms:
 * that is what any app on the phone would see while this runs.
 *
 * In the last window a process holding 64 MiB forks a child that exits at
 * once, as a browser starting a helper might: how long the fork and the
 * child's end take, and what the probe saw meanwhile.
 *
 * Every 10 s, and at the end, it prints one line to the Open Runtime's log:
 *   load: t=S rtt/s=N rtt_p50_us=.. rtt_p99_us=.. probe_p50_us=.. probe_p99_us=.. probe_max_us=..
 */
#define _GNU_SOURCE
#include <poll.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHILDREN 7
#define WORKERS 2
#define IDLERS 8
#define MSG 512
#define SECONDS 50
#define STALL_AT 42
#define BIG (64 << 20)
#define WINDOW 10
#define MAX_SAMPLES 200000

static uint64_t now_us(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000 + t.tv_nsec / 1000;
}

static int send_all(int fd, const char *buf, size_t len) {
    while (len) {
        struct iovec v = {(void *)buf, len};
        struct msghdr m = {0};
        m.msg_iov = &v;
        m.msg_iovlen = 1;
        ssize_t n = sendmsg(fd, &m, 0);
        if (n <= 0)
            return -1;
        buf += n;
        len -= n;
    }
    return 0;
}

static int recv_all(int fd, char *buf, size_t len) {
    while (len) {
        struct iovec v = {buf, len};
        struct msghdr m = {0};
        m.msg_iov = &v;
        m.msg_iovlen = 1;
        ssize_t n = recvmsg(fd, &m, 0);
        if (n <= 0)
            return -1;
        buf += n;
        len -= n;
    }
    return 0;
}

/* ---- a child: one I/O thread, workers, idle threads, a yielder ---- */

static int sock;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t ready = PTHREAD_COND_INITIALIZER;
static char pending[MSG];
static int have, done;

static void *io_thread(void *arg) {
    (void)arg;
    char buf[MSG];
    for (;;) {
        struct pollfd p = {sock, POLLIN, 0};
        struct timespec t = {0, 100 * 1000000};
        int r = ppoll(&p, 1, &t, NULL);
        if (r == 0)
            continue;
        if (r < 0 || recv_all(sock, buf, MSG))
            break;
        pthread_mutex_lock(&lock);
        memcpy(pending, buf, MSG);
        have = 1;
        pthread_cond_signal(&ready);
        pthread_mutex_unlock(&lock);
    }
    pthread_mutex_lock(&lock);
    done = 1;
    pthread_cond_broadcast(&ready);
    pthread_mutex_unlock(&lock);
    return NULL;
}

static void *worker(void *arg) {
    (void)arg;
    char buf[MSG];
    for (;;) {
        pthread_mutex_lock(&lock);
        while (!have && !done)
            pthread_cond_wait(&ready, &lock);
        if (done) {
            pthread_mutex_unlock(&lock);
            return NULL;
        }
        memcpy(buf, pending, MSG);
        have = 0;
        pthread_mutex_unlock(&lock);
        /* A little work: about what laying out a small change costs. */
        volatile uint32_t h = 2166136261u;
        for (int round = 0; round < 8; round++)
            for (int i = 0; i < MSG; i++)
                h = (h ^ (uint8_t)buf[i]) * 16777619u;
        buf[0] = (char)h;
        if (send_all(sock, buf, MSG))
            return NULL;
    }
}

static void *idler(void *arg) {
    (void)arg;
    pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
    pthread_cond_t c = PTHREAD_COND_INITIALIZER;
    pthread_mutex_lock(&m);
    for (;;) {
        struct timespec t;
        clock_gettime(CLOCK_REALTIME, &t);
        t.tv_nsec += 50 * 1000000;
        if (t.tv_nsec >= 1000000000) {
            t.tv_sec++;
            t.tv_nsec -= 1000000000;
        }
        pthread_cond_timedwait(&c, &m, &t);
        if (__atomic_load_n(&done, __ATOMIC_RELAXED))
            return NULL;
    }
}

static void *yielder(void *arg) {
    (void)arg;
    while (!__atomic_load_n(&done, __ATOMIC_RELAXED)) {
        for (int i = 0; i < 50; i++)
            sched_yield();
        usleep(20000);
    }
    return NULL;
}

static void child(int fd) {
    sock = fd;
    pthread_t t;
    for (int i = 0; i < WORKERS; i++)
        pthread_create(&t, NULL, worker, NULL);
    for (int i = 0; i < IDLERS; i++)
        pthread_create(&t, NULL, idler, NULL);
    pthread_create(&t, NULL, yielder, NULL);
    io_thread(NULL);
    _exit(0);
}

/* ---- the parent: a driver per child and the probe ---- */

static uint32_t rtt[MAX_SAMPLES], probe[MAX_SAMPLES];
static int rtts, probes;
static pthread_mutex_t stats = PTHREAD_MUTEX_INITIALIZER;
static volatile int stop;

static void *driver(void *arg) {
    int fd = (int)(intptr_t)arg;
    char buf[MSG];
    memset(buf, 'x', MSG);
    while (!stop) {
        uint64_t t0 = now_us();
        if (send_all(fd, buf, MSG) || recv_all(fd, buf, MSG))
            break;
        uint32_t us = (uint32_t)(now_us() - t0);
        pthread_mutex_lock(&stats);
        if (rtts < MAX_SAMPLES)
            rtt[rtts++] = us;
        pthread_mutex_unlock(&stats);
    }
    return NULL;
}

static void *prober(void *arg) {
    (void)arg;
    while (!stop) {
        uint64_t t0 = now_us();
        getppid();
        uint32_t us = (uint32_t)(now_us() - t0);
        pthread_mutex_lock(&stats);
        if (probes < MAX_SAMPLES)
            probe[probes++] = us;
        pthread_mutex_unlock(&stats);
        usleep(2000);
    }
    return NULL;
}

/* The serve loop's own account since the last ask (runtime/open/meter.rs). */
static void loop_report(const char *what) {
    char buf[1024];
    int fd = open("/dev/violet/sys", O_RDWR);
    if (fd < 0)
        return;
    if (write(fd, "loop\n", 5) == 5) {
        ssize_t n = read(fd, buf, sizeof buf - 1);
        if (n > 0 && what) {
            buf[n] = 0;
            printf("load: %s %s", what, buf);
            fflush(stdout);
        }
    }
    close(fd);
}

/* At STALL_AT seconds: fork with 64 MiB of touched memory, then reap the child. */
static uint64_t start_us;
static void *staller(void *arg) {
    (void)arg;
    char *big = malloc(BIG);
    if (!big)
        return NULL;
    memset(big, 1, BIG);
    while (now_us() - start_us < (uint64_t)STALL_AT * 1000000)
        usleep(50000);
    uint64_t t0 = now_us();
    pid_t pid = fork();
    if (pid == 0)
        _exit(big[12345] == 1 ? 0 : 1);
    uint64_t t1 = now_us();
    int status = 0;
    waitpid(pid, &status, 0);
    uint64_t t2 = now_us();
    printf("load: stall fork_ms=%u reap_ms=%u child_status=%d\n", (unsigned)((t1 - t0) / 1000), (unsigned)((t2 - t1) / 1000), status);
    fflush(stdout);
    free(big);
    return NULL;
}

static int cmp(const void *a, const void *b) {
    uint32_t x = *(const uint32_t *)a, y = *(const uint32_t *)b;
    return x < y ? -1 : x > y;
}

static uint32_t pct(uint32_t *v, int n, int p) {
    return n ? v[(int64_t)(n - 1) * p / 100] : 0;
}

static void report(const char *what, int secs, int window) {
    pthread_mutex_lock(&stats);
    qsort(rtt, rtts, sizeof rtt[0], cmp);
    qsort(probe, probes, sizeof probe[0], cmp);
    printf("load: %s t=%d rtt/s=%d rtt_p50_us=%u rtt_p99_us=%u probe_p50_us=%u probe_p99_us=%u probe_max_us=%u\n",
           what, secs, rtts / window, pct(rtt, rtts, 50), pct(rtt, rtts, 99),
           pct(probe, probes, 50), pct(probe, probes, 99), probes ? probe[probes - 1] : 0);
    fflush(stdout);
    rtts = probes = 0;
    pthread_mutex_unlock(&stats);
    loop_report(what);
}

int main(void) {
    int fds[CHILDREN];
    /* The loop alone, before any load: the idle reference. */
    sleep(3);
    loop_report(NULL);
    sleep(5);
    loop_report("idle");
    for (int i = 0; i < CHILDREN; i++) {
        int sv[2];
        if (socketpair(AF_UNIX, SOCK_STREAM, 0, sv)) {
            printf("load: socketpair failed\n");
            return 1;
        }
        pid_t pid = fork();
        if (pid == 0) {
            close(sv[0]);
            for (int j = 0; j < i; j++)
                close(fds[j]);
            child(sv[1]);
        }
        close(sv[1]);
        fds[i] = sv[0];
    }
    printf("load: start %d processes, %d threads\n", CHILDREN + 1,
           CHILDREN + 2 + CHILDREN * (1 + WORKERS + IDLERS + 1));
    fflush(stdout);
    pthread_t t;
    for (int i = 0; i < CHILDREN; i++)
        pthread_create(&t, NULL, driver, (void *)(intptr_t)fds[i]);
    pthread_create(&t, NULL, prober, NULL);
    loop_report(NULL);
    uint64_t start = now_us();
    start_us = start;
    pthread_create(&t, NULL, staller, NULL);
    int all_rtt = 0;
    for (int s = WINDOW; s <= SECONDS; s += WINDOW) {
        while (now_us() - start < (uint64_t)s * 1000000)
            usleep(100000);
        all_rtt += rtts;
        report("window", s, WINDOW);
    }
    stop = 1;
    for (int i = 0; i < CHILDREN; i++)
        shutdown(fds[i], SHUT_RDWR);
    printf("load: done rtt/s=%d\n", all_rtt / SECONDS);
    fflush(stdout);
    while (wait(NULL) > 0) {
    }
    return 0;
}
