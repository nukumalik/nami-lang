pub const HTTP_RUNTIME_C: &str = r#"
#ifdef _WIN32
  #define NAMI_HTTP_NO_POSIX 1
#else
  #ifndef _POSIX_C_SOURCE
    #define _POSIX_C_SOURCE 200809L
  #endif
  #include <netdb.h>
  #include <sys/socket.h>
  #include <sys/types.h>
  #include <unistd.h>
#endif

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
    /* Safe single-quoted shell escaping via POSIX '\'' */
    if (!url || !*url) return nami_http_err("empty URL");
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

    size_t bcap = 4096, blen = 0;
    char* resp = (char*)malloc(bcap);
    if (!resp) { pclose(fp); return nami_http_err("out of memory"); }
    size_t nr;
    while ((nr = fread(resp + blen, 1, bcap - blen - 1, fp)) > 0) {
        blen += nr;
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
#ifdef NAMI_HTTP_NO_POSIX
    return nami_http_curl_fallback(method, url, body, content_type);
#else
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
    int fd = -1;
    for (struct addrinfo* ai = res; ai != NULL; ai = ai->ai_next) {
        fd = socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
        if (fd < 0) continue;
        if (connect(fd, ai->ai_addr, ai->ai_addrlen) == 0) break;
        close(fd);
        fd = -1;
    }
    freeaddrinfo(res);
    if (fd < 0) return nami_http_err("TCP connection failed");

    size_t body_len = body ? strlen(body) : 0;
    size_t req_cap = strlen(method) + strlen(path) + strlen(host) + (content_type ? strlen(content_type) : 0) + body_len + 256;
    char* req = (char*)malloc(req_cap);
    if (!req) { close(fd); return nami_http_err("out of memory"); }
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
        ssize_t n = send(fd, req + sent, (size_t)req_len - sent, 0);
        if (n <= 0) { free(req); close(fd); return nami_http_err("send failed"); }
        sent += (size_t)n;
    }
    if (body_len > 0) {
        sent = 0;
        while (sent < body_len) {
            ssize_t n = send(fd, body + sent, body_len - sent, 0);
            if (n <= 0) { free(req); close(fd); return nami_http_err("send body failed"); }
            sent += (size_t)n;
        }
    }
    free(req);

    size_t rcap = 4096, rlen = 0;
    char* resp = (char*)malloc(rcap);
    if (!resp) { close(fd); return nami_http_err("out of memory"); }
    ssize_t nr;
    while ((nr = recv(fd, resp + rlen, rcap - rlen - 1, 0)) > 0) {
        rlen += (size_t)nr;
        if (rcap - rlen - 1 < 512) {
            rcap *= 2;
            char* nresp = (char*)realloc(resp, rcap);
            if (!nresp) { free(resp); close(fd); return nami_http_err("out of memory"); }
            resp = nresp;
        }
    }
    close(fd);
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
#endif
}

static inline nami_tuple_string_opt_error_t httpGet(nami_str_t url) {
    return nami_http_request("GET", url.ptr, NULL, NULL);
}

static inline nami_tuple_string_opt_error_t httpPost(nami_str_t url, nami_str_t body, nami_str_t content_type) {
    return nami_http_request("POST", url.ptr, body.ptr, content_type.ptr);
}
"#;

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
            .body = nami_str_lit("")
        },
        .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = s } }
    };
}

