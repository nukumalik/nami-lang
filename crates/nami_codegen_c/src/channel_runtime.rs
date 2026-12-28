//! Portable C11 cross-platform `nami_channel_t` runtime (bounded/unbounded ring buffer)
//! and atomic frozen-region header helpers for `v1.3.0` multi-core concurrency (RFC 0003).

#[allow(dead_code)]
pub const CHANNEL_RUNTIME_C: &str = r#"
/* ===== nami_channel_t — Portable C11 MPMC channel (POSIX pthread / Win32 SRWLOCK) ===== */
#ifndef NAMI_CHANNEL_H
#define NAMI_CHANNEL_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
  #ifndef WIN32_LEAN_AND_MEAN
    #define WIN32_LEAN_AND_MEAN
  #endif
  #include <windows.h>
  typedef SRWLOCK nami_chan_lock_t;
  typedef CONDITION_VARIABLE nami_chan_cond_t;
  #define NAMI_CHAN_LOCK_INIT(l) InitializeSRWLock(&(l))
  #define NAMI_CHAN_LOCK_DESTROY(l) ((void)0)
  #define NAMI_CHAN_LOCK(l) AcquireSRWLockExclusive(&(l))
  #define NAMI_CHAN_UNLOCK(l) ReleaseSRWLockExclusive(&(l))
  #define NAMI_CHAN_COND_INIT(c) InitializeConditionVariable(&(c))
  #define NAMI_CHAN_COND_DESTROY(c) ((void)0)
  #define NAMI_CHAN_WAIT(c, l) SleepConditionVariableSRW(&(c), &(l), INFINITE, 0)
  #define NAMI_CHAN_SIGNAL(c) WakeConditionVariable(&(c))
  #define NAMI_CHAN_BROADCAST(c) WakeAllConditionVariable(&(c))
  typedef struct { volatile LONG64 rc; } nami_frozen_hdr_t;
  static inline void nami_frozen_init(nami_frozen_hdr_t* h) { h->rc = 1; }
  static inline void nami_frozen_retain(nami_frozen_hdr_t* h) { InterlockedIncrement64(&h->rc); }
  static inline bool nami_frozen_release(nami_frozen_hdr_t* h) { return InterlockedDecrement64(&h->rc) == 0; }
#else
  #include <pthread.h>
  #include <stdatomic.h>
  typedef pthread_mutex_t nami_chan_lock_t;
  typedef pthread_cond_t nami_chan_cond_t;
  #define NAMI_CHAN_LOCK_INIT(l) pthread_mutex_init(&(l), NULL)
  #define NAMI_CHAN_LOCK_DESTROY(l) pthread_mutex_destroy(&(l))
  #define NAMI_CHAN_LOCK(l) pthread_mutex_lock(&(l))
  #define NAMI_CHAN_UNLOCK(l) pthread_mutex_unlock(&(l))
  #define NAMI_CHAN_COND_INIT(c) pthread_cond_init(&(c), NULL)
  #define NAMI_CHAN_COND_DESTROY(c) pthread_cond_destroy(&(c))
  #define NAMI_CHAN_WAIT(c, l) pthread_cond_wait(&(c), &(l))
  #define NAMI_CHAN_SIGNAL(c) pthread_cond_signal(&(c))
  #define NAMI_CHAN_BROADCAST(c) pthread_cond_broadcast(&(c))
  typedef struct { _Atomic int64_t rc; } nami_frozen_hdr_t;
  static inline void nami_frozen_init(nami_frozen_hdr_t* h) { atomic_init(&h->rc, 1); }
  static inline void nami_frozen_retain(nami_frozen_hdr_t* h) { atomic_fetch_add_explicit(&h->rc, 1, memory_order_relaxed); }
  static inline bool nami_frozen_release(nami_frozen_hdr_t* h) { return atomic_fetch_sub_explicit(&h->rc, 1, memory_order_acq_rel) == 1; }
#endif

