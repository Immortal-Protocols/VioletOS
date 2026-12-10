#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <libproc.h>
#include <poll.h>
#include <signal.h>
#include <spawn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern char **environ;

#ifndef POSIX_SPAWN_CLOEXEC_DEFAULT
#define POSIX_SPAWN_CLOEXEC_DEFAULT 0x4000
#endif

static const char *const kVersion = "emulator-supervisor 1.0.0";
static const off_t kMaxLogBytes = 2LL * 1024 * 1024;

typedef struct {
    pid_t parent_pid;
    const char *qmp_socket;
    const char *serial_log;
    const char *qemu_log;
    const char *touch_fifo;
    const char *pid_file;
    const char *disk_path;
    const char *session_dir;
    const char *session_uuid;
    const char *qemu_bin;
    char *const *qemu_argv;
} Config;

static uint64_t monotonic_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
        return 0;
    }
    return (uint64_t)ts.tv_sec * 1000ULL + (uint64_t)(ts.tv_nsec / 1000000L);
}

static void set_cloexec(int fd) {
    if (fd >= 0) {
        int flags = fcntl(fd, F_GETFD, 0);
        if (flags >= 0) {
            (void)fcntl(fd, F_SETFD, flags | FD_CLOEXEC);
        }
    }
}

static int move_above_stdio(int fd) {
    if (fd < 0 || fd > STDERR_FILENO) {
        return fd;
    }
    int nfd = fcntl(fd, F_DUPFD_CLOEXEC, STDERR_FILENO + 1);
    if (nfd >= 0) {
        close(fd);
        return nfd;
    }
    return fd;
}

static bool set_nonblock(int fd, bool enabled) {
    int flags = fcntl(fd, F_GETFL, 0);
    if (flags < 0) {
        return false;
    }
    int next = enabled ? (flags | O_NONBLOCK) : (flags & ~O_NONBLOCK);
    return fcntl(fd, F_SETFL, next) == 0;
}

static bool write_all_fd(int fd, const char *buf, size_t len) {
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, buf + off, len - off);
        if (n > 0) {
            off += (size_t)n;
        } else if (n < 0 && errno == EINTR) {
            continue;
        } else {
            return false;
        }
    }
    return true;
}

static void maybe_rotate_log(int *fd_ptr, const char *path, uint64_t *bytes_written) {
    if (!fd_ptr || *fd_ptr < 0 || !path) {
        return;
    }
    if (*bytes_written < (uint64_t)kMaxLogBytes) {
        return;
    }
    struct stat st;
    if (fstat(*fd_ptr, &st) == 0 && st.st_size < kMaxLogBytes) {
        *bytes_written = (uint64_t)(st.st_size > 0 ? st.st_size : 0);
        return;
    }
    size_t len = strlen(path);
    char *rotated = malloc(len + 3);
    if (!rotated) {
        return;
    }
    snprintf(rotated, len + 3, "%s.1", path);
    close(*fd_ptr);
    *fd_ptr = -1;
    (void)rename(path, rotated);
    free(rotated);
    int next_fd = open(path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    *fd_ptr = next_fd;
    *bytes_written = 0;
}

static void drain_serial_pipe(int pipe_rd, int *serial_fd, const char *serial_path,
                              uint64_t *serial_bytes, bool *pipe_open) {
    if (!pipe_open || !*pipe_open || pipe_rd < 0) {
        return;
    }
    char buf[8192];
    for (;;) {
        ssize_t n = read(pipe_rd, buf, sizeof(buf));
        if (n > 0) {
            if (serial_fd && *serial_fd >= 0) {
                (void)write_all_fd(*serial_fd, buf, (size_t)n);
                *serial_bytes += (uint64_t)n;
                maybe_rotate_log(serial_fd, serial_path, serial_bytes);
            }
        } else if (n == 0) {
            *pipe_open = false;
            return;
        } else if (errno == EINTR) {
            continue;
        } else if (errno == EAGAIN || errno == EWOULDBLOCK) {
            return;
        } else {
            *pipe_open = false;
            return;
        }
    }
}

static bool parent_alive(pid_t expected_parent) {
    if (expected_parent <= 1) {
        return false;
    }
    if (getppid() != expected_parent) {
        return false;
    }
    if (kill(expected_parent, 0) != 0 && errno == ESRCH) {
        return false;
    }
    return true;
}

static bool leash_pipe_eof(void) {
    struct pollfd pfd = {.fd = STDIN_FILENO, .events = POLLIN | POLLHUP, .revents = 0};
    int rc = poll(&pfd, 1, 0);
    if (rc < 0) {
        return errno != EINTR;
    }
    if (pfd.revents & (POLLHUP | POLLERR | POLLNVAL)) {
        return true;
    }
    if (pfd.revents & POLLIN) {
        char tmp[64];
        ssize_t n = read(STDIN_FILENO, tmp, sizeof(tmp));
        if (n == 0) {
            return true;
        }
        if (n < 0 && errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR) {
            return true;
        }
    }
    return false;
}

static void write_json_escaped(FILE *f, const char *s) {
    fputc('"', f);
    if (s) {
        for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
            unsigned char c = *p;
            if (c == '"' || c == '\\') {
                fputc('\\', f);
                fputc((int)c, f);
            } else if (c == '\n') {
                fputs("\\n", f);
            } else if (c == '\r') {
                fputs("\\r", f);
            } else if (c == '\t') {
                fputs("\\t", f);
            } else if (c < 0x20) {
                fprintf(f, "\\u%04x", (unsigned)c);
            } else {
                fputc((int)c, f);
            }
        }
    }
    fputc('"', f);
}

