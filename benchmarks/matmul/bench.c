#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    const int64_t n = 200;
    const int64_t sz = n * n;
    double* a = (double*)calloc((size_t)sz, sizeof(double));
    double* b = (double*)calloc((size_t)sz, sizeof(double));
    double* c = (double*)calloc((size_t)sz, sizeof(double));
    if (!a || !b || !c) return 1;
    for (int64_t i = 0; i < n; i++) {
        for (int64_t j = 0; j < n; j++) {
            a[i * n + j] = (double)((i * 17 + j * 31) % 100) / 100.0;
            b[i * n + j] = (double)((i * 29 + j * 13) % 100) / 100.0;
        }
    }
    for (int64_t i = 0; i < n; i++) {
        int64_t row_a = i * n;
        for (int64_t k = 0; k < n; k++) {
            double aik = a[row_a + k];
            int64_t row_b = k * n;
            for (int64_t j = 0; j < n; j++) {
                c[row_a + j] += aik * b[row_b + j];
            }
        }
    }
    double sum = 0.0;
    for (int64_t i = 0; i < sz; i++) {
        sum += c[i];
    }
    free(a);
    free(b);
    free(c);
    printf("%.4f\n", sum);
    return 0;
}
