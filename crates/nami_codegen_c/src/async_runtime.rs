pub const ASYNC_RUNTIME_C: &str = r#"
#ifndef _WIN32
  #ifndef _POSIX_C_SOURCE
    #define _POSIX_C_SOURCE 200809L
  #endif
  #include <pthread.h>
  #include <time.h>
#else
  #ifndef WIN32_LEAN_AND_MEAN
    #define WIN32_LEAN_AND_MEAN
  #endif
  #include <windows.h>
  #include <process.h>
#endif

typedef struct nami_async_job {
    int kind; /* 1 = sleep, 2 = readFile */
    int64_t ms;
    char* path_copy;
    char* file_data;
    size_t file_len;
    char* err_msg;
    int done;
    int freed;
    struct nami_async_job* next;
    struct nami_async_job* all_prev;
    struct nami_async_job* all_next;
} nami_async_job_t;

static nami_async_job_t* nami_async_all_jobs = NULL;
static nami_async_job_t* nami_async_freelist = NULL;
static int nami_async_freelist_count = 0;
#define NAMI_ASYNC_FREELIST_CAP 64

static inline void nami_async_free_job(nami_async_job_t* job) {
    if (!job || job->freed) return;
    job->freed = 1;
    free(job->path_copy);
    job->path_copy = NULL;
    free(job->file_data);
    job->file_data = NULL;
    free(job->err_msg);
    job->err_msg = NULL;
}

static inline void nami_async_unlink_job(nami_async_job_t* job) {
    if (job->all_prev) job->all_prev->all_next = job->all_next;
    else if (nami_async_all_jobs == job) nami_async_all_jobs = job->all_next;
    if (job->all_next) job->all_next->all_prev = job->all_prev;
    job->all_prev = NULL;
    job->all_next = NULL;
}

/* ===== Single-Threaded Cooperative FIFO Microtask Queue (non-atomic ARC safe) ===== */
typedef void (*nami_coro_poll_fn)(void* frame);
typedef struct {
    nami_coro_poll_fn poll;
    void* frame;
} nami_microtask_t;

static nami_microtask_t* nami_mt_buf = NULL;
static size_t nami_mt_cap = 0;
static size_t nami_mt_head = 0;
static size_t nami_mt_tail = 0;
static size_t nami_mt_len = 0;

static inline void nami_microtask_push(nami_coro_poll_fn poll, void* frame) {
    if (nami_mt_len >= nami_mt_cap) {
        size_t ncap = (nami_mt_cap == 0) ? 64u : (nami_mt_cap * 2u);
        nami_microtask_t* nbuf = (nami_microtask_t*)malloc(ncap * sizeof(nami_microtask_t));
        if (!nbuf) {
            if (poll) poll(frame);
            return;
        }
        for (size_t i = 0; i < nami_mt_len; i++) {
            nbuf[i] = nami_mt_buf[(nami_mt_head + i) % nami_mt_cap];
        }
        free(nami_mt_buf);
        nami_mt_buf = nbuf;
        nami_mt_cap = ncap;
        nami_mt_head = 0;
        nami_mt_tail = nami_mt_len;
    }
    nami_mt_buf[nami_mt_tail] = (nami_microtask_t){ .poll = poll, .frame = frame };
    nami_mt_tail = (nami_mt_tail + 1u) % nami_mt_cap;
    nami_mt_len++;
}

static inline int nami_microtask_run_one(void) {
    if (nami_mt_len == 0) return 0;
    nami_microtask_t t = nami_mt_buf[nami_mt_head];
    nami_mt_head = (nami_mt_head + 1u) % nami_mt_cap;
    nami_mt_len--;
    if (t.poll) t.poll(t.frame);
    return 1;
}

static inline void nami_microtask_drain(void) {
    while (nami_mt_len > 0) {
        nami_microtask_run_one();
    }
}

static inline void nami_microtask_free_queue(void) {
    free(nami_mt_buf);
    nami_mt_buf = NULL;
    nami_mt_cap = 0;
    nami_mt_head = 0;
    nami_mt_tail = 0;
    nami_mt_len = 0;
}

static void nami_microtask_noop_poll(void* frame) {
    (void)frame;
}

#ifndef _WIN32
#define NAMI_ASYNC_WORKERS 4
static pthread_mutex_t nami_async_mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t nami_async_cv = PTHREAD_COND_INITIALIZER;
static pthread_cond_t nami_async_done_cv = PTHREAD_COND_INITIALIZER;
static pthread_t nami_async_threads[NAMI_ASYNC_WORKERS];
static nami_async_job_t* nami_async_head = NULL;
static nami_async_job_t* nami_async_tail = NULL;
static int nami_async_started = 0;
static int nami_async_stopping = 0;