static uint64_t query_proc_start_usec(pid_t pid) {
    struct proc_bsdinfo info;
    memset(&info, 0, sizeof(info));
    int n = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, sizeof(info));
    if (n != (int)sizeof(info)) {
        return 0;
    }
    return (uint64_t)info.pbi_start_tvsec * 1000000ULL + (uint64_t)info.pbi_start_tvusec;
}

static bool write_pid_file(const Config *cfg, pid_t qemu_pid, uint64_t start_usec) {
    size_t len = strlen(cfg->pid_file);
    char *tmp_path = malloc(len + 32);
    if (!tmp_path) {
        return false;
    }
    snprintf(tmp_path, len + 32, "%s.tmp.%d", cfg->pid_file, (int)getpid());
    int fd = open(tmp_path, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600);
    if (fd < 0) {
        free(tmp_path);
        return false;
    }
    FILE *f = fdopen(fd, "w");
    if (!f) {
        close(fd);
        unlink(tmp_path);
        free(tmp_path);
        return false;
    }
    fprintf(f, "{\n");
    fprintf(f, "  \"supervisorPid\": %d,\n", (int)getpid());
    fprintf(f, "  \"qemuPid\": %d,\n", (int)qemu_pid);
    fprintf(f, "  \"qemuPgid\": %d,\n", (int)qemu_pid);
    fprintf(f, "  \"qemuStartTimeUsec\": %llu,\n", (unsigned long long)start_usec);
    fprintf(f, "  \"diskPath\": ");
    write_json_escaped(f, cfg->disk_path);
    fprintf(f, ",\n  \"qmpSocketPath\": ");
    write_json_escaped(f, cfg->qmp_socket);
    fprintf(f, ",\n  \"sessionDir\": ");
    write_json_escaped(f, cfg->session_dir);
    fprintf(f, ",\n  \"sessionUUID\": ");
    write_json_escaped(f, cfg->session_uuid);
    fprintf(f, "\n}\n");
    if (fclose(f) != 0) {
        unlink(tmp_path);
        free(tmp_path);
        return false;
    }
    if (rename(tmp_path, cfg->pid_file) != 0) {
        unlink(tmp_path);
        free(tmp_path);
        return false;
    }
    free(tmp_path);
    return true;
}

