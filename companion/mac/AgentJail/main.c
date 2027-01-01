// violet-jail: start a Mac build or coding agent so it is not Violet Agent.app's
// responsibility. macOS TCC answers a process's requests for the microphone,
// camera, screen recording, Accessibility, Automation and protected folders by
// asking about its "responsible" process, which is normally the app that started
// it. A child spawned with responsibility disclaimed is responsible for itself,
// so the grants the person gave Violet Agent do not reach code an agent wrote.
//
//   violet-jail -- /absolute/program [args...]
//
// Usually the program is /usr/bin/sandbox-exec with a profile from
// AgentJail.swift. The helper forwards termination signals, exits with the
// child's status (128+signal when it was killed), and kills the child if
// the app that started it goes away. It leads its own process group. It refuses to run, rather than run
// unconfined, when this macOS cannot disclaim responsibility.
#include <dlfcn.h>
#include <errno.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

typedef int (*disclaim_fn)(posix_spawnattr_t *, int);

static volatile pid_t child = 0;

static void forward(int sig) {
    if (child > 0) {
        (void)kill(child, sig);
    }
}

static int status_of(int st) {
    if (WIFEXITED(st)) return WEXITSTATUS(st);
    if (WIFSIGNALED(st)) return 128 + WTERMSIG(st);
    return 1;
}

int main(int argc, char **argv) {
    int i = 1;
    if (i < argc && strcmp(argv[i], "--version") == 0) {
        puts("violet-jail 1");
        return 0;
    }
    if (i < argc && strcmp(argv[i], "--") == 0) i++;
    if (i >= argc || argv[i][0] != '/') {
        fprintf(stderr, "violet-jail: usage: violet-jail -- /absolute/program [args...]\n");
        return 64;
    }
    pid_t parent = getppid();
    if (parent <= 1) {
        fprintf(stderr, "violet-jail: the app that started this job has gone\n");
        return 125;
    }
    // Lead a process group of our own, so the app can stop the job and everything it started with one
    // killpg(SIGKILL), even if this helper is the one killed (AgentJail.forceStop).
    (void)setpgid(0, 0);
    disclaim_fn disclaim = (disclaim_fn)dlsym(RTLD_DEFAULT, "responsibility_spawnattrs_setdisclaim");
    if (disclaim == NULL) {
        fprintf(stderr, "violet-jail: this macOS cannot disclaim responsibility; not starting the job\n");
        return 126;
    }
    posix_spawnattr_t attr;
    if (posix_spawnattr_init(&attr) != 0) return 126;
    sigset_t none, all;
    sigemptyset(&none);
    sigfillset(&all);
    posix_spawnattr_setsigmask(&attr, &none);
    posix_spawnattr_setsigdefault(&attr, &all);
    posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETSIGMASK | POSIX_SPAWN_SETSIGDEF);
    if (disclaim(&attr, 1) != 0) {
        fprintf(stderr, "violet-jail: could not disclaim responsibility; not starting the job\n");
        return 126;
    }

    struct sigaction sa;
    memset(&sa, 0, sizeof sa);
    sa.sa_handler = forward;
    sigemptyset(&sa.sa_mask);
    const int forwarded[] = {SIGTERM, SIGINT, SIGHUP, SIGQUIT, SIGUSR1, SIGUSR2};
    for (size_t k = 0; k < sizeof forwarded / sizeof forwarded[0]; k++) {
        (void)sigaction(forwarded[k], &sa, NULL);
    }

    pid_t pid;
    int rc = posix_spawn(&pid, argv[i], NULL, &attr, &argv[i], environ);
    posix_spawnattr_destroy(&attr);
    if (rc != 0) {
        fprintf(stderr, "violet-jail: cannot start %s: %s\n", argv[i], strerror(rc));
        return 127;
    }
    child = pid;

    // Watch the app as well as the job: if the app dies, so does the job.
    int kq = kqueue();
    if (kq >= 0) {
        struct kevent ev;
        EV_SET(&ev, (uintptr_t)parent, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
        if (kevent(kq, &ev, 1, NULL, 0, NULL) != 0 || getppid() != parent) {
            (void)kill(pid, SIGKILL);
        }
        EV_SET(&ev, (uintptr_t)pid, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
        (void)kevent(kq, &ev, 1, NULL, 0, NULL);
        for (;;) {
            struct kevent out;
            int n = kevent(kq, NULL, 0, &out, 1, NULL);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) break;
            if ((pid_t)out.ident == parent) {
                (void)kill(pid, SIGKILL);
            }
            break;
        }
    }
    int st = 0;
    while (waitpid(pid, &st, 0) < 0) {
        if (errno != EINTR) return 1;
    }
    return status_of(st);
}
