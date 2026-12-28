pub const HTTP_RUNTIME_C: &str = concat!(
    include_str!("nami_net.h"),
    r#"

static inline nami_tuple_string_opt_error_t nami_http_err(const char* msg) {
    size_t n = strlen(msg);
    char* buf = NULL;
    nami_str_t s = nami_str_alloc(n + 1, &buf);
    if (buf) memcpy(buf, msg, n + 1);
    return (nami_tuple_string_opt_error_t){
        .v0 = nami_str_lit(""),
        .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = s } }
    };
}

static inline nami_tuple_string_opt_error_t nami_http_curl_fallback(
    const char* method,
    const char* url,
    const char* body,
    const char* content_type
) {
    if (!url || !*url) return nami_http_err("empty URL");
#ifdef _WIN32
    (void)method; (void)body; (void)content_type;
    return nami_http_err("HTTPS client fallback via POSIX popen/curl is not supported on Windows");
#else
    /* Safe single-quoted shell escaping via POSIX '\'' */
    size_t cap = strlen(url) * 4 + 256;
    if (body) cap += strlen(body) * 4;
    if (content_type) cap += strlen(content_type) * 4;
    char* cmd = (char*)malloc(cap);
    if (!cmd) return nami_http_err("out of memory");
    size_t pos = 0;
    const char* head = "curl -fsSL ";
    size_t hl = strlen(head);
    memcpy(cmd + pos, head, hl);
    pos += hl;
    if (strcmp(method, "POST") == 0) {
        const char* post_flag = "-X POST ";
        size_t pl = strlen(post_flag);
        memcpy(cmd + pos, post_flag, pl);
        pos += pl;
        if (content_type && *content_type) {
            if (strchr(content_type, '\r') || strchr(content_type, '\n')) {
                free(cmd);
                return nami_http_err("CRLF forbidden in Content-Type");
            }
            const char* hf = "-H 'Content-Type: ";
            size_t hfl = strlen(hf);
            memcpy(cmd + pos, hf, hfl);
            pos += hfl;
            for (const char* p = content_type; *p; p++) {
                if (*p == '\'') { memcpy(cmd + pos, "'\\''", 4); pos += 4; }
                else cmd[pos++] = *p;
            }
            cmd[pos++] = '\'';
            cmd[pos++] = ' ';
        }
        if (body) {
            const char* df = "--data-raw '";
            size_t dfl = strlen(df);
            memcpy(cmd + pos, df, dfl);
            pos += dfl;
            for (const char* p = body; *p; p++) {
                if (*p == '\'') { memcpy(cmd + pos, "'\\''", 4); pos += 4; }
                else cmd[pos++] = *p;
            }
            cmd[pos++] = '\'';
            cmd[pos++] = ' ';
        }
    }
    cmd[pos++] = '\'';
    for (const char* p = url; *p; p++) {
        if (*p == '\'') { memcpy(cmd + pos, "'\\''", 4); pos += 4; }
        else cmd[pos++] = *p;
    }
    cmd[pos++] = '\'';
    cmd[pos] = '\0';

    FILE* fp = popen(cmd, "r");
    free(cmd);
    if (!fp) return nami_http_err("failed to invoke curl for HTTPS");

    const size_t max_resp = (10u * 1024u * 1024u);
    size_t bcap = 4096, blen = 0;
    char* resp = (char*)malloc(bcap);
    if (!resp) { pclose(fp); return nami_http_err("out of memory"); }
    size_t nr;
    while ((nr = fread(resp + blen, 1, bcap - blen - 1, fp)) > 0) {
        blen += nr;
        if (blen > max_resp) {
            free(resp);
            pclose(fp);
            return nami_http_err("HTTPS response exceeded max body size");
        }
        if (bcap - blen - 1 < 512) {
            bcap *= 2;
            char* nresp = (char*)realloc(resp, bcap);
            if (!nresp) { free(resp); pclose(fp); return nami_http_err("out of memory"); }
            resp = nresp;
        }
    }
    int status = pclose(fp);
    if (status != 0) {
        free(resp);
        return nami_http_err("HTTPS request failed via curl");
    }
    char* out_buf = NULL;
    nami_str_t out = nami_str_alloc(blen + 1, &out_buf);
    if (out_buf) {
        if (blen > 0) memcpy(out_buf, resp, blen);
        out_buf[blen] = '\0';
    }
    free(resp);
    return (nami_tuple_string_opt_error_t){
        .v0 = out,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
#endif
}

static inline nami_tuple_string_opt_error_t nami_http_request(
    const char* method,
    const char* url,
    const char* body,
    const char* content_type
) {
    if (!url) return nami_http_err("invalid URL");
    if (strncmp(url, "https://", 8) == 0) {
        return nami_http_curl_fallback(method, url, body, content_type);
    }
    if (strncmp(url, "http://", 7) != 0) {
        return nami_http_err("URL must start with http:// or https://");
    }
    if (nami_net_init() != 0) {
        return nami_http_err("network initialization failed");
    }
    const char* rest = url + 7;
    const char* path = strchr(rest, '/');
    const char* host_end = path ? path : (rest + strlen(rest));
    if (!path) path = "/";
    const char* colon = (const char*)memchr(rest, ':', (size_t)(host_end - rest));
    char host[256];
    char port[16];
    if (colon) {
        size_t hlen = (size_t)(colon - rest);
        size_t plen = (size_t)(host_end - (colon + 1));
        if (hlen == 0 || hlen >= sizeof(host) || plen == 0 || plen >= sizeof(port)) {
            return nami_http_err("invalid host or port");
        }
        memcpy(host, rest, hlen); host[hlen] = '\0';
        memcpy(port, colon + 1, plen); port[plen] = '\0';
    } else {
        size_t hlen = (size_t)(host_end - rest);
        if (hlen == 0 || hlen >= sizeof(host)) return nami_http_err("invalid host");
        memcpy(host, rest, hlen); host[hlen] = '\0';
        memcpy(port, "80", 3);
    }

    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    struct addrinfo* res = NULL;
    if (getaddrinfo(host, port, &hints, &res) != 0) {
        return nami_http_err("DNS resolution failed");
    }
    nami_sock_t fd = NAMI_INVALID_SOCK;
    for (struct addrinfo* ai = res; ai != NULL; ai = ai->ai_next) {
        fd = socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
        if (!nami_sock_valid(fd)) continue;
        if (connect(fd, ai->ai_addr, (int)ai->ai_addrlen) == 0) break;
        nami_close_sock(fd);
        fd = NAMI_INVALID_SOCK;
    }
    freeaddrinfo(res);
    if (!nami_sock_valid(fd)) return nami_http_err("TCP connection failed");

    size_t body_len = body ? strlen(body) : 0;
    size_t req_cap = strlen(method) + strlen(path) + strlen(host) + (content_type ? strlen(content_type) : 0) + body_len + 256;
    char* req = (char*)malloc(req_cap);
    if (!req) { nami_close_sock(fd); return nami_http_err("out of memory"); }
    int req_len = 0;
    if (strcmp(method, "POST") == 0) {
        req_len = snprintf(
            req, req_cap,
            "POST %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\nContent-Type: %s\r\nContent-Length: %zu\r\n\r\n",
            path, host, content_type ? content_type : "application/octet-stream", body_len
        );
    } else {
        req_len = snprintf(
            req, req_cap,
            "GET %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\n\r\n",
            path, host
        );
    }
    size_t sent = 0;
    while (sent < (size_t)req_len) {
        long long n = (long long)nami_net_send(fd, req + sent, (size_t)req_len - sent, MSG_NOSIGNAL);
        if (n <= 0) { free(req); nami_close_sock(fd); return nami_http_err("send failed"); }
        sent += (size_t)n;
    }
    if (body_len > 0) {
        sent = 0;
        while (sent < body_len) {
            long long n = (long long)nami_net_send(fd, body + sent, body_len - sent, MSG_NOSIGNAL);
            if (n <= 0) { free(req); nami_close_sock(fd); return nami_http_err("send body failed"); }
            sent += (size_t)n;
        }
    }
    free(req);

    size_t rcap = 4096, rlen = 0;
    char* resp = (char*)malloc(rcap);
    if (!resp) { nami_close_sock(fd); return nami_http_err("out of memory"); }
    long long nr;
    while ((nr = (long long)nami_net_recv(fd, resp + rlen, rcap - rlen - 1, 0)) > 0) {
        rlen += (size_t)nr;
        if (rcap - rlen - 1 < 512) {
            rcap *= 2;
            char* nresp = (char*)realloc(resp, rcap);
            if (!nresp) { free(resp); nami_close_sock(fd); return nami_http_err("out of memory"); }
            resp = nresp;
        }
    }
    nami_close_sock(fd);
    resp[rlen] = '\0';
    const char* sep = strstr(resp, "\r\n\r\n");
    const char* payload = sep ? (sep + 4) : resp;
    size_t plen = rlen - (size_t)(payload - resp);
    char* out_buf = NULL;
    nami_str_t out = nami_str_alloc(plen + 1, &out_buf);
    if (out_buf) {
        if (plen > 0) memcpy(out_buf, payload, plen);
        out_buf[plen] = '\0';
    }
    free(resp);
    return (nami_tuple_string_opt_error_t){
        .v0 = out,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_string_opt_error_t httpGet(nami_str_t url) {
    return nami_http_request("GET", url.ptr, NULL, NULL);
}

static inline nami_tuple_string_opt_error_t httpPost(nami_str_t url, nami_str_t body, nami_str_t content_type) {
    return nami_http_request("POST", url.ptr, body.ptr, content_type.ptr);
}
"#
);

impl crate::CGenerator {
    pub(super) fn emit_http_client_ex_runtime(&mut self) {
        let code = r#"
/* ===== std/http client enhanced (httpRequest) ===== */
#ifndef _WIN32
#include <sys/time.h>
#endif

static inline nami_tuple_HttpClientResponse_opt_error_t nami_http_client_ex_err(const char* msg) {
    size_t n = strlen(msg);
    char* buf = NULL;
    nami_str_t s = nami_str_alloc(n + 1, &buf);
    if (buf) memcpy(buf, msg, n + 1);
    return (nami_tuple_HttpClientResponse_opt_error_t){
        .v0 = (HttpClientResponse){
            .status = 0,
            .headers = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 },
            .body = nami_str_lit(""),
            .bodyBytes = (nami_opt_arr_u8_t){ .has_value = false }
        },
        .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = s } }
    };
}

static inline nami_tuple_HttpClientResponse_opt_error_t nami_http_parse_raw_response(const char* raw, size_t rlen) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    const char* cur_raw = raw;
    size_t cur_len = rlen;
    const char* sep = NULL;
    int64_t status = 0;

    /* Skip intermediate 1xx informational responses (e.g., HTTP/1.1 100 Continue). */
    for (;;) {
        sep = strstr(cur_raw, "\r\n\r\n");
        const char* line_end = strstr(cur_raw, "\r\n");
        status = 0;
        if (line_end) {
            const char* sp = (const char*)memchr(cur_raw, ' ', (size_t)(line_end - cur_raw));
            if (sp) status = (int64_t)strtol(sp + 1, NULL, 10);
        }
        if (sep && status >= 100 && status < 200) {
            size_t adv = (size_t)((sep + 4) - cur_raw);
            if (adv >= cur_len) break;
            cur_raw += adv;
            cur_len -= adv;
            continue;
        }
        break;
    }

    const char* payload = sep ? (sep + 4) : cur_raw;
    size_t plen = cur_len - (size_t)(payload - cur_raw);
    const char* line_end = strstr(cur_raw, "\r\n");
    if (line_end) {
        const char* cur = line_end + 2;
        while (sep && cur < sep) {
            const char* next = strstr(cur, "\r\n");
            if (!next || next == cur) break;
            const char* colon = (const char*)memchr(cur, ':', (size_t)(next - cur));
            if (colon) {
                size_t klen = (size_t)(colon - cur);
                const char* vstart = colon + 1;
                while (vstart < next && (*vstart == ' ' || *vstart == '\t')) vstart++;
                const char* vend = next;
                while (vend > vstart && (vend[-1] == ' ' || vend[-1] == '\t')) vend--;
                size_t vlen = (size_t)(vend - vstart);
                char* kbuf = NULL;
                nami_str_t ks = nami_str_alloc(klen + 1, &kbuf);
                if (kbuf) { memcpy(kbuf, cur, klen); kbuf[klen] = '\0'; }
                char* vbuf = NULL;
                nami_str_t vs = nami_str_alloc(vlen + 1, &vbuf);
                if (vbuf) { memcpy(vbuf, vstart, vlen); vbuf[vlen] = '\0'; }
                nami_map_string_string_t_set(&hdrs, ks, vs);
                nami_str_release(ks);
                nami_str_release(vs);
            }
            cur = next + 2;
        }
    }
    char* out_buf = NULL;
    nami_str_t out = nami_str_alloc(plen + 1, &out_buf);
    if (out_buf) {
        if (plen > 0) memcpy(out_buf, payload, plen);
        out_buf[plen] = '\0';
    }
    nami_opt_arr_u8_t body_bytes = (nami_opt_arr_u8_t){ .has_value = false };
    if (plen > 0 && memchr(payload, '\0', plen) != NULL) {
        uint8_t* rawb = (uint8_t*)malloc(plen);
        if (rawb) {
            memcpy(rawb, payload, plen);
#ifdef NAMI_ARC_DEBUG
            nami_arc_live++;
#endif
            body_bytes.has_value = true;
            body_bytes.value = (nami_arr_u8_t){ .data = rawb, .length = (int64_t)plen, .cap = (int64_t)plen, .heap = true };
        }
    }
    return (nami_tuple_HttpClientResponse_opt_error_t){
        .v0 = (HttpClientResponse){
            .status = status,
            .headers = hdrs,
            .body = out,
            .bodyBytes = body_bytes
        },
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static void nami_shell_append_sq(char** buf, size_t* len, size_t* cap, const char* s) {
    size_t sl = strlen(s);
    size_t need = *len + sl * 4 + 4;
    if (need > *cap) {
        size_t ncap = (*cap == 0) ? 256 : *cap;
        while (ncap < need) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) return;
        *buf = nb;
        *cap = ncap;
    }
    (*buf)[(*len)++] = '\'';
    for (size_t i = 0; i < sl; i++) {
        if (s[i] == '\'') {
            memcpy(*buf + *len, "'\\''", 4);
            *len += 4;
        } else {
            (*buf)[(*len)++] = s[i];
        }
    }
    (*buf)[(*len)++] = '\'';
    (*buf)[*len] = '\0';
}

static void nami_shell_append_raw(char** buf, size_t* len, size_t* cap, const char* s) {
    size_t sl = strlen(s);
    size_t need = *len + sl + 1;
    if (need > *cap) {
        size_t ncap = (*cap == 0) ? 256 : *cap;
        while (ncap < need) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) return;
        *buf = nb;
        *cap = ncap;
    }
    memcpy(*buf + *len, s, sl);
    *len += sl;
    (*buf)[*len] = '\0';
}