static void remove_owned_pid_file(const Config *cfg) {
    if (!cfg->pid_file || !cfg->session_uuid || !*cfg->session_uuid) {
        return;
    }
    int fd = open(cfg->pid_file, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) {
        return;
    }
    char buf[8192];
    ssize_t n = read(fd, buf, sizeof(buf) - 1);
    close(fd);
    if (n <= 0) {
        return;
    }
    buf[n] = '\0';
    size_t uuid_len = strlen(cfg->session_uuid);
    char *needle = malloc(uuid_len + 32);
    if (!needle) {
        return;
    }
    snprintf(needle, uuid_len + 32, "\"sessionUUID\": \"%s\"", cfg->session_uuid);
    bool match = (strstr(buf, needle) != NULL);
    free(needle);
    if (!match) {
        needle = malloc(uuid_len + 32);
        if (needle) {
            snprintf(needle, uuid_len + 32, "\"sessionUUID\":\"%s\"", cfg->session_uuid);
            match = (strstr(buf, needle) != NULL);
            free(needle);
        }
    }
    if (match) {
        (void)unlink(cfg->pid_file);
    }
}

static void cleanup_session_dir_if_orphan(const Config *cfg) {
    if (cfg->qmp_socket && *cfg->qmp_socket) {
        (void)unlink(cfg->qmp_socket);
    }
    if (!cfg->session_dir || !*cfg->session_dir) {
        return;
    }
    static const char *const kFiles[] = {"guest.ram", "power.sock", "touch.fifo", "log", "ram-path"};
    size_t dir_len = strlen(cfg->session_dir);
    for (size_t i = 0; i < sizeof(kFiles) / sizeof(kFiles[0]); i++) {
        size_t full_len = dir_len + 1 + strlen(kFiles[i]) + 1;
        char *p = malloc(full_len);
        if (p) {
            snprintf(p, full_len, "%s/%s", cfg->session_dir, kFiles[i]);
            (void)unlink(p);
            free(p);
        }
    }
    (void)rmdir(cfg->session_dir);
}

static bool reap_qemu_nonblocking(pid_t qemu_pid, int *status_out) {
    int st = 0;
    pid_t r;
    do {
        r = waitpid(qemu_pid, &st, WNOHANG);
    } while (r < 0 && errno == EINTR);
    if (r == qemu_pid) {
        if (status_out) {
            *status_out = st;
        }
        return true;
    }
    if (r < 0 && errno == ECHILD) {
        return true;
    }
    return false;
}

static int connect_qmp_nonblocking(const char *sock_path, uint64_t deadline_ms) {
    if (!sock_path || !*sock_path) {
        return -1;
    }
    struct sockaddr_un addr;
    memset(&addr, 0, sizeof(addr));
    if (strlen(sock_path) >= sizeof(addr.sun_path)) {
        return -1;
    }
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0) {
        return -1;
    }
    set_cloexec(fd);
    if (!set_nonblock(fd, true)) {
        close(fd);
        return -1;
    }
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, sock_path, strlen(sock_path) + 1);
    if (connect(fd, (struct sockaddr *)&addr, (socklen_t)sizeof(addr)) == 0) {
        return fd;
    }
    if (errno != EINPROGRESS && errno != EALREADY) {
        close(fd);
        return -1;
    }
    while (monotonic_ms() < deadline_ms) {
        uint64_t now = monotonic_ms();
        int rem = (now < deadline_ms) ? (int)(deadline_ms - now) : 0;
        if (rem > 50) {
            rem = 50;
        }
        struct pollfd pfd = {.fd = fd, .events = POLLOUT, .revents = 0};
        int rc = poll(&pfd, 1, rem);
        if (rc > 0) {
            int err = 0;
            socklen_t errlen = sizeof(err);
            if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &errlen) == 0 && err == 0) {
                return fd;
            }
            close(fd);
            return -1;
        }
        if (rc < 0 && errno != EINTR) {
            close(fd);
            return -1;
        }
    }
    close(fd);
    return -1;
}