static void nami_async_exec_job(nami_async_job_t* job) {
    if (job->kind == 1) {
        if (job->ms > 0) {
            struct timespec ts;
            ts.tv_sec = (time_t)(job->ms / 1000);
            ts.tv_nsec = (long)((job->ms % 1000) * 1000000L);
            nanosleep(&ts, NULL);
        }
    } else if (job->kind == 2) {
        FILE* fp = job->path_copy ? fopen(job->path_copy, "rb") : NULL;
        if (!fp) {
            const char* msg = "failed to open file";
            size_t mlen = strlen(msg);
            job->err_msg = (char*)malloc(mlen + 1);
            if (job->err_msg) memcpy(job->err_msg, msg, mlen + 1);
        } else {
            fseek(fp, 0, SEEK_END);
            long sz = ftell(fp);
            fseek(fp, 0, SEEK_SET);
            if (sz < 0) sz = 0;
            char* buf = (char*)malloc((size_t)sz + 1);
            if (!buf) {
                fclose(fp);
                const char* msg = "out of memory";
                size_t mlen = strlen(msg);
                job->err_msg = (char*)malloc(mlen + 1);
                if (job->err_msg) memcpy(job->err_msg, msg, mlen + 1);
            } else {
                size_t nr = (sz > 0) ? fread(buf, 1, (size_t)sz, fp) : 0;
                fclose(fp);
                buf[nr] = '\0';
                job->file_data = buf;
                job->file_len = nr;
            }
        }
    }
}

static void* nami_async_worker(void* arg) {
    (void)arg;
    for (;;) {
        pthread_mutex_lock(&nami_async_mu);
        while (!nami_async_head && !nami_async_stopping) {
            pthread_cond_wait(&nami_async_cv, &nami_async_mu);
        }
        if (nami_async_stopping && !nami_async_head) {
            pthread_mutex_unlock(&nami_async_mu);
            break;
        }
        nami_async_job_t* job = nami_async_head;
        nami_async_head = job->next;
        if (!nami_async_head) nami_async_tail = NULL;
        pthread_mutex_unlock(&nami_async_mu);

        nami_async_exec_job(job);

        pthread_mutex_lock(&nami_async_mu);
        job->done = 1;
        pthread_cond_broadcast(&nami_async_done_cv);
        pthread_mutex_unlock(&nami_async_mu);
    }
    return NULL;
}

static inline void nami_async_ensure_started(void) {
    pthread_mutex_lock(&nami_async_mu);
    if (!nami_async_started) {
        nami_async_started = 1;
        nami_async_stopping = 0;
        for (int i = 0; i < NAMI_ASYNC_WORKERS; i++) {
            pthread_create(&nami_async_threads[i], NULL, nami_async_worker, NULL);
        }
    }
    pthread_mutex_unlock(&nami_async_mu);
}

static inline nami_async_job_t* nami_async_alloc_job(void) {
    pthread_mutex_lock(&nami_async_mu);
    nami_async_job_t* job = nami_async_freelist;
    if (job) {
        nami_async_freelist = job->all_next;
        nami_async_freelist_count--;
        pthread_mutex_unlock(&nami_async_mu);
        memset(job, 0, sizeof(*job));
        return job;
    }
    pthread_mutex_unlock(&nami_async_mu);
    return (nami_async_job_t*)calloc(1, sizeof(nami_async_job_t));
}

static inline void nami_async_reclaim_job(nami_async_job_t* job) {
    if (!job) return;
    nami_async_free_job(job);
    pthread_mutex_lock(&nami_async_mu);
    nami_async_unlink_job(job);
    if (nami_async_freelist_count < NAMI_ASYNC_FREELIST_CAP) {
        job->all_next = nami_async_freelist;
        nami_async_freelist = job;
        nami_async_freelist_count++;
        pthread_mutex_unlock(&nami_async_mu);
        return;
    }
    pthread_mutex_unlock(&nami_async_mu);
    free(job);
}

static inline void nami_async_submit(nami_async_job_t* job) {
    nami_async_ensure_started();
    pthread_mutex_lock(&nami_async_mu);
    job->all_prev = NULL;
    job->all_next = nami_async_all_jobs;
    if (nami_async_all_jobs) nami_async_all_jobs->all_prev = job;
    nami_async_all_jobs = job;
    job->next = NULL;
    if (nami_async_tail) nami_async_tail->next = job;
    else nami_async_head = job;
    nami_async_tail = job;
    pthread_cond_signal(&nami_async_cv);
    pthread_mutex_unlock(&nami_async_mu);
}

