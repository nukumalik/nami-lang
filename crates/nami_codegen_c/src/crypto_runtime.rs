use super::*;

impl CGenerator {
    pub(super) fn emit_crypto_runtime(&mut self) {
        let code = r#"
/* ===== std/crypto (Pure ISO C11, zero external deps) ===== */
#define NAMI_HAS_CRYPTO_RUNTIME 1

typedef struct {
    uint32_t state[8];
    uint64_t bitlen;
    uint8_t data[64];
    size_t datalen;
} nami_sha256_ctx_t;

static const uint32_t nami_sha256_k[64] = {
    0x428a2f98u,0x71374491u,0xb5c0fbcfu,0xe9b5dba5u,0x3956c25bu,0x59f111f1u,0x923f82a4u,0xab1c5ed5u,
    0xd807aa98u,0x12835b01u,0x243185beu,0x550c7dc3u,0x72be5d74u,0x80deb1feu,0x9bdc06a7u,0xc19bf174u,
    0xe49b69c1u,0xefbe4786u,0x0fc19dc6u,0x240ca1ccu,0x2de92c6fu,0x4a7484aau,0x5cb0a9dcu,0x76f988dau,
    0x983e5152u,0xa831c66du,0xb00327c8u,0xbf597fc7u,0xc6e00bf3u,0xd5a79147u,0x06ca6351u,0x14292967u,
    0x27b70a85u,0x2e1b2138u,0x4d2c6dfcu,0x53380d13u,0x650a7354u,0x766a0abbu,0x81c2c92eu,0x92722c85u,
    0xa2bfe8a1u,0xa81a664bu,0xc24b8b70u,0xc76c51a3u,0xd192e819u,0xd6990624u,0xf40e3585u,0x106aa070u,
    0x19a4c116u,0x1e376c08u,0x2748774cu,0x34b0bcb5u,0x391c0cb3u,0x4ed8aa4au,0x5b9cca4fu,0x682e6ff3u,
    0x748f82eeu,0x78a5636fu,0x84c87814u,0x8cc70208u,0x90befffau,0xa4506cebu,0xbef9a3f7u,0xc67178f2u
};

static inline uint32_t nami_rotr32(uint32_t x, unsigned n) {
    return (x >> n) | (x << (32u - n));
}

static void nami_sha256_transform(nami_sha256_ctx_t* ctx, const uint8_t data[64]) {
    uint32_t m[64];
    for (int i = 0; i < 16; i++) {
        m[i] = ((uint32_t)data[i * 4] << 24) |
               ((uint32_t)data[i * 4 + 1] << 16) |
               ((uint32_t)data[i * 4 + 2] << 8) |
               ((uint32_t)data[i * 4 + 3]);
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = nami_rotr32(m[i - 15], 7) ^ nami_rotr32(m[i - 15], 18) ^ (m[i - 15] >> 3);
        uint32_t s1 = nami_rotr32(m[i - 2], 17) ^ nami_rotr32(m[i - 2], 19) ^ (m[i - 2] >> 10);
        m[i] = m[i - 16] + s0 + m[i - 7] + s1;
    }
    uint32_t a = ctx->state[0], b = ctx->state[1], c = ctx->state[2], d = ctx->state[3];
    uint32_t e = ctx->state[4], f = ctx->state[5], g = ctx->state[6], h = ctx->state[7];
    for (int i = 0; i < 64; i++) {
        uint32_t S1 = nami_rotr32(e, 6) ^ nami_rotr32(e, 11) ^ nami_rotr32(e, 25);
        uint32_t ch = (e & f) ^ ((~e) & g);
        uint32_t t1 = h + S1 + ch + nami_sha256_k[i] + m[i];
        uint32_t S0 = nami_rotr32(a, 2) ^ nami_rotr32(a, 13) ^ nami_rotr32(a, 22);
        uint32_t maj = (a & b) ^ (a & c) ^ (b & c);
        uint32_t t2 = S0 + maj;
        h = g; g = f; f = e; e = d + t1;
        d = c; c = b; b = a; a = t1 + t2;
    }
    ctx->state[0] += a; ctx->state[1] += b; ctx->state[2] += c; ctx->state[3] += d;
    ctx->state[4] += e; ctx->state[5] += f; ctx->state[6] += g; ctx->state[7] += h;
}

static void nami_sha256_init(nami_sha256_ctx_t* ctx) {
    ctx->datalen = 0;
    ctx->bitlen = 0;
    ctx->state[0] = 0x6a09e667u;
    ctx->state[1] = 0xbb67ae85u;
    ctx->state[2] = 0x3c6ef372u;
    ctx->state[3] = 0xa54ff53au;
    ctx->state[4] = 0x510e527fu;
    ctx->state[5] = 0x9b05688cu;
    ctx->state[6] = 0x1f83d9abu;
    ctx->state[7] = 0x5be0cd19u;
}

static void nami_sha256_update(nami_sha256_ctx_t* ctx, const uint8_t* data, size_t len) {
    for (size_t i = 0; i < len; i++) {
        ctx->data[ctx->datalen++] = data[i];
        if (ctx->datalen == 64) {
            nami_sha256_transform(ctx, ctx->data);
            ctx->bitlen += 512;
            ctx->datalen = 0;
        }
    }
}

static void nami_sha256_final(nami_sha256_ctx_t* ctx, uint8_t hash[32]) {
    size_t i = ctx->datalen;
    if (ctx->datalen < 56) {
        ctx->data[i++] = 0x80;
        while (i < 56) ctx->data[i++] = 0x00;
    } else {
        ctx->data[i++] = 0x80;
        while (i < 64) ctx->data[i++] = 0x00;
        nami_sha256_transform(ctx, ctx->data);
        memset(ctx->data, 0, 56);
    }
    ctx->bitlen += (uint64_t)ctx->datalen * 8u;
    ctx->data[63] = (uint8_t)(ctx->bitlen);
    ctx->data[62] = (uint8_t)(ctx->bitlen >> 8);
    ctx->data[61] = (uint8_t)(ctx->bitlen >> 16);
    ctx->data[60] = (uint8_t)(ctx->bitlen >> 24);
    ctx->data[59] = (uint8_t)(ctx->bitlen >> 32);
    ctx->data[58] = (uint8_t)(ctx->bitlen >> 40);
    ctx->data[57] = (uint8_t)(ctx->bitlen >> 48);
    ctx->data[56] = (uint8_t)(ctx->bitlen >> 56);
    nami_sha256_transform(ctx, ctx->data);
    for (int j = 0; j < 8; j++) {
        hash[j * 4]     = (uint8_t)((ctx->state[j] >> 24) & 0xffu);
        hash[j * 4 + 1] = (uint8_t)((ctx->state[j] >> 16) & 0xffu);
        hash[j * 4 + 2] = (uint8_t)((ctx->state[j] >> 8) & 0xffu);
        hash[j * 4 + 3] = (uint8_t)(ctx->state[j] & 0xffu);
    }
}

static nami_str_t nami_bytes_to_hex(const uint8_t* data, size_t len) {
    static const char hex[] = "0123456789abcdef";
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(len * 2 + 1, &buf);
    if (!buf) return res;
    for (size_t i = 0; i < len; i++) {
        buf[i * 2]     = hex[(data[i] >> 4) & 0x0fu];
        buf[i * 2 + 1] = hex[data[i] & 0x0fu];
    }
    buf[len * 2] = '\0';
    return res;
}

static inline nami_str_t sha256(nami_str_t s) {
    const char* p = s.ptr ? s.ptr : "";
    nami_sha256_ctx_t ctx;
    uint8_t hash[32];
    nami_sha256_init(&ctx);
    nami_sha256_update(&ctx, (const uint8_t*)p, strlen(p));
    nami_sha256_final(&ctx, hash);
    return nami_bytes_to_hex(hash, 32);
}

static inline nami_str_t hmacSha256(nami_str_t key, nami_str_t msg) {
    const char* kp = key.ptr ? key.ptr : "";
    const char* mp = msg.ptr ? msg.ptr : "";
    size_t klen = strlen(kp);
    size_t mlen = strlen(mp);
    uint8_t kblock[64];
    memset(kblock, 0, sizeof(kblock));
    if (klen > 64) {
        nami_sha256_ctx_t kctx;
        nami_sha256_init(&kctx);
        nami_sha256_update(&kctx, (const uint8_t*)kp, klen);
        nami_sha256_final(&kctx, kblock);
    } else {
        memcpy(kblock, kp, klen);
    }
    uint8_t ipad[64], opad[64];
    for (int i = 0; i < 64; i++) {
        ipad[i] = kblock[i] ^ 0x36u;
        opad[i] = kblock[i] ^ 0x5cu;
    }
    uint8_t inner[32], outer[32];
    nami_sha256_ctx_t ictx;
    nami_sha256_init(&ictx);
    nami_sha256_update(&ictx, ipad, 64);
    nami_sha256_update(&ictx, (const uint8_t*)mp, mlen);
    nami_sha256_final(&ictx, inner);

    nami_sha256_ctx_t octx;
    nami_sha256_init(&octx);
    nami_sha256_update(&octx, opad, 64);
    nami_sha256_update(&octx, inner, 32);
    nami_sha256_final(&octx, outer);
    memset(kblock, 0, sizeof(kblock));
    memset(ipad, 0, sizeof(ipad));
    memset(opad, 0, sizeof(opad));
    return nami_bytes_to_hex(outer, 32);
}

static inline nami_str_t hexEncode(nami_str_t s) {
    const char* p = s.ptr ? s.ptr : "";
    return nami_bytes_to_hex((const uint8_t*)p, strlen(p));
}

static int nami_hex_val(char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static inline nami_tuple_string_opt_error_t hexDecode(nami_str_t s) {
    const char* p = s.ptr ? s.ptr : "";
    size_t len = strlen(p);
    if (len % 2 != 0) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("hexDecode: odd length input") } }
        };
    }
    size_t out_len = len / 2;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(out_len + 1, &buf);
    if (!buf) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("out of memory") } }
        };
    }
    for (size_t i = 0; i < out_len; i++) {
        int hi = nami_hex_val(p[i * 2]);
        int lo = nami_hex_val(p[i * 2 + 1]);
        if (hi < 0 || lo < 0) {
            nami_str_release(res);
            return (nami_tuple_string_opt_error_t){
                .v0 = nami_str_lit(""),
                .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("hexDecode: invalid hex character") } }
            };
        }
        buf[i] = (char)((hi << 4) | lo);
    }
    buf[out_len] = '\0';
    return (nami_tuple_string_opt_error_t){
        .v0 = res,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_str_t base64Encode(nami_str_t s) {
    static const char tbl[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const uint8_t* p = (const uint8_t*)(s.ptr ? s.ptr : "");
    size_t len = strlen((const char*)p);
    size_t out_len = ((len + 2) / 3) * 4;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(out_len + 1, &buf);
    if (!buf) return res;
    size_t o = 0;
    for (size_t i = 0; i < len; i += 3) {
        uint32_t a = p[i];
        uint32_t b = (i + 1 < len) ? p[i + 1] : 0;
        uint32_t c = (i + 2 < len) ? p[i + 2] : 0;
        uint32_t triple = (a << 16) | (b << 8) | c;
        buf[o++] = tbl[(triple >> 18) & 0x3fu];
        buf[o++] = tbl[(triple >> 12) & 0x3fu];
        buf[o++] = (i + 1 < len) ? tbl[(triple >> 6) & 0x3fu] : '=';
        buf[o++] = (i + 2 < len) ? tbl[triple & 0x3fu] : '=';
    }
    buf[o] = '\0';
    return res;
}

static int nami_b64_val(char c) {
    if (c >= 'A' && c <= 'Z') return c - 'A';
    if (c >= 'a' && c <= 'z') return c - 'a' + 26;
    if (c >= '0' && c <= '9') return c - '0' + 52;
    if (c == '+') return 62;
    if (c == '/') return 63;
    return -1;
}

static inline nami_tuple_string_opt_error_t base64Decode(nami_str_t s) {
    const char* p = s.ptr ? s.ptr : "";
    size_t len = strlen(p);
    if (len == 0) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    if (len % 4 != 0) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("base64Decode: invalid length") } }
        };
    }
    size_t out_len = (len / 4) * 3;
    if (p[len - 1] == '=') out_len--;
    if (len >= 2 && p[len - 2] == '=') out_len--;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(out_len + 1, &buf);
    if (!buf) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("out of memory") } }
        };
    }
    size_t o = 0;
    for (size_t i = 0; i < len; i += 4) {
        int a = nami_b64_val(p[i]);
        int b = nami_b64_val(p[i + 1]);
        int c = (p[i + 2] == '=') ? 0 : nami_b64_val(p[i + 2]);
        int d = (p[i + 3] == '=') ? 0 : nami_b64_val(p[i + 3]);
        if (a < 0 || b < 0 || c < 0 || d < 0) {
            nami_str_release(res);
            return (nami_tuple_string_opt_error_t){
                .v0 = nami_str_lit(""),
                .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("base64Decode: invalid character") } }
            };
        }
        uint32_t triple = ((uint32_t)a << 18) | ((uint32_t)b << 12) | ((uint32_t)c << 6) | (uint32_t)d;
        if (o < out_len) buf[o++] = (char)((triple >> 16) & 0xffu);
        if (p[i + 2] != '=' && o < out_len) buf[o++] = (char)((triple >> 8) & 0xffu);
        if (p[i + 3] != '=' && o < out_len) buf[o++] = (char)(triple & 0xffu);
    }
    buf[out_len] = '\0';
    return (nami_tuple_string_opt_error_t){
        .v0 = res,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

/* ===== Binary-safe SHA-256 / HMAC-SHA256 / Base64URL / CSPRNG / Constant-time ===== */

#ifdef _WIN32
#include <windows.h>
#include <bcrypt.h>
#else
#include <fcntl.h>
#include <unistd.h>
#if defined(__linux__) || defined(__ANDROID__)
#include <sys/random.h>
#endif
#endif

static inline bool nami_csprng_fill(uint8_t* buf, size_t len) {
    if (len == 0) return true;
    if (!buf) return false;
#if defined(_WIN32)
    if (len > (size_t)ULONG_MAX) return false;
    return BCryptGenRandom(NULL, buf, (ULONG)len, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0;
#elif defined(__APPLE__) || defined(__FreeBSD__) || defined(__OpenBSD__) || defined(__NetBSD__)
    arc4random_buf(buf, len);
    return true;
#else
    size_t off = 0;
#if defined(__linux__) || defined(__ANDROID__)
    while (off < len) {
        size_t chunk = len - off;
        if (chunk > 256) chunk = 256;
        if (getentropy(buf + off, chunk) != 0) {
            break;
        }
        off += chunk;
    }
    if (off == len) return true;
#endif
    int fd = open("/dev/urandom", O_RDONLY);
    if (fd < 0) return false;
    while (off < len) {
        ssize_t n = read(fd, buf + off, len - off);
        if (n < 0) {
            if (errno == EINTR) continue;
            close(fd);
            return false;
        }
        if (n == 0) {
            close(fd);
            return false;
        }
        off += (size_t)n;
    }
    close(fd);
    return true;
#endif
}

static inline nami_tuple_arr_u8_opt_error_t randomBytes(int64_t len) {
    nami_arr_u8_t empty = (nami_arr_u8_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    if (len < 0 || len > 65536) {
        return (nami_tuple_arr_u8_opt_error_t){
            .v0 = empty,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("randomBytes: len must be between 0 and 65536") } }
        };
    }
    if (len == 0) {
        return (nami_tuple_arr_u8_opt_error_t){
            .v0 = empty,
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    uint8_t* buf = (uint8_t*)malloc((size_t)len);
    if (!buf) {
        return (nami_tuple_arr_u8_opt_error_t){
            .v0 = empty,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("randomBytes: out of memory") } }
        };
    }
    if (!nami_csprng_fill(buf, (size_t)len)) {
        free(buf);
        return (nami_tuple_arr_u8_opt_error_t){
            .v0 = empty,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("randomBytes: OS CSPRNG failed") } }
        };
    }