static bool qmp_exchange_line(int qmp_fd, const char *send_cmd, uint64_t deadline_ms,
                              pid_t qemu_pid, int serial_rd, int *serial_fd,
                              const char *serial_path, uint64_t *serial_bytes,
                              bool *pipe_open, bool *reaped, int *status_out) {
    if (send_cmd) {
        size_t off = 0;
        size_t len = strlen(send_cmd);
        while (off < len) {
            drain_serial_pipe(serial_rd, serial_fd, serial_path, serial_bytes, pipe_open);
            if (reap_qemu_nonblocking(qemu_pid, status_out)) {
                *reaped = true;
                return false;
            }
            uint64_t now = monotonic_ms();
            if (now >= deadline_ms) {
                return false;
            }
            ssize_t n = send(qmp_fd, send_cmd + off, len - off, 0);
            if (n > 0) {
                off += (size_t)n;
                continue;
            }
            if (n < 0 && errno == EINTR) {
                continue;
            }
            if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
                struct pollfd pfds[2] = {
                    {.fd = qmp_fd, .events = POLLOUT, .revents = 0},
                    {.fd = (*pipe_open ? serial_rd : -1), .events = POLLIN, .revents = 0},
                };
                int wait_ms = (int)(deadline_ms - now);
                if (wait_ms > 50) {
                    wait_ms = 50;
                }
                (void)poll(pfds, 2, wait_ms);
                continue;
            }
            return false;
        }
    }

    char line[2048];
    size_t pos = 0;
    while (monotonic_ms() < deadline_ms) {
        drain_serial_pipe(serial_rd, serial_fd, serial_path, serial_bytes, pipe_open);
        if (reap_qemu_nonblocking(qemu_pid, status_out)) {
            *reaped = true;
            return false;
        }
        uint64_t now = monotonic_ms();
        if (now >= deadline_ms) {
            break;
        }
        struct pollfd pfds[2] = {
            {.fd = qmp_fd, .events = POLLIN, .revents = 0},
            {.fd = (*pipe_open ? serial_rd : -1), .events = POLLIN, .revents = 0},
        };
        int wait_ms = (int)(deadline_ms - now);
        if (wait_ms > 50) {
            wait_ms = 50;
        }
        int rc = poll(pfds, 2, wait_ms);
        if (rc < 0 && errno == EINTR) {
            continue;
        }
        if (pfds[0].revents & (POLLIN | POLLHUP)) {
            char chunk[512];
            ssize_t n = recv(qmp_fd, chunk, sizeof(chunk), 0);
            if (n <= 0) {
                if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK || errno == EINTR)) {
                    continue;
                }
                return false;
            }
            for (ssize_t i = 0; i < n; i++) {
                if (pos + 1 < sizeof(line)) {
                    line[pos++] = chunk[i];
                }
                if (chunk[i] == '\n') {
                    line[pos] = '\0';
                    if (strstr(line, "\"event\"") != NULL) {
                        pos = 0;
                        continue;
                    }
                    return true;
                }
            }
        }
    }
    return false;
}

