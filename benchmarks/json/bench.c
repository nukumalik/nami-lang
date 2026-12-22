#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef enum { J_NULL, J_BOOL, J_INT, J_STR, J_ARR, J_OBJ } JTag;

typedef struct JVal JVal;
struct JVal {
    JTag tag;
    int64_t len;
    int64_t cap;
    union {
        bool b;
        int64_t i;
        char* s;
        JVal** items;
        struct { char** keys; JVal** vals; } obj;
    } d;
};

static JVal* jnew(JTag t) {
    JVal* v = (JVal*)calloc(1, sizeof(JVal));
    if (!v) exit(1);
    v->tag = t;
    return v;
}

static void jfree(JVal* v) {
    if (!v) return;
    if (v->tag == J_STR) free(v->d.s);
    else if (v->tag == J_ARR) {
        for (int64_t i = 0; i < v->len; i++) jfree(v->d.items[i]);
        free(v->d.items);
    } else if (v->tag == J_OBJ) {
        for (int64_t i = 0; i < v->len; i++) {
            free(v->d.obj.keys[i]);
            jfree(v->d.obj.vals[i]);
        }
        free(v->d.obj.keys);
        free(v->d.obj.vals);
    }
    free(v);
}

static JVal* jget(const JVal* o, const char* k) {
    for (int64_t i = 0; i < o->len; i++) {
        if (strcmp(o->d.obj.keys[i], k) == 0) return o->d.obj.vals[i];
    }
    return NULL;
}

static void jws(const char** p) {
    while (**p == ' ' || **p == '\t' || **p == '\n' || **p == '\r') (*p)++;
}

static char* jparse_str(const char** p) {
    (*p)++;
    const char* s = *p;
    while (**p && **p != '"') (*p)++;
    size_t n = (size_t)(*p - s);
    char* out = (char*)malloc(n + 1);
    if (!out) exit(1);
    memcpy(out, s, n);
    out[n] = '\0';
    if (**p == '"') (*p)++;
    return out;
}

static JVal* jparse(const char** p) {
    jws(p);
    if (**p == '"') {
        JVal* v = jnew(J_STR);
        v->d.s = jparse_str(p);
        return v;
    }
    if (**p == 't') { *p += 4; JVal* v = jnew(J_BOOL); v->d.b = true; return v; }
    if (**p == 'f') { *p += 5; JVal* v = jnew(J_BOOL); v->d.b = false; return v; }
    if (**p == 'n') { *p += 4; return jnew(J_NULL); }
    if (**p == '[') {
        (*p)++;
        JVal* a = jnew(J_ARR);
        jws(p);
        if (**p == ']') { (*p)++; return a; }
        for (;;) {
            JVal* e = jparse(p);
            if (a->len >= a->cap) {
                a->cap = a->cap ? a->cap * 2 : 8;
                a->d.items = (JVal**)realloc(a->d.items, (size_t)a->cap * sizeof(JVal*));
            }
            a->d.items[a->len++] = e;
            jws(p);
            if (**p == ',') { (*p)++; continue; }
            (*p)++;
            return a;
        }
    }
    if (**p == '{') {
        (*p)++;
        JVal* o = jnew(J_OBJ);
        jws(p);
        if (**p == '}') { (*p)++; return o; }
        for (;;) {
            jws(p);
            char* k = jparse_str(p);
            jws(p);
            (*p)++;
            JVal* val = jparse(p);
            if (o->len >= o->cap) {
                o->cap = o->cap ? o->cap * 2 : 8;
                o->d.obj.keys = (char**)realloc(o->d.obj.keys, (size_t)o->cap * sizeof(char*));
                o->d.obj.vals = (JVal**)realloc(o->d.obj.vals, (size_t)o->cap * sizeof(JVal*));
            }
            o->d.obj.keys[o->len] = k;
            o->d.obj.vals[o->len] = val;
            o->len++;
            jws(p);
            if (**p == ',') { (*p)++; continue; }
            (*p)++;
            return o;
        }
    }
    char* endp = NULL;
    long long iv = strtoll(*p, &endp, 10);
    *p = endp;
    JVal* v = jnew(J_INT);
    v->d.i = (int64_t)iv;
    return v;
}

typedef struct { char* data; size_t len; size_t cap; } Buf;
static void bput(Buf* b, const char* s, size_t n) {
    if (b->len + n + 1 > b->cap) {
        b->cap = b->cap ? b->cap * 2 : 128;
        while (b->cap < b->len + n + 1) b->cap *= 2;
        b->data = (char*)realloc(b->data, b->cap);
    }
    memcpy(b->data + b->len, s, n);
    b->len += n;
    b->data[b->len] = '\0';
}
static void jwrite(Buf* b, const JVal* v) {
    if (v->tag == J_NULL) bput(b, "null", 4);
    else if (v->tag == J_BOOL) bput(b, v->d.b ? "true" : "false", v->d.b ? 4 : 5);
    else if (v->tag == J_INT) {
        char tmp[32];
        int n = snprintf(tmp, sizeof(tmp), "%" PRId64, v->d.i);
        bput(b, tmp, (size_t)n);
    } else if (v->tag == J_STR) {
        bput(b, "\"", 1);
        bput(b, v->d.s, strlen(v->d.s));
        bput(b, "\"", 1);
    } else if (v->tag == J_ARR) {
        bput(b, "[", 1);
        for (int64_t i = 0; i < v->len; i++) {
            if (i > 0) bput(b, ",", 1);
            jwrite(b, v->d.items[i]);
        }
        bput(b, "]", 1);
    } else {
        bput(b, "{", 1);
        for (int64_t i = 0; i < v->len; i++) {
            if (i > 0) bput(b, ",", 1);
            bput(b, "\"", 1);
            bput(b, v->d.obj.keys[i], strlen(v->d.obj.keys[i]));
            bput(b, "\":", 2);
            jwrite(b, v->d.obj.vals[i]);
        }
        bput(b, "}", 1);
    }
}

int main(void) {
    const char* payload = "{\"name\":\"Nami\",\"version\":2,\"fast\":true,\"tags\":[\"typed\",\"arc\",\"native\"],\"nested\":{\"a\":10,\"b\":20,\"c\":30}}";
    int64_t checksum = 0;
    size_t last_len = 0;
    for (int i = 0; i < 50000; i++) {
        const char* p = payload;
        JVal* doc = jparse(&p);
        JVal* ver = jget(doc, "version");
        JVal* nested = jget(doc, "nested");
        JVal* a = jget(nested, "a");
        JVal* c = jget(nested, "c");
        JVal* tags = jget(doc, "tags");
        checksum += ver->d.i + a->d.i + c->d.i + tags->len;
        Buf b = { NULL, 0, 0 };
        jwrite(&b, doc);
        last_len = b.len;
        free(b.data);
        jfree(doc);
    }
    printf("%" PRId64 " %zu\n", checksum, last_len);
    return 0;
}