static inline void nami_async_wait_job(nami_async_job_t* job) {
    if (!job) return;
    nami_microtask_drain();
    pthread_mutex_lock(&nami_async_mu);
    while (!job->done) {
        pthread_cond_wait(&nami_async_done_cv, &nami_async_mu);
    }
    pthread_mutex_unlock(&nami_async_mu);
}

static inline void nami_async_shutdown(void) {
    nami_microtask_drain();
    nami_microtask_free_queue();
    pthread_mutex_lock(&nami_async_mu);
    if (nami_async_started) {
        nami_async_stopping = 1;
        pthread_cond_broadcast(&nami_async_cv);
        pthread_mutex_unlock(&nami_async_mu);
        for (int i = 0; i < NAMI_ASYNC_WORKERS; i++) {
            pthread_join(nami_async_threads[i], NULL);
        }
        nami_async_started = 0;
    } else {
        pthread_mutex_unlock(&nami_async_mu);
    }
    /* Free any remaining unawaited jobs and freelist. */
    nami_async_job_t* cur = nami_async_all_jobs;
    nami_async_all_jobs = NULL;
    while (cur) {
        nami_async_job_t* next = cur->all_next;
        nami_async_free_job(cur);
        free(cur);
        cur = next;
    }
    cur = nami_async_freelist;
    nami_async_freelist = NULL;
    nami_async_freelist_count = 0;
    while (cur) {
        nami_async_job_t* next = cur->all_next;
        free(cur);
        cur = next;
    }
}
#else
#define NAMI_ASYNC_WORKERS 4
static CRITICAL_SECTION nami_async_mu;
static CONDITION_VARIABLE nami_async_cv;
static CONDITION_VARIABLE nami_async_done_cv;
static HANDLE nami_async_threads[NAMI_ASYNC_WORKERS];
static nami_async_job_t* nami_async_head = NULL;
static nami_async_job_t* nami_async_tail = NULL;
static LONG nami_async_init_state = 0;
static int nami_async_started = 0;
static int nami_async_stopping = 0;

static void nami_async_init_sync(void) {
    for (;;) {
        LONG st = InterlockedCompareExchange(&nami_async_init_state, 1, 0);
        if (st == 2) return;
        if (st == 0) {
            InitializeCriticalSection(&nami_async_mu);
            InitializeConditionVariable(&nami_async_cv);
            InitializeConditionVariable(&nami_async_done_cv);
            InterlockedExchange(&nami_async_init_state, 2);
            return;
        }
        Sleep(0);
    }
}

static void nami_async_exec_job_win32(nami_async_job_t* job) {
    if (job->kind == 1) {
        if (job->ms > 0) {
            DWORD ms = (job->ms > 0x7FFFFFFF) ? 0x7FFFFFFFu : (DWORD)job->ms;
            Sleep(ms);
        }
    } else if (job->kind == 2) {
        FILE* fp = NULL;
        if (job->path_copy) {
            int need = MultiByteToWideChar(CP_UTF8, 0, job->path_copy, -1, NULL, 0);
            if (need > 0) {
                wchar_t* wp = (wchar_t*)malloc((size_t)need * sizeof(wchar_t));
                if (wp && MultiByteToWideChar(CP_UTF8, 0, job->path_copy, -1, wp, need) > 0) {
                    fp = _wfopen(wp, L"rb");
                }
                free(wp);
            }
        }
        if (!fp) {
            const char* msg = "failed to open file";
            size_t mlen = strlen(msg);
            job->err_msg = (char*)malloc(mlen + 1);
            if (job->err_msg) memcpy(job->err_msg, msg, mlen + 1);
        } else {
            fseek(fp, 0, SEEK_END);
            long sz = ftell(fp);
            fseek(fp, 0, SEEK_SET);
            if (sz < 0) sz = 0;
            char* buf = (char*)malloc((size_t)sz + 1);
            if (!buf) {
                fclose(fp);
                const char* msg = "out of memory";
                size_t mlen = strlen(msg);
                job->err_msg = (char*)malloc(mlen + 1);
                if (job->err_msg) memcpy(job->err_msg, msg, mlen + 1);
            } else {
                size_t nr = (sz > 0) ? fread(buf, 1, (size_t)sz, fp) : 0;
                fclose(fp);
                buf[nr] = '\0';
                job->file_data = buf;
                job->file_len = nr;
            }
        }
    }
}