static void terminate_qemu_cleanly(const Config *cfg, pid_t qemu_pid, int serial_rd,
                                   int *serial_fd, uint64_t *serial_bytes,
                                   bool *pipe_open, int *status_out) {
    bool reaped = reap_qemu_nonblocking(qemu_pid, status_out);
    if (!reaped) {
        uint64_t qmp_deadline = monotonic_ms() + 1500ULL;
        int qmp_fd = connect_qmp_nonblocking(cfg->qmp_socket, qmp_deadline);
        bool qmp_quit_sent = false;
        if (qmp_fd >= 0) {
            static const char kCaps[] = "{\"execute\":\"qmp_capabilities\"}\r\n";
            static const char kQuit[] = "{\"execute\":\"quit\"}\r\n";
            if (qmp_exchange_line(qmp_fd, NULL, qmp_deadline, qemu_pid, serial_rd,
                                  serial_fd, cfg->serial_log, serial_bytes,
                                  pipe_open, &reaped, status_out) &&
                !reaped &&
                qmp_exchange_line(qmp_fd, kCaps, qmp_deadline, qemu_pid, serial_rd,
                                  serial_fd, cfg->serial_log, serial_bytes,
                                  pipe_open, &reaped, status_out) &&
                !reaped) {
                qmp_quit_sent = qmp_exchange_line(qmp_fd, kQuit, qmp_deadline, qemu_pid, serial_rd,
                                                  serial_fd, cfg->serial_log, serial_bytes,
                                                  pipe_open, &reaped, status_out);
            }
            close(qmp_fd);
        }
        while (qmp_quit_sent && !reaped && monotonic_ms() < qmp_deadline) {
            drain_serial_pipe(serial_rd, serial_fd, cfg->serial_log, serial_bytes, pipe_open);
            if (reap_qemu_nonblocking(qemu_pid, status_out)) {
                reaped = true;
                break;
            }
            struct pollfd pfd = {.fd = (*pipe_open ? serial_rd : -1), .events = POLLIN, .revents = 0};
            uint64_t now = monotonic_ms();
            int wait_ms = (now < qmp_deadline) ? (int)(qmp_deadline - now) : 0;
            if (wait_ms > 20) {
                wait_ms = 20;
            }
            (void)poll(&pfd, 1, wait_ms);
        }
    }

    if (!reaped) {
        (void)kill(-qemu_pid, SIGTERM);
        (void)kill(qemu_pid, SIGTERM);
        uint64_t term_deadline = monotonic_ms() + 1000ULL;
        while (!reaped && monotonic_ms() < term_deadline) {
            drain_serial_pipe(serial_rd, serial_fd, cfg->serial_log, serial_bytes, pipe_open);
            if (reap_qemu_nonblocking(qemu_pid, status_out)) {
                reaped = true;
                break;
            }
            struct pollfd pfd = {.fd = (*pipe_open ? serial_rd : -1), .events = POLLIN, .revents = 0};
            uint64_t now = monotonic_ms();
            int wait_ms = (now < term_deadline) ? (int)(term_deadline - now) : 0;
            if (wait_ms > 20) {
                wait_ms = 20;
            }
            (void)poll(&pfd, 1, wait_ms);
        }
    }

    if (!reaped) {
        (void)kill(-qemu_pid, SIGKILL);
        (void)kill(qemu_pid, SIGKILL);
        int st = 0;
        pid_t r;
        do {
            drain_serial_pipe(serial_rd, serial_fd, cfg->serial_log, serial_bytes, pipe_open);
            r = waitpid(qemu_pid, &st, 0);
        } while (r < 0 && errno == EINTR);
        if (r == qemu_pid && status_out) {
            *status_out = st;
        }
    }
    drain_serial_pipe(serial_rd, serial_fd, cfg->serial_log, serial_bytes, pipe_open);
}