static inline nami_tuple_HttpClientResponse_opt_error_t nami_http_parse_raw_response(const char* raw, size_t rlen) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    const char* sep = strstr(raw, "\r\n\r\n");
    const char* payload = sep ? (sep + 4) : raw;
    size_t plen = rlen - (size_t)(payload - raw);

    int64_t status = 0;
    const char* line_end = strstr(raw, "\r\n");
    if (line_end) {
        const char* sp = (const char*)memchr(raw, ' ', (size_t)(line_end - raw));
        if (sp) {
            status = (int64_t)strtol(sp + 1, NULL, 10);
        }
        const char* cur = line_end + 2;
        while (sep && cur < sep) {
            const char* next = strstr(cur, "\r\n");
            if (!next || next == cur) break;
            const char* colon = (const char*)memchr(cur, ':', (size_t)(next - cur));
            if (colon) {
                size_t klen = (size_t)(colon - cur);
                const char* vstart = colon + 1;
                while (vstart < next && (*vstart == ' ' || *vstart == '\t')) vstart++;
                size_t vlen = (size_t)(next - vstart);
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
    return (nami_tuple_HttpClientResponse_opt_error_t){
        .v0 = (HttpClientResponse){ .status = status, .headers = hdrs, .body = out },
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
        size_t hlen = strlen(k) + strlen(v) + 4;
        char* hline = (char*)malloc(hlen);
        if (hline) {
            snprintf(hline, hlen, "%s: %s", k, v);
            nami_shell_append_raw(&cmd, &clen, &ccap, " -H ");
            nami_shell_append_sq(&cmd, &clen, &ccap, hline);
            free(hline);
        }
    }
    if (req.body.ptr && req.body.ptr[0] != '\0') {
        nami_shell_append_raw(&cmd, &clen, &ccap, " --data-raw ");
        nami_shell_append_sq(&cmd, &clen, &ccap, req.body.ptr);
    }
    nami_shell_append_raw(&cmd, &clen, &ccap, " ");
    nami_shell_append_sq(&cmd, &clen, &ccap, url);
    if (!cmd) return nami_http_client_ex_err("out of memory");

    FILE* fp = popen(cmd, "r");
    free(cmd);
    if (!fp) return nami_http_client_ex_err("failed to invoke curl");

    size_t bcap = 4096, blen = 0;
    char* resp = (char*)malloc(bcap);
    if (!resp) { pclose(fp); return nami_http_client_ex_err("out of memory"); }
    size_t nr;
    while ((nr = fread(resp + blen, 1, bcap - blen - 1, fp)) > 0) {
        blen += nr;
        if (bcap - blen - 1 < 512) {
            bcap *= 2;
            char* nresp = (char*)realloc(resp, bcap);
            if (!nresp) { free(resp); pclose(fp); return nami_http_client_ex_err("out of memory"); }
            resp = nresp;
        }
    }
    int status = pclose(fp);
    if (status != 0) {
        free(resp);
        return nami_http_client_ex_err("HTTPS request failed via curl");
    }
    resp[blen] = '\0';
    nami_tuple_HttpClientResponse_opt_error_t parsed = nami_http_parse_raw_response(resp, blen);
    free(resp);
    return parsed;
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
#ifdef NAMI_HTTP_NO_POSIX
    return nami_http_client_ex_curl(req);
#else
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
    int fd = -1;
    for (struct addrinfo* ai = res; ai != NULL; ai = ai->ai_next) {
        fd = socket(ai->ai_family, ai->ai_socktype, ai->ai_protocol);
        if (fd < 0) continue;
        if (req.timeoutMs > 0) {
            struct timeval tv;
            tv.tv_sec = (time_t)(req.timeoutMs / 1000);
            tv.tv_usec = (suseconds_t)((req.timeoutMs % 1000) * 1000);
            setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
            setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));
        }
        if (connect(fd, ai->ai_addr, ai->ai_addrlen) == 0) break;
        close(fd);
        fd = -1;
    }
    freeaddrinfo(res);
    if (fd < 0) return nami_http_client_ex_err("TCP connection failed");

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
    if (!hdr_buf) { close(fd); return nami_http_client_ex_err("out of memory"); }

    size_t sent = 0;
    while (sent < hlen) {
        ssize_t n = send(fd, hdr_buf + sent, hlen - sent, 0);
        if (n <= 0) { free(hdr_buf); close(fd); return nami_http_client_ex_err("send failed"); }
        sent += (size_t)n;
    }
    free(hdr_buf);
    if (body_len > 0) {
        sent = 0;
        while (sent < body_len) {
            ssize_t n = send(fd, body + sent, body_len - sent, 0);
            if (n <= 0) { close(fd); return nami_http_client_ex_err("send body failed"); }
            sent += (size_t)n;
        }
    }

    size_t rcap = 4096, rlen = 0;
    char* resp = (char*)malloc(rcap);
    if (!resp) { close(fd); return nami_http_client_ex_err("out of memory"); }
    ssize_t nr;
    while ((nr = recv(fd, resp + rlen, rcap - rlen - 1, 0)) > 0) {
        rlen += (size_t)nr;
        if (rcap - rlen - 1 < 512) {
            rcap *= 2;
            char* nresp = (char*)realloc(resp, rcap);
            if (!nresp) { free(resp); close(fd); return nami_http_client_ex_err("out of memory"); }
            resp = nresp;
        }
    }
    close(fd);
    resp[rlen] = '\0';
    nami_tuple_HttpClientResponse_opt_error_t parsed = nami_http_parse_raw_response(resp, rlen);
    free(resp);
    return parsed;
#endif
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }

    pub(super) fn emit_http_server_runtime(&mut self) {
        let code = r#"
#ifndef _WIN32
#include <netdb.h>
#include <signal.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>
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

static inline const char* nami_http_reason(int64_t status) {
    switch (status) {
        case 200: return "OK";
        case 201: return "Created";
        case 204: return "No Content";
        case 301: return "Moved Permanently";
        case 302: return "Found";
        case 400: return "Bad Request";
        case 401: return "Unauthorized";
        case 403: return "Forbidden";
        case 404: return "Not Found";
        case 405: return "Method Not Allowed";
        case 408: return "Request Timeout";
        case 413: return "Payload Too Large";
        case 431: return "Request Header Fields Too Large";
        case 500: return "Internal Server Error";
        case 502: return "Bad Gateway";
        case 503: return "Service Unavailable";
        default: return "Unknown";
    }
}

static inline HttpResponse textResponse(int64_t status, nami_str_t body) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    nami_map_string_string_t_set(&hdrs, nami_str_lit("Content-Type"), nami_str_lit("text/plain; charset=utf-8"));
    return (HttpResponse){ .status = status, .headers = hdrs, .body = nami_str_retain(body) };
}