#ifdef NAMI_ARC_DEBUG
    nami_arc_live++;
#endif
    return (nami_tuple_arr_u8_opt_error_t){
        .v0 = (nami_arr_u8_t){ .data = buf, .length = len, .cap = len, .heap = true },
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_string_opt_error_t randomHex(int64_t byteLen) {
    if (byteLen < 0 || byteLen > 65536) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("randomHex: byteLen must be between 0 and 65536") } }
        };
    }
    if (byteLen == 0) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    uint8_t* tmp = (uint8_t*)malloc((size_t)byteLen);
    if (!tmp) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("randomHex: out of memory") } }
        };
    }
    if (!nami_csprng_fill(tmp, (size_t)byteLen)) {
        free(tmp);
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("randomHex: OS CSPRNG failed") } }
        };
    }
    nami_str_t hex = nami_bytes_to_hex(tmp, (size_t)byteLen);
    memset(tmp, 0, (size_t)byteLen);
    free(tmp);
    return (nami_tuple_string_opt_error_t){
        .v0 = hex,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline bool constantTimeEq(nami_str_t a, nami_str_t b) {
    const unsigned char* pa = (const unsigned char*)(a.ptr ? a.ptr : "");
    const unsigned char* pb = (const unsigned char*)(b.ptr ? b.ptr : "");
    size_t la = strlen((const char*)pa);
    size_t lb = strlen((const char*)pb);
    size_t maxl = la > lb ? la : lb;
    unsigned char diff = (unsigned char)((la ^ lb) != 0);
    for (size_t i = 0; i < maxl; i++) {
        unsigned char ca = (i < la) ? pa[i] : 0;
        unsigned char cb = (i < lb) ? pb[i] : 0;
        diff |= (unsigned char)(ca ^ cb);
    }
    return diff == 0;
}

static inline bool constantTimeEqBytes(nami_arr_u8_t a, nami_arr_u8_t b) {
    size_t la = (a.length > 0 && a.data) ? (size_t)a.length : 0;
    size_t lb = (b.length > 0 && b.data) ? (size_t)b.length : 0;
    size_t maxl = la > lb ? la : lb;
    unsigned char diff = (unsigned char)((la ^ lb) != 0);
    for (size_t i = 0; i < maxl; i++) {
        unsigned char ca = (i < la) ? a.data[i] : 0;
        unsigned char cb = (i < lb) ? b.data[i] : 0;
        diff |= (unsigned char)(ca ^ cb);
    }
    return diff == 0;
}

static inline nami_str_t sha256Bytes(nami_arr_u8_t data) {
    nami_sha256_ctx_t ctx;
    uint8_t hash[32];
    nami_sha256_init(&ctx);
    if (data.data && data.length > 0) {
        nami_sha256_update(&ctx, data.data, (size_t)data.length);
    }
    nami_sha256_final(&ctx, hash);
    return nami_bytes_to_hex(hash, 32);
}

static inline nami_str_t hmacSha256Bytes(nami_arr_u8_t key, nami_arr_u8_t data) {
    size_t klen = (key.data && key.length > 0) ? (size_t)key.length : 0;
    size_t mlen = (data.data && data.length > 0) ? (size_t)data.length : 0;
    uint8_t kblock[64];
    memset(kblock, 0, sizeof(kblock));
    if (klen > 64) {
        nami_sha256_ctx_t kctx;
        nami_sha256_init(&kctx);
        nami_sha256_update(&kctx, key.data, klen);
        nami_sha256_final(&kctx, kblock);
    } else if (klen > 0) {
        memcpy(kblock, key.data, klen);
    }
    uint8_t ipad[64], opad[64];
    for (int i = 0; i < 64; i++) {
        ipad[i] = kblock[i] ^ 0x36u;
        opad[i] = kblock[i] ^ 0x5cu;
    }
    uint8_t inner[32], outer[32];
    nami_sha256_ctx_t ictx;
    nami_sha256_init(&ictx);
    nami_sha256_update(&ictx, ipad, 64);
    if (mlen > 0) nami_sha256_update(&ictx, data.data, mlen);
    nami_sha256_final(&ictx, inner);

    nami_sha256_ctx_t octx;
    nami_sha256_init(&octx);
    nami_sha256_update(&octx, opad, 64);
    nami_sha256_update(&octx, inner, 32);
    nami_sha256_final(&octx, outer);
    memset(kblock, 0, sizeof(kblock));
    memset(ipad, 0, sizeof(ipad));
    memset(opad, 0, sizeof(opad));
    return nami_bytes_to_hex(outer, 32);
}

static inline nami_str_t nami_base64url_encode_raw(const uint8_t* p, size_t len) {
    static const char tbl[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    size_t out_len = (len / 3) * 4;
    size_t rem = len % 3;
    if (rem == 1) out_len += 2;
    else if (rem == 2) out_len += 3;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(out_len + 1, &buf);
    if (!buf) return res;
    size_t o = 0;
    for (size_t i = 0; i < len; i += 3) {
        uint32_t a = p[i];
        uint32_t b = (i + 1 < len) ? p[i + 1] : 0;
        uint32_t c = (i + 2 < len) ? p[i + 2] : 0;
        uint32_t triple = (a << 16) | (b << 8) | c;
        buf[o++] = tbl[(triple >> 18) & 0x3fu];
        buf[o++] = tbl[(triple >> 12) & 0x3fu];
        if (i + 1 < len) buf[o++] = tbl[(triple >> 6) & 0x3fu];
        if (i + 2 < len) buf[o++] = tbl[triple & 0x3fu];
    }
    buf[o] = '\0';
    return res;
}

static inline nami_str_t base64UrlEncode(nami_str_t s) {
    const uint8_t* p = (const uint8_t*)(s.ptr ? s.ptr : "");
    return nami_base64url_encode_raw(p, strlen((const char*)p));
}

static int nami_b64url_val(char c) {
    if (c >= 'A' && c <= 'Z') return c - 'A';
    if (c >= 'a' && c <= 'z') return c - 'a' + 26;
    if (c >= '0' && c <= '9') return c - '0' + 52;
    if (c == '-') return 62;
    if (c == '_') return 63;
    return -1;
}

static inline nami_tuple_string_opt_error_t base64UrlDecode(nami_str_t s) {
    const char* p = s.ptr ? s.ptr : "";
    size_t len = strlen(p);
    while (len > 0 && p[len - 1] == '=') len--;
    if (len == 0) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    size_t rem = len % 4;
    if (rem == 1) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("base64UrlDecode: invalid length") } }
        };
    }
    size_t out_len = (len / 4) * 3;
    if (rem == 2) out_len += 1;
    else if (rem == 3) out_len += 2;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(out_len + 1, &buf);
    if (!buf) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("out of memory") } }
        };
    }
    size_t o = 0;
    for (size_t i = 0; i < len; i += 4) {
        int a = nami_b64url_val(p[i]);
        int b = (i + 1 < len) ? nami_b64url_val(p[i + 1]) : -1;
        int c = (i + 2 < len) ? nami_b64url_val(p[i + 2]) : 0;
        int d = (i + 3 < len) ? nami_b64url_val(p[i + 3]) : 0;
        if (a < 0 || b < 0 || c < 0 || d < 0) {
            nami_str_release(res);
            return (nami_tuple_string_opt_error_t){
                .v0 = nami_str_lit(""),
                .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("base64UrlDecode: invalid character") } }
            };
        }
        uint32_t triple = ((uint32_t)a << 18) | ((uint32_t)b << 12) | ((uint32_t)c << 6) | (uint32_t)d;
        if (o < out_len) buf[o++] = (char)((triple >> 16) & 0xffu);
        if (i + 2 < len && o < out_len) buf[o++] = (char)((triple >> 8) & 0xffu);
        if (i + 3 < len && o < out_len) buf[o++] = (char)(triple & 0xffu);
    }
    buf[out_len] = '\0';
    return (nami_tuple_string_opt_error_t){
        .v0 = res,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }
}
