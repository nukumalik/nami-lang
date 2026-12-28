#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    uint64_t h = UINT64_C(14695981039346656037);
    const uint64_t prime = UINT64_C(1099511628211);
    const uint64_t mask = UINT64_C(0xff);
    for (uint64_t i = 0; i < UINT64_C(5000000); i++) {
        uint64_t b = (i * UINT64_C(131) + UINT64_C(17)) & mask;
        h = (h ^ b) * prime;
        h = h ^ (h >> 32);
    }
    printf("%016" PRIx64 "\n", h);
    return 0;
}