static bool parse_args(int argc, char **argv, Config *cfg) {
    memset(cfg, 0, sizeof(*cfg));
    cfg->parent_pid = -1;
    int i = 1;
    while (i < argc) {
        const char *arg = argv[i];
        if (strcmp(arg, "--version") == 0) {
            printf("%s\n", kVersion);
            exit(0);
        } else if (strcmp(arg, "--") == 0) {
            i++;
            break;
        } else if (strcmp(arg, "--parent-pid") == 0 && i + 1 < argc) {
            cfg->parent_pid = (pid_t)strtol(argv[++i], NULL, 10);
        } else if (strcmp(arg, "--qmp-socket") == 0 && i + 1 < argc) {
            cfg->qmp_socket = argv[++i];
        } else if (strcmp(arg, "--serial-log") == 0 && i + 1 < argc) {
            cfg->serial_log = argv[++i];
        } else if (strcmp(arg, "--qemu-log") == 0 && i + 1 < argc) {
            cfg->qemu_log = argv[++i];
        } else if (strcmp(arg, "--touch-fifo") == 0 && i + 1 < argc) {
            cfg->touch_fifo = argv[++i];
        } else if (strcmp(arg, "--pid-file") == 0 && i + 1 < argc) {
            cfg->pid_file = argv[++i];
        } else if (strcmp(arg, "--disk-path") == 0 && i + 1 < argc) {
            cfg->disk_path = argv[++i];
        } else if (strcmp(arg, "--session-dir") == 0 && i + 1 < argc) {
            cfg->session_dir = argv[++i];
        } else if (strcmp(arg, "--session-uuid") == 0 && i + 1 < argc) {
            cfg->session_uuid = argv[++i];
        } else {
            fprintf(stderr, "emulator-supervisor: unknown or incomplete option: %s\n", arg);
            return false;
        }
        i++;
    }
    if (i >= argc) {
        fprintf(stderr, "emulator-supervisor: missing -- <qemu_bin> <args...>\n");
        return false;
    }
    cfg->qemu_bin = argv[i];
    cfg->qemu_argv = &argv[i];
    if (cfg->parent_pid <= 1 || !cfg->qmp_socket || !cfg->serial_log || !cfg->qemu_log ||
        !cfg->touch_fifo || !cfg->pid_file || !cfg->disk_path || !cfg->session_dir ||
        !cfg->session_uuid) {
        fprintf(stderr, "emulator-supervisor: missing required arguments\n");
        return false;
    }
    return true;
}

