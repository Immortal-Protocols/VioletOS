/* Runs a .dex on ART as an ordinary VioletOS app (spikes/android-art).
 *
 * Starts class Main of the bundle's classes.dex. ART's libraries are files of
 * the same sealed bundle: the Open Runtime maps their code read-execute, and
 * code from nowhere an app can write. The VM's JIT is off, so it never asks
 * for executable memory of its own. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <pwd.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>
#include "jni.h"

#ifndef MAP_FIXED_NOREPLACE
#define MAP_FIXED_NOREPLACE 0x100000
#endif
#define HOME "/apps/dexhello"
#define JARS HOME "/art/"

/* ART keeps object references in 32 bits, so its heap must lie below 4 GiB. It
 * asks with an address hint; the Open Runtime takes hints only above 4 GiB,
 * but does place a mapping at a fixed free address. This definition, in the
 * program, is the one libartbase.so's calls bind to. */
__attribute__((visibility("default")))
void *mmap(void *at, size_t len, int prot, int flags, int fd, off_t off) {
    uintptr_t a = (uintptr_t)at;
    if (a && a + len <= (1ull << 32) && !(flags & MAP_FIXED))
        flags |= MAP_FIXED_NOREPLACE;
    return (void *)syscall(SYS_mmap, at, len, prot, flags, fd, off);
}

/* java.lang.System will not initialize without a user, and VioletOS has no
 * /etc/passwd: every app is its own owner. */
__attribute__((visibility("default")))
int getpwuid_r(uid_t uid, struct passwd *pw, char *buf, size_t len, struct passwd **found) {
    static char name[] = "app", home[] = "/tmp", none[] = "";
    (void)buf, (void)len;
    *pw = (struct passwd){.pw_name = name, .pw_passwd = none, .pw_uid = uid, .pw_gid = getgid(), .pw_gecos = none, .pw_dir = home, .pw_shell = none};
    *found = pw;
    return 0;
}

static long ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static int fail(const char *what, const char *why) {
    printf("dex: %s failed: %s\n", what, why ? why : "?");
    return 1;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    setenv("ANDROID_ROOT", HOME "/art", 1);
    setenv("ANDROID_DATA", "/tmp", 1);
    /* This ART dereferences a null name unless its cache directory exists. */
    setenv("XDG_CACHE_HOME", "/tmp/cache", 1);
    mkdir("/tmp/cache", 0700);
    mkdir("/tmp/cache/art", 0700);
    mkdir("/tmp/cache/art/arm64", 0700);
    setenv("ICU_DATA", HOME "/art/icu", 1);
    long start = ms();
    void *art = dlopen("libart.so", RTLD_NOW | RTLD_GLOBAL);
    if (!art) return fail("dlopen libart.so", dlerror());
    printf("dex: libart.so loaded in %ld ms\n", ms() - start);
    jint (*create)(JavaVM **, JNIEnv **, void *) = (jint (*)(JavaVM **, JNIEnv **, void *))dlsym(art, "JNI_CreateJavaVM");
    if (!create) return fail("dlsym JNI_CreateJavaVM", dlerror());

    JavaVMOption options[] = {
        {"-Xbootclasspath:" JARS "core-oj-hostdex.jar:" JARS "core-libart-hostdex.jar", 0},
        {"-cp", 0}, {HOME "/classes.dex", 0},
        {"-Xusejit:false", 0},          /* no executable memory at run time */
        {"-Xnoimage-dex2oat", 0},       /* no compiler process: interpret */
        {"-Xms4m", 0},
        {"-Xmx48m", 0},
        {"-Ximage:" HOME "/boot/boot.art", 0}, /* libraries compiled ahead of time, if the bundle has them */
    };
    JavaVMInitArgs args = {JNI_VERSION_1_6, sizeof options / sizeof *options - !!access(HOME "/boot", F_OK), options, JNI_FALSE};
    JavaVM *vm;
    JNIEnv *env;
    start = ms();
    if (create(&vm, &env, &args) != JNI_OK) return fail("JNI_CreateJavaVM", "see above");
    printf("dex: ART started in %ld ms\n", ms() - start);

    /* FindClass from a thread with no Java frame uses the system class loader. */
    jclass main_class = (*env)->FindClass(env, "Main");
    jmethodID run = main_class ? (*env)->GetStaticMethodID(env, main_class, "main", "([Ljava/lang/String;)V") : NULL;
    if (run) {
        jobjectArray none = (*env)->NewObjectArray(env, 0, (*env)->FindClass(env, "java/lang/String"), NULL);
        (*env)->CallStaticVoidMethod(env, main_class, run, none);
    }
    int failed = (*env)->ExceptionCheck(env);
    if (failed) (*env)->ExceptionDescribe(env);
    printf("dex: %s after %ld ms\n", failed || !run ? "failed" : "done", ms() - start);
    fflush(NULL);
    _exit(failed || !run); /* no DestroyJavaVM: nothing of the app outlives it */
}
