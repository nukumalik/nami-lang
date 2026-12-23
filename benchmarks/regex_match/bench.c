#include <inttypes.h>
#include <regex.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    const char* pattern = "[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,}";
    const char* sample = "contact alice.smith@example.com or bob+dev@nami-lang.org, ignore bad@, ok: carol@sub.domain.io; end.";
    int64_t total_matches = 0;
    int64_t total_len = 0;
    for (int64_t i = 0; i < 5000; i++) {
        regex_t re;
        if (regcomp(&re, pattern, REG_EXTENDED) != 0) return 1;
        if (regexec(&re, sample, 0, NULL, 0) == 0) total_matches++;
        regfree(&re);

        if (regcomp(&re, pattern, REG_EXTENDED) != 0) return 1;
        const char* cur = sample;
        regmatch_t pm;
        while (regexec(&re, cur, 1, &pm, 0) == 0) {
            int64_t mlen = (int64_t)(pm.rm_eo - pm.rm_so);
            if (mlen == 0) {
                if (*cur == '\0') break;
                cur++;
                continue;
            }
            total_len += mlen;
            cur += pm.rm_eo;
        }
        regfree(&re);
    }
    printf("%" PRId64 " %" PRId64 "\n", total_matches, total_len);
    return 0;
}
