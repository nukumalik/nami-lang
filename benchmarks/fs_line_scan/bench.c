#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    FILE* f = fopen("/tmp/nami_bench_lines.txt", "rb");
    if (!f) return 1;
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    fseek(f, 0, SEEK_SET);
    char* buf = (char*)malloc((size_t)sz + 1);
    if (!buf) { fclose(f); return 1; }
    size_t nr = fread(buf, 1, (size_t)sz, f);
    fclose(f);
    buf[nr] = '\0';

    int64_t matched = 0;
    int64_t total_bytes = 0;
    char* p = buf;
    char* end = buf + nr;
    while (p < end) {
        char* nl = (char*)memchr(p, '\n', (size_t)(end - p));
        char* line_end = nl ? nl : end;
        size_t len = (size_t)(line_end - p);
        if (len > 0) {
            total_bytes += (int64_t)len;
            *line_end = '\0';
            if (strstr(p, "ERROR") != NULL) matched++;
        }
        p = nl ? nl + 1 : end;
    }
    free(buf);
    printf("%" PRId64 " %" PRId64 "\n", matched, total_bytes);
    return 0;
}
