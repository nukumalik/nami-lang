#include <inttypes.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static char* fmt_str(const char* fmt, ...) {
    va_list a, b;
    va_start(a, fmt);
    va_copy(b, a);
    int len = vsnprintf(NULL, 0, fmt, a);
    va_end(a);
    char* buf = (char*)malloc((size_t)len + 1);
    vsnprintf(buf, (size_t)len + 1, fmt, b);
    va_end(b);
    return buf;
}

static char* make_greeting(const char* name, int64_t n) {
    char* msg = fmt_str("Hello, %s #%" PRId64, name, n);
    char* msg2 = fmt_str("%s!", msg);
    free(msg);
    return msg2;
}

int main(void) {
    char* last = NULL;
    for (int64_t i = 0; i < 200000; i++) {
        char* g = make_greeting("Nami", i);
        free(last);
        last = g;
    }
    printf("%s\n", last);
    free(last);
    return 0;
}
