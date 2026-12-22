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