typedef struct nami_channel {
    void** buf;
    size_t cap;       /* allocated slots */
    size_t max_cap;   /* 0 = unbounded */
    size_t head;
    size_t tail;
    size_t count;
    bool closed;
    nami_chan_lock_t lock;
    nami_chan_cond_t not_empty;
    nami_chan_cond_t not_full;
} nami_channel_t;

static inline nami_channel_t* nami_channel_new(size_t bounded_cap) {
    nami_channel_t* ch = (nami_channel_t*)calloc(1, sizeof(nami_channel_t));
    if (!ch) return NULL;
    size_t init_cap = bounded_cap > 0 ? bounded_cap : 16;
    ch->buf = (void**)malloc(init_cap * sizeof(void*));
    if (!ch->buf) { free(ch); return NULL; }
    ch->cap = init_cap;
    ch->max_cap = bounded_cap;
    NAMI_CHAN_LOCK_INIT(ch->lock);
    NAMI_CHAN_COND_INIT(ch->not_empty);
    NAMI_CHAN_COND_INIT(ch->not_full);
    return ch;
}

static inline bool nami_channel_send(nami_channel_t* ch, void* item) {
    if (!ch) return false;
    NAMI_CHAN_LOCK(ch->lock);
    while (!ch->closed && ch->max_cap > 0 && ch->count == ch->max_cap) {
        NAMI_CHAN_WAIT(ch->not_full, ch->lock);
    }
    if (ch->closed) {
        NAMI_CHAN_UNLOCK(ch->lock);
        return false;
    }
    if (ch->max_cap == 0 && ch->count == ch->cap) {
        size_t new_cap = ch->cap * 2;
        void** nbuf = (void**)malloc(new_cap * sizeof(void*));
        if (!nbuf) {
            NAMI_CHAN_UNLOCK(ch->lock);
            return false;
        }
        for (size_t i = 0; i < ch->count; i++) {
            nbuf[i] = ch->buf[(ch->head + i) % ch->cap];
        }
        free(ch->buf);
        ch->buf = nbuf;
        ch->cap = new_cap;
        ch->head = 0;
        ch->tail = ch->count;
    }
    ch->buf[ch->tail] = item;
    ch->tail = (ch->tail + 1) % ch->cap;
    ch->count++;
    NAMI_CHAN_SIGNAL(ch->not_empty);
    NAMI_CHAN_UNLOCK(ch->lock);
    return true;
}

static inline bool nami_channel_recv(nami_channel_t* ch, void** out_item) {
    if (!ch) return false;
    NAMI_CHAN_LOCK(ch->lock);
    while (ch->count == 0 && !ch->closed) {
        NAMI_CHAN_WAIT(ch->not_empty, ch->lock);
    }
    if (ch->count == 0 && ch->closed) {
        NAMI_CHAN_UNLOCK(ch->lock);
        return false;
    }
    void* val = ch->buf[ch->head];
    ch->head = (ch->head + 1) % ch->cap;
    ch->count--;
    if (ch->max_cap > 0) NAMI_CHAN_SIGNAL(ch->not_full);
    NAMI_CHAN_UNLOCK(ch->lock);
    if (out_item) *out_item = val;
    return true;
}

static inline bool nami_channel_try_recv(nami_channel_t* ch, void** out_item) {
    if (!ch) return false;
    NAMI_CHAN_LOCK(ch->lock);
    if (ch->count == 0) {
        NAMI_CHAN_UNLOCK(ch->lock);
        return false;
    }
    void* val = ch->buf[ch->head];
    ch->head = (ch->head + 1) % ch->cap;
    ch->count--;
    if (ch->max_cap > 0) NAMI_CHAN_SIGNAL(ch->not_full);
    NAMI_CHAN_UNLOCK(ch->lock);
    if (out_item) *out_item = val;
    return true;
}

