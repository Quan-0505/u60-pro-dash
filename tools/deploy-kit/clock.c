#define _POSIX_C_SOURCE 200809L
#include <time.h>

/* Linked only into the screenshot harness. Gesture deadlines use monotonic time. */
time_t __wrap_time(time_t *out) {
    const time_t fixed = 1704067200;
    if (out) *out = fixed;
    return fixed;
}

int __real_clock_gettime(clockid_t, struct timespec *);
int __wrap_clock_gettime(clockid_t id, struct timespec *ts) {
    if (id != CLOCK_REALTIME) return __real_clock_gettime(id, ts);
    ts->tv_sec = __wrap_time(NULL);
    ts->tv_nsec = 0;
    return 0;
}
