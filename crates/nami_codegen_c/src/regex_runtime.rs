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

static inline nami_tuple_bool_opt_error_t regexMatch(nami_str_t pattern, nami_str_t text) {
    regex_t re;
    int rc = regcomp(&re, pattern.ptr ? pattern.ptr : "", REG_EXTENDED | REG_NOSUB);
    if (rc != 0) {
        nami_str_t em = nami_regex_err_str(rc, &re);
        regfree(&re);
        return (nami_tuple_bool_opt_error_t){
            .v0 = false,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    int m = regexec(&re, text.ptr ? text.ptr : "", 0, NULL, 0);
    regfree(&re);
    return (nami_tuple_bool_opt_error_t){
        .v0 = (m == 0),
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_opt_string_opt_error_t regexFind(nami_str_t pattern, nami_str_t text) {
    regex_t re;
    int rc = regcomp(&re, pattern.ptr ? pattern.ptr : "", REG_EXTENDED);
    if (rc != 0) {
        nami_str_t em = nami_regex_err_str(rc, &re);
        regfree(&re);
        return (nami_tuple_opt_string_opt_error_t){
            .v0 = (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") },
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const char* s = text.ptr ? text.ptr : "";
    regmatch_t pm;
    if (regexec(&re, s, 1, &pm, 0) == 0 && pm.rm_so >= 0) {
        size_t len = (size_t)(pm.rm_eo - pm.rm_so);
        char* buf = NULL;
        nami_str_t sub = nami_str_alloc(len + 1, &buf);
        if (buf) {
            memcpy(buf, s + pm.rm_so, len);
            buf[len] = '\0';
        }
        regfree(&re);
        return (nami_tuple_opt_string_opt_error_t){
            .v0 = (nami_opt_string_t){ .has_value = true, .value = sub },
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    regfree(&re);
    return (nami_tuple_opt_string_opt_error_t){
        .v0 = (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") },
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_arr_string_opt_error_t regexFindAll(nami_str_t pattern, nami_str_t text) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    regex_t re;
    int rc = regcomp(&re, pattern.ptr ? pattern.ptr : "", REG_EXTENDED);
    if (rc != 0) {
        nami_str_t em = nami_regex_err_str(rc, &re);
        regfree(&re);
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
        if (regexec(&re, cur, 1, &pm, eflags) != 0 || pm.rm_so < 0) break;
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
    regfree(&re);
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
    regex_t re;
    int rc = regcomp(&re, pattern.ptr ? pattern.ptr : "", REG_EXTENDED);
    if (rc != 0) {
        nami_str_t em = nami_regex_err_str(rc, &re);
        regfree(&re);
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
        if (regexec(&re, cur, 1, &pm, eflags) != 0 || pm.rm_so < 0) {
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
    regfree(&re);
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
    regex_t re;
    int rc = regcomp(&re, pattern.ptr ? pattern.ptr : "", REG_EXTENDED);
    if (rc != 0) {
        nami_str_t em = nami_regex_err_str(rc, &re);
        regfree(&re);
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
        if (regexec(&re, cur, 1, &pm, eflags) != 0 || pm.rm_so < 0) {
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
    regfree(&re);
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