static inline HttpResponse jsonResponse(int64_t status, nami_str_t body) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    nami_map_string_string_t_set(&hdrs, nami_str_lit("Content-Type"), nami_str_lit("application/json; charset=utf-8"));
    return (HttpResponse){ .status = status, .headers = hdrs, .body = nami_str_retain(body) };
}

static inline HttpResponse statusResponse(int64_t status) {
    nami_map_string_string_t hdrs = (nami_map_string_string_t){ .entries = NULL, .length = 0, .cap = 0 };
    return (HttpResponse){ .status = status, .headers = hdrs, .body = nami_str_lit("") };
}

#ifndef _WIN32
static inline bool nami_http_send_all(int fd, const char* buf, size_t len) {
    size_t sent = 0;
    while (sent < len) {
        ssize_t n = send(fd, buf + sent, len - sent, 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            return false;
        }
        if (n == 0) return false;
        sent += (size_t)n;
    }
    return true;
}

static inline void nami_http_send_simple(int fd, int64_t status, const char* body) {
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

static inline void nami_http_handle_client(int client_fd, nami_fn_HttpRequest_to_HttpResponse_t handler) {
    struct timeval tv;
    tv.tv_sec = 5;
    tv.tv_usec = 0;
    setsockopt(client_fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    setsockopt(client_fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv));

    size_t cap = 4096, rlen = 0;
    char* raw = (char*)malloc(cap);
    if (!raw) { close(client_fd); return; }
    char* header_end = NULL;
    while (!header_end) {
        if (rlen >= NAMI_HTTP_MAX_HEADER_BYTES) {
            nami_http_send_simple(client_fd, 431, "Request Header Fields Too Large\n");
            free(raw);
            close(client_fd);
            return;
        }
        if (cap - rlen - 1 < 1024) {
            size_t ncap = cap * 2;
            if (ncap > NAMI_HTTP_MAX_HEADER_BYTES + 4096) ncap = NAMI_HTTP_MAX_HEADER_BYTES + 4096;
            char* nraw = (char*)realloc(raw, ncap);
            if (!nraw) { free(raw); close(client_fd); return; }
            raw = nraw; cap = ncap;
        }
        ssize_t n = recv(client_fd, raw + rlen, cap - rlen - 1, 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            free(raw);
            close(client_fd);
            return;
        }
        if (n == 0) {
            free(raw);
            close(client_fd);
            return;
        }
        rlen += (size_t)n;
        raw[rlen] = '\0';
        header_end = strstr(raw, "\r\n\r\n");
    }

    size_t hdr_len = (size_t)(header_end - raw);
    char* first_crlf = strstr(raw, "\r\n");
    if (!first_crlf || first_crlf > header_end) {
        nami_http_send_simple(client_fd, 400, "Bad Request\n");
        free(raw);
        close(client_fd);
        return;
    }
    *first_crlf = '\0';
    char* sp1 = strchr(raw, ' ');
    char* sp2 = sp1 ? strchr(sp1 + 1, ' ') : NULL;
    if (!sp1 || !sp2 || sp1 == raw || sp2 == sp1 + 1) {
        nami_http_send_simple(client_fd, 400, "Bad Request\n");
        free(raw);
        close(client_fd);
        return;
    }
    *sp1 = '\0';
    *sp2 = '\0';
    const char* method_c = raw;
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
    bool has_cl = false;
    size_t content_len = 0;
    bool bad_cl = false;
    bool cl_too_large = false;

    char* line = first_crlf + 2;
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
            if (strcmp(key, "content-length") == 0) {
                size_t parsed = 0;
                if (!nami_http_parse_cl(val, &parsed)) {
                    bad_cl = true;
                } else if (has_cl && parsed != content_len) {
                    bad_cl = true;
                } else {
                    has_cl = true;
                    content_len = parsed;
                    if (content_len > NAMI_HTTP_MAX_BODY_BYTES) cl_too_large = true;
                }
            }
            nami_str_t ks = nami_http_srv_str(key, strlen(key));
            nami_str_t vs = nami_http_srv_str(val, strlen(val));
            nami_map_string_string_t_set(&hdrs, ks, vs);
            nami_str_release(ks);
            nami_str_release(vs);
        }
        line = next + 2;
    }

    if (bad_cl || cl_too_large) {
        nami_str_release(method_s);
        nami_str_release(path_s);
        nami_str_release(query_s);
        nami_map_string_string_t_free(&hdrs);
        free(raw);
        if (cl_too_large) nami_http_send_simple(client_fd, 413, "Payload Too Large\n");
        else nami_http_send_simple(client_fd, 400, "Bad Request\n");
        close(client_fd);
        return;
    }

    nami_str_t body_s = nami_str_lit("");
    if (has_cl && content_len > 0) {
        char* bbuf = NULL;
        body_s = nami_str_alloc(content_len + 1, &bbuf);
        if (!bbuf) {
            nami_str_release(method_s);
            nami_str_release(path_s);
            nami_str_release(query_s);
            nami_map_string_string_t_free(&hdrs);
            free(raw);
            nami_http_send_simple(client_fd, 500, "Internal Server Error\n");
            close(client_fd);
            return;
        }
        size_t already_read = rlen - (hdr_len + 4);
        if (already_read > content_len) already_read = content_len;
        if (already_read > 0) memcpy(bbuf, raw + hdr_len + 4, already_read);
        size_t got = already_read;
        while (got < content_len) {
            ssize_t n = recv(client_fd, bbuf + got, content_len - got, 0);
            if (n < 0) {
                if (errno == EINTR) continue;
                break;
            }
            if (n == 0) break;
            got += (size_t)n;
        }
        bbuf[got] = '\0';
        if (got < content_len) {
            nami_str_release(method_s);
            nami_str_release(path_s);
            nami_str_release(query_s);
            nami_str_release(body_s);
            nami_map_string_string_t_free(&hdrs);
            free(raw);
            nami_http_send_simple(client_fd, 400, "Incomplete Request Body\n");
            close(client_fd);
            return;
        }
    }
    free(raw);

    HttpRequest req = (HttpRequest){
        .method = method_s,
        .path = path_s,
        .query = query_s,
        .headers = hdrs,
        .body = body_s
    };
    HttpResponse resp = handler.call(handler.env, req);
    HttpRequest_release(&req);

    size_t blen = strlen(resp.body.ptr);
    char status_line[160];
    int slen = snprintf(
        status_line, sizeof(status_line),
        "HTTP/1.1 %" PRId64 " %s\r\nContent-Length: %zu\r\nConnection: close\r\n",
        resp.status, nami_http_reason(resp.status), blen
    );
    bool ok = slen > 0 && nami_http_send_all(client_fd, status_line, (size_t)slen);
    if (ok && resp.headers.entries) {
        for (int64_t i = 0; i < resp.headers.cap && ok; i++) {
            if (resp.headers.entries[i].state != 1) continue;
            const char* k = resp.headers.entries[i].key.ptr;
            const char* v = resp.headers.entries[i].value.ptr;
            /* Drop any response header entry containing CR or LF (CRLF injection defense). */
            if (nami_http_has_crlf(k) || nami_http_has_crlf(v)) continue;
            if (!nami_http_send_all(client_fd, k, strlen(k))
                || !nami_http_send_all(client_fd, ": ", 2)
                || !nami_http_send_all(client_fd, v, strlen(v))
                || !nami_http_send_all(client_fd, "\r\n", 2)) {
                ok = false;
            }
        }
    }
    if (ok) ok = nami_http_send_all(client_fd, "\r\n", 2);
    if (ok && blen > 0) nami_http_send_all(client_fd, resp.body.ptr, blen);

    HttpResponse_release(&resp);
    close(client_fd);
}
#endif

