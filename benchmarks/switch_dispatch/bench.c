#include <stdio.h>
#include <stdint.h>

static int64_t classify(int64_t n) {
    switch (n) {
        case 0: return 1;
        case 1: return 3;
        case 2: return 7;
        case 3: return 13;
        case 4: return 21;
        case 5: return 31;
        case 6: return 43;
        default: return 5;
    }
}

int main(void) {
    int64_t acc = 0;
    for (int64_t i = 0; i < 2000000; i++) {
        acc += classify(i % 8);
    }
    printf("%lld\n", (long long)acc);
    return 0;
}
