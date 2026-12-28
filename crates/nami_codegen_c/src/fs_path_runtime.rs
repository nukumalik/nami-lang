use super::*;

impl CGenerator {
    pub(super) fn emit_fs_win32_helpers(&mut self) {
        let code = r#"
/* ===== Cross-platform FS UTF-8 / UTF-16 Win32 helpers ===== */
#ifdef _WIN32
  #ifndef WIN32_LEAN_AND_MEAN
    #define WIN32_LEAN_AND_MEAN
  #endif
  #include <windows.h>
  #include <wchar.h>
  #include <sys/stat.h>

  static inline wchar_t* nami_utf8_to_wide(const char* utf8) {
      if (!utf8) utf8 = "";
      int need = MultiByteToWideChar(CP_UTF8, 0, utf8, -1, NULL, 0);
      if (need <= 0) return NULL;
      wchar_t* w = (wchar_t*)malloc((size_t)need * sizeof(wchar_t));
      if (!w) return NULL;
      if (MultiByteToWideChar(CP_UTF8, 0, utf8, -1, w, need) <= 0) {
          free(w);
          return NULL;
      }
      return w;
  }

  static inline nami_str_t nami_wide_to_utf8(const wchar_t* w) {
      if (!w) return nami_str_lit("");
      int need = WideCharToMultiByte(CP_UTF8, 0, w, -1, NULL, 0, NULL, NULL);
      if (need <= 0) return nami_str_lit("");
      char* buf = NULL;
      nami_str_t res = nami_str_alloc((size_t)need, &buf);
      if (!buf) return res;
      if (WideCharToMultiByte(CP_UTF8, 0, w, -1, buf, need, NULL, NULL) <= 0) {
          buf[0] = '\0';
      }
      return res;
  }

  static inline FILE* nami_fopen_utf8(const char* path, const char* mode) {
      wchar_t* wp = nami_utf8_to_wide(path);
      wchar_t* wm = nami_utf8_to_wide(mode);
      if (!wp || !wm) { free(wp); free(wm); return NULL; }
      FILE* f = _wfopen(wp, wm);
      free(wp);
      free(wm);
      return f;
  }

  static inline nami_str_t nami_win32_err_str(DWORD err) {
      char msg[256];
      DWORD n = FormatMessageA(
          FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
          NULL, err, 0, msg, (DWORD)sizeof(msg) - 1, NULL
      );
      if (n == 0) {
          int k = snprintf(msg, sizeof(msg), "win32 error %lu", (unsigned long)err);
          n = (k > 0) ? (DWORD)k : 0;
      }
      while (n > 0 && (msg[n - 1] == '\r' || msg[n - 1] == '\n' || msg[n - 1] == ' ')) n--;
      msg[n] = '\0';
      char* buf = NULL;
      nami_str_t s = nami_str_alloc((size_t)n + 1, &buf);
      if (buf) memcpy(buf, msg, (size_t)n + 1);
      return s;
  }
#else
  static inline FILE* nami_fopen_utf8(const char* path, const char* mode) {
      return fopen(path, mode);
  }
#endif
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }

    pub(super) fn emit_fs_extra_runtime(&mut self) {
        let code = r#"
#ifndef _WIN32
#include <dirent.h>
#include <sys/stat.h>
#endif

static inline nami_str_t nami_fs_errno_str(int err) {
    const char* msg = strerror(err);
    size_t n = strlen(msg);
    char* buf = NULL;
    nami_str_t s = nami_str_alloc(n + 1, &buf);
    if (buf) memcpy(buf, msg, n + 1);
    return s;
}

static inline nami_tuple_bool_opt_error_t appendFile(nami_str_t path, nami_str_t content) {
    FILE* f = nami_fopen_utf8(path.ptr, "ab");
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

static inline nami_tuple_bool_opt_error_t nami_std_mkdir(nami_str_t path) {
#ifdef _WIN32
    wchar_t* wp = nami_utf8_to_wide(path.ptr);
    if (!wp) {
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("invalid UTF-8 path") } } };
    }
    BOOL ok = CreateDirectoryW(wp, NULL);
    DWORD err = ok ? 0 : GetLastError();
    free(wp);
    if (ok) {
        return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
    }
    if (err == ERROR_ALREADY_EXISTS) {
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("directory already exists") } } };
    }
    return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_win32_err_str(err) } } };