static inline nami_tuple_HttpClientResponse_opt_error_t nami_http_client_ex_curl(HttpClientRequest req) {
#ifdef _WIN32
    (void)req;
    return nami_http_client_ex_err("HTTPS client fallback via POSIX popen/curl is not supported on Windows");
#else
    const char* method = (req.method.ptr && req.method.ptr[0]) ? req.method.ptr : "GET";
    const char* url = req.url.ptr ? req.url.ptr : "";
    if (!*url) return nami_http_client_ex_err("empty URL");
    char* cmd = NULL;
    size_t clen = 0, ccap = 0;
    nami_shell_append_raw(&cmd, &clen, &ccap, "curl -sS -i -X ");
    nami_shell_append_sq(&cmd, &clen, &ccap, method);
    if (req.timeoutMs > 0) {
        char tbuf[32];
        double secs = (double)req.timeoutMs / 1000.0;
        snprintf(tbuf, sizeof(tbuf), " --max-time %.3f", secs);
        nami_shell_append_raw(&cmd, &clen, &ccap, tbuf);
    }
    for (int64_t i = 0; i < req.headers.cap; i++) {
        if (req.headers.entries[i].state != 1) continue;
        const char* k = req.headers.entries[i].key.ptr ? req.headers.entries[i].key.ptr : "";
        const char* v = req.headers.entries[i].value.ptr ? req.headers.entries[i].value.ptr : "";
        /* Reject CR/LF in outgoing curl headers (CRLF injection defense). */
        if (strchr(k, '\r') || strchr(k, '\n') || strchr(v, '\r') || strchr(v, '\n')) {
            free(cmd);
            return nami_http_client_ex_err("CRLF forbidden in request header");
        }
        size_t hlen = strlen(k) + strlen(v) + 4;
        char* hline = (char*)malloc(hlen);
        if (hline) {
            snprintf(hline, hlen, "%s: %s", k, v);
            nami_shell_append_raw(&cmd, &clen, &ccap, " -H ");
            nami_shell_append_sq(&cmd, &clen, &ccap, hline);
            free(hline);
        }
    }
    char body_tmp_path[64];
    body_tmp_path[0] = '\0';
    if (req.bodyBytes.has_value && req.bodyBytes.value.data && req.bodyBytes.value.length > 0) {
        strcpy(body_tmp_path, "/tmp/nami_curl_body_XXXXXX");
        int tfd = mkstemp(body_tmp_path);
        if (tfd < 0) {
            free(cmd);
            return nami_http_client_ex_err("failed to create temp file for binary body");
        }
        size_t to_write = (size_t)req.bodyBytes.value.length;
        size_t wrote = 0;
        while (wrote < to_write) {
            ssize_t nw = write(tfd, req.bodyBytes.value.data + wrote, to_write - wrote);
            if (nw <= 0) {
                if (nw < 0 && errno == EINTR) continue;
                close(tfd);
                unlink(body_tmp_path);
                free(cmd);
                return nami_http_client_ex_err("failed to write binary body temp file");
            }
            wrote += (size_t)nw;
        }
        close(tfd);
        nami_shell_append_raw(&cmd, &clen, &ccap, " --data-binary @");
        nami_shell_append_sq(&cmd, &clen, &ccap, body_tmp_path);
    } else if (req.body.ptr && req.body.ptr[0] != '\0') {
        nami_shell_append_raw(&cmd, &clen, &ccap, " --data-raw ");
        nami_shell_append_sq(&cmd, &clen, &ccap, req.body.ptr);
    }
    nami_shell_append_raw(&cmd, &clen, &ccap, " -- ");
    nami_shell_append_sq(&cmd, &clen, &ccap, url);
    if (!cmd) {
        if (body_tmp_path[0]) unlink(body_tmp_path);
        return nami_http_client_ex_err("out of memory");
    }

    FILE* fp = popen(cmd, "r");
    free(cmd);
    if (!fp) {
        if (body_tmp_path[0]) unlink(body_tmp_path);
        return nami_http_client_ex_err("failed to invoke curl");
    }

    const size_t max_resp = (10u * 1024u * 1024u);
    size_t bcap = 4096, blen = 0;
    char* resp = (char*)malloc(bcap);
    if (!resp) {
        pclose(fp);
        if (body_tmp_path[0]) unlink(body_tmp_path);
        return nami_http_client_ex_err("out of memory");
    }
    size_t nr;
    while ((nr = fread(resp + blen, 1, bcap - blen - 1, fp)) > 0) {
        blen += nr;
        if (blen > max_resp) {
            free(resp);
            pclose(fp);
            if (body_tmp_path[0]) unlink(body_tmp_path);
            return nami_http_client_ex_err("HTTPS response exceeded max body size");
        }
        if (bcap - blen - 1 < 512) {
            bcap *= 2;
            char* nresp = (char*)realloc(resp, bcap);
            if (!nresp) {
                free(resp);
                pclose(fp);
                if (body_tmp_path[0]) unlink(body_tmp_path);
                return nami_http_client_ex_err("out of memory");
            }
            resp = nresp;
        }
    }
    int status = pclose(fp);
    if (body_tmp_path[0]) unlink(body_tmp_path);
    if (status != 0) {
        free(resp);
        return nami_http_client_ex_err("HTTPS request failed via curl");
    }
    resp[blen] = '\0';
    nami_tuple_HttpClientResponse_opt_error_t parsed = nami_http_parse_raw_response(resp, blen);
    free(resp);
    return parsed;
#endif
}

static inline nami_tuple_HttpClientResponse_opt_error_t httpRequest(HttpClientRequest req) {
    const char* method = (req.method.ptr && req.method.ptr[0]) ? req.method.ptr : "GET";
    const char* url = req.url.ptr ? req.url.ptr : "";
    if (!*url) return nami_http_client_ex_err("empty URL");
    if (strncmp(url, "https://", 8) == 0) {
        return nami_http_client_ex_curl(req);
    }
    if (strncmp(url, "http://", 7) != 0) {
        return nami_http_client_ex_err("URL must start with http:// or https://");
    }
    if (nami_net_init() != 0) {
        return nami_http_client_ex_err("network initialization failed");
    }
    const char* rest = url + 7;
    const char* path = strchr(rest, '/');
    const char* host_end = path ? path : (rest + strlen(rest));
    if (!path) path = "/";
    const char* colon = (const char*)memchr(rest, ':', (size_t)(host_end - rest));
    char host[256];
    char port[16];
    if (colon) {
        size_t hlen = (size_t)(colon - rest);
        size_t plen = (size_t)(host_end - (colon + 1));
        if (hlen == 0 || hlen >= sizeof(host) || plen == 0 || plen >= sizeof(port)) {
            return nami_http_client_ex_err("invalid host or port");
        }
        memcpy(host, rest, hlen); host[hlen] = '\0';
        memcpy(port, colon + 1, plen); port[plen] = '\0';
    } else {
        size_t hlen = (size_t)(host_end - rest);
        if (hlen == 0 || hlen >= sizeof(host)) return nami_http_client_ex_err("invalid host");
        memcpy(host, rest, hlen); host[hlen] = '\0';
        memcpy(port, "80", 3);
    }

    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;
    struct addrinfo* res = NULL;
    if (getaddrinfo(host, port, &hints, &res) != 0) {
        return nami_http_client_ex_err("DNS resolution failed");
    }
    nami_sock_t fd = NAMI_INVALID_SOCK;
    for (struct addrinfo* ai = res; ai != NULL; ai = ai->ai_next) {
        fd = socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
        if (!nami_sock_valid(fd)) continue;
        if (req.timeoutMs > 0) {
#ifdef _WIN32
            DWORD tv_ms = (DWORD)(req.timeoutMs > 0x7FFFFFFF ? 0x7FFFFFFF : req.timeoutMs);
            setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, (const char*)&tv_ms, sizeof(tv_ms));
            setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, (const char*)&tv_ms, sizeof(tv_ms));
#else
            struct timeval tv;
            tv.tv_sec = (time_t)(req.timeoutMs / 1000);
            tv.tv_usec = (suseconds_t)((req.timeoutMs % 1000) * 1000);
            setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
            setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
#endif
        }
        if (connect(fd, ai->ai_addr, (int)ai->ai_addrlen) == 0) break;
        nami_close_sock(fd);
        fd = NAMI_INVALID_SOCK;
    }
    freeaddrinfo(res);
    if (!nami_sock_valid(fd)) return nami_http_client_ex_err("TCP connection failed");

    const char* body = req.body.ptr ? req.body.ptr : "";
    size_t body_len = strlen(body);
    char* hdr_buf = NULL;
    size_t hlen = 0, hcap = 0;
    nami_shell_append_raw(&hdr_buf, &hlen, &hcap, method);
    nami_shell_append_raw(&hdr_buf, &hlen, &hcap, " ");
    nami_shell_append_raw(&hdr_buf, &hlen, &hcap, path);
    nami_shell_append_raw(&hdr_buf, &hlen, &hcap, " HTTP/1.1\r\nHost: ");
    nami_shell_append_raw(&hdr_buf, &hlen, &hcap, host);
    nami_shell_append_raw(&hdr_buf, &hlen, &hcap, "\r\nConnection: close\r\n");
    for (int64_t i = 0; i < req.headers.cap; i++) {
        if (req.headers.entries[i].state != 1) continue;
        const char* k = req.headers.entries[i].key.ptr ? req.headers.entries[i].key.ptr : "";
        const char* v = req.headers.entries[i].value.ptr ? req.headers.entries[i].value.ptr : "";
        nami_shell_append_raw(&hdr_buf, &hlen, &hcap, k);
        nami_shell_append_raw(&hdr_buf, &hlen, &hcap, ": ");
        nami_shell_append_raw(&hdr_buf, &hlen, &hcap, v);
        nami_shell_append_raw(&hdr_buf, &hlen, &hcap, "\r\n");
    }
    if (body_len > 0) {
        char cl[64];
        snprintf(cl, sizeof(cl), "Content-Length: %zu\r\n", body_len);
        nami_shell_append_raw(&hdr_buf, &hlen, &hcap, cl);
    }
    nami_shell_append_raw(&hdr_buf, &hlen, &hcap, "\r\n");
    if (!hdr_buf) { nami_close_sock(fd); return nami_http_client_ex_err("out of memory"); }

    size_t sent = 0;
    while (sent < hlen) {
        long long n = (long long)nami_net_send(fd, hdr_buf + sent, hlen - sent, MSG_NOSIGNAL);
        if (n <= 0) { free(hdr_buf); nami_close_sock(fd); return nami_http_client_ex_err("send failed"); }
        sent += (size_t)n;
    }
    free(hdr_buf);
    if (body_len > 0) {
        sent = 0;
        while (sent < body_len) {
            long long n = (long long)nami_net_send(fd, body + sent, body_len - sent, MSG_NOSIGNAL);
            if (n <= 0) { nami_close_sock(fd); return nami_http_client_ex_err("send body failed"); }
            sent += (size_t)n;
        }
    }

    size_t rcap = 4096, rlen = 0;
    char* resp = (char*)malloc(rcap);
    if (!resp) { nami_close_sock(fd); return nami_http_client_ex_err("out of memory"); }
    long long nr;
    while ((nr = (long long)nami_net_recv(fd, resp + rlen, rcap - rlen - 1, 0)) > 0) {
        rlen += (size_t)nr;
        if (rcap - rlen - 1 < 512) {
            rcap *= 2;
            char* nresp = (char*)realloc(resp, rcap);
            if (!nresp) { free(resp); nami_close_sock(fd); return nami_http_client_ex_err("out of memory"); }
            resp = nresp;
        }
    }
    nami_close_sock(fd);
    resp[rlen] = '\0';
    nami_tuple_HttpClientResponse_opt_error_t parsed = nami_http_parse_raw_response(resp, rlen);
    free(resp);
    return parsed;
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }

    pub(super) fn emit_http_server_runtime(&mut self) {
        self.out.push_str(include_str!("nami_net.h"));
        let code = r#"
#include <signal.h>
#include <time.h>
#ifndef _WIN32
#include <arpa/inet.h>
#include <sys/time.h>
#endif

#define NAMI_HTTP_MAX_HEADER_BYTES (64 * 1024)
#define NAMI_HTTP_MAX_BODY_BYTES (10 * 1024 * 1024)

static inline nami_str_t nami_http_srv_str(const char* p, size_t len) {
    if (len == 0) return nami_str_lit("");
    char* buf = NULL;
    nami_str_t s = nami_str_alloc(len + 1, &buf);
    if (buf) { memcpy(buf, p, len); buf[len] = '\0'; }
    return s;
}

static inline nami_str_t nami_http_srv_errno_str(int err) {
    const char* msg = strerror(err);
    return nami_http_srv_str(msg, strlen(msg));
}

static inline nami_tuple_bool_opt_error_t nami_http_srv_err(const char* msg) {
    return (nami_tuple_bool_opt_error_t){
        .v0 = false,
        .v1 = (nami_opt_error_t){
            .has_value = true,
            .value = (nami_error_t){ .message = nami_http_srv_str(msg, strlen(msg)) }
        }
    };
}

static inline bool nami_http_has_crlf(const char* s) {
    if (!s) return false;
    for (; *s; s++) {
        if (*s == '\r' || *s == '\n') return true;
    }
    return false;
}

static inline bool nami_http_eq_ci_n(const char* a, size_t alen, const char* b) {
    size_t blen = strlen(b);
    if (alen != blen) return false;
    for (size_t i = 0; i < alen; i++) {
        if (tolower((unsigned char)a[i]) != tolower((unsigned char)b[i])) return false;
    }
    return true;
}

static inline bool nami_http_valid_header_name(const char* s, size_t len) {
    if (len == 0) return false;
    for (size_t i = 0; i < len; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c <= 0x20 || c >= 0x7f) return false;
        if (strchr("()<>@,;:\\\"/[]?={}", (char)c) != NULL) return false;
    }
    return true;
}

