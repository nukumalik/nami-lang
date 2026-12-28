#include <inttypes.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    uint8_t state;
    char* key;
    int64_t val;
} Entry;

typedef struct {
    Entry* entries;
    int64_t len;
    int64_t cap;
} Map;

static inline uint64_t hash_str(const char* s) {
    uint64_t h = UINT64_C(14695981039346656037);
    for (const unsigned char* p = (const unsigned char*)s; *p; p++) {
        h ^= *p;
        h *= UINT64_C(1099511628211);
    }
    return h;
}

static void map_grow(Map* m, int64_t ncap) {
    Entry* ne = (Entry*)calloc((size_t)ncap, sizeof(Entry));
    if (!ne) exit(1);
    uint64_t mask = (uint64_t)(ncap - 1);
    for (int64_t i = 0; i < m->cap; i++) {
        if (m->entries[i].state == 1) {
            size_t idx = (size_t)(hash_str(m->entries[i].key) & mask);
            while (ne[idx].state == 1) idx = (idx + 1) & (size_t)mask;
            ne[idx] = m->entries[i];
        }
    }
    free(m->entries);
    m->entries = ne;
    m->cap = ncap;
}

static void map_set(Map* m, const char* key, int64_t val) {
    if (m->cap == 0 || (m->len + 1) * 10 >= m->cap * 7) {
        map_grow(m, m->cap == 0 ? 8 : m->cap * 2);
    }
    uint64_t mask = (uint64_t)(m->cap - 1);
    size_t idx = (size_t)(hash_str(key) & mask);
    size_t tomb = (size_t)-1;
    while (true) {
        Entry* e = &m->entries[idx];
        if (e->state == 0) {
            size_t dst = tomb != (size_t)-1 ? tomb : idx;
            size_t klen = strlen(key);
            char* copy = (char*)malloc(klen + 1);
            if (!copy) exit(1);
            memcpy(copy, key, klen + 1);
            m->entries[dst].state = 1;
            m->entries[dst].key = copy;
            m->entries[dst].val = val;
            m->len++;
            return;
        }
        if (e->state == 1 && strcmp(e->key, key) == 0) {
            e->val = val;
            return;
        }
        if (e->state == 2 && tomb == (size_t)-1) tomb = idx;
        idx = (idx + 1) & (size_t)mask;
    }
}

static bool map_get(const Map* m, const char* key, int64_t* out) {
    if (m->cap == 0) return false;
    uint64_t mask = (uint64_t)(m->cap - 1);
    size_t idx = (size_t)(hash_str(key) & mask);
    while (true) {
        const Entry* e = &m->entries[idx];
        if (e->state == 0) return false;
        if (e->state == 1 && strcmp(e->key, key) == 0) {
            *out = e->val;
            return true;
        }
        idx = (idx + 1) & (size_t)mask;
    }
}

static void map_delete(Map* m, const char* key) {
    if (m->cap == 0) return;
    uint64_t mask = (uint64_t)(m->cap - 1);
    size_t idx = (size_t)(hash_str(key) & mask);
    while (true) {
        Entry* e = &m->entries[idx];
        if (e->state == 0) return;
        if (e->state == 1 && strcmp(e->key, key) == 0) {
            free(e->key);
            e->state = 2;
            m->len--;
            return;
        }
        idx = (idx + 1) & (size_t)mask;
    }
}

int main(void) {
    Map m = { NULL, 0, 0 };
    const int64_t n = 200000;
    char k[32];
    for (int64_t i = 0; i < n; i++) {
        snprintf(k, sizeof(k), "k%" PRId64, i);
        map_set(&m, k, i);
    }
    int64_t sum = 0;
    for (int64_t i = 0; i < n; i++) {
        snprintf(k, sizeof(k), "k%" PRId64, i);
        int64_t v = 0;
        if (map_get(&m, k, &v)) sum += v;
    }
    for (int64_t i = 0; i < n; i += 2) {
        snprintf(k, sizeof(k), "k%" PRId64, i);
        map_delete(&m, k);
    }
    printf("%" PRId64 " %" PRId64 "\n", sum, m.len);
    for (int64_t i = 0; i < m.cap; i++) {
        if (m.entries[i].state == 1) free(m.entries[i].key);
    }
    free(m.entries);
    return 0;
}
