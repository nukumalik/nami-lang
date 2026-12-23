use super::*;

impl CGenerator {
    pub(super) fn emit_regex_runtime(&mut self) {
        let code = r#"
/* ===== std/regex (POSIX ERE <regex.h>, ARC-safe) ===== */
#include <regex.h>

static nami_str_t nami_regex_err_str(int errcode, const regex_t* re) {
    size_t need = regerror(errcode, re, NULL, 0);
    if (need == 0) return nami_str_lit("regex error");
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(need, &buf);
    if (!buf) return res;
    regerror(errcode, re, buf, need);
    return res;
}

#define NAMI_REGEX_CACHE_CAP 16

typedef struct {
    char* pattern;
    int flags;
    regex_t re;
    uint64_t stamp;
    int used;
} nami_regex_cache_entry_t;

static nami_regex_cache_entry_t nami_regex_cache[NAMI_REGEX_CACHE_CAP];
static uint64_t nami_regex_cache_clock = 0;
static int nami_regex_cache_atexit_set = 0;

static void nami_regex_cache_cleanup(void) {
    for (int i = 0; i < NAMI_REGEX_CACHE_CAP; i++) {
        if (nami_regex_cache[i].used) {
            regfree(&nami_regex_cache[i].re);
            free(nami_regex_cache[i].pattern);
            nami_regex_cache[i].pattern = NULL;
            nami_regex_cache[i].used = 0;
        }
    }
}

static int nami_regex_get_compiled(const char* pat, int flags, regex_t** out_re, nami_str_t* err_out) {
    if (!pat) pat = "";
    int victim = 0;
    uint64_t min_stamp = UINT64_MAX;
    for (int i = 0; i < NAMI_REGEX_CACHE_CAP; i++) {
        if (nami_regex_cache[i].used) {
            if (nami_regex_cache[i].flags == flags && strcmp(nami_regex_cache[i].pattern, pat) == 0) {
                nami_regex_cache[i].stamp = ++nami_regex_cache_clock;
                *out_re = &nami_regex_cache[i].re;
                return 0;
            }
            if (nami_regex_cache[i].stamp < min_stamp) {
                min_stamp = nami_regex_cache[i].stamp;
                victim = i;
            }
        } else {
            victim = i;
            min_stamp = 0;
            break;
        }
    }
    regex_t tmp;
    int rc = regcomp(&tmp, pat, flags);
    if (rc != 0) {
        *err_out = nami_regex_err_str(rc, &tmp);
        regfree(&tmp);
        return rc;
    }
    if (!nami_regex_cache_atexit_set) {
        atexit(nami_regex_cache_cleanup);
        nami_regex_cache_atexit_set = 1;
    }
    size_t plen = strlen(pat);
    char* pcopy = (char*)malloc(plen + 1);
    if (!pcopy) {
        regfree(&tmp);
        *err_out = nami_str_lit("out of memory");
        return -1;
    }
    memcpy(pcopy, pat, plen + 1);
    if (nami_regex_cache[victim].used) {
        regfree(&nami_regex_cache[victim].re);
        free(nami_regex_cache[victim].pattern);
    }
    nami_regex_cache[victim].pattern = pcopy;
    nami_regex_cache[victim].flags = flags;
    nami_regex_cache[victim].re = tmp;
    nami_regex_cache[victim].stamp = ++nami_regex_cache_clock;
    nami_regex_cache[victim].used = 1;
    *out_re = &nami_regex_cache[victim].re;
    return 0;
}

static inline nami_tuple_bool_opt_error_t regexMatch(nami_str_t pattern, nami_str_t text) {
    regex_t* re = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled(pattern.ptr, REG_EXTENDED | REG_NOSUB, &re, &em) != 0) {
        return (nami_tuple_bool_opt_error_t){
            .v0 = false,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    int m = regexec(re, text.ptr ? text.ptr : "", 0, NULL, 0);
    return (nami_tuple_bool_opt_error_t){
        .v0 = (m == 0),
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_opt_string_opt_error_t regexFind(nami_str_t pattern, nami_str_t text) {
    regex_t* re = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled(pattern.ptr, REG_EXTENDED, &re, &em) != 0) {
        return (nami_tuple_opt_string_opt_error_t){
            .v0 = (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") },
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const char* s = text.ptr ? text.ptr : "";
    regmatch_t pm;
    if (regexec(re, s, 1, &pm, 0) == 0 && pm.rm_so >= 0) {
        size_t len = (size_t)(pm.rm_eo - pm.rm_so);
        char* buf = NULL;
        nami_str_t sub = nami_str_alloc(len + 1, &buf);
        if (buf) {
            memcpy(buf, s + pm.rm_so, len);
            buf[len] = '\0';
        }
        return (nami_tuple_opt_string_opt_error_t){
            .v0 = (nami_opt_string_t){ .has_value = true, .value = sub },
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    return (nami_tuple_opt_string_opt_error_t){
        .v0 = (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") },
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_arr_string_opt_error_t regexFindAll(nami_str_t pattern, nami_str_t text) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    regex_t* re = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled(pattern.ptr, REG_EXTENDED, &re, &em) != 0) {
        return (nami_tuple_arr_string_opt_error_t){
            .v0 = out,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const char* base = text.ptr ? text.ptr : "";
    const char* cur = base;
    size_t total = strlen(base);
    int eflags = 0;
    while (cur <= base + total) {
        regmatch_t pm;
        if (regexec(re, cur, 1, &pm, eflags) != 0 || pm.rm_so < 0) break;
        size_t len = (size_t)(pm.rm_eo - pm.rm_so);
        char* buf = NULL;
        nami_str_t sub = nami_str_alloc(len + 1, &buf);
        if (buf) {
            memcpy(buf, cur + pm.rm_so, len);
            buf[len] = '\0';
        }
        nami_arr_string_t_push(&out, sub);
        nami_str_release(sub);
        if (pm.rm_eo == 0) {
            if (*cur == '\0') break;
            cur += 1;
        } else {
            cur += pm.rm_eo;
        }
        eflags = REG_NOTBOL;
    }
    return (nami_tuple_arr_string_opt_error_t){
        .v0 = out,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static void nami_sb_append(char** buf, size_t* len, size_t* cap, const char* data, size_t n) {
    if (*len + n + 1 > *cap) {
        size_t ncap = (*cap == 0) ? 64 : *cap;
        while (ncap < *len + n + 1) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) return;
        *buf = nb;
        *cap = ncap;
    }
    if (n > 0) memcpy(*buf + *len, data, n);
    *len += n;
    (*buf)[*len] = '\0';
}

static nami_tuple_string_opt_error_t nami_regex_replace_impl(nami_str_t pattern, nami_str_t text, nami_str_t repl, bool replace_all) {
    regex_t* re = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled(pattern.ptr, REG_EXTENDED, &re, &em) != 0) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const char* s = text.ptr ? text.ptr : "";
    const char* r = repl.ptr ? repl.ptr : "";
    size_t rlen = strlen(r);
    size_t slen = strlen(s);
    const char* cur = s;
    char* tmp = NULL;
    size_t tlen = 0, tcap = 0;
    int eflags = 0;
    bool matched_any = false;
    while (cur <= s + slen) {
        regmatch_t pm;
        if (regexec(re, cur, 1, &pm, eflags) != 0 || pm.rm_so < 0) {
            nami_sb_append(&tmp, &tlen, &tcap, cur, strlen(cur));
            break;
        }
        matched_any = true;
        nami_sb_append(&tmp, &tlen, &tcap, cur, (size_t)pm.rm_so);
        nami_sb_append(&tmp, &tlen, &tcap, r, rlen);
        if (!replace_all) {
            nami_sb_append(&tmp, &tlen, &tcap, cur + pm.rm_eo, strlen(cur + pm.rm_eo));
            break;
        }
        if (pm.rm_eo == 0) {
            if (*cur == '\0') break;
            nami_sb_append(&tmp, &tlen, &tcap, cur, 1);
            cur += 1;
        } else {
            cur += pm.rm_eo;
        }
        eflags = REG_NOTBOL;
    }
    if (!matched_any && !tmp) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_retain(text),
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    char* out_buf = NULL;
    nami_str_t res = nami_str_alloc(tlen + 1, &out_buf);
    if (out_buf) {
        if (tmp && tlen > 0) memcpy(out_buf, tmp, tlen);
        out_buf[tlen] = '\0';
    }
    free(tmp);
    return (nami_tuple_string_opt_error_t){
        .v0 = res,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_string_opt_error_t regexReplace(nami_str_t pattern, nami_str_t text, nami_str_t repl) {
    return nami_regex_replace_impl(pattern, text, repl, false);
}

static inline nami_tuple_string_opt_error_t regexReplaceAll(nami_str_t pattern, nami_str_t text, nami_str_t repl) {
    return nami_regex_replace_impl(pattern, text, repl, true);
}

static inline nami_tuple_arr_string_opt_error_t regexSplit(nami_str_t pattern, nami_str_t text) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    regex_t* re = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled(pattern.ptr, REG_EXTENDED, &re, &em) != 0) {
        return (nami_tuple_arr_string_opt_error_t){
            .v0 = out,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const char* s = text.ptr ? text.ptr : "";
    size_t slen = strlen(s);
    const char* cur = s;
    int eflags = 0;
    while (cur <= s + slen) {
        regmatch_t pm;
        if (regexec(re, cur, 1, &pm, eflags) != 0 || pm.rm_so < 0) {
            size_t len = strlen(cur);
            char* buf = NULL;
            nami_str_t seg = nami_str_alloc(len + 1, &buf);
            if (buf) memcpy(buf, cur, len + 1);
            nami_arr_string_t_push(&out, seg);
            nami_str_release(seg);
            break;
        }
        size_t seg_len = (size_t)pm.rm_so;
        char* buf = NULL;
        nami_str_t seg = nami_str_alloc(seg_len + 1, &buf);
        if (buf) {
            if (seg_len > 0) memcpy(buf, cur, seg_len);
            buf[seg_len] = '\0';
        }
        nami_arr_string_t_push(&out, seg);
        nami_str_release(seg);
        if (pm.rm_eo == 0) {
            if (*cur == '\0') break;
            cur += 1;
        } else {
            cur += pm.rm_eo;
        }
        eflags = REG_NOTBOL;
    }
    return (nami_tuple_arr_string_opt_error_t){
        .v0 = out,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }
}
