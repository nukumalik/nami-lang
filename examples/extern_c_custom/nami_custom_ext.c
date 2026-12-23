#include "nami_custom_ext.h"

int64_t nami_ext_add_scaled(int64_t a, int64_t b, int64_t scale) {
    return (a + b) * scale;
}

const char* nami_ext_greeting(void) {
    return "Hello from custom C library!";
}