static unsigned __stdcall nami_async_worker_win32(void* arg) {
    (void)arg;
    for (;;) {
        EnterCriticalSection(&nami_async_mu);
        while (!nami_async_head && !nami_async_stopping) {
            SleepConditionVariableCS(&nami_async_cv, &nami_async_mu, INFINITE);
        }
        if (nami_async_stopping && !nami_async_head) {
            LeaveCriticalSection(&nami_async_mu);
            break;
        }
        nami_async_job_t* job = nami_async_head;
        nami_async_head = job->next;
        if (!nami_async_head) nami_async_tail = NULL;
        LeaveCriticalSection(&nami_async_mu);

        nami_async_exec_job_win32(job);

        EnterCriticalSection(&nami_async_mu);
        job->done = 1;
        WakeAllConditionVariable(&nami_async_done_cv);
        LeaveCriticalSection(&nami_async_mu);
    }
    return 0;
}

static inline void nami_async_ensure_started(void) {
    nami_async_init_sync();
    EnterCriticalSection(&nami_async_mu);
    if (!nami_async_started) {
        nami_async_started = 1;
        nami_async_stopping = 0;
        for (int i = 0; i < NAMI_ASYNC_WORKERS; i++) {
            nami_async_threads[i] = (HANDLE)_beginthreadex(NULL, 0, nami_async_worker_win32, NULL, 0, NULL);
        }
    }
    LeaveCriticalSection(&nami_async_mu);
}

static inline nami_async_job_t* nami_async_alloc_job(void) {
    nami_async_init_sync();
    EnterCriticalSection(&nami_async_mu);
    nami_async_job_t* job = nami_async_freelist;
    if (job) {
        nami_async_freelist = job->all_next;
        nami_async_freelist_count--;
        LeaveCriticalSection(&nami_async_mu);
        memset(job, 0, sizeof(*job));
        return job;
    }
    LeaveCriticalSection(&nami_async_mu);
    return (nami_async_job_t*)calloc(1, sizeof(nami_async_job_t));
}

static inline void nami_async_reclaim_job(nami_async_job_t* job) {
    if (!job) return;
    nami_async_free_job(job);
    nami_async_init_sync();
    EnterCriticalSection(&nami_async_mu);
    nami_async_unlink_job(job);
    if (nami_async_freelist_count < NAMI_ASYNC_FREELIST_CAP) {
        job->all_next = nami_async_freelist;
        nami_async_freelist = job;
        nami_async_freelist_count++;
        LeaveCriticalSection(&nami_async_mu);
        return;
    }
    LeaveCriticalSection(&nami_async_mu);
    free(job);
}

static inline void nami_async_submit(nami_async_job_t* job) {
    nami_async_ensure_started();
    EnterCriticalSection(&nami_async_mu);
    job->all_prev = NULL;
    job->all_next = nami_async_all_jobs;
    if (nami_async_all_jobs) nami_async_all_jobs->all_prev = job;
    nami_async_all_jobs = job;
    job->next = NULL;
    if (nami_async_tail) nami_async_tail->next = job;
    else nami_async_head = job;
    nami_async_tail = job;
    WakeConditionVariable(&nami_async_cv);
    LeaveCriticalSection(&nami_async_mu);
}

static inline void nami_async_wait_job(nami_async_job_t* job) {
    if (!job) return;
    nami_microtask_drain();
    nami_async_init_sync();
    EnterCriticalSection(&nami_async_mu);
    while (!job->done) {
        SleepConditionVariableCS(&nami_async_done_cv, &nami_async_mu, INFINITE);
    }
    LeaveCriticalSection(&nami_async_mu);
}

static inline void nami_async_shutdown(void) {
    nami_microtask_drain();
    nami_microtask_free_queue();
    if (nami_async_init_state == 2) {
        EnterCriticalSection(&nami_async_mu);
        if (nami_async_started) {
            nami_async_stopping = 1;
            WakeAllConditionVariable(&nami_async_cv);
            LeaveCriticalSection(&nami_async_mu);
            for (int i = 0; i < NAMI_ASYNC_WORKERS; i++) {
                if (nami_async_threads[i]) {
                    WaitForSingleObject(nami_async_threads[i], INFINITE);
                    CloseHandle(nami_async_threads[i]);
                    nami_async_threads[i] = NULL;
                }
            }
            nami_async_started = 0;
        } else {
            LeaveCriticalSection(&nami_async_mu);
        }
    }
    nami_async_job_t* cur = nami_async_all_jobs;
    nami_async_all_jobs = NULL;
    while (cur) {
        nami_async_job_t* next = cur->all_next;
        nami_async_free_job(cur);
        free(cur);
        cur = next;
    }
    cur = nami_async_freelist;
    nami_async_freelist = NULL;
    nami_async_freelist_count = 0;
    while (cur) {
        nami_async_job_t* next = cur->all_next;
        free(cur);
        cur = next;
    }
}
#endif

