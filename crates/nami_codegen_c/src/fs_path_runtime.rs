use super::*;

impl CGenerator {
    pub(super) fn emit_fs_extra_runtime(&mut self) {
        let code = r#"
#include <dirent.h>
#include <sys/stat.h>

static inline nami_str_t nami_fs_errno_str(int err) {
    const char* msg = strerror(err);
    size_t n = strlen(msg);
    char* buf = NULL;
    nami_str_t s = nami_str_alloc(n + 1, &buf);
    if (buf) memcpy(buf, msg, n + 1);
    return s;
}

static inline nami_tuple_bool_opt_error_t appendFile(nami_str_t path, nami_str_t content) {
    FILE* f = fopen(path.ptr, "ab");
    if (!f) {
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_fs_errno_str(errno) } } };
    }
    size_t len = strlen(content.ptr);
    size_t nw = fwrite(content.ptr, 1, len, f);
    int ferr = ferror(f);
    int err = errno;
    fclose(f);
    if (nw != len || ferr) {
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_fs_errno_str(err ? err : EIO) } } };
    }
    return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
}

static inline nami_tuple_bool_opt_error_t mkdir(nami_str_t path) {
    if (mkdir(path.ptr, 0755) == 0) {
        return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
    }
    return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_fs_errno_str(errno) } } };
}

static inline nami_tuple_arr_string_opt_error_t readDir(nami_str_t path) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    DIR* dir = opendir(path.ptr);
    if (!dir) {
        return (nami_tuple_arr_string_opt_error_t){ .v0 = out, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_fs_errno_str(errno) } } };
    }
    struct dirent* ent;
    while ((ent = readdir(dir)) != NULL) {
        if (strcmp(ent->d_name, ".") == 0 || strcmp(ent->d_name, "..") == 0) continue;
        size_t n = strlen(ent->d_name);
        char* buf = NULL;
        nami_str_t name = nami_str_alloc(n + 1, &buf);
        if (!buf) {
            closedir(dir);
            nami_arr_string_t_free(&out);
            return (nami_tuple_arr_string_opt_error_t){ .v0 = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false }, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("out of memory") } } };
        }
        memcpy(buf, ent->d_name, n + 1);
        nami_arr_string_t_push(&out, name);
        nami_str_release(name);
    }
    closedir(dir);
    return (nami_tuple_arr_string_opt_error_t){ .v0 = out, .v1 = (nami_opt_error_t){ .has_value = false } };
}

static inline nami_tuple_bool_opt_error_t rename(nami_str_t from, nami_str_t to) {
    if (rename(from.ptr, to.ptr) == 0) {
        return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
    }
    return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_fs_errno_str(errno) } } };
}

static inline bool isDir(nami_str_t path) {
    struct stat st;
    if (stat(path.ptr, &st) != 0) return false;
    return S_ISDIR(st.st_mode);
}

