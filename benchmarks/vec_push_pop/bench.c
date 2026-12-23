#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    int64_t* data;
    size_t len;
    size_t cap;
} IntVec;

static void iv_push(IntVec* v, int64_t x) {
    if (v->len == v->cap) {
        size_t ncap = v->cap ? v->cap * 2 : 8;
        v->data = (int64_t*)realloc(v->data, ncap * sizeof(int64_t));
        if (!v->data) exit(1);
        v->cap = ncap;
    }
    v->data[v->len++] = x;
}

typedef struct {
    char** data;
    size_t len;
    size_t cap;
} StrVec;

static void sv_push(StrVec* v, char* s) {
    if (v->len == v->cap) {
        size_t ncap = v->cap ? v->cap * 2 : 8;
        v->data = (char**)realloc(v->data, ncap * sizeof(char*));
        if (!v->data) exit(1);
        v->cap = ncap;
    }
    v->data[v->len++] = s;
}

int main(void) {
    int64_t checksum = 0;
    for (int64_t round = 0; round < 3; round++) {
        IntVec nums = {NULL, 0, 0};
        for (int64_t i = 0; i < 200000; i++) {
            iv_push(&nums, i + round);
        }
        while (nums.len > 0) {
            int64_t v = nums.data[--nums.len];
            checksum += v % 97;
        }
        free(nums.data);
    }
    StrVec strs = {NULL, 0, 0};
    for (int64_t i = 0; i < 50000; i++) {
        char buf[32];
        int n = snprintf(buf, sizeof(buf), "item_%" PRId64, i);
        char* s = (char*)malloc((size_t)n + 1);
        if (!s) exit(1);
        memcpy(s, buf, (size_t)n + 1);
        sv_push(&strs, s);
    }
    while (strs.len > 0) {
        char* s = strs.data[--strs.len];
        checksum += (int64_t)strlen(s);
        free(s);
    }
    free(strs.data);
    printf("%" PRId64 "\n", checksum);
    return 0;
}