static inline void nami_http_format_date(char* buf, size_t cap) {
    time_t now = time(NULL);
    struct tm tm_utc;
#ifdef _WIN32
    if (gmtime_s(&tm_utc, &now) != 0) { buf[0] = '\0'; return; }
#else
    if (!gmtime_r(&now, &tm_utc)) { buf[0] = '\0'; return; }
#endif
    if (strftime(buf, cap, "%a, %d %b %Y %H:%M:%S GMT", &tm_utc) == 0) {
        buf[0] = '\0';
    }
}

static inline const char* nami_http_reason(int64_t status) {
    switch (status) {
        case 200: return "OK";
        case 201: return "Created";
        case 204: return "No Content";
        case 301: return "Moved Permanently";
        case 302: return "Found";
        case 303: return "See Other";
        case 304: return "Not Modified";
        case 307: return "Temporary Redirect";
        case 308: return "Permanent Redirect";
        case 400: return "Bad Request";
        case 401: return "Unauthorized";
        case 403: return "Forbidden";
        case 404: return "Not Found";
        case 405: return "Method Not Allowed";
        case 408: return "Request Timeout";
        case 409: return "Conflict";
        case 413: return "Payload Too Large";
        case 415: return "Unsupported Media Type";
        case 422: return "Unprocessable Content";
        case 429: return "Too Many Requests";
        case 431: return "Request Header Fields Too Large";
        case 500: return "Internal Server Error";
        case 502: return "Bad Gateway";
        case 503: return "Service Unavailable";
        case 504: return "Gateway Timeout";
        default: return "Unknown";
    }
}

static inline HttpResponse nami_http_resp_init(int64_t status, nami_map_string_string_t hdrs, nami_str_t body) {
    return (HttpResponse){
        .status = status,
        .headers = hdrs,
        .body = body,
        .bodyBytes = (nami_opt_arr_u8_t){ .has_value = false },
        .setCookies = (nami_opt_arr_string_t){ .has_value = false },
        .rawHeaders = (nami_opt_arr_HttpHeader_t){ .has_value = false }
    };
}

static inline HttpResponse textResponse(int64_t status, nami_str_t body) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    nami_map_string_string_t_set(&hdrs, nami_str_lit("Content-Type"), nami_str_lit("text/plain; charset=utf-8"));
    return nami_http_resp_init(status, hdrs, nami_str_retain(body));
}

static inline HttpResponse jsonResponse(int64_t status, nami_str_t body) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    nami_map_string_string_t_set(&hdrs, nami_str_lit("Content-Type"), nami_str_lit("application/json; charset=utf-8"));
    return nami_http_resp_init(status, hdrs, nami_str_retain(body));
}

static inline HttpResponse statusResponse(int64_t status) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    return nami_http_resp_init(status, hdrs, nami_str_lit(""));
}

static inline HttpResponse bytesResponse(int64_t status, nami_str_t contentType, nami_arr_u8_t body) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    const char* ct = (contentType.ptr && !nami_http_has_crlf(contentType.ptr)) ? contentType.ptr : "application/octet-stream";
    nami_str_t ct_s = nami_http_srv_str(ct, strlen(ct));
    nami_map_string_string_t_set(&hdrs, nami_str_lit("Content-Type"), ct_s);
    nami_str_release(ct_s);
    HttpResponse resp = nami_http_resp_init(status, hdrs, nami_str_lit(""));
    resp.bodyBytes.has_value = true;
    resp.bodyBytes.value = nami_arr_u8_t_clone(body);
    return resp;
}

static inline HttpResponse htmlResponse(int64_t status, nami_str_t body) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    nami_map_string_string_t_set(&hdrs, nami_str_lit("Content-Type"), nami_str_lit("text/html; charset=utf-8"));
    return nami_http_resp_init(status, hdrs, nami_str_retain(body));
}

static inline HttpResponse redirectResponse(int64_t status, nami_str_t location) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    const char* loc = (location.ptr && location.ptr[0] != '\0' && !nami_http_has_crlf(location.ptr)) ? location.ptr : "/";
    nami_str_t loc_s = nami_http_srv_str(loc, strlen(loc));
    nami_map_string_string_t_set(&hdrs, nami_str_lit("Location"), loc_s);
    nami_str_release(loc_s);
    return nami_http_resp_init(status, hdrs, nami_str_lit(""));
}

static inline int nami_http_hex_digit(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static inline nami_tuple_string_opt_error_t nami_http_percent_decode_impl(const char* p, size_t len, bool plus_as_space) {
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(len + 1, &buf);
    if (!buf) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("percentDecode: out of memory") } }
        };
    }
    size_t o = 0;
    for (size_t i = 0; i < len; i++) {
        char c = p[i];
        if (plus_as_space && c == '+') {
            buf[o++] = ' ';
        } else if (c == '%') {
            if (i + 2 >= len) {
                nami_str_release(res);
                return (nami_tuple_string_opt_error_t){
                    .v0 = nami_str_lit(""),
                    .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("percentDecode: truncated escape") } }
                };
            }
            int hi = nami_http_hex_digit(p[i + 1]);
            int lo = nami_http_hex_digit(p[i + 2]);
            if (hi < 0 || lo < 0) {
                nami_str_release(res);
                return (nami_tuple_string_opt_error_t){
                    .v0 = nami_str_lit(""),
                    .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("percentDecode: invalid hex escape") } }
                };
            }
            buf[o++] = (char)((hi << 4) | lo);
            i += 2;
        } else {
            buf[o++] = c;
        }
    }
    buf[o] = '\0';
    return (nami_tuple_string_opt_error_t){
        .v0 = res,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_string_opt_error_t percentDecode(nami_str_t s) {
    const char* p = s.ptr ? s.ptr : "";
    return nami_http_percent_decode_impl(p, strlen(p), false);
}

static inline nami_map_string_string_t parseQuery(nami_str_t query) {
    nami_map_string_string_t m = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    const char* p = query.ptr ? query.ptr : "";
    if (*p == '?') p++;
    while (*p) {
        const char* amp = strchr(p, '&');
        size_t plen = amp ? (size_t)(amp - p) : strlen(p);
        if (plen > 0) {
            const char* eq = (const char*)memchr(p, '=', plen);
            size_t klen = eq ? (size_t)(eq - p) : plen;
            const char* vp = eq ? eq + 1 : "";
            size_t vlen = eq ? (plen - klen - 1) : 0;
            nami_tuple_string_opt_error_t kd = nami_http_percent_decode_impl(p, klen, true);
            nami_tuple_string_opt_error_t vd = nami_http_percent_decode_impl(vp, vlen, true);
            if (!kd.v1.has_value && !vd.v1.has_value) {
                nami_map_string_string_t_set(&m, kd.v0, vd.v0);
            }
            nami_str_release(kd.v0);
            nami_opt_error_t_release(&kd.v1);
            nami_str_release(vd.v0);
            nami_opt_error_t_release(&vd.v1);
        }
        if (!amp) break;
        p = amp + 1;
    }
    return m;
}

static inline nami_map_string_string_t parseFormUrlEncoded(nami_str_t body) {
    return parseQuery(body);
}

static inline nami_tuple_string_opt_error_t normalizeSafePath(nami_str_t rawPath) {
    const char* p = rawPath.ptr ? rawPath.ptr : "";
    nami_tuple_string_opt_error_t dec = nami_http_percent_decode_impl(p, strlen(p), false);
    if (dec.v1.has_value) return dec;
    const char* dp = dec.v0.ptr ? dec.v0.ptr : "";
    size_t dlen = strlen(dp);
    if (memchr(dp, '\0', dlen) != NULL || strchr(dp, '\\') != NULL) {
        nami_str_release(dec.v0);
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("normalizeSafePath: invalid character") } }
        };
    }
    /* Reject encoded null bytes (%00) by checking raw string too */
    for (size_t i = 0; p[i]; i++) {
        if (p[i] == '%' && p[i + 1] == '0' && p[i + 2] == '0') {
            nami_str_release(dec.v0);
            return (nami_tuple_string_opt_error_t){
                .v0 = nami_str_lit(""),
                .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("normalizeSafePath: null byte forbidden") } }
            };
        }
    }
    char* out = (char*)malloc(dlen + 2);
    if (!out) {
        nami_str_release(dec.v0);
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("normalizeSafePath: out of memory") } }
        };
    }
    size_t o = 0;
    size_t depth = 0;
    const char* s = dp;
    while (*s) {
        while (*s == '/') s++;
        if (!*s) break;
        const char* end = s;
        while (*end && *end != '/') end++;
        size_t slen = (size_t)(end - s);
        if (slen == 1 && s[0] == '.') {
            /* skip */
        } else if (slen == 2 && s[0] == '.' && s[1] == '.') {
            if (depth == 0) {
                free(out);
                nami_str_release(dec.v0);
                return (nami_tuple_string_opt_error_t){
                    .v0 = nami_str_lit(""),
                    .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("normalizeSafePath: path traversal forbidden") } }
                };
            }
            while (o > 0 && out[o - 1] != '/') o--;
            if (o > 0) o--;
            depth--;
        } else {
            out[o++] = '/';
            memcpy(out + o, s, slen);
            o += slen;
            depth++;
        }
        s = end;
    }
    if (o == 0) out[o++] = '/';
    out[o] = '\0';
    nami_str_release(dec.v0);
    nami_str_t norm = nami_http_srv_str(out, o);
    free(out);
    return (nami_tuple_string_opt_error_t){
        .v0 = norm,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_map_string_string_t parseCookies(nami_str_t headerValue) {
    nami_map_string_string_t m = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    const char* p = headerValue.ptr ? headerValue.ptr : "";
    while (*p) {
        while (*p == ' ' || *p == '\t' || *p == ';') p++;
        if (!*p) break;
        const char* semi = strchr(p, ';');
        size_t plen = semi ? (size_t)(semi - p) : strlen(p);
        const char* end = p + plen;
        while (end > p && (end[-1] == ' ' || end[-1] == '\t')) end--;
        plen = (size_t)(end - p);
        const char* eq = (const char*)memchr(p, '=', plen);
        if (eq && eq > p) {
            const char* ke = eq;
            while (ke > p && (ke[-1] == ' ' || ke[-1] == '\t')) ke--;
            const char* vs = eq + 1;
            while (vs < end && (*vs == ' ' || *vs == '\t')) vs++;
            nami_str_t ks = nami_http_srv_str(p, (size_t)(ke - p));
            nami_str_t val_s = nami_http_srv_str(vs, (size_t)(end - vs));
            nami_map_string_string_t_set(&m, ks, val_s);
            nami_str_release(ks);
            nami_str_release(val_s);
        }
        if (!semi) break;
        p = semi + 1;
    }
    return m;
}

static inline bool nami_cookie_part_bad(const char* s) {
    if (!s) return false;
    for (; *s; s++) {
        if (*s == '\r' || *s == '\n' || *s == ';') return true;
    }
    return false;
}

static inline bool nami_http_buf_append_str(char** buf, size_t* len, size_t* cap, const char* s) {
    size_t slen = strlen(s);
    if (*len + slen + 1 > *cap) {
        size_t ncap = *cap ? *cap * 2 : 128;
        while (ncap < *len + slen + 1) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) return false;
        *buf = nb;
        *cap = ncap;
    }
    memcpy(*buf + *len, s, slen);
    *len += slen;
    (*buf)[*len] = '\0';
    return true;
}

