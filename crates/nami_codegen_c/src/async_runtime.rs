pub const ASYNC_RUNTIME_C: &str = r#"
#ifndef _WIN32
  #ifndef _POSIX_C_SOURCE
    #define _POSIX_C_SOURCE 200809L
  #endif
  #include <pthread.h>
  #include <time.h>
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
    struct nami_async_job* all_next;
} nami_async_job_t;

static nami_async_job_t* nami_async_all_jobs = NULL;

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

static inline void nami_async_submit(nami_async_job_t* job) {
    nami_async_ensure_started();
    pthread_mutex_lock(&nami_async_mu);
    job->all_next = nami_async_all_jobs;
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
    pthread_mutex_lock(&nami_async_mu);
    while (!job->done) {
        pthread_cond_wait(&nami_async_done_cv, &nami_async_mu);
    }
    pthread_mutex_unlock(&nami_async_mu);
}

static inline void nami_async_shutdown(void) {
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
    /* Free all jobs (including any unawaited promises). */
    nami_async_job_t* cur = nami_async_all_jobs;
    nami_async_all_jobs = NULL;
    while (cur) {
        nami_async_job_t* next = cur->all_next;
        nami_async_free_job(cur);
        free(cur);
        cur = next;
    }
}
#else
static inline void nami_async_submit(nami_async_job_t* job) {
    job->all_next = nami_async_all_jobs;
    nami_async_all_jobs = job;
    job->done = 1;
}
static inline void nami_async_wait_job(nami_async_job_t* job) { (void)job; }
static inline void nami_async_shutdown(void) {
    nami_async_job_t* cur = nami_async_all_jobs;
    nami_async_all_jobs = NULL;
    while (cur) {
        nami_async_job_t* next = cur->all_next;
        nami_async_free_job(cur);
        free(cur);
        cur = next;
    }
}
#endif

typedef struct {
    nami_async_job_t* job;
    int resolved;
} nami_promise_void_t;

static inline nami_promise_void_t sleepAsync(int64_t ms) {
    nami_async_job_t* job = (nami_async_job_t*)calloc(1, sizeof(nami_async_job_t));
    if (!job) return (nami_promise_void_t){ .job = NULL, .resolved = 1 };
    job->kind = 1;
    job->ms = ms;
    nami_async_submit(job);
    return (nami_promise_void_t){ .job = job, .resolved = 0 };
}

static inline void nami_await_void(nami_promise_void_t* p) {
    if (!p || p->resolved) return;
    if (p->job) {
        nami_async_wait_job(p->job);
        nami_async_free_job(p->job);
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
    nami_async_job_t* job = (nami_async_job_t*)calloc(1, sizeof(nami_async_job_t));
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
    nami_async_free_job(p.job);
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