typedef struct {
    nami_async_job_t* job;
    int resolved;
    int queued;
} nami_promise_void_t;

static inline nami_promise_void_t sleepAsync(int64_t ms) {
    if (ms <= 0) {
        nami_microtask_push(nami_microtask_noop_poll, NULL);
        return (nami_promise_void_t){ .job = NULL, .resolved = 0, .queued = 1 };
    }
    nami_async_job_t* job = nami_async_alloc_job();
    if (!job) return (nami_promise_void_t){ .job = NULL, .resolved = 1, .queued = 0 };
    job->kind = 1;
    job->ms = ms;
    nami_async_submit(job);
    return (nami_promise_void_t){ .job = job, .resolved = 0, .queued = 0 };
}

static inline void nami_await_void(nami_promise_void_t* p) {
    if (!p || p->resolved) return;
    if (p->queued) {
        nami_microtask_drain();
        p->queued = 0;
    }
    if (p->job) {
        nami_async_wait_job(p->job);
        nami_async_reclaim_job(p->job);
        p->job = NULL;
    }
    p->resolved = 1;
}

static inline void nami_await_void_once(nami_promise_void_t p) {
    nami_await_void(&p);
}

typedef struct {
    nami_async_job_t* job;
    int resolved;
    nami_tuple_string_opt_error_t value;
} nami_promise_tuple_string_opt_error_t;

static inline nami_promise_tuple_string_opt_error_t readFileAsync(nami_str_t path) {
    nami_async_job_t* job = nami_async_alloc_job();
    if (!job) {
        return (nami_promise_tuple_string_opt_error_t){
            .job = NULL,
            .resolved = 1,
            .value = (nami_tuple_string_opt_error_t){
                .v0 = nami_str_lit(""),
                .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("out of memory") } }
            }
        };
    }
    job->kind = 2;
    const char* sp = path.ptr ? path.ptr : "";
    size_t slen = strlen(sp);
    job->path_copy = (char*)malloc(slen + 1);
    if (job->path_copy) memcpy(job->path_copy, sp, slen + 1);
    nami_async_submit(job);
    return (nami_promise_tuple_string_opt_error_t){ .job = job, .resolved = 0 };
}

static inline nami_tuple_string_opt_error_t nami_await_read_file_once(nami_promise_tuple_string_opt_error_t p) {
    if (p.resolved || !p.job) return p.value;
    nami_async_wait_job(p.job);
    nami_tuple_string_opt_error_t res;
    if (p.job->err_msg) {
        size_t mlen = strlen(p.job->err_msg);
        char* buf = NULL;
        nami_str_t msg = nami_str_alloc(mlen + 1, &buf);
        if (buf) memcpy(buf, p.job->err_msg, mlen + 1);
        res = (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = msg } }
        };
    } else {
        size_t flen = p.job->file_len;
        char* buf = NULL;
        nami_str_t content = nami_str_alloc(flen + 1, &buf);
        if (buf) {
            if (flen > 0 && p.job->file_data) memcpy(buf, p.job->file_data, flen);
            buf[flen] = '\0';
        }
        res = (nami_tuple_string_opt_error_t){
            .v0 = content,
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    nami_async_reclaim_job(p.job);
    return res;
}

static inline nami_tuple_string_opt_error_t nami_await_read_file(nami_promise_tuple_string_opt_error_t* p) {
    if (!p->resolved && p->job) {
        p->value = nami_await_read_file_once(*p);
        p->job = NULL;
        p->resolved = 1;
        /* Return first ownership transfer; repeat awaits retain cached value safely. */
        return p->value;
    }
    return (nami_tuple_string_opt_error_t){
        .v0 = nami_str_retain(p->value.v0),
        .v1 = p->value.v1.has_value
            ? (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_retain(p->value.v1.value.message) } }
            : (nami_opt_error_t){ .has_value = false }
    };
}
"#;
