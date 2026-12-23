#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    const int64_t n = 1000000;
    int64_t* is_prime = (int64_t*)malloc((size_t)(n + 1) * sizeof(int64_t));
    if (!is_prime) return 1;
    for (int64_t i = 0; i <= n; i++) is_prime[i] = 1;
    is_prime[0] = 0;
    is_prime[1] = 0;
    for (int64_t p = 2; p * p <= n; p++) {
        if (is_prime[p] == 1) {
            for (int64_t m = p * p; m <= n; m += p) {
                is_prime[m] = 0;
            }
        }
    }
    int64_t count = 0;
    int64_t last = 0;
    for (int64_t i = 2; i <= n; i++) {
        if (is_prime[i] == 1) {
            count++;
            last = i;
        }
    }
    free(is_prime);
    printf("%" PRId64 " %" PRId64 "\n", count, last);
    return 0;
}