static inline nami_str_t formatSetCookie(nami_str_t name, nami_str_t value, CookieOptions opts) {
    const char* n = name.ptr ? name.ptr : "";
    const char* v = value.ptr ? value.ptr : "";
    if (!*n || nami_cookie_part_bad(n) || nami_cookie_part_bad(v)) {
        return nami_str_lit("");
    }
    char* buf = NULL;
    size_t len = 0, cap = 0;
    bool ok = nami_http_buf_append_str(&buf, &len, &cap, n)
        && nami_http_buf_append_str(&buf, &len, &cap, "=")
        && nami_http_buf_append_str(&buf, &len, &cap, v);
    const char* path = (opts.path.has_value && opts.path.value.ptr && opts.path.value.ptr[0]) ? opts.path.value.ptr : "/";
    if (ok && !nami_cookie_part_bad(path)) {
        ok = nami_http_buf_append_str(&buf, &len, &cap, "; Path=")
            && nami_http_buf_append_str(&buf, &len, &cap, path);
    }
    if (ok && opts.domain.has_value && opts.domain.value.ptr && opts.domain.value.ptr[0] && !nami_cookie_part_bad(opts.domain.value.ptr)) {
        ok = nami_http_buf_append_str(&buf, &len, &cap, "; Domain=")
            && nami_http_buf_append_str(&buf, &len, &cap, opts.domain.value.ptr);
    }
    if (ok && opts.maxAge.has_value) {
        char mbuf[64];
        snprintf(mbuf, sizeof(mbuf), "; Max-Age=%" PRId64, opts.maxAge.value);
        ok = nami_http_buf_append_str(&buf, &len, &cap, mbuf);
    }
    bool http_only = opts.httpOnly.has_value ? opts.httpOnly.value : true;
    if (ok && http_only) ok = nami_http_buf_append_str(&buf, &len, &cap, "; HttpOnly");
    if (ok && opts.secure.has_value && opts.secure.value) ok = nami_http_buf_append_str(&buf, &len, &cap, "; Secure");
    if (ok && opts.sameSite.has_value && opts.sameSite.value.ptr && opts.sameSite.value.ptr[0] && !nami_cookie_part_bad(opts.sameSite.value.ptr)) {
        ok = nami_http_buf_append_str(&buf, &len, &cap, "; SameSite=")
            && nami_http_buf_append_str(&buf, &len, &cap, opts.sameSite.value.ptr);
    }
    nami_str_t out = (ok && buf) ? nami_http_srv_str(buf, len) : nami_str_lit("");
    free(buf);
    return out;
}

#ifdef NAMI_HAS_CRYPTO_RUNTIME
static inline nami_str_t signCookie(nami_str_t value, nami_str_t secret) {
    nami_str_t payload = base64UrlEncode(value);
    nami_str_t sig = hmacSha256(secret, payload);
    size_t pl = payload.ptr ? strlen(payload.ptr) : 0;
    size_t sl = sig.ptr ? strlen(sig.ptr) : 0;
    char* buf = NULL;
    nami_str_t out = nami_str_alloc(pl + 1 + sl + 1, &buf);
    if (buf) {
        if (pl > 0) memcpy(buf, payload.ptr, pl);
        buf[pl] = '.';
        if (sl > 0) memcpy(buf + pl + 1, sig.ptr, sl);
        buf[pl + 1 + sl] = '\0';
    }
    nami_str_release(payload);
    nami_str_release(sig);
    return out;
}

static inline nami_tuple_string_opt_error_t verifySignedCookie(nami_str_t token, nami_str_t secret) {
    const char* tp = token.ptr ? token.ptr : "";
    const char* dot = strchr(tp, '.');
    if (!dot || dot == tp || dot[1] == '\0' || strchr(dot + 1, '.') != NULL) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("verifySignedCookie: invalid token format") } }
        };
    }
    nami_str_t payload = nami_http_srv_str(tp, (size_t)(dot - tp));
    nami_str_t given_sig = nami_http_srv_str(dot + 1, strlen(dot + 1));
    nami_str_t expected_sig = hmacSha256(secret, payload);
    bool valid = constantTimeEq(given_sig, expected_sig);
    nami_str_release(given_sig);
    nami_str_release(expected_sig);
    if (!valid) {
        nami_str_release(payload);
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("verifySignedCookie: invalid signature") } }
        };
    }
    nami_tuple_string_opt_error_t decoded = base64UrlDecode(payload);
    nami_str_release(payload);
    return decoded;
}
#endif

static inline const uint8_t* nami_memmem(const uint8_t* hay, size_t hlen, const uint8_t* needle, size_t nlen) {
    if (nlen == 0) return hay;
    if (hlen < nlen) return NULL;
    for (size_t i = 0; i <= hlen - nlen; i++) {
        if (hay[i] == needle[0] && memcmp(hay + i, needle, nlen) == 0) {
            return hay + i;
        }
    }
    return NULL;
}

static inline nami_str_t nami_extract_param(const char* hdr, const char* param) {
    const char* p = hdr;
    while (*p) {
        while (*p == ' ' || *p == '\t' || *p == ';') p++;
        if (!*p) break;
        const char* semi = strchr(p, ';');
        size_t len = semi ? (size_t)(semi - p) : strlen(p);
        const char* eq = (const char*)memchr(p, '=', len);
        if (eq) {
            const char* ke = eq;
            while (ke > p && (ke[-1] == ' ' || ke[-1] == '\t')) ke--;
            if (nami_http_eq_ci_n(p, (size_t)(ke - p), param)) {
                const char* vs = eq + 1;
                const char* ve = p + len;
                while (vs < ve && (*vs == ' ' || *vs == '\t')) vs++;
                while (ve > vs && (ve[-1] == ' ' || ve[-1] == '\t')) ve--;
                if (ve - vs >= 2 && vs[0] == '"' && ve[-1] == '"') {
                    vs++;
                    ve--;
                }
                return nami_http_srv_str(vs, (size_t)(ve - vs));
            }
        }
        if (!semi) break;
        p = semi + 1;
    }
    return nami_str_lit("");
}

#define NAMI_HTTP_MAX_MULTIPART_PARTS 64

static inline nami_tuple_arr_FormPart_opt_error_t parseMultipart(nami_str_t contentType, nami_arr_u8_t body) {
    nami_arr_FormPart_t empty = (nami_arr_FormPart_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    /* Enforce maxBodyBytes BEFORE any memory allocation. */
    if (body.length < 0 || (size_t)body.length > NAMI_HTTP_MAX_BODY_BYTES) {
        return (nami_tuple_arr_FormPart_opt_error_t){
            .v0 = empty,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("parseMultipart: payload too large") } }
        };
    }
    const char* ct = contentType.ptr ? contentType.ptr : "";
    nami_str_t bval = nami_extract_param(ct, "boundary");
    if (!bval.ptr || bval.ptr[0] == '\0' || strlen(bval.ptr) > 200) {
        nami_str_release(bval);
        return (nami_tuple_arr_FormPart_opt_error_t){
            .v0 = empty,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("parseMultipart: missing or invalid boundary") } }
        };
    }
    char delim[208];
    size_t dlen = (size_t)snprintf(delim, sizeof(delim), "--%s", bval.ptr);
    nami_str_release(bval);

    const uint8_t* data = body.data ? body.data : (const uint8_t*)"";
    size_t blen = (size_t)body.length;
    const uint8_t* cur = nami_memmem(data, blen, (const uint8_t*)delim, dlen);
    if (!cur) {
        return (nami_tuple_arr_FormPart_opt_error_t){
            .v0 = empty,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("parseMultipart: boundary not found") } }
        };
    }

    int64_t part_cap = 0;
    int64_t part_len = 0;
    FormPart* parts = NULL;

    for (;;) {
        cur += dlen;
        size_t rem = blen - (size_t)(cur - data);
        if (rem >= 2 && cur[0] == '-' && cur[1] == '-') break; /* closing boundary */
        if (rem >= 2 && cur[0] == '\r' && cur[1] == '\n') { cur += 2; rem -= 2; }
        else break;

        const uint8_t* hdr_end = nami_memmem(cur, rem, (const uint8_t*)"\r\n\r\n", 4);
        if (!hdr_end) break;

        /* Parse part headers */
        size_t phlen = (size_t)(hdr_end - cur);
        char* phbuf = (char*)malloc(phlen + 1);
        if (!phbuf) break;
        memcpy(phbuf, cur, phlen);
        phbuf[phlen] = '\0';

        nami_str_t p_name = nami_str_lit("");
        nami_opt_string_t p_filename = (nami_opt_string_t){ .has_value = false };
        nami_opt_string_t p_ct = (nami_opt_string_t){ .has_value = false };

        char* line = phbuf;
        while (*line) {
            char* nl = strstr(line, "\r\n");
            if (nl) *nl = '\0';
            char* col = strchr(line, ':');
            if (col) {
                *col = '\0';
                const char* val = col + 1;
                while (*val == ' ' || *val == '\t') val++;
                if (nami_http_eq_ci_n(line, strlen(line), "content-disposition")) {
                    nami_str_release(p_name);
                    p_name = nami_extract_param(val, "name");
                    nami_str_t fn = nami_extract_param(val, "filename");
                    if (fn.ptr && fn.ptr[0] != '\0') {
                        if (p_filename.has_value) nami_str_release(p_filename.value);
                        p_filename.has_value = true;
                        p_filename.value = fn;
                    } else {
                        nami_str_release(fn);
                    }
                } else if (nami_http_eq_ci_n(line, strlen(line), "content-type")) {
                    if (p_ct.has_value) nami_str_release(p_ct.value);
                    p_ct.has_value = true;
                    p_ct.value = nami_http_srv_str(val, strlen(val));
                }
            }
            if (!nl) break;
            line = nl + 2;
        }
        free(phbuf);

        const uint8_t* pdata = hdr_end + 4;
        size_t p_rem = blen - (size_t)(pdata - data);
        char next_delim[212];
        size_t ndlen = (size_t)snprintf(next_delim, sizeof(next_delim), "\r\n%s", delim);
        const uint8_t* next_b = nami_memmem(pdata, p_rem, (const uint8_t*)next_delim, ndlen);
        if (!next_b) {
            nami_str_release(p_name);
            nami_opt_string_t_release(&p_filename);
            nami_opt_string_t_release(&p_ct);
            break;
        }
        /* Enforce max parts limit BEFORE allocating/growing FormPart array */
        if (part_len >= NAMI_HTTP_MAX_MULTIPART_PARTS) {
            nami_str_release(p_name);
            nami_opt_string_t_release(&p_filename);
            nami_opt_string_t_release(&p_ct);
            nami_arr_FormPart_t arr = (nami_arr_FormPart_t){ .data = parts, .length = part_len, .cap = part_cap, .heap = (parts != NULL) };
            nami_arr_FormPart_t_free(&arr);
            return (nami_tuple_arr_FormPart_opt_error_t){
                .v0 = empty,
                .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("parseMultipart: too many parts") } }
            };
        }
        size_t payload_len = (size_t)(next_b - pdata);
        uint8_t* payload_buf = NULL;
        if (payload_len > 0) {
            payload_buf = (uint8_t*)malloc(payload_len);
            if (!payload_buf) {
                nami_str_release(p_name);
                nami_opt_string_t_release(&p_filename);
                nami_opt_string_t_release(&p_ct);
                nami_arr_FormPart_t arr = (nami_arr_FormPart_t){ .data = parts, .length = part_len, .cap = part_cap, .heap = (parts != NULL) };
                nami_arr_FormPart_t_free(&arr);
                return (nami_tuple_arr_FormPart_opt_error_t){
                    .v0 = empty,
                    .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("parseMultipart: out of memory") } }
                };
            }
            memcpy(payload_buf, pdata, payload_len);
#ifdef NAMI_ARC_DEBUG
            nami_arc_live++;
