use super::*;

impl CGenerator {
    pub(super) fn emit_time_runtime(&mut self) {
        let code = r#"
#include <time.h>

static inline int64_t nowMs(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (int64_t)ts.tv_sec * INT64_C(1000) + (int64_t)(ts.tv_nsec / 1000000L);
}

static inline int64_t nowSec(void) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    return (int64_t)ts.tv_sec;
}

static inline int64_t monotonicMs(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * INT64_C(1000) + (int64_t)(ts.tv_nsec / 1000000L);
}

static inline void sleepMs(int64_t ms) {
    if (ms <= 0) return;
    struct timespec req;
    req.tv_sec = (time_t)(ms / 1000);
    req.tv_nsec = (long)((ms % 1000) * 1000000L);
    nanosleep(&req, NULL);
}

static inline void nami_epoch_ms_split(int64_t epoch_ms, time_t* out_sec, int* out_ms) {
    int64_t sec = epoch_ms / 1000;
    int64_t rem = epoch_ms % 1000;
    if (rem < 0) {
        rem += 1000;
        sec -= 1;
    }
    *out_sec = (time_t)sec;
    *out_ms = (int)rem;
}

static inline nami_str_t formatISO(int64_t epoch_ms) {
    time_t sec = 0;
    int ms = 0;
    nami_epoch_ms_split(epoch_ms, &sec, &ms);
    struct tm tm_utc;
    if (!gmtime_r(&sec, &tm_utc)) return nami_str_lit("");
    char tmp[32];
    int n = snprintf(
        tmp,
        sizeof(tmp),
        "%04d-%02d-%02dT%02d:%02d:%02d.%03dZ",
        tm_utc.tm_year + 1900,
        tm_utc.tm_mon + 1,
        tm_utc.tm_mday,
        tm_utc.tm_hour,
        tm_utc.tm_min,
        tm_utc.tm_sec,
        ms
    );
    if (n < 0) return nami_str_lit("");
    char* buf = NULL;
    nami_str_t res = nami_str_alloc((size_t)n + 1, &buf);
    if (buf) memcpy(buf, tmp, (size_t)n + 1);
    return res;
}

static inline nami_str_t formatTime(int64_t epoch_ms, nami_str_t fmt) {
    if (fmt.ptr[0] == '\0') return nami_str_lit("");
    time_t sec = 0;
    int ms = 0;
    (void)ms;
    nami_epoch_ms_split(epoch_ms, &sec, &ms);
    struct tm tm_utc;
    if (!gmtime_r(&sec, &tm_utc)) return nami_str_lit("");
    size_t cap = 128;
    while (cap <= 65536) {
        char* tmp = (char*)malloc(cap);
        if (!tmp) return nami_str_lit("");
        size_t n = strftime(tmp, cap, fmt.ptr, &tm_utc);
        if (n > 0) {
            char* buf = NULL;
            nami_str_t res = nami_str_alloc(n + 1, &buf);
            if (buf) memcpy(buf, tmp, n + 1);
            free(tmp);
            return res;
        }
        free(tmp);
        cap *= 2;
    }
    return nami_str_lit("");
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }
}
