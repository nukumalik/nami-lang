use super::*;

impl CGenerator {
    pub(super) fn emit_cli_runtime(&mut self, emit_parse_flags: bool) {
        let mut code = String::from(
            r#"
/* ===== std/cli (Stateless CLI flag helpers over nami_argc/nami_argv) ===== */

static bool nami_cli_matches_name(const char* flag_body, size_t body_len, const char* name) {
    return strlen(name) == body_len && strncmp(flag_body, name, body_len) == 0;
}

static inline bool hasFlag(nami_str_t name) {
    const char* target = name.ptr ? name.ptr : "";
    for (int i = 1; i < nami_argc; i++) {
        const char* a = nami_argv[i];
        if (strcmp(a, "--") == 0) break;
        if (strncmp(a, "--", 2) == 0 && a[2] != '\0') {
            const char* body = a + 2;
            const char* eq = strchr(body, '=');
            size_t blen = eq ? (size_t)(eq - body) : strlen(body);
            if (nami_cli_matches_name(body, blen, target)) return true;
        } else if (a[0] == '-' && a[1] != '\0') {
            const char* body = a + 1;
            const char* eq = strchr(body, '=');
            size_t blen = eq ? (size_t)(eq - body) : strlen(body);
            if (nami_cli_matches_name(body, blen, target)) return true;
        }
    }
    return false;
}

static inline nami_opt_string_t getFlag(nami_str_t name) {
    const char* target = name.ptr ? name.ptr : "";
    for (int i = 1; i < nami_argc; i++) {
        const char* a = nami_argv[i];
        if (strcmp(a, "--") == 0) break;
        const char* body = NULL;
        if (strncmp(a, "--", 2) == 0 && a[2] != '\0') {
            body = a + 2;
        } else if (a[0] == '-' && a[1] != '\0') {
            body = a + 1;
        } else {
            continue;
        }
        const char* eq = strchr(body, '=');
        size_t blen = eq ? (size_t)(eq - body) : strlen(body);
        if (!nami_cli_matches_name(body, blen, target)) continue;
        if (eq) {
            return (nami_opt_string_t){ .has_value = true, .value = nami_str_lit(eq + 1) };
        }
        if (i + 1 < nami_argc && nami_argv[i + 1][0] != '-') {
            return (nami_opt_string_t){ .has_value = true, .value = nami_str_lit(nami_argv[i + 1]) };
        }
        return (nami_opt_string_t){ .has_value = true, .value = nami_str_lit("true") };
    }
    return (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") };
}

static inline nami_arr_string_t positionalArgs(void) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    bool after_dd = false;
    for (int i = 1; i < nami_argc; i++) {
        const char* a = nami_argv[i];
        if (after_dd) {
            nami_arr_string_t_push(&out, nami_str_lit(a));
            continue;
        }
        if (strcmp(a, "--") == 0) {
            after_dd = true;
            continue;
        }
        if (strncmp(a, "--", 2) == 0 && a[2] != '\0') {
            if (!strchr(a + 2, '=') && i + 1 < nami_argc && nami_argv[i + 1][0] != '-') {
                i++;
            }
            continue;
        }
        if (a[0] == '-' && a[1] != '\0') {
            if (!strchr(a + 1, '=') && i + 1 < nami_argc && nami_argv[i + 1][0] != '-') {
                i++;
            }
            continue;
        }
        nami_arr_string_t_push(&out, nami_str_lit(a));
    }
    return out;
}
"#,
        );
        if emit_parse_flags {
            code.push_str(
                r#"
static inline nami_map_string_string_t parseFlags(void) {
    nami_map_string_string_t m = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    for (int i = 1; i < nami_argc; i++) {
        const char* a = nami_argv[i];
        if (strcmp(a, "--") == 0) break;
        const char* body = NULL;
        if (strncmp(a, "--", 2) == 0 && a[2] != '\0') {
            body = a + 2;
        } else if (a[0] == '-' && a[1] != '\0') {
            body = a + 1;
        } else {
            continue;
        }
        const char* eq = strchr(body, '=');
        if (eq) {
            size_t klen = (size_t)(eq - body);
            char* kbuf = NULL;
            nami_str_t k = nami_str_alloc(klen + 1, &kbuf);
            if (kbuf) {
                memcpy(kbuf, body, klen);
                kbuf[klen] = '\0';
            }
            nami_map_string_string_t_set(&m, k, nami_str_lit(eq + 1));
            nami_str_release(k);
        } else if (i + 1 < nami_argc && nami_argv[i + 1][0] != '-') {
            nami_map_string_string_t_set(&m, nami_str_lit(body), nami_str_lit(nami_argv[i + 1]));
            i++;
        } else {
            nami_map_string_string_t_set(&m, nami_str_lit(body), nami_str_lit("true"));
        }
    }
    return m;
}
"#,
            );
        }
        self.out.push_str(&code);
        self.out.push('\n');
    }
}