#endif
        }
        if (part_len == part_cap) {
            int64_t ncap = part_cap ? part_cap * 2 : 4;
            if (ncap > NAMI_HTTP_MAX_MULTIPART_PARTS) ncap = NAMI_HTTP_MAX_MULTIPART_PARTS;
            bool first_alloc = (parts == NULL);
            FormPart* np = (FormPart*)realloc(parts, (size_t)ncap * sizeof(FormPart));
            if (!np) {
                free(payload_buf);
                nami_str_release(p_name);
                nami_opt_string_t_release(&p_filename);
                nami_opt_string_t_release(&p_ct);
                nami_arr_FormPart_t arr = (nami_arr_FormPart_t){ .data = parts, .length = part_len, .cap = part_cap, .heap = (parts != NULL) };
                nami_arr_FormPart_t_free(&arr);
                return (nami_tuple_arr_FormPart_opt_error_t){
                    .v0 = empty,
                    .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("parseMultipart: out of memory") } }
                };
            }
            if (first_alloc) {
#ifdef NAMI_ARC_DEBUG
                nami_arc_live++;
#endif
            }
            parts = np;
            part_cap = ncap;
        }
        parts[part_len++] = (FormPart){
            .name = p_name,
            .filename = p_filename,
            .contentType = p_ct,
            .data = (nami_arr_u8_t){ .data = payload_buf, .length = (int64_t)payload_len, .cap = (int64_t)payload_len, .heap = (payload_buf != NULL) }
        };
        cur = next_b + 2; /* points to delim */
    }
    return (nami_tuple_arr_FormPart_opt_error_t){
        .v0 = (nami_arr_FormPart_t){ .data = parts, .length = part_len, .cap = part_cap, .heap = (parts != NULL) },
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline bool nami_http_send_all(nami_sock_t fd, const char* buf, size_t len) {
    size_t sent = 0;
    while (sent < len) {
        long long n = (long long)nami_net_send(fd, buf + sent, len - sent, MSG_NOSIGNAL);
        if (n < 0) {
            if (nami_net_last_errno() == EINTR) continue;
            return false;
        }
        if (n == 0) return false;
        sent += (size_t)n;
    }
    return true;
}

static inline void nami_http_send_simple(nami_sock_t fd, int64_t status, const char* body) {
    size_t blen = strlen(body);
    char hdr[256];
    int hlen = snprintf(
        hdr, sizeof(hdr),
        "HTTP/1.1 %" PRId64 " %s\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: %zu\r\nConnection: close\r\n\r\n",
        status, nami_http_reason(status), blen
    );
    if (hlen > 0) nami_http_send_all(fd, hdr, (size_t)hlen);
    if (blen > 0) nami_http_send_all(fd, body, blen);
}

static inline bool nami_http_parse_cl(const char* val, size_t* out_len) {
    if (!val || *val == '\0') return false;
    while (*val == ' ' || *val == '\t') val++;
    if (*val == '\0' || *val == '-') return false;
    size_t acc = 0;
    bool any = false;
    while (*val >= '0' && *val <= '9') {
        any = true;
        size_t d = (size_t)(*val - '0');
        if (acc > (SIZE_MAX - d) / 10) return false;
        acc = acc * 10 + d;
        val++;
    }
    while (*val == ' ' || *val == '\t') val++;
    if (!any || *val != '\0') return false;
    *out_len = acc;
    return true;
}

#define NAMI_HTTP_MAX_CONNS 1024
#define NAMI_HTTP_IDLE_MS 5000
#define NAMI_HTTP_MAX_REQS 1000

static inline int64_t nami_http_now_ms(void) {
#ifdef _WIN32
    return (int64_t)GetTickCount64();
#else
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000 + (int64_t)(ts.tv_nsec / 1000000);
#endif
}

static inline void nami_http_set_nonblock(nami_sock_t fd) {
    (void)nami_set_nonblock(fd);
}

static inline bool nami_http_str_has_ci(const char* hay, const char* needle) {
    if (!hay || !needle) return false;
    size_t nlen = strlen(needle);
    for (const char* p = hay; *p; p++) {
        size_t i = 0;
        while (i < nlen && p[i] && tolower((unsigned char)p[i]) == tolower((unsigned char)needle[i])) {
            i++;
        }
        if (i == nlen) return true;
    }
    return false;
}

typedef struct {
    size_t max_header_bytes;
    size_t max_body_bytes;
    int64_t idle_timeout_ms;
    int64_t read_timeout_ms;
    int64_t shutdown_timeout_ms;
    bool capture_body_bytes;
} nami_http_server_cfg_t;

static volatile sig_atomic_t nami_http_stop = 0;

static void nami_http_on_signal(int sig) {
    (void)sig;
    nami_http_stop = 1;
}

#ifdef _WIN32
static BOOL WINAPI nami_http_win_ctrl(DWORD ctrl) {
    if (ctrl == CTRL_C_EVENT || ctrl == CTRL_BREAK_EVENT || ctrl == CTRL_CLOSE_EVENT) {
        nami_http_stop = 1;
        return TRUE;
    }
    return FALSE;
}
#endif

static inline void nami_http_install_signals(void) {
    nami_http_stop = 0;
#ifdef _WIN32
    SetConsoleCtrlHandler(nami_http_win_ctrl, TRUE);
    signal(SIGINT, nami_http_on_signal);
    signal(SIGTERM, nami_http_on_signal);
#else
    struct sigaction sa;
    memset(&sa, 0, sizeof(sa));
    sa.sa_handler = nami_http_on_signal;
    sigemptyset(&sa.sa_mask);
    sa.sa_flags = 0;
    sigaction(SIGINT, &sa, NULL);
    sigaction(SIGTERM, &sa, NULL);
#endif
}

/* Returns: 0 = need more data, 1 = decoded, -1 = 400 malformed, -2 = 413 too large */
static inline int nami_http_decode_chunked(
    const char* src,
    size_t avail,
    size_t max_bytes,
    uint8_t** out_buf,
    size_t* out_len,
    size_t* out_consumed
) {
    size_t pos = 0;
    size_t total = 0;
    size_t cap = 0;
    uint8_t* dst = NULL;

    for (;;) {
        const char* crlf = (const char*)memchr(src + pos, '\r', avail - pos);
        while (crlf && (size_t)(crlf - src) + 1 < avail && crlf[1] != '\n') {
            crlf = (const char*)memchr(crlf + 1, '\r', avail - (size_t)(crlf + 1 - src));
        }
        if (!crlf || (size_t)(crlf - src) + 1 >= avail) {
            free(dst);
            return 0; /* wait for chunk size line */
        }
        size_t line_end = (size_t)(crlf - src);
        /* Parse hex chunk size (allow optional ;extension) */
        size_t chunk_size = 0;
        bool any_hex = false;
        size_t p = pos;
        while (p < line_end) {
            unsigned char c = (unsigned char)src[p];
            if (c == ';' || c == ' ' || c == '\t') break;
            int d = -1;
            if (c >= '0' && c <= '9') d = c - '0';
            else if (c >= 'a' && c <= 'f') d = c - 'a' + 10;
            else if (c >= 'A' && c <= 'F') d = c - 'A' + 10;
            else { free(dst); return -1; }
            any_hex = true;
            if (chunk_size > (SIZE_MAX - (size_t)d) / 16) { free(dst); return -1; }
            chunk_size = chunk_size * 16 + (size_t)d;
            p++;
        }
        if (!any_hex) { free(dst); return -1; }
        /* If trailing whitespace without ';', reject stray chars */
        if (p < line_end && src[p] != ';') {
            while (p < line_end && (src[p] == ' ' || src[p] == '\t')) p++;
            if (p < line_end && src[p] != ';') { free(dst); return -1; }
        }
        pos = line_end + 2;

        if (chunk_size == 0) {
            /* Consume optional trailers until empty CRLF */
            for (;;) {
                if (avail - pos < 2) { free(dst); return 0; }
                if (src[pos] == '\r' && src[pos + 1] == '\n') {
                    pos += 2;
                    *out_buf = dst;
                    *out_len = total;
                    *out_consumed = pos;
                    return 1;
                }
                const char* tr = (const char*)memchr(src + pos, '\r', avail - pos);
                while (tr && (size_t)(tr - src) + 1 < avail && tr[1] != '\n') {
                    tr = (const char*)memchr(tr + 1, '\r', avail - (size_t)(tr + 1 - src));
                }
                if (!tr || (size_t)(tr - src) + 1 >= avail) { free(dst); return 0; }
                pos = (size_t)(tr - src) + 2;
            }
        }

        if (chunk_size > max_bytes || total > max_bytes - chunk_size) {
            free(dst);
            return -2;
        }
        if (avail - pos < chunk_size + 2) {
            free(dst);
            return 0; /* wait for chunk payload + CRLF */
        }
        if (src[pos + chunk_size] != '\r' || src[pos + chunk_size + 1] != '\n') {
            free(dst);
            return -1;
        }
        if (total + chunk_size > cap) {
            size_t ncap = cap ? cap * 2 : 1024;
            while (ncap < total + chunk_size) ncap *= 2;
            uint8_t* nd = (uint8_t*)realloc(dst, ncap);
            if (!nd) { free(dst); return -1; }
            dst = nd;
            cap = ncap;
        }
        memcpy(dst + total, src + pos, chunk_size);
        total += chunk_size;
        pos += chunk_size + 2;
    }
}

typedef struct nami_http_conn {
    nami_sock_t fd;
    char* rbuf;
    size_t rlen;
    size_t rcap;
    char* wbuf;
    size_t wlen;
    size_t wsent;
    size_t wcap;
    bool keep_alive;
    bool close_after_write;
    int req_count;
    int64_t last_active_ms;
    bool want_write;
    char remote_addr[64];
} nami_http_conn_t;

static inline void nami_http_conn_free(nami_http_conn_t* c) {
    if (nami_sock_valid(c->fd)) nami_close_sock(c->fd);
    free(c->rbuf);
    free(c->wbuf);
    c->fd = NAMI_INVALID_SOCK;
    c->rbuf = NULL;
    c->wbuf = NULL;
    c->rlen = c->rcap = 0;
    c->wlen = c->wsent = c->wcap = 0;
}

static inline bool nami_http_wbuf_append(nami_http_conn_t* c, const char* data, size_t n) {
    if (n == 0) return true;
    if (c->wlen + n > c->wcap) {
        size_t ncap = c->wcap ? c->wcap * 2 : 512;
        while (ncap < c->wlen + n) ncap *= 2;
        char* nw = (char*)realloc(c->wbuf, ncap);
        if (!nw) return false;
        c->wbuf = nw;
        c->wcap = ncap;
    }
    memcpy(c->wbuf + c->wlen, data, n);
    c->wlen += n;
    return true;
}

static inline void nami_http_queue_simple(nami_http_conn_t* c, int64_t status, const char* body, bool close_conn) {
    size_t blen = strlen(body);
    char hdr[256];
    int hlen = snprintf(
        hdr, sizeof(hdr),
        "HTTP/1.1 %" PRId64 " %s\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: %zu\r\nConnection: %s\r\n\r\n",
        status, nami_http_reason(status), blen, close_conn ? "close" : "keep-alive"
    );
    if (hlen > 0) nami_http_wbuf_append(c, hdr, (size_t)hlen);
    if (blen > 0) nami_http_wbuf_append(c, body, blen);
    c->close_after_write = close_conn;
}

static inline void nami_http_format_peer(nami_sock_t fd, char out[64]) {
    out[0] = '\0';
    struct sockaddr_storage ss;
    socklen_t slen = (socklen_t)sizeof(ss);
    if (getpeername(fd, (struct sockaddr*)&ss, &slen) != 0) return;
    if (ss.ss_family == AF_INET) {
        struct sockaddr_in* s4 = (struct sockaddr_in*)&ss;
        inet_ntop(AF_INET, &s4->sin_addr, out, 64);
    } else if (ss.ss_family == AF_INET6) {
        struct sockaddr_in6* s6 = (struct sockaddr_in6*)&ss;
        inet_ntop(AF_INET6, &s6->sin6_addr, out, 64);
    }
}

/* Returns: 0 = need more data, 1 = response queued, -1 = fatal error/close */
static inline int nami_http_try_process(
    nami_http_conn_t* c,
    const nami_http_server_cfg_t* cfg,
    nami_fn_HttpRequest_to_HttpResponse_t handler
) {
    if (c->rlen == 0) return 0;
    c->rbuf[c->rlen] = '\0';
    char* header_end = strstr(c->rbuf, "\r\n\r\n");
    if (!header_end) {
        /* Reject embedded NUL bytes inside the header block immediately (avoid stalling until timeout/431). */
        if (memchr(c->rbuf, '\0', c->rlen) != NULL) {
            nami_http_queue_simple(c, 400, "Bad Request\n", true);
            return 1;
        }
        if (c->rlen >= cfg->max_header_bytes) {
            nami_http_queue_simple(c, 431, "Request Header Fields Too Large\n", true);
            return 1;
        }
        return 0;
    }

    size_t hdr_len = (size_t)(header_end - c->rbuf);
    if (hdr_len >= cfg->max_header_bytes) {
        nami_http_queue_simple(c, 431, "Request Header Fields Too Large\n", true);
        return 1;
    }

    /* Reject bare LF inside header block (HTTP request smuggling defense). */
    for (size_t hi = 0; hi < hdr_len; hi++) {
        if (c->rbuf[hi] == '\n' && (hi == 0 || c->rbuf[hi - 1] != '\r')) {
            nami_http_queue_simple(c, 400, "Bad Request\n", true);
            return 1;
        }
    }

    /* Scan request line and headers without mutating buffer until full request arrives. */
    size_t content_len = 0;
    bool has_cl = false;
    bool bad_cl = false;
    bool cl_too_large = false;
    bool has_te = false;
    bool te_chunked = false;
    bool te_bad = false;
    bool has_host = false;
    bool is_http10 = false;
    bool conn_close = false;
    bool conn_keep = false;
    bool bad_hdr = false;

    const char* first_crlf = strstr(c->rbuf, "\r\n");
    if (!first_crlf || first_crlf > header_end) {
        nami_http_queue_simple(c, 400, "Bad Request\n", true);
        return 1;
    }
    const char* sp1 = (const char*)memchr(c->rbuf, ' ', (size_t)(first_crlf - c->rbuf));
    const char* sp2 = sp1 ? (const char*)memchr(sp1 + 1, ' ', (size_t)(first_crlf - (sp1 + 1))) : NULL;
    if (!sp1 || !sp2 || sp1 == c->rbuf || sp2 == sp1 + 1) {
        nami_http_queue_simple(c, 400, "Bad Request\n", true);
        return 1;
    }
    size_t vlen = (size_t)(first_crlf - (sp2 + 1));
    if (vlen >= 8 && strncmp(sp2 + 1, "HTTP/1.0", 8) == 0) is_http10 = true;

    const char* scan = first_crlf + 2;
    while (scan < header_end) {
        const char* next = strstr(scan, "\r\n");
        if (!next || next > header_end) next = header_end;
        /* Reject obs-fold (line starting with SP/HTAB) */
        if (scan < next && (*scan == ' ' || *scan == '\t')) {
            bad_hdr = true;
            break;
        }
        const char* colon = (const char*)memchr(scan, ':', (size_t)(next - scan));
        if (!colon || colon == scan || !nami_http_valid_header_name(scan, (size_t)(colon - scan))) {
            bad_hdr = true;
            break;
        }
        size_t klen = (size_t)(colon - scan);
        const char* val = colon + 1;
        while (val < next && (*val == ' ' || *val == '\t')) val++;
        const char* vend = next;
        while (vend > val && (vend[-1] == ' ' || vend[-1] == '\t')) vend--;
        size_t slen = (size_t)(vend - val);

        if (nami_http_eq_ci_n(scan, klen, "content-length")) {
            char tmp_cl[64];
            if (slen >= sizeof(tmp_cl)) {
                bad_cl = true;
            } else {
                memcpy(tmp_cl, val, slen);
                tmp_cl[slen] = '\0';
                size_t parsed = 0;
                if (!nami_http_parse_cl(tmp_cl, &parsed)) bad_cl = true;
                else if (has_cl && parsed != content_len) bad_cl = true;
                else {
                    has_cl = true;
                    content_len = parsed;
                    if (content_len > cfg->max_body_bytes) cl_too_large = true;
                }
            }
        } else if (nami_http_eq_ci_n(scan, klen, "transfer-encoding")) {
            has_te = true;
            if (nami_http_eq_ci_n(val, slen, "chunked")) te_chunked = true;
            else te_bad = true;
        } else if (nami_http_eq_ci_n(scan, klen, "connection")) {
            char tmp_conn[64];
            size_t cl = slen < sizeof(tmp_conn) - 1 ? slen : sizeof(tmp_conn) - 1;
            memcpy(tmp_conn, val, cl);
            tmp_conn[cl] = '\0';
            if (nami_http_str_has_ci(tmp_conn, "close")) conn_close = true;
            if (nami_http_str_has_ci(tmp_conn, "keep-alive")) conn_keep = true;
        } else if (nami_http_eq_ci_n(scan, klen, "host")) {
            has_host = true;
        }
        scan = next + 2;
    }

    if (bad_hdr || (!is_http10 && !has_host) || (has_te && has_cl) || te_bad || bad_cl) {
        nami_http_queue_simple(c, 400, "Bad Request\n", true);
        return 1;
    }
    if (cl_too_large) {
        nami_http_queue_simple(c, 413, "Payload Too Large\n", true);
        return 1;
    }

    uint8_t* decoded_chunked = NULL;
    size_t body_len = content_len;
    const uint8_t* body_src = (const uint8_t*)(c->rbuf + hdr_len + 4);
    size_t req_total = 0;

    /* Handle Transfer-Encoding: chunked BEFORE req_total content-length check. */
    if (te_chunked) {
        size_t consumed = 0;
        int cr = nami_http_decode_chunked(
            c->rbuf + hdr_len + 4,
            c->rlen - (hdr_len + 4),
            cfg->max_body_bytes,
            &decoded_chunked,
            &body_len,
            &consumed
        );
        if (cr == 0) return 0;
        if (cr == -2) {
            nami_http_queue_simple(c, 413, "Payload Too Large\n", true);
            return 1;
        }
        if (cr < 0) {
            nami_http_queue_simple(c, 400, "Bad Request\n", true);
            return 1;
        }
        body_src = decoded_chunked;
        req_total = hdr_len + 4 + consumed;
    } else {
        req_total = hdr_len + 4 + content_len;
        if (c->rlen < req_total) {
            return 0; /* wait for remaining body bytes */
        }
    }

    /* Full request is available; now parse in-place. */
    char* m_end = (char*)sp1;
    char* t_end = (char*)sp2;
    char* fl_end = (char*)first_crlf;
    *m_end = '\0';
    *t_end = '\0';
    *fl_end = '\0';

    const char* method_c = c->rbuf;
    bool is_head_req = (strcmp(method_c, "HEAD") == 0);
    const char* target_c = sp1 + 1;
    const char* qmark = strchr(target_c, '?');
    nami_str_t method_s = nami_http_srv_str(method_c, strlen(method_c));
    nami_str_t path_s = qmark
        ? nami_http_srv_str(target_c, (size_t)(qmark - target_c))
        : nami_http_srv_str(target_c, strlen(target_c));
    nami_str_t query_s = qmark
        ? nami_http_srv_str(qmark + 1, strlen(qmark + 1))
        : nami_str_lit("");

    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    char* line = fl_end + 2;
    while (line < header_end) {
        char* next = strstr(line, "\r\n");
        if (!next || next > header_end) next = header_end;
        *next = '\0';
        char* colon = strchr(line, ':');
        if (colon && colon > line) {
            *colon = '\0';
            char* key = line;
            for (char* p = key; *p; p++) *p = (char)tolower((unsigned char)*p);
            char* val = colon + 1;
            while (*val == ' ' || *val == '\t') val++;
            char* vend = val + strlen(val);
            while (vend > val && (vend[-1] == ' ' || vend[-1] == '\t')) vend--;
            *vend = '\0';
            nami_str_t ks = nami_http_srv_str(key, strlen(key));
            nami_str_t vs = nami_http_srv_str(val, strlen(val));
            nami_opt_string_t prev_opt = nami_map_string_string_t_get(hdrs, ks);
            if (prev_opt.has_value) {
                nami_str_t prev = prev_opt.value;
                const char* sep = (strcmp(key, "cookie") == 0) ? "; " : ", ";
                size_t pl = prev.ptr ? strlen(prev.ptr) : 0;
                size_t sepl = strlen(sep);
                size_t vl = strlen(val);
                char* joined = NULL;
                nami_str_t js = nami_str_alloc(pl + sepl + vl + 1, &joined);
                if (joined) {
                    if (pl > 0) memcpy(joined, prev.ptr, pl);
                    memcpy(joined + pl, sep, sepl);
                    if (vl > 0) memcpy(joined + pl + sepl, val, vl);
                    joined[pl + sepl + vl] = '\0';
                    nami_map_string_string_t_set(&hdrs, ks, js);
                    nami_str_release(js);
                }
            } else {
                nami_map_string_string_t_set(&hdrs, ks, vs);
            }
            nami_str_release(ks);
            nami_str_release(vs);
        }
        line = next + 2;
    }

    nami_str_t body_s = nami_str_lit("");
    nami_opt_arr_u8_t body_bytes_opt = (nami_opt_arr_u8_t){ .has_value = false };
    if (body_len > 0) {
        bool has_nul = (memchr(body_src, '\0', body_len) != NULL);
        char* bbuf = NULL;
        body_s = nami_str_alloc(body_len + 1, &bbuf);
        if (!bbuf) {
            free(decoded_chunked);
            nami_str_release(method_s);
            nami_str_release(path_s);
            nami_str_release(query_s);
            nami_map_string_string_t_free(&hdrs);
            nami_http_queue_simple(c, 500, "Internal Server Error\n", true);
            return 1;
        }
        memcpy(bbuf, body_src, body_len);
        bbuf[body_len] = '\0';
        /* Avoid double allocation on hot path (e.g. JSON echo): only populate bodyBytes when needed. */
        if (cfg->capture_body_bytes || has_nul) {
            uint8_t* rawb = (uint8_t*)malloc(body_len);
            if (rawb) {
                memcpy(rawb, body_src, body_len);
#ifdef NAMI_ARC_DEBUG
                nami_arc_live++;
#endif
                body_bytes_opt.has_value = true;
                body_bytes_opt.value = (nami_arr_u8_t){
                    .data = rawb,
                    .length = (int64_t)body_len,
                    .cap = (int64_t)body_len,
                    .heap = true
                };
            }
        }
    }
    free(decoded_chunked);

    /* Consume this request from rbuf, keeping any pipelined bytes. */
    size_t leftover = c->rlen - req_total;
    if (leftover > 0) memmove(c->rbuf, c->rbuf + req_total, leftover);
    c->rlen = leftover;
    c->req_count++;

    bool keep_alive = is_http10 ? conn_keep : !conn_close;
    if (c->req_count >= NAMI_HTTP_MAX_REQS) keep_alive = false;
    c->keep_alive = keep_alive;

    nami_opt_string_t remote_opt = (nami_opt_string_t){ .has_value = false };
    if (c->remote_addr[0] != '\0') {
        remote_opt.has_value = true;
        remote_opt.value = nami_http_srv_str(c->remote_addr, strlen(c->remote_addr));
    }

    HttpRequest req = (HttpRequest){
        .method = method_s,
        .path = path_s,
        .query = query_s,
        .headers = hdrs,
        .body = body_s,
        .bodyBytes = body_bytes_opt,
        .remoteAddr = remote_opt
    };
    HttpResponse resp = handler.call(handler.env, req);
    HttpRequest_release(&req);

    const char* bptr = resp.body.ptr ? resp.body.ptr : "";
    size_t blen = strlen(bptr);
    if (resp.bodyBytes.has_value) {
        bptr = resp.bodyBytes.value.data ? (const char*)resp.bodyBytes.value.data : "";
        blen = (resp.bodyBytes.value.length > 0) ? (size_t)resp.bodyBytes.value.length : 0;
    }

    bool no_body_status = (resp.status == 204 || resp.status == 304);
    bool emit_body = (!no_body_status && !is_head_req && blen > 0);
    char date_buf[64];
    nami_http_format_date(date_buf, sizeof(date_buf));

    char status_line[288];
    int slen = 0;
    if (no_body_status) {
        /* RFC 9110: omit Content-Length on 204 / 304 responses. */
        if (date_buf[0] != '\0') {
            slen = snprintf(
                status_line, sizeof(status_line),
                "HTTP/1.1 %" PRId64 " %s\r\nDate: %s\r\nConnection: %s\r\n",
                resp.status, nami_http_reason(resp.status), date_buf, keep_alive ? "keep-alive" : "close"
            );
        } else {
            slen = snprintf(
                status_line, sizeof(status_line),
                "HTTP/1.1 %" PRId64 " %s\r\nConnection: %s\r\n",
                resp.status, nami_http_reason(resp.status), keep_alive ? "keep-alive" : "close"
            );
        }
    } else {
        /* RFC 9110: keep original Content-Length on HEAD without emitting body. */
        if (date_buf[0] != '\0') {
            slen = snprintf(
                status_line, sizeof(status_line),
                "HTTP/1.1 %" PRId64 " %s\r\nDate: %s\r\nContent-Length: %zu\r\nConnection: %s\r\n",
                resp.status, nami_http_reason(resp.status), date_buf, blen, keep_alive ? "keep-alive" : "close"
            );
        } else {
            slen = snprintf(
                status_line, sizeof(status_line),
                "HTTP/1.1 %" PRId64 " %s\r\nContent-Length: %zu\r\nConnection: %s\r\n",
                resp.status, nami_http_reason(resp.status), blen, keep_alive ? "keep-alive" : "close"
            );
        }
    }
    c->wlen = 0;
    c->wsent = 0;
    c->close_after_write = !keep_alive;
    bool ok = slen > 0 && nami_http_wbuf_append(c, status_line, (size_t)slen);
    if (ok && resp.headers.entries) {
        for (int64_t i = 0; i < resp.headers.cap && ok; i++) {
            if (resp.headers.entries[i].state != 1) continue;
            const char* k = resp.headers.entries[i].key.ptr;
            const char* v = resp.headers.entries[i].value.ptr;
            /* Drop any response header entry containing CR or LF (CRLF injection defense). */
            if (nami_http_has_crlf(k) || nami_http_has_crlf(v)) continue;
            if (!nami_http_wbuf_append(c, k, strlen(k))
                || !nami_http_wbuf_append(c, ": ", 2)
                || !nami_http_wbuf_append(c, v, strlen(v))
                || !nami_http_wbuf_append(c, "\r\n", 2)) {
                ok = false;
            }
        }
    }
    if (ok && resp.rawHeaders.has_value && resp.rawHeaders.value.data) {
        for (int64_t i = 0; i < resp.rawHeaders.value.length && ok; i++) {
            const char* k = resp.rawHeaders.value.data[i].name.ptr;
            const char* v = resp.rawHeaders.value.data[i].value.ptr;
            if (!k || !v || nami_http_has_crlf(k) || nami_http_has_crlf(v)) continue;
            if (!nami_http_wbuf_append(c, k, strlen(k))
                || !nami_http_wbuf_append(c, ": ", 2)
                || !nami_http_wbuf_append(c, v, strlen(v))
                || !nami_http_wbuf_append(c, "\r\n", 2)) {
                ok = false;
            }
        }
    }
    if (ok && resp.setCookies.has_value && resp.setCookies.value.data) {
        for (int64_t i = 0; i < resp.setCookies.value.length && ok; i++) {
            const char* cv = resp.setCookies.value.data[i].ptr;
            if (!cv || nami_http_has_crlf(cv)) continue;
            if (!nami_http_wbuf_append(c, "Set-Cookie: ", 12)
                || !nami_http_wbuf_append(c, cv, strlen(cv))
                || !nami_http_wbuf_append(c, "\r\n", 2)) {
                ok = false;
            }
        }
    }
    if (ok) ok = nami_http_wbuf_append(c, "\r\n", 2);
    if (ok && emit_body) ok = nami_http_wbuf_append(c, bptr, blen);
    HttpResponse_release(&resp);
    return ok ? 1 : -1;
}

static inline nami_http_server_cfg_t nami_http_default_cfg(void) {
    return (nami_http_server_cfg_t){
        .max_header_bytes = NAMI_HTTP_MAX_HEADER_BYTES,
        .max_body_bytes = NAMI_HTTP_MAX_BODY_BYTES,
        .idle_timeout_ms = NAMI_HTTP_IDLE_MS,
        .read_timeout_ms = 10000,
        .shutdown_timeout_ms = 5000,
        .capture_body_bytes = false
    };
}

static inline nami_tuple_bool_opt_error_t nami_serve_impl(
    const char* host_c,
    int64_t port,
    bool reuse_port,
    int64_t backlog,
    const nami_http_server_cfg_t* cfg,
    nami_fn_HttpRequest_to_HttpResponse_t handler
) {
    if (port < 0 || port > 65535) return nami_http_srv_err("invalid port");
#ifdef _WIN32
    if (reuse_port) return nami_http_srv_err("SO_REUSEPORT is not supported on Windows");
#else
  #ifndef SO_REUSEPORT
    if (reuse_port) return nami_http_srv_err("SO_REUSEPORT is not supported on this platform");
  #endif
#endif
    int bl = (backlog <= 0) ? 128 : (backlog > 0x7FFFFFFF ? 0x7FFFFFFF : (int)backlog);
    if (nami_net_init() != 0) return nami_http_srv_err("network initialization failed");
#ifndef _WIN32
    signal(SIGPIPE, SIG_IGN);
#endif
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%" PRId64, port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_STREAM;
    hints.ai_flags = AI_PASSIVE;
    struct addrinfo* res = NULL;
    int gai = getaddrinfo((host_c && host_c[0]) ? host_c : NULL, port_str, &hints, &res);
    if (gai != 0 || !res) {
        return nami_http_srv_err("address resolution failed");
    }
    nami_sock_t listen_fd = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (!nami_sock_valid(listen_fd)) {
        int err = nami_net_last_errno();
        freeaddrinfo(res);
        nami_str_t em = nami_http_srv_errno_str(err);
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } } };
    }
    int yes = 1;