int main(int argc, char **argv) {
    Config cfg;
    if (!parse_args(argc, argv, &cfg)) {
        return 2;
    }

    (void)signal(SIGPIPE, SIG_IGN);

    set_cloexec(STDIN_FILENO);
    (void)set_nonblock(STDIN_FILENO, true);

    if (!parent_alive(cfg.parent_pid) || leash_pipe_eof()) {
        return 1;
    }

    int fifo_fd = move_above_stdio(open(cfg.touch_fifo, O_RDONLY | O_NONBLOCK | O_NOFOLLOW));
    if (fifo_fd < 0) {
        fprintf(stderr, "emulator-supervisor: failed to open touch fifo: errno=%d\n", errno);
        return 1;
    }
    struct stat fifo_st;
    if (fstat(fifo_fd, &fifo_st) != 0 || !S_ISFIFO(fifo_st.st_mode)) {
        close(fifo_fd);
        fprintf(stderr, "emulator-supervisor: touch-fifo path is not a FIFO\n");
        return 1;
    }
    set_cloexec(fifo_fd);
    if (!parent_alive(cfg.parent_pid) || leash_pipe_eof()) {
        close(fifo_fd);
        return 1;
    }
    if (!set_nonblock(fifo_fd, false)) {
        close(fifo_fd);
        return 1;
    }

    int serial_fd = move_above_stdio(open(cfg.serial_log, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600));
    int qemu_log_fd = move_above_stdio(open(cfg.qemu_log, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600));
    if (serial_fd < 0 || qemu_log_fd < 0) {
        if (serial_fd >= 0) close(serial_fd);
        if (qemu_log_fd >= 0) close(qemu_log_fd);
        close(fifo_fd);
        fprintf(stderr, "emulator-supervisor: failed to open log files: errno=%d\n", errno);
        return 1;
    }

    uint64_t serial_bytes = 0;
    struct stat sst;
    if (fstat(serial_fd, &sst) == 0 && sst.st_size > 0) {
        serial_bytes = (uint64_t)sst.st_size;
    }

    int serial_pipe[2] = {-1, -1};
    if (pipe(serial_pipe) != 0) {
        close(serial_fd);
        close(qemu_log_fd);
        close(fifo_fd);
        fprintf(stderr, "emulator-supervisor: pipe failed: errno=%d\n", errno);
        return 1;
    }
    serial_pipe[0] = move_above_stdio(serial_pipe[0]);
    serial_pipe[1] = move_above_stdio(serial_pipe[1]);
    set_cloexec(serial_pipe[0]);
    set_cloexec(serial_pipe[1]);
    (void)set_nonblock(serial_pipe[0], true);

    posix_spawnattr_t attr;
    posix_spawn_file_actions_t actions;
    sigset_t default_sigs;
    sigset_t empty_mask;
    sigemptyset(&default_sigs);
    sigaddset(&default_sigs, SIGTERM);
    sigaddset(&default_sigs, SIGINT);
    sigaddset(&default_sigs, SIGHUP);
    sigaddset(&default_sigs, SIGPIPE);
    sigemptyset(&empty_mask);
    posix_spawnattr_init(&attr);
    posix_spawn_file_actions_init(&actions);
    (void)posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_CLOEXEC_DEFAULT |
                                              POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
    (void)posix_spawnattr_setpgroup(&attr, 0);
    (void)posix_spawnattr_setsigdefault(&attr, &default_sigs);
    (void)posix_spawnattr_setsigmask(&attr, &empty_mask);
    (void)posix_spawn_file_actions_adddup2(&actions, fifo_fd, STDIN_FILENO);
    (void)posix_spawn_file_actions_adddup2(&actions, serial_pipe[1], STDOUT_FILENO);
    (void)posix_spawn_file_actions_adddup2(&actions, qemu_log_fd, STDERR_FILENO);

    pid_t qemu_pid = -1;
    int spawn_err = posix_spawn(&qemu_pid, cfg.qemu_bin, &actions, &attr, cfg.qemu_argv, environ);
    posix_spawn_file_actions_destroy(&actions);
    posix_spawnattr_destroy(&attr);
    close(fifo_fd);
    close(serial_pipe[1]);
    close(qemu_log_fd);

    if (spawn_err != 0 || qemu_pid <= 0) {
        close(serial_pipe[0]);
        close(serial_fd);
        fprintf(stderr, "emulator-supervisor: posix_spawn failed: errno=%d\n", spawn_err);
        return 1;
    }

    (void)signal(SIGTERM, SIG_IGN);
    (void)signal(SIGINT, SIG_IGN);
    (void)signal(SIGHUP, SIG_IGN);

    uint64_t qemu_start_usec = query_proc_start_usec(qemu_pid);
    (void)write_pid_file(&cfg, qemu_pid, qemu_start_usec);

    int kq = kqueue();
    if (kq >= 0) {
        set_cloexec(kq);
    }

    bool pipe_open = true;
    int qemu_status = 0;
    bool qemu_exited = false;
    bool shutdown_requested = false;
    bool signal_received = false;
    bool saw_parent_exit = false;

    if (kq >= 0) {
        struct kevent evs[8];
        int nev = 0;
        EV_SET(&evs[nev++], STDIN_FILENO, EVFILT_READ, EV_ADD | EV_CLEAR, 0, 0, NULL);
        EV_SET(&evs[nev++], (uintptr_t)qemu_pid, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
        EV_SET(&evs[nev++], (uintptr_t)cfg.parent_pid, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
        EV_SET(&evs[nev++], serial_pipe[0], EVFILT_READ, EV_ADD | EV_CLEAR, 0, 0, NULL);
        EV_SET(&evs[nev++], SIGTERM, EVFILT_SIGNAL, EV_ADD, 0, 0, NULL);
        EV_SET(&evs[nev++], SIGINT, EVFILT_SIGNAL, EV_ADD, 0, 0, NULL);
        EV_SET(&evs[nev++], SIGHUP, EVFILT_SIGNAL, EV_ADD, 0, 0, NULL);
        EV_SET(&evs[nev++], 1, EVFILT_TIMER, EV_ADD, 0, 1000, NULL);

        for (int idx = 0; idx < nev; idx++) {
            struct kevent single = evs[idx];
            if (kevent(kq, &single, 1, NULL, 0, NULL) < 0) {
                if (single.filter == EVFILT_PROC && single.ident == (uintptr_t)cfg.parent_pid && errno == ESRCH) {
                    shutdown_requested = true;
                    saw_parent_exit = true;
                } else if (single.filter == EVFILT_PROC && single.ident == (uintptr_t)qemu_pid && errno == ESRCH) {
                    if (reap_qemu_nonblocking(qemu_pid, &qemu_status)) {
                        qemu_exited = true;
                    }
                }
            }
        }
    }

    while (!qemu_exited && !shutdown_requested) {
        if (!parent_alive(cfg.parent_pid)) {
            shutdown_requested = true;
            saw_parent_exit = true;
            break;
        }
        if (leash_pipe_eof()) {
            shutdown_requested = true;
            break;
        }
        if (reap_qemu_nonblocking(qemu_pid, &qemu_status)) {
            qemu_exited = true;
            break;
        }

        if (kq < 0) {
            struct pollfd pfds[2] = {
                {.fd = STDIN_FILENO, .events = POLLIN | POLLHUP, .revents = 0},
                {.fd = (pipe_open ? serial_pipe[0] : -1), .events = POLLIN, .revents = 0},
            };
            (void)poll(pfds, 2, 200);
            drain_serial_pipe(serial_pipe[0], &serial_fd, cfg.serial_log, &serial_bytes, &pipe_open);
            continue;
        }

        struct kevent out[8];
        int n = kevent(kq, NULL, 0, out, 8, NULL);
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            break;
        }
        for (int idx = 0; idx < n; idx++) {
            struct kevent *ev = &out[idx];
            if (ev->filter == EVFILT_READ && ev->ident == (uintptr_t)serial_pipe[0]) {
                drain_serial_pipe(serial_pipe[0], &serial_fd, cfg.serial_log, &serial_bytes, &pipe_open);
                if (ev->flags & EV_EOF) {
                    pipe_open = false;
                }
            } else if (ev->filter == EVFILT_READ && ev->ident == (uintptr_t)STDIN_FILENO) {
                if ((ev->flags & EV_EOF) != 0 || leash_pipe_eof()) {
                    shutdown_requested = true;
                }
            } else if (ev->filter == EVFILT_PROC && ev->ident == (uintptr_t)cfg.parent_pid) {
                shutdown_requested = true;
                saw_parent_exit = true;
            } else if (ev->filter == EVFILT_PROC && ev->ident == (uintptr_t)qemu_pid) {
                if (reap_qemu_nonblocking(qemu_pid, &qemu_status)) {
                    qemu_exited = true;
                }
            } else if (ev->filter == EVFILT_SIGNAL) {
                shutdown_requested = true;
                signal_received = true;
            } else if (ev->filter == EVFILT_TIMER) {
                if (!parent_alive(cfg.parent_pid)) {
                    shutdown_requested = true;
                    saw_parent_exit = true;
                } else if (leash_pipe_eof()) {
                    shutdown_requested = true;
                }
                if (!qemu_exited && reap_qemu_nonblocking(qemu_pid, &qemu_status)) {
                    qemu_exited = true;
                }
            }
        }
        if (pipe_open) {
            drain_serial_pipe(serial_pipe[0], &serial_fd, cfg.serial_log, &serial_bytes, &pipe_open);
        }
    }

    if (shutdown_requested && !qemu_exited) {
        terminate_qemu_cleanly(&cfg, qemu_pid, serial_pipe[0], &serial_fd,
                               &serial_bytes, &pipe_open, &qemu_status);
    } else if (pipe_open) {
        drain_serial_pipe(serial_pipe[0], &serial_fd, cfg.serial_log, &serial_bytes, &pipe_open);
    }

    if (kq >= 0) close(kq);
    if (serial_pipe[0] >= 0) close(serial_pipe[0]);
    if (serial_fd >= 0) close(serial_fd);

    remove_owned_pid_file(&cfg);
    if (!signal_received && (saw_parent_exit || !parent_alive(cfg.parent_pid))) {
        cleanup_session_dir_if_orphan(&cfg);
    }

    if (shutdown_requested && !qemu_exited) {
        return 0;
    }
    if (WIFEXITED(qemu_status)) {
        return WEXITSTATUS(qemu_status);
    }
    if (WIFSIGNALED(qemu_status)) {
        return 128 + WTERMSIG(qemu_status);
    }
    return 0;
}