#else
    if (mkdir(path.ptr, 0755) == 0) {
        return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
    }
    return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_fs_errno_str(errno) } } };
#endif
}

static inline nami_tuple_arr_string_opt_error_t readDir(nami_str_t path) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
#ifdef _WIN32
    wchar_t* wp = nami_utf8_to_wide(path.ptr);
    if (!wp) {
        return (nami_tuple_arr_string_opt_error_t){ .v0 = out, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("invalid UTF-8 path") } } };
    }
    size_t wlen = wcslen(wp);
    wchar_t* pat = (wchar_t*)malloc((wlen + 3) * sizeof(wchar_t));
    if (!pat) {
        free(wp);
        return (nami_tuple_arr_string_opt_error_t){ .v0 = out, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("out of memory") } } };
    }
    memcpy(pat, wp, wlen * sizeof(wchar_t));
    if (wlen > 0 && pat[wlen - 1] != L'\\' && pat[wlen - 1] != L'/') {
        pat[wlen++] = L'\\';
    }
    pat[wlen++] = L'*';
    pat[wlen] = L'\0';
    free(wp);

    WIN32_FIND_DATAW fd;
    HANDLE h = FindFirstFileW(pat, &fd);
    free(pat);
    if (h == INVALID_HANDLE_VALUE) {
        DWORD err = GetLastError();
        return (nami_tuple_arr_string_opt_error_t){ .v0 = out, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_win32_err_str(err) } } };
    }
    do {
        if (wcscmp(fd.cFileName, L".") == 0 || wcscmp(fd.cFileName, L"..") == 0) continue;
        nami_str_t name = nami_wide_to_utf8(fd.cFileName);
        nami_arr_string_t_push(&out, name);
        nami_str_release(name);
    } while (FindNextFileW(h, &fd));
    FindClose(h);
    return (nami_tuple_arr_string_opt_error_t){ .v0 = out, .v1 = (nami_opt_error_t){ .has_value = false } };
#else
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
#endif
}

static inline nami_tuple_bool_opt_error_t nami_std_rename(nami_str_t from, nami_str_t to) {
#ifdef _WIN32
    wchar_t* wf = nami_utf8_to_wide(from.ptr);
    wchar_t* wt = nami_utf8_to_wide(to.ptr);
    if (!wf || !wt) {
        free(wf); free(wt);
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("invalid UTF-8 path") } } };
    }
    BOOL ok = MoveFileExW(wf, wt, MOVEFILE_REPLACE_EXISTING);
    DWORD err = ok ? 0 : GetLastError();
    free(wf);
    free(wt);
    if (ok) {
        return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
    }
    return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_win32_err_str(err) } } };
#else
    if (rename(from.ptr, to.ptr) == 0) {
        return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
    }
    return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_fs_errno_str(errno) } } };
#endif
}

static inline bool isDir(nami_str_t path) {
#ifdef _WIN32
    wchar_t* wp = nami_utf8_to_wide(path.ptr);
    if (!wp) return false;
    struct _stat64 st;
    int rc = _wstat64(wp, &st);
    free(wp);
    if (rc != 0) return false;
    return (st.st_mode & _S_IFDIR) != 0;
#else
    struct stat st;
    if (stat(path.ptr, &st) != 0) return false;
    return S_ISDIR(st.st_mode);
#endif
}