#ifdef _WIN32
    /* On Windows, SO_REUSEADDR allows hijacking an active port; use SO_EXCLUSIVEADDRUSE for reusePort=false. */
    setsockopt(listen_fd, SOL_SOCKET, SO_EXCLUSIVEADDRUSE, (const char*)&yes, sizeof(yes));
#else
    setsockopt(listen_fd, SOL_SOCKET, SO_REUSEADDR, (const char*)&yes, sizeof(yes));
  #ifdef SO_REUSEPORT
    if (reuse_port) {
        if (setsockopt(listen_fd, SOL_SOCKET, SO_REUSEPORT, (const char*)&yes, sizeof(yes)) < 0) {
            int err = nami_net_last_errno();
            nami_close_sock(listen_fd);
            freeaddrinfo(res);
            nami_str_t em = nami_http_srv_errno_str(err);
            return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } } };
        }
    }
  #endif
#endif
    if (bind(listen_fd, res->ai_addr, (int)res->ai_addrlen) < 0) {
        int err = nami_net_last_errno();
        nami_close_sock(listen_fd);
        freeaddrinfo(res);
        nami_str_t em = nami_http_srv_errno_str(err);
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } } };
    }
    freeaddrinfo(res);
    if (listen(listen_fd, bl) < 0) {
        int err = nami_net_last_errno();
        nami_close_sock(listen_fd);
        nami_str_t em = nami_http_srv_errno_str(err);
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } } };
    }
    nami_http_set_nonblock(listen_fd);

