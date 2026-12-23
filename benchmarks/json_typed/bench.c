#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    int64_t a, b, c;
} Nested;

typedef struct {
    char name[32];
    int64_t version;
    int fast;
    char tags[4][16];
    int64_t tag_count;
    Nested nested;
} Payload;

static const char* skip_ws(const char* p) {
    while (*p == ' ' || *p == '\t' || *p == '\n' || *p == '\r') p++;
    return p;
}

static const char* parse_str_into(const char* p, char* out, size_t cap) {
    if (*p != '"') return NULL;
    p++;
    size_t i = 0;
    while (*p && *p != '"') {
        if (i + 1 < cap) out[i++] = *p;
        p++;
    }
    if (*p != '"') return NULL;
    out[i] = '\0';
    return p + 1;
}

static const char* parse_int(const char* p, int64_t* out) {
    char* end = NULL;
    *out = strtoll(p, &end, 10);
    return (end == p) ? NULL : end;
}

static int parse_payload(const char* p, Payload* dst) {
    memset(dst, 0, sizeof(*dst));
    p = skip_ws(p);
    if (*p++ != '{') return 0;
    char key[32];
    while ((p = skip_ws(p)) && *p && *p != '}') {
        p = parse_str_into(p, key, sizeof(key));
        if (!p) return 0;
        p = skip_ws(p);
        if (*p++ != ':') return 0;
        p = skip_ws(p);
        if (strcmp(key, "name") == 0) {
            p = parse_str_into(p, dst->name, sizeof(dst->name));
        } else if (strcmp(key, "version") == 0) {
            p = parse_int(p, &dst->version);
        } else if (strcmp(key, "fast") == 0) {
            if (strncmp(p, "true", 4) == 0) { dst->fast = 1; p += 4; }
            else if (strncmp(p, "false", 5) == 0) { dst->fast = 0; p += 5; }
            else return 0;
        } else if (strcmp(key, "tags") == 0) {
            if (*p++ != '[') return 0;
            while ((p = skip_ws(p)) && *p && *p != ']') {
                p = parse_str_into(p, dst->tags[dst->tag_count], 16);
                if (!p) return 0;
                dst->tag_count++;
                p = skip_ws(p);
                if (*p == ',') p++;
            }
            if (*p++ != ']') return 0;
        } else if (strcmp(key, "nested") == 0) {
            if (*p++ != '{') return 0;
            char nkey[16];
            while ((p = skip_ws(p)) && *p && *p != '}') {
                p = parse_str_into(p, nkey, sizeof(nkey));
                if (!p) return 0;
                p = skip_ws(p);
                if (*p++ != ':') return 0;
                p = skip_ws(p);
                int64_t val = 0;
                p = parse_int(p, &val);
                if (!p) return 0;
                if (strcmp(nkey, "a") == 0) dst->nested.a = val;
                else if (strcmp(nkey, "b") == 0) dst->nested.b = val;
                else if (strcmp(nkey, "c") == 0) dst->nested.c = val;
                p = skip_ws(p);
                if (*p == ',') p++;
            }
            if (*p++ != '}') return 0;
        }
        if (!p) return 0;
        p = skip_ws(p);
        if (*p == ',') p++;
    }
    return *p == '}';
}

static size_t encode_payload(const Payload* src, char* buf, size_t cap) {
    return (size_t)snprintf(
        buf, cap,
        "{\"name\":\"%s\",\"version\":%" PRId64 ",\"fast\":%s,\"tags\":[\"%s\",\"%s\",\"%s\"],\"nested\":{\"a\":%" PRId64 ",\"b\":%" PRId64 ",\"c\":%" PRId64 "}}",
        src->name, src->version, src->fast ? "true" : "false",
        src->tags[0], src->tags[1], src->tags[2],
        src->nested.a, src->nested.b, src->nested.c
    );
}

int main(void) {
    const char* raw = "{\"name\":\"Nami\",\"version\":2,\"fast\":true,\"tags\":[\"typed\",\"arc\",\"native\"],\"nested\":{\"a\":10,\"b\":20,\"c\":30}}";
    int64_t checksum = 0;
    size_t last_len = 0;
    char out[256];
    for (int64_t i = 0; i < 50000; i++) {
        Payload doc;
        if (!parse_payload(raw, &doc)) return 1;
        checksum += doc.version + doc.nested.a + doc.nested.c + doc.tag_count;
        last_len = encode_payload(&doc, out, sizeof(out));
    }
    printf("%" PRId64 " %zu\n", checksum, last_len);
    return 0;
}