static inline void nami_channel_close(nami_channel_t* ch) {
    if (!ch) return;
    NAMI_CHAN_LOCK(ch->lock);
    ch->closed = true;
    NAMI_CHAN_BROADCAST(ch->not_empty);
    NAMI_CHAN_BROADCAST(ch->not_full);
    NAMI_CHAN_UNLOCK(ch->lock);
}

static inline void nami_channel_free(nami_channel_t* ch) {
    if (!ch) return;
    NAMI_CHAN_COND_DESTROY(ch->not_full);
    NAMI_CHAN_COND_DESTROY(ch->not_empty);
    NAMI_CHAN_LOCK_DESTROY(ch->lock);
    free(ch->buf);
    free(ch);
}

#endif /* NAMI_CHANNEL_H */
"#;

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn channel_runtime_multithread_bounded_and_unbounded() {
        let test_src = format!(
            r#"
#include <stdio.h>
#include <stdint.h>
{CHANNEL_RUNTIME_C}

typedef struct {{
    nami_channel_t* ch;
    int64_t count;
}} prod_arg_t;

static void* producer(void* arg) {{
    prod_arg_t* pa = (prod_arg_t*)arg;
    for (int64_t i = 1; i <= pa->count; i++) {{
        if (!nami_channel_send(pa->ch, (void*)(uintptr_t)i)) return (void*)1;
    }}
    return NULL;
}}

int main(void) {{
    nami_channel_t* bch = nami_channel_new(8);
    if (!bch) return 2;
    void* dummy = NULL;
    if (nami_channel_try_recv(bch, &dummy)) return 3;

    pthread_t t1, t2;
    prod_arg_t a = {{ .ch = bch, .count = 500 }};
    pthread_create(&t1, NULL, producer, &a);
    pthread_create(&t2, NULL, producer, &a);

    int64_t sum = 0;
    for (int i = 0; i < 1000; i++) {{
        void* item = NULL;
        if (!nami_channel_recv(bch, &item)) return 4;
        sum += (int64_t)(uintptr_t)item;
    }}
    pthread_join(t1, NULL);
    pthread_join(t2, NULL);
    nami_channel_close(bch);
    if (nami_channel_send(bch, (void*)1)) return 5;
    nami_channel_free(bch);

    /* Expected: 2 * (500 * 501 / 2) = 250500 */
    if (sum != 250500) {{
        fprintf(stderr, "sum=%lld\n", (long long)sum);
        return 6;
    }}

    /* Atomic frozen header sanity */
    nami_frozen_hdr_t fh;
    nami_frozen_init(&fh);
    nami_frozen_retain(&fh);
    if (nami_frozen_release(&fh)) return 7;
    if (!nami_frozen_release(&fh)) return 8;

    /* Unbounded grow path */
    nami_channel_t* uch = nami_channel_new(0);
    for (int64_t i = 1; i <= 100; i++) {{
        if (!nami_channel_send(uch, (void*)(uintptr_t)i)) return 9;
    }}
    nami_channel_close(uch);
    int64_t usum = 0;
    void* item = NULL;
    while (nami_channel_recv(uch, &item)) {{
        usum += (int64_t)(uintptr_t)item;
    }}
    nami_channel_free(uch);
    if (usum != 5050) return 10;

    printf("OK\n");
    return 0;
}}
"#
        );

        let pid = std::process::id();
        let c_path = std::env::temp_dir().join(format!("nami_chan_test_{pid}.c"));
        let bin_path = std::env::temp_dir().join(format!("nami_chan_test_{pid}"));
        std::fs::write(&c_path, test_src).unwrap();
        let st = Command::new("cc")
            .args(["-O2", "-std=c11", "-pthread"])
            .arg(&c_path)
            .args(["-o"])
            .arg(&bin_path)
            .status()
            .unwrap();
        assert!(st.success(), "cc failed for channel_runtime test");
        let out = Command::new(&bin_path).output().unwrap();
        let _ = std::fs::remove_file(&c_path);
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            out.status.success(),
            "channel test failed: status={} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "OK");
    }
}