static inline bool isFile(nami_str_t path) {
    struct stat st;
    if (stat(path.ptr, &st) != 0) return false;
    return S_ISREG(st.st_mode);
}
"#;
        // Rename conflicting POSIX names via macros so `mkdir` and `rename` inside our inline helpers call libc!
        // Note: actually use `#pragma` / inline wrappers before defining our static inline functions.
        let fixed = code
            .replace("if (mkdir(path.ptr, 0755)", "if ((mkdir)(path.ptr, 0755)")
            .replace("if (rename(from.ptr, to.ptr)", "if ((rename)(from.ptr, to.ptr)")
            .replace(
                "static inline nami_tuple_bool_opt_error_t mkdir(nami_str_t path)",
                "static inline nami_tuple_bool_opt_error_t nami_std_mkdir(nami_str_t path)",
            )
            .replace(
                "static inline nami_tuple_bool_opt_error_t rename(nami_str_t from, nami_str_t to)",
                "static inline nami_tuple_bool_opt_error_t nami_std_rename(nami_str_t from, nami_str_t to)",
            )
            .replace(
                "if ((mkdir)(path.ptr, 0755)",
                "if (mkdir(path.ptr, 0755)",
            )
            .replace(
                "if ((rename)(from.ptr, to.ptr)",
                "if (rename(from.ptr, to.ptr)",
            );
        self.out.push_str(&fixed);
        self.out.push('\n');
    }

    pub(super) fn emit_path_runtime(&mut self) {
        let code = r#"
static inline bool isAbsolute(nami_str_t p) {
    return p.ptr[0] == '/';
}

static inline nami_str_t join(nami_str_t a, nami_str_t b) {
    if (b.ptr[0] == '/') return nami_str_retain(b);
    size_t la = strlen(a.ptr);
    if (la == 0) return nami_str_retain(b);
    size_t lb = strlen(b.ptr);
    if (lb == 0) return nami_str_retain(a);
    bool a_slash = a.ptr[la - 1] == '/';
    size_t need = la + lb + (a_slash ? 0 : 1) + 1;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(need, &buf);
    if (!buf) return res;
    memcpy(buf, a.ptr, la);
    size_t pos = la;
    if (!a_slash) buf[pos++] = '/';
    memcpy(buf + pos, b.ptr, lb);
    buf[pos + lb] = '\0';
    return res;
}

static inline nami_str_t dirname(nami_str_t p) {
    size_t len = strlen(p.ptr);
    if (len == 0) return nami_str_lit(".");
    while (len > 1 && p.ptr[len - 1] == '/') len--;
    size_t i = len;
    while (i > 0 && p.ptr[i - 1] != '/') i--;
    if (i == 0) return nami_str_lit(".");
    while (i > 1 && p.ptr[i - 1] == '/') i--;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(i + 1, &buf);
    if (buf) { memcpy(buf, p.ptr, i); buf[i] = '\0'; }
    return res;
}

static inline nami_str_t basename(nami_str_t p) {
    size_t len = strlen(p.ptr);
    if (len == 0) return nami_str_lit("");
    while (len > 1 && p.ptr[len - 1] == '/') len--;
    if (len == 1 && p.ptr[0] == '/') return nami_str_lit("/");
    size_t start = len;
    while (start > 0 && p.ptr[start - 1] != '/') start--;
    size_t blen = len - start;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(blen + 1, &buf);
    if (buf) { memcpy(buf, p.ptr + start, blen); buf[blen] = '\0'; }
    return res;
}

static inline nami_str_t extname(nami_str_t p) {
    size_t len = strlen(p.ptr);
    while (len > 1 && p.ptr[len - 1] == '/') len--;
    size_t base_start = len;
    while (base_start > 0 && p.ptr[base_start - 1] != '/') base_start--;
    if (len <= base_start) return nami_str_lit("");
    size_t dot = len;
    while (dot > base_start && p.ptr[dot - 1] != '.') dot--;
    if (dot <= base_start || dot - 1 == base_start) return nami_str_lit("");
    size_t elen = len - (dot - 1);
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(elen + 1, &buf);
    if (buf) { memcpy(buf, p.ptr + (dot - 1), elen); buf[elen] = '\0'; }
    return res;
}

static inline nami_str_t normalize(nami_str_t p) {
    const char* s = p.ptr;
    size_t len = strlen(s);
    if (len == 0) return nami_str_lit(".");
    bool is_abs = s[0] == '/';
    size_t seg_cap = 16, seg_len = 0;
    const char** seg_ptr = (const char**)malloc(seg_cap * sizeof(const char*));
    size_t* seg_sz = (size_t*)malloc(seg_cap * sizeof(size_t));
    if (!seg_ptr || !seg_sz) { free(seg_ptr); free(seg_sz); return nami_str_lit("."); }
    size_t i = 0;
    while (i < len) {
        while (i < len && s[i] == '/') i++;
        if (i >= len) break;
        size_t start = i;
        while (i < len && s[i] != '/') i++;
        size_t slen = i - start;
        if (slen == 1 && s[start] == '.') continue;
        if (slen == 2 && s[start] == '.' && s[start + 1] == '.') {
            if (seg_len > 0 && !(seg_sz[seg_len - 1] == 2 && seg_ptr[seg_len - 1][0] == '.' && seg_ptr[seg_len - 1][1] == '.')) {
                seg_len--;
                continue;
            }
            if (is_abs) continue;
        }
        if (seg_len >= seg_cap) {
            size_t ncap = seg_cap * 2;
            const char** np = (const char**)realloc(seg_ptr, ncap * sizeof(const char*));
            size_t* ns = (size_t*)realloc(seg_sz, ncap * sizeof(size_t));
            if (!np || !ns) { free(np ? np : seg_ptr); free(ns ? ns : seg_sz); return nami_str_lit("."); }
            seg_ptr = np; seg_sz = ns; seg_cap = ncap;
        }
        seg_ptr[seg_len] = s + start;
        seg_sz[seg_len] = slen;
        seg_len++;
    }
    if (seg_len == 0) {
        free(seg_ptr); free(seg_sz);
        return is_abs ? nami_str_lit("/") : nami_str_lit(".");
    }
    size_t total = is_abs ? 1 : 0;
    for (size_t k = 0; k < seg_len; k++) total += seg_sz[k] + (k + 1 < seg_len ? 1 : 0);
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(total + 1, &buf);
    if (buf) {
        size_t pos = 0;
        if (is_abs) buf[pos++] = '/';
        for (size_t k = 0; k < seg_len; k++) {
            memcpy(buf + pos, seg_ptr[k], seg_sz[k]);
            pos += seg_sz[k];
            if (k + 1 < seg_len) buf[pos++] = '/';
        }
        buf[pos] = '\0';
    }
    free(seg_ptr);
    free(seg_sz);
    return res;
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }
}
