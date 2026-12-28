#include <stdio.h>
#include <stdint.h>

int main(void) {
    double pi = 3.14159;
    char buf[64];
    for (int64_t i = 0; i < 100000; i++) {
        snprintf(buf, sizeof(buf), "%06lld:%04llx:%.2f", (long long)i, (unsigned long long)i, pi);
    }
    puts(buf);
    return 0;
}
