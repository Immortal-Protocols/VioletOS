// One packet in flight. Only the consumer touches the queue or presentation
// target while a job is outstanding. ar_record owns the mapped Vulkan memory
// again only after draining. The game can prepare its next CPU scene meanwhile.
#include <pthread.h>
static int submit_cached(void);
static int present_cached(unsigned);
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t changed = PTHREAD_COND_INITIALIZER;
static pthread_t worker;
static int started, outstanding, closing, error, ready, first_after_focus=1;
static unsigned origin;
static void *consume(void *unused) {
    (void)unused;
    pthread_mutex_lock(&lock);
    for (;;) {
        while (!outstanding && !closing)
            pthread_cond_wait(&changed, &lock);
        if (closing) break;
        unsigned y = origin;
        pthread_mutex_unlock(&lock);
        int result = submit_cached();
        if (!result) result = present_cached(y);
        pthread_mutex_lock(&lock);
        error = result;
        outstanding = 0;
        pthread_cond_signal(&changed);
    }
    pthread_mutex_unlock(&lock);
    return NULL;
}
static int drain(void) {
    pthread_mutex_lock(&lock);
    while (outstanding) pthread_cond_wait(&changed, &lock);
    int result = error;
    pthread_mutex_unlock(&lock);
    return result;
}
static int start_worker(void) {
    if (started) return 0;
    error = closing = outstanding = ready = 0;
    first_after_focus = 1;
    if (pthread_create(&worker,NULL,consume,NULL)) return -1;
    started = 1;
    return 0;
}
static void stop_worker(void) {
    if (!started) return;
    if (drain()) fprintf(stderr, "GPU submission failed before release\n");
    pthread_mutex_lock(&lock);
    closing = 1;
    pthread_cond_signal(&changed);
    pthread_mutex_unlock(&lock);
    pthread_join(worker,NULL);
    started = 0;
}
static int schedule(unsigned y) {
    if (!started) return -1;
    if (!ready) return drain() ? -1 : present_cached(y);
    pthread_mutex_lock(&lock);
    origin = y;
    outstanding = 1;
    ready = 0;
    pthread_cond_signal(&changed);
    pthread_mutex_unlock(&lock);
    if (!first_after_focus) return 0;
    first_after_focus = 0;
    return drain();
}