static inline nami_tuple_bool_opt_error_t serveOn(nami_str_t host, int64_t port, nami_fn_HttpRequest_to_HttpResponse_t handler) {
#ifdef _WIN32
    (void)host; (void)port; (void)handler;
    return nami_http_srv_err("serveOn is only supported on POSIX systems");
#else
    if (port < 0 || port > 65535) return nami_http_srv_err("invalid port");
    signal(SIGPIPE, SIG_IGN);
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%" PRId64, port);
    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_INET;
    hints.ai_socktype = SOCK_STREAM;
    hints.ai_flags = AI_PASSIVE;
    struct addrinfo* res = NULL;
    int gai = getaddrinfo(host.ptr[0] ? host.ptr : NULL, port_str, &hints, &res);
    if (gai != 0 || !res) {
        return nami_http_srv_err(gai_strerror(gai));
    }
    int listen_fd = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
    if (listen_fd < 0) {
        int err = errno;
        freeaddrinfo(res);
        nami_str_t em = nami_http_srv_errno_str(err);
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } } };
    }
    int yes = 1;
    setsockopt(listen_fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof(yes));
    if (bind(listen_fd, res->ai_addr, res->ai_addrlen) < 0) {
        int err = errno;
        close(listen_fd);
        freeaddrinfo(res);
        nami_str_t em = nami_http_srv_errno_str(err);
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } } };
    }
    freeaddrinfo(res);
    if (listen(listen_fd, 64) < 0) {
        int err = errno;
        close(listen_fd);
        nami_str_t em = nami_http_srv_errno_str(err);
        return (nami_tuple_bool_opt_error_t){ .v0 = false, .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } } };
    }
    for (;;) {
        int client_fd = accept(listen_fd, NULL, NULL);
        if (client_fd < 0) {
            if (errno == EINTR) continue;
            break;
        }
        nami_http_handle_client(client_fd, handler);
    }
    close(listen_fd);
    return (nami_tuple_bool_opt_error_t){ .v0 = true, .v1 = (nami_opt_error_t){ .has_value = false } };
#endif
}

static inline nami_tuple_bool_opt_error_t serve(int64_t port, nami_fn_HttpRequest_to_HttpResponse_t handler) {
    return serveOn(nami_str_lit("0.0.0.0"), port, handler);
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }
}