#if defined(NAMI_HAS_EPOLL) || defined(NAMI_HAS_KQUEUE)
    int conn_cap = 1024;
    const int conn_max_cap = 65536;
    nami_http_conn_t* conns = (nami_http_conn_t*)calloc((size_t)conn_cap, sizeof(nami_http_conn_t));
    if (!conns) {
        nami_close_sock(listen_fd);
        return nami_http_srv_err("out of memory");
    }
    for (int i = 0; i < conn_cap; i++) conns[i].fd = NAMI_INVALID_SOCK;

  #if defined(NAMI_HAS_EPOLL)
    int epfd = epoll_create1(EPOLL_CLOEXEC);
    if (epfd < 0) {
        free(conns);
        nami_close_sock(listen_fd);
        return nami_http_srv_err("epoll_create1 failed");
    }
    struct epoll_event ev_listen;
    memset(&ev_listen, 0, sizeof(ev_listen));
    ev_listen.events = EPOLLIN;
    ev_listen.data.u64 = UINT64_MAX;
    if (epoll_ctl(epfd, EPOLL_CTL_ADD, listen_fd, &ev_listen) < 0) {
        close(epfd);
        free(conns);
        nami_close_sock(listen_fd);
        return nami_http_srv_err("epoll_ctl ADD listen failed");
    }
    const int max_ev = 256;
    struct epoll_event events[256];
  #else
    int kqfd = kqueue();
    if (kqfd < 0) {
        free(conns);
        nami_close_sock(listen_fd);
        return nami_http_srv_err("kqueue failed");
    }
    struct kevent kev_listen;
    EV_SET(&kev_listen, (uintptr_t)listen_fd, EVFILT_READ, EV_ADD | EV_ENABLE, 0, 0, (void*)(uintptr_t)UINTPTR_MAX);
    if (kevent(kqfd, &kev_listen, 1, NULL, 0, NULL) < 0) {
        close(kqfd);
        free(conns);
        nami_close_sock(listen_fd);
        return nami_http_srv_err("kevent ADD listen failed");
    }
    const int max_ev = 256;
    struct kevent events[256];
  #endif

    int64_t last_sweep_ms = nami_http_now_ms();
    int free_hint = 0;
    bool stopping = false;
    int64_t stop_deadline_ms = 0;
    nami_http_install_signals();

    for (;;) {
        if (nami_http_stop && !stopping) {
            stopping = true;
            stop_deadline_ms = nami_http_now_ms() + cfg->shutdown_timeout_ms;
  #if defined(NAMI_HAS_EPOLL)
            epoll_ctl(epfd, EPOLL_CTL_DEL, listen_fd, NULL);
  #else
            struct kevent kev_del;
            EV_SET(&kev_del, (uintptr_t)listen_fd, EVFILT_READ, EV_DELETE, 0, 0, NULL);
            kevent(kqfd, &kev_del, 1, NULL, 0, NULL);
  #endif
            nami_close_sock(listen_fd);
            listen_fd = NAMI_INVALID_SOCK;
        }
        if (stopping) {
            int active = 0;
            for (int i = 0; i < conn_cap; i++) {
                if (nami_sock_valid(conns[i].fd)) {
                    if (conns[i].wlen > conns[i].wsent) active++;
                    else {
  #if defined(NAMI_HAS_EPOLL)
                        epoll_ctl(epfd, EPOLL_CTL_DEL, conns[i].fd, NULL);
  #endif
                        nami_http_conn_free(&conns[i]);
                    }
                }
            }
            if (active == 0 || nami_http_now_ms() >= stop_deadline_ms) break;
        }
  #if defined(NAMI_HAS_EPOLL)
        int wait_ms = stopping ? 50 : 1000;
        int n = epoll_wait(epfd, events, max_ev, wait_ms);
  #else
        struct timespec kq_ts;
        kq_ts.tv_sec = stopping ? 0 : 1;
        kq_ts.tv_nsec = stopping ? 50000000L : 0L;
        int n = kevent(kqfd, NULL, 0, events, max_ev, &kq_ts);
  #endif
        if (n < 0) {
            if (nami_net_last_errno() == EINTR) continue;
            break;
        }
        int64_t now = nami_http_now_ms();

        for (int e_i = 0; e_i < n; e_i++) {
  #if defined(NAMI_HAS_EPOLL)
            uint64_t tag = events[e_i].data.u64;
            uint32_t ev_bits = events[e_i].events;
            bool is_listen = (tag == UINT64_MAX);
            bool ev_err = (ev_bits & EPOLLERR) != 0;
            bool ev_hup = (ev_bits & EPOLLHUP) != 0;
            bool ev_in = (ev_bits & EPOLLIN) != 0;
            bool ev_out = (ev_bits & EPOLLOUT) != 0;
            int idx = is_listen ? -1 : (int)tag;
  #else
            uintptr_t tag = (uintptr_t)events[e_i].udata;
            bool is_listen = (tag == (uintptr_t)UINTPTR_MAX);
            bool ev_err = (events[e_i].flags & EV_ERROR) != 0;
            bool ev_hup = (events[e_i].flags & EV_EOF) != 0;
            bool ev_in = (events[e_i].filter == EVFILT_READ);
            bool ev_out = (events[e_i].filter == EVFILT_WRITE);
            int idx = is_listen ? -1 : (int)tag;
  #endif
            if (is_listen) {
                for (;;) {
                    nami_sock_t cfd = accept(listen_fd, NULL, NULL);
                    if (!nami_sock_valid(cfd)) {
                        int aerr = nami_net_last_errno();
                        if (nami_net_would_block(aerr)) break;
                        if (aerr == EINTR) continue;
                        break;
                    }
                    int slot = -1;
                    for (int k = 0; k < conn_cap; k++) {
                        int cand = (free_hint + k) % conn_cap;
                        if (!nami_sock_valid(conns[cand].fd)) {
                            slot = cand;
                            free_hint = (cand + 1) % conn_cap;
                            break;
                        }
                    }
                    if (slot < 0 && conn_cap < conn_max_cap) {
                        int new_cap = conn_cap * 2;
                        if (new_cap > conn_max_cap) new_cap = conn_max_cap;
                        nami_http_conn_t* nc = (nami_http_conn_t*)realloc(conns, (size_t)new_cap * sizeof(nami_http_conn_t));
                        if (nc) {
                            memset(&nc[conn_cap], 0, (size_t)(new_cap - conn_cap) * sizeof(nami_http_conn_t));
                            for (int k = conn_cap; k < new_cap; k++) nc[k].fd = NAMI_INVALID_SOCK;
                            conns = nc;
                            slot = conn_cap;
                            free_hint = (slot + 1) % new_cap;
                            conn_cap = new_cap;
                        }
                    }
                    if (slot < 0) {
                        nami_close_sock(cfd);
                        continue;
                    }
                    nami_http_set_nonblock(cfd);
                    int one = 1;
                    setsockopt(cfd, IPPROTO_TCP, TCP_NODELAY, (const char*)&one, sizeof(one));
                    conns[slot].fd = cfd;
                    conns[slot].rcap = 4096;
                    conns[slot].rbuf = (char*)malloc(conns[slot].rcap);
                    conns[slot].rlen = 0;
                    conns[slot].wlen = conns[slot].wsent = 0;
                    conns[slot].keep_alive = true;
                    conns[slot].close_after_write = false;
                    conns[slot].req_count = 0;
                    conns[slot].last_active_ms = now;
                    conns[slot].want_write = false;
                    nami_http_format_peer(cfd, conns[slot].remote_addr);
                    if (!conns[slot].rbuf) {
                        nami_http_conn_free(&conns[slot]);
                        continue;
                    }
  #if defined(NAMI_HAS_EPOLL)
                    struct epoll_event cev;
                    memset(&cev, 0, sizeof(cev));
                    cev.events = EPOLLIN;
                    cev.data.u64 = (uint64_t)slot;
                    if (epoll_ctl(epfd, EPOLL_CTL_ADD, cfd, &cev) < 0) {
                        nami_http_conn_free(&conns[slot]);
                    }
  #else
                    struct kevent cev;
                    EV_SET(&cev, (uintptr_t)cfd, EVFILT_READ, EV_ADD | EV_ENABLE, 0, 0, (void*)(uintptr_t)slot);
                    if (kevent(kqfd, &cev, 1, NULL, 0, NULL) < 0) {
                        nami_http_conn_free(&conns[slot]);
                    }
  #endif
                }
                continue;
            }

            if (idx < 0 || idx >= conn_cap) continue;
            nami_http_conn_t* c = &conns[idx];
            if (!nami_sock_valid(c->fd)) continue;
            if (ev_err || (ev_hup && !ev_in)) {
  #if defined(NAMI_HAS_EPOLL)
                epoll_ctl(epfd, EPOLL_CTL_DEL, c->fd, NULL);
  #endif
                nami_http_conn_free(c);
                continue;
            }
            bool close_conn = false;
            if (ev_in && c->wlen == c->wsent) {
                bool drop = false;
                for (;;) {
                    if (c->rcap - c->rlen - 1 < 1024) {
                        size_t ncap = c->rcap * 2;
                        if (ncap > cfg->max_header_bytes + cfg->max_body_bytes + 4096) {
                            drop = true;
                            break;
                        }
                        char* nr = (char*)realloc(c->rbuf, ncap);
                        if (!nr) { drop = true; break; }
                        c->rbuf = nr;
                        c->rcap = ncap;
                    }
                    long long nr = (long long)nami_net_recv(c->fd, c->rbuf + c->rlen, c->rcap - c->rlen - 1, 0);
                    if (nr > 0) {
                        c->rlen += (size_t)nr;
                        c->last_active_ms = now;
                    } else if (nr == 0) {
                        drop = true;
                        break;
                    } else {
                        int rerr = nami_net_last_errno();
                        if (nami_net_would_block(rerr)) break;
                        if (rerr == EINTR) continue;
                        drop = true;
                        break;
                    }
                }
                if (drop && c->rlen == 0) {
                    close_conn = true;
                } else {
                    int pr = nami_http_try_process(c, cfg, handler);
                    if (pr < 0) {
                        close_conn = true;
                    } else if (pr > 0) {
                        while (c->wsent < c->wlen) {
                            long long s = (long long)nami_net_send(c->fd, c->wbuf + c->wsent, c->wlen - c->wsent, MSG_NOSIGNAL);
                            if (s > 0) {
                                c->wsent += (size_t)s;
                                c->last_active_ms = now;
                            } else {
                                int serr = nami_net_last_errno();
                                if (s < 0 && serr == EINTR) continue;
                                if (s < 0 && nami_net_would_block(serr)) break;
                                close_conn = true;
                                break;
                            }
                        }
                        if (!close_conn && c->wsent == c->wlen) {
                            c->wlen = c->wsent = 0;
                            if (c->close_after_write) close_conn = true;
                        }
                    }
                }
            } else if (ev_out && c->wlen > c->wsent) {
                while (c->wsent < c->wlen) {
                    long long s = (long long)nami_net_send(c->fd, c->wbuf + c->wsent, c->wlen - c->wsent, MSG_NOSIGNAL);
                    if (s > 0) {
                        c->wsent += (size_t)s;
                        c->last_active_ms = now;
                    } else {
                        int serr = nami_net_last_errno();
                        if (s < 0 && serr == EINTR) continue;
                        if (s < 0 && nami_net_would_block(serr)) break;
                        close_conn = true;
                        break;
                    }
                }
                if (!close_conn && c->wsent == c->wlen) {
                    c->wlen = c->wsent = 0;
                    if (c->close_after_write) close_conn = true;
                }
            }

            if (close_conn) {
  #if defined(NAMI_HAS_EPOLL)
                epoll_ctl(epfd, EPOLL_CTL_DEL, c->fd, NULL);
  #endif
                nami_http_conn_free(c);
                continue;
            }
            bool need_write = (c->wlen > c->wsent);
            if (need_write != c->want_write) {
                c->want_write = need_write;
  #if defined(NAMI_HAS_EPOLL)
                struct epoll_event cev;
                memset(&cev, 0, sizeof(cev));
                cev.events = need_write ? EPOLLOUT : EPOLLIN;
                cev.data.u64 = (uint64_t)idx;
                epoll_ctl(epfd, EPOLL_CTL_MOD, c->fd, &cev);
  #else
                struct kevent ch[2];
                if (need_write) {
                    EV_SET(&ch[0], (uintptr_t)c->fd, EVFILT_READ, EV_DISABLE, 0, 0, (void*)(uintptr_t)idx);
                    EV_SET(&ch[1], (uintptr_t)c->fd, EVFILT_WRITE, EV_ADD | EV_ENABLE, 0, 0, (void*)(uintptr_t)idx);
                } else {
                    EV_SET(&ch[0], (uintptr_t)c->fd, EVFILT_WRITE, EV_DELETE, 0, 0, (void*)(uintptr_t)idx);
                    EV_SET(&ch[1], (uintptr_t)c->fd, EVFILT_READ, EV_ENABLE, 0, 0, (void*)(uintptr_t)idx);
                }
                kevent(kqfd, ch, 2, NULL, 0, NULL);
  #endif
            }
        }

        if (now - last_sweep_ms >= 1000) {
            last_sweep_ms = now;
            for (int i = 0; i < conn_cap; i++) {
                if (!nami_sock_valid(conns[i].fd)) continue;
                int64_t limit = (conns[i].rlen > 0) ? cfg->read_timeout_ms : cfg->idle_timeout_ms;
                if (now - conns[i].last_active_ms > limit) {
  #if defined(NAMI_HAS_EPOLL)
                    epoll_ctl(epfd, EPOLL_CTL_DEL, conns[i].fd, NULL);
  #endif
                    nami_http_conn_free(&conns[i]);
                }
            }
        }
    }

    for (int i = 0; i < conn_cap; i++) nami_http_conn_free(&conns[i]);
    free(conns);
  #if defined(NAMI_HAS_EPOLL)
    close(epfd);
  #else
    close(kqfd);
  #endif
    if (nami_sock_valid(listen_fd)) nami_close_sock(listen_fd);
    return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
