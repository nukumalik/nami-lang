#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    int64_t* data;
    int64_t len;
    int64_t cap;
} Vec;

static inline void vec_push(Vec* v, int64_t x) {
    if (v->len >= v->cap) {
        int64_t ncap = v->cap == 0 ? 8 : v->cap * 2;
        int64_t* nd = (int64_t*)realloc(v->data, (size_t)ncap * sizeof(int64_t));
        if (!nd) exit(1);
        v->data = nd;
        v->cap = ncap;
    }
    v->data[v->len++] = x;
}

int main(void) {
    Vec nums = { NULL, 0, 0 };
    const int64_t n = 500000;
    for (int64_t i = 0; i < n; i++) vec_push(&nums, i);
    Vec evens = { NULL, 0, 0 };
    for (int64_t i = 0; i < nums.len; i++) {
        if (nums.data[i] % 2 == 0) vec_push(&evens, nums.data[i]);
    }
    Vec scaled = { NULL, 0, 0 };
    for (int64_t i = 0; i < evens.len; i++) {
        vec_push(&scaled, evens.data[i] * 3 + 1);
    }
    int64_t sum = 0;
    for (int64_t i = 0; i < scaled.len; i++) sum += scaled.data[i];
    printf("%" PRId64 "\n", sum);
    free(scaled.data);
    free(evens.data);
    free(nums.data);
    return 0;
}