static inline bool isFile(nami_str_t path) {
#ifdef _WIN32
    wchar_t* wp = nami_utf8_to_wide(path.ptr);
    if (!wp) return false;
    struct _stat64 st;
    int rc = _wstat64(wp, &st);
    free(wp);
    if (rc != 0) return false;
    return (st.st_mode & _S_IFREG) != 0;
#else
    struct stat st;
    if (stat(path.ptr, &st) != 0) return false;
    return S_ISREG(st.st_mode);
#endif
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }

    pub(super) fn emit_path_runtime(&mut self) {
        let code = r#"
#ifdef _WIN32
  #define NAMI_PATH_SEP '\\'
  #define NAMI_PATH_SEP_STR "\\"
#else
  #define NAMI_PATH_SEP '/'
  #define NAMI_PATH_SEP_STR "/"
#endif

static inline bool nami_is_sep(char ch) {
    return ch == '/' || ch == '\\';
}

static inline bool nami_has_drive_prefix(const char* s, size_t len) {
    if (len < 2) return false;
    char d = s[0];
    bool is_alpha = (d >= 'A' && d <= 'Z') || (d >= 'a' && d <= 'z');
    return is_alpha && s[1] == ':';
}

/* Length of root prefix: e.g. 3 for "C:\", 1 for "/", 2 for "\\" UNC start, 0 for relative. */
static inline size_t nami_path_root_len(const char* s, size_t len) {
    if (len == 0) return 0;
    if (nami_has_drive_prefix(s, len)) {
        if (len >= 3 && nami_is_sep(s[2])) return 3;
        return 0; /* drive-relative like "C:foo" is NOT absolute */
    }
    if (len >= 2 && s[0] == '\\' && s[1] == '\\') return 2;
    if (nami_is_sep(s[0])) return 1;
    return 0;
}

static inline bool isAbsolute(nami_str_t p) {
    const char* s = p.ptr ? p.ptr : "";
    return nami_path_root_len(s, strlen(s)) > 0;
}

static inline nami_str_t join(nami_str_t a, nami_str_t b) {
    const char* pa = a.ptr ? a.ptr : "";
    const char* pb = b.ptr ? b.ptr : "";
    size_t la = strlen(pa);
    size_t lb = strlen(pb);
    if (nami_path_root_len(pb, lb) > 0) return nami_str_retain(b);
    if (la == 0) return nami_str_retain(b);
    if (lb == 0) return nami_str_retain(a);
    bool a_sep = nami_is_sep(pa[la - 1]);
    size_t need = la + lb + (a_sep ? 0 : 1) + 1;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(need, &buf);
    if (!buf) return res;
    size_t pos = 0;
    for (size_t i = 0; i < la; i++) {
        buf[pos++] = nami_is_sep(pa[i]) ? NAMI_PATH_SEP : pa[i];
    }
    if (!a_sep) buf[pos++] = NAMI_PATH_SEP;
    for (size_t i = 0; i < lb; i++) {
        buf[pos++] = nami_is_sep(pb[i]) ? NAMI_PATH_SEP : pb[i];
    }
    buf[pos] = '\0';
    return res;
}

static inline nami_str_t dirname(nami_str_t p) {
    const char* s = p.ptr ? p.ptr : "";
    size_t len = strlen(s);
    if (len == 0) return nami_str_lit(".");
    size_t root = nami_path_root_len(s, len);
    while (len > root && nami_is_sep(s[len - 1])) len--;
    if (len <= root) {
        if (root == 0) return nami_str_lit(".");
        char* buf = NULL;
        nami_str_t res = nami_str_alloc(root + 1, &buf);
        if (buf) {
            for (size_t k = 0; k < root; k++) {
                buf[k] = nami_is_sep(s[k]) ? NAMI_PATH_SEP : s[k];
            }
            buf[root] = '\0';
        }
        return res;
    }
    size_t i = len;
    while (i > root && !nami_is_sep(s[i - 1])) i--;
    if (i <= root) {
        if (root == 0) return nami_str_lit(".");
        char* buf = NULL;
        nami_str_t res = nami_str_alloc(root + 1, &buf);
        if (buf) {
            for (size_t k = 0; k < root; k++) {
                buf[k] = nami_is_sep(s[k]) ? NAMI_PATH_SEP : s[k];
            }
            buf[root] = '\0';
        }
        return res;
    }
    while (i > root && nami_is_sep(s[i - 1])) i--;
    if (i == 0 && root > 0) i = root;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(i + 1, &buf);
    if (buf) {
        for (size_t k = 0; k < i; k++) {
            buf[k] = nami_is_sep(s[k]) ? NAMI_PATH_SEP : s[k];
        }
        buf[i] = '\0';
    }
    return res;
}

static inline nami_str_t basename(nami_str_t p) {
    const char* s = p.ptr ? p.ptr : "";
    size_t len = strlen(s);
    if (len == 0) return nami_str_lit("");
    size_t root = nami_path_root_len(s, len);
    while (len > root && nami_is_sep(s[len - 1])) len--;
    if (len <= root && root > 0) {
        return (root == 1) ? nami_str_lit(NAMI_PATH_SEP_STR) : nami_str_lit("");
    }
    size_t start = len;
    while (start > root && !nami_is_sep(s[start - 1])) start--;
    size_t blen = len - start;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(blen + 1, &buf);
    if (buf) { memcpy(buf, s + start, blen); buf[blen] = '\0'; }
    return res;
}

static inline nami_str_t extname(nami_str_t p) {
    const char* s = p.ptr ? p.ptr : "";
    size_t len = strlen(s);
    size_t root = nami_path_root_len(s, len);
    while (len > root && nami_is_sep(s[len - 1])) len--;
    size_t base_start = len;
    while (base_start > root && !nami_is_sep(s[base_start - 1])) base_start--;
    if (len <= base_start) return nami_str_lit("");
    size_t dot = len;
    while (dot > base_start && s[dot - 1] != '.') dot--;
    if (dot <= base_start || dot - 1 == base_start) return nami_str_lit("");
    size_t elen = len - (dot - 1);
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(elen + 1, &buf);
    if (buf) { memcpy(buf, s + (dot - 1), elen); buf[elen] = '\0'; }
    return res;
}

static inline nami_str_t normalize(nami_str_t p) {
    const char* s = p.ptr ? p.ptr : "";
    size_t len = strlen(s);
    if (len == 0) return nami_str_lit(".");
    size_t root = nami_path_root_len(s, len);
    bool is_abs = root > 0;
    size_t seg_cap = 16, seg_len = 0;
    const char** seg_ptr = (const char**)malloc(seg_cap * sizeof(const char*));
    size_t* seg_sz = (size_t*)malloc(seg_cap * sizeof(size_t));
    if (!seg_ptr || !seg_sz) { free(seg_ptr); free(seg_sz); return nami_str_lit("."); }
    size_t i = root;
    while (i < len) {
        while (i < len && nami_is_sep(s[i])) i++;
        if (i >= len) break;
        size_t start = i;
        while (i < len && !nami_is_sep(s[i])) i++;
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
        if (!is_abs) return nami_str_lit(".");
        char* buf = NULL;
        nami_str_t res = nami_str_alloc(root + 1, &buf);
        if (buf) {
            for (size_t k = 0; k < root; k++) {
                buf[k] = nami_is_sep(s[k]) ? NAMI_PATH_SEP : s[k];
            }
            buf[root] = '\0';
        }
        return res;
    }
    size_t total = is_abs ? root : 0;
    for (size_t k = 0; k < seg_len; k++) total += seg_sz[k] + (k + 1 < seg_len ? 1 : 0);
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(total + 1, &buf);
    if (buf) {
        size_t pos = 0;
        if (is_abs) {
            for (size_t k = 0; k < root; k++) {
                buf[pos++] = nami_is_sep(s[k]) ? NAMI_PATH_SEP : s[k];
            }
        }
        for (size_t k = 0; k < seg_len; k++) {
            memcpy(buf + pos, seg_ptr[k], seg_sz[k]);
            pos += seg_sz[k];
            if (k + 1 < seg_len) buf[pos++] = NAMI_PATH_SEP;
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