#else
    nami_http_conn_t* conns = (nami_http_conn_t*)calloc(NAMI_HTTP_MAX_CONNS, sizeof(nami_http_conn_t));
    nami_pollfd_t* pfds = (nami_pollfd_t*)malloc((NAMI_HTTP_MAX_CONNS + 1) * sizeof(nami_pollfd_t));
    if (!conns || !pfds) {
        free(conns);
        free(pfds);
        nami_close_sock(listen_fd);
        return nami_http_srv_err("out of memory");
    }
    for (int i = 0; i < NAMI_HTTP_MAX_CONNS; i++) conns[i].fd = NAMI_INVALID_SOCK;

    bool stopping = false;
    int64_t stop_deadline_ms = 0;
    nami_http_install_signals();

    for (;;) {
        if (nami_http_stop && !stopping) {
            stopping = true;
            stop_deadline_ms = nami_http_now_ms() + cfg->shutdown_timeout_ms;
            if (nami_sock_valid(listen_fd)) {
                nami_close_sock(listen_fd);
                listen_fd = NAMI_INVALID_SOCK;
            }
        }
        int nfds = 0;
        if (!stopping && nami_sock_valid(listen_fd)) {
            pfds[nfds].fd = listen_fd;
            pfds[nfds].events = POLLIN;
            pfds[nfds].revents = 0;
            nfds++;
        }

        int map_idx[NAMI_HTTP_MAX_CONNS + 1];
        int active_writes = 0;
        for (int i = 0; i < NAMI_HTTP_MAX_CONNS; i++) {
            if (!nami_sock_valid(conns[i].fd)) continue;
            if (stopping && conns[i].wlen == conns[i].wsent) {
                nami_http_conn_free(&conns[i]);
                continue;
            }
            if (conns[i].wlen > conns[i].wsent) active_writes++;
            pfds[nfds].fd = conns[i].fd;
            pfds[nfds].events = (conns[i].wlen > conns[i].wsent) ? POLLOUT : POLLIN;
            pfds[nfds].revents = 0;
            map_idx[nfds] = i;
            nfds++;
        }
        if (stopping && (active_writes == 0 || nami_http_now_ms() >= stop_deadline_ms)) break;

        int rc = nami_poll(pfds, (unsigned long)nfds, stopping ? 50 : 1000);
        if (rc < 0) {
            if (nami_net_last_errno() == EINTR) continue;
            break;
        }
        int64_t now = nami_http_now_ms();

        /* Accept any pending connections */
        int client_start = (!stopping && nfds > 0 && pfds[0].fd == listen_fd) ? 1 : 0;
        if (client_start == 1 && (pfds[0].revents & POLLIN)) {
            for (;;) {
                nami_sock_t cfd = accept(listen_fd, NULL, NULL);
                if (!nami_sock_valid(cfd)) {
                    int aerr = nami_net_last_errno();
                    if (nami_net_would_block(aerr)) break;
                    if (aerr == EINTR) continue;
                    break;
                }
                int slot = -1;
                for (int i = 0; i < NAMI_HTTP_MAX_CONNS; i++) {
                    if (!nami_sock_valid(conns[i].fd)) { slot = i; break; }
                }
                if (slot < 0) {
                    nami_close_sock(cfd);
                    continue;
                }
                nami_http_set_nonblock(cfd);
                int one = 1;
                setsockopt(cfd, IPPROTO_TCP, TCP_NODELAY, (const char*)&one, sizeof(one));
                conns[slot].fd = cfd;
                conns[slot].rcap = 4096;
                conns[slot].rbuf = (char*)malloc(conns[slot].rcap);
                conns[slot].rlen = 0;
                conns[slot].wlen = conns[slot].wsent = 0;
                conns[slot].keep_alive = true;
                conns[slot].close_after_write = false;
                conns[slot].req_count = 0;
                conns[slot].last_active_ms = now;
                nami_http_format_peer(cfd, conns[slot].remote_addr);
                if (!conns[slot].rbuf) {
                    nami_http_conn_free(&conns[slot]);
                }
            }
        }

        /* Service client sockets */
        for (int p = client_start; p < nfds; p++) {
            int i = map_idx[p];
            nami_http_conn_t* c = &conns[i];
            if (!nami_sock_valid(c->fd)) continue;
            short ev = pfds[p].revents;
            if ((ev & (POLLERR | POLLNVAL)) || ((ev & POLLHUP) && !(ev & POLLIN))) {
                nami_http_conn_free(c);
                continue;
            }
            if ((ev & POLLIN) && c->wlen == c->wsent) {
                bool drop = false;
                for (;;) {
                    if (c->rcap - c->rlen - 1 < 1024) {
                        size_t ncap = c->rcap * 2;
                        if (ncap > cfg->max_header_bytes + cfg->max_body_bytes + 4096) {
                            drop = true;
                            break;
                        }
                        char* nr = (char*)realloc(c->rbuf, ncap);
                        if (!nr) { drop = true; break; }
                        c->rbuf = nr;
                        c->rcap = ncap;
                    }
                    long long n = (long long)nami_net_recv(c->fd, c->rbuf + c->rlen, c->rcap - c->rlen - 1, 0);
                    if (n > 0) {
                        c->rlen += (size_t)n;
                        c->last_active_ms = now;
                    } else if (n == 0) {
                        drop = true;
                        break;
                    } else {
                        int rerr = nami_net_last_errno();
                        if (nami_net_would_block(rerr)) break;
                        if (rerr == EINTR) continue;
                        drop = true;
                        break;
                    }
                }
                if (drop && c->rlen == 0) {
                    nami_http_conn_free(c);
                    continue;
                }
                int pr = nami_http_try_process(c, cfg, handler);
                if (pr < 0) {
                    nami_http_conn_free(c);
                    continue;
                }
                if (pr > 0) {
                    /* Attempt immediate flush to avoid an extra poll round-trip. */
                    while (c->wsent < c->wlen) {
                        long long s = (long long)nami_net_send(c->fd, c->wbuf + c->wsent, c->wlen - c->wsent, MSG_NOSIGNAL);
                        if (s > 0) {
                            c->wsent += (size_t)s;
                            c->last_active_ms = now;
                        } else {
                            int serr = nami_net_last_errno();
                            if (s < 0 && serr == EINTR) continue;
                            if (s < 0 && nami_net_would_block(serr)) break;
                            nami_http_conn_free(c);
                            break;
                        }
                    }
                    if (nami_sock_valid(c->fd) && c->wsent == c->wlen) {
                        c->wlen = c->wsent = 0;
                        if (c->close_after_write) {
                            nami_http_conn_free(c);
                            continue;
                        }
                    }
                }
            } else if ((ev & POLLOUT) && c->wlen > c->wsent) {
                while (c->wsent < c->wlen) {
                    long long s = (long long)nami_net_send(c->fd, c->wbuf + c->wsent, c->wlen - c->wsent, MSG_NOSIGNAL);
                    if (s > 0) {
                        c->wsent += (size_t)s;
                        c->last_active_ms = now;
                    } else {
                        int serr = nami_net_last_errno();
                        if (s < 0 && serr == EINTR) continue;
                        if (s < 0 && nami_net_would_block(serr)) break;
                        nami_http_conn_free(c);
                        break;
                    }
                }
                if (nami_sock_valid(c->fd) && c->wsent == c->wlen) {
                    c->wlen = c->wsent = 0;
                    if (c->close_after_write) {
                        nami_http_conn_free(c);
                        continue;
                    }
                }
            } else if (now - c->last_active_ms > ((c->rlen > 0) ? cfg->read_timeout_ms : cfg->idle_timeout_ms)) {
                nami_http_conn_free(c);
            }
        }
    }

    for (int i = 0; i < NAMI_HTTP_MAX_CONNS; i++) nami_http_conn_free(&conns[i]);
    free(conns);
    free(pfds);
    if (nami_sock_valid(listen_fd)) nami_close_sock(listen_fd);
    return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
#endif
}

static inline void nami_http_release_handler(nami_fn_HttpRequest_to_HttpResponse_t* h) {
    if (h && h->env && --(*(int64_t*)h->env) == 0) {
        if (h->drop) h->drop(h->env);
        free(h->env);
        h->env = NULL;
#ifdef NAMI_ARC_DEBUG
        nami_arc_live--;
#endif
    }
}

static inline nami_tuple_bool_opt_error_t serveOn(nami_str_t host, int64_t port, nami_fn_HttpRequest_to_HttpResponse_t handler) {
    nami_http_server_cfg_t cfg = nami_http_default_cfg();
    nami_tuple_bool_opt_error_t res = nami_serve_impl(host.ptr, port, false, 128, &cfg, handler);
    nami_http_release_handler(&handler);
    return res;
}

static inline nami_tuple_bool_opt_error_t serveWithOptions(ServeOptions opts, nami_fn_HttpRequest_to_HttpResponse_t handler) {
    const char* host = (opts.host.has_value && opts.host.value.ptr) ? opts.host.value.ptr : "0.0.0.0";
    bool reuse_port = opts.reusePort.has_value ? opts.reusePort.value : false;
    int64_t backlog = opts.backlog.has_value ? opts.backlog.value : 128;
    nami_http_server_cfg_t cfg = nami_http_default_cfg();
    if (opts.maxHeaderBytes.has_value && opts.maxHeaderBytes.value > 0) {
        cfg.max_header_bytes = (size_t)opts.maxHeaderBytes.value;
    }
    if (opts.maxBodyBytes.has_value && opts.maxBodyBytes.value >= 0) {
        cfg.max_body_bytes = (size_t)opts.maxBodyBytes.value;
    }
    if (opts.idleTimeoutMs.has_value && opts.idleTimeoutMs.value > 0) {
        cfg.idle_timeout_ms = opts.idleTimeoutMs.value;
    }
    if (opts.readTimeoutMs.has_value && opts.readTimeoutMs.value > 0) {
        cfg.read_timeout_ms = opts.readTimeoutMs.value;
    }
    if (opts.shutdownTimeoutMs.has_value && opts.shutdownTimeoutMs.value >= 0) {
        cfg.shutdown_timeout_ms = opts.shutdownTimeoutMs.value;
    }
    if (opts.captureBodyBytes.has_value) {
        cfg.capture_body_bytes = opts.captureBodyBytes.value;
    }
    nami_tuple_bool_opt_error_t res = nami_serve_impl(host, opts.port, reuse_port, backlog, &cfg, handler);
    nami_http_release_handler(&handler);
    return res;
}

static inline nami_tuple_bool_opt_error_t serve(int64_t port, nami_fn_HttpRequest_to_HttpResponse_t handler) {
    nami_http_server_cfg_t cfg = nami_http_default_cfg();
    nami_tuple_bool_opt_error_t res = nami_serve_impl("0.0.0.0", port, false, 128, &cfg, handler);
    nami_http_release_handler(&handler);
    return res;
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }
}
