use super::*;

pub(super) const REGEX_RUNTIME_C: &str = r#"
/* ===== std/regex (Pure C11 Pike VM, UTF-8 safe, leftmost-first, ARC-safe) ===== */

#ifndef NAMI_TLS
#ifdef _MSC_VER
#define NAMI_TLS __declspec(thread)
#else
#define NAMI_TLS _Thread_local
#endif
#endif

#define NAMI_RX_MAX_PATTERN_LEN 4096u
#define NAMI_RX_MAX_INSTS       16384u
#define NAMI_RX_MAX_DEPTH       64u
#define NAMI_RX_MAX_CAPTURES    32u
#define NAMI_RX_MAX_PREFIX      64u
#define NAMI_REGEX_CACHE_CAP    16
#define NAMI_RX_DFA_MAX_INSTS   512u
#define NAMI_RX_DFA_WORDS       (NAMI_RX_DFA_MAX_INSTS / 64u)
#define NAMI_RX_DFA_INIT_CAP    16u
#define NAMI_RX_DFA_MAX_STATES  256u
#define NAMI_RX_DFA_HASH_CAP    512u
#define NAMI_RX_DFA_UNKNOWN     (-1)
#define NAMI_RX_DFA_DEAD        (-2)
#define NAMI_RX_DFA_OVERFLOW    (-3)

typedef struct {
    uint32_t lo;
    uint32_t hi;
} nami_rx_range_t;

typedef struct {
    bool negated;
    uint64_t ascii_lo;
    uint64_t ascii_hi;
    nami_rx_range_t* ranges;
    size_t num_ranges;
    size_t cap_ranges;
} nami_rx_class_t;

enum {
    NAMI_RX_OP_MATCH = 0,
    NAMI_RX_OP_CHAR,
    NAMI_RX_OP_ANY,
    NAMI_RX_OP_CLASS,
    NAMI_RX_OP_JMP,
    NAMI_RX_OP_SPLIT,
    NAMI_RX_OP_SAVE,
    NAMI_RX_OP_BOL,
    NAMI_RX_OP_EOL
};

typedef struct {
    uint8_t op;
    uint32_t cp;
    uint32_t arg;
    int32_t out;
    int32_t out1;
} nami_rx_inst_t;

typedef struct {
    int32_t next[128];
    uint64_t nfa_bits[NAMI_RX_DFA_WORDS];
    uint8_t is_match;
} nami_rx_dfa_state_t;

typedef struct {
    nami_rx_dfa_state_t* states;
    size_t count;
    size_t cap;
    size_t n_words;
    int32_t hash[NAMI_RX_DFA_HASH_CAP];
} nami_rx_dfa_t;

typedef struct {
    nami_rx_inst_t* insts;
    size_t num_insts;
    size_t cap_insts;
    nami_rx_class_t* classes;
    size_t num_classes;
    size_t cap_classes;
    uint32_t num_groups;
    bool anchored_start;
    uint8_t prefix[NAMI_RX_MAX_PREFIX];
    size_t prefix_len;
    bool dfa_eligible;
    bool dfa_overflow;
    bool dfa_empty_match;
    uint64_t dfa_start_lo;
    uint64_t dfa_start_hi;
    nami_rx_dfa_t* dfa;
} nami_rx_prog_t;

/* Decode one UTF-8 codepoint from (data, len) at pos.
 * Invalid/truncated/overlong/surrogate/>U+10FFFF bytes yield U+FFFD and advance 1 byte. */
static size_t nami_rx_utf8_decode(const uint8_t* data, size_t len, size_t pos, uint32_t* out_cp) {
    if (pos >= len) {
        if (out_cp) *out_cp = 0;
        return 0;
    }
    uint8_t b0 = data[pos];
    if (b0 < 0x80u) {
        if (out_cp) *out_cp = (uint32_t)b0;
        return 1;
    }
    if ((b0 & 0xE0u) == 0xC0u && pos + 1 < len) {
        uint8_t b1 = data[pos + 1];
        if ((b1 & 0xC0u) == 0x80u) {
            uint32_t cp = ((uint32_t)(b0 & 0x1Fu) << 6) | (uint32_t)(b1 & 0x3Fu);
            if (cp >= 0x80u) {
                if (out_cp) *out_cp = cp;
                return 2;
            }
        }
    } else if ((b0 & 0xF0u) == 0xE0u && pos + 2 < len) {
        uint8_t b1 = data[pos + 1];
        uint8_t b2 = data[pos + 2];
        if ((b1 & 0xC0u) == 0x80u && (b2 & 0xC0u) == 0x80u) {
            uint32_t cp = ((uint32_t)(b0 & 0x0Fu) << 12) |
                          ((uint32_t)(b1 & 0x3Fu) << 6) |
                          (uint32_t)(b2 & 0x3Fu);
            if (cp >= 0x800u && !(cp >= 0xD800u && cp <= 0xDFFFu)) {
                if (out_cp) *out_cp = cp;
                return 3;
            }
        }
    } else if ((b0 & 0xF8u) == 0xF0u && pos + 3 < len) {
        uint8_t b1 = data[pos + 1];
        uint8_t b2 = data[pos + 2];
        uint8_t b3 = data[pos + 3];
        if ((b1 & 0xC0u) == 0x80u && (b2 & 0xC0u) == 0x80u && (b3 & 0xC0u) == 0x80u) {
            uint32_t cp = ((uint32_t)(b0 & 0x07u) << 18) |
                          ((uint32_t)(b1 & 0x3Fu) << 12) |
                          ((uint32_t)(b2 & 0x3Fu) << 6) |
                          (uint32_t)(b3 & 0x3Fu);
            if (cp >= 0x10000u && cp <= 0x10FFFFu) {
                if (out_cp) *out_cp = cp;
                return 4;
            }
        }
    }
    if (out_cp) *out_cp = 0xFFFDu;
    return 1;
}

static size_t nami_rx_utf8_encode(uint32_t cp, uint8_t out[4]) {
    if (cp <= 0x7Fu) {
        out[0] = (uint8_t)cp;
        return 1;
    } else if (cp <= 0x7FFu) {
        out[0] = (uint8_t)(0xC0u | (cp >> 6));
        out[1] = (uint8_t)(0x80u | (cp & 0x3Fu));
        return 2;
    } else if (cp <= 0xFFFFu) {
        out[0] = (uint8_t)(0xE0u | (cp >> 12));
        out[1] = (uint8_t)(0x80u | ((cp >> 6) & 0x3Fu));
        out[2] = (uint8_t)(0x80u | (cp & 0x3Fu));
        return 3;
    } else if (cp <= 0x10FFFFu) {
        out[0] = (uint8_t)(0xF0u | (cp >> 18));
        out[1] = (uint8_t)(0x80u | ((cp >> 12) & 0x3Fu));
        out[2] = (uint8_t)(0x80u | ((cp >> 6) & 0x3Fu));
        out[3] = (uint8_t)(0x80u | (cp & 0x3Fu));
        return 4;
    }
    out[0] = 0xEFu; out[1] = 0xBFu; out[2] = 0xBDu;
    return 3;
}

static void nami_rx_class_free(nami_rx_class_t* c) {
    free(c->ranges);
    c->ranges = NULL;
    c->num_ranges = 0;
    c->cap_ranges = 0;
}

static void nami_rx_dfa_free(nami_rx_dfa_t* d) {
    if (!d) return;
    free(d->states);
    free(d);
}

static void nami_rx_prog_free(nami_rx_prog_t* p) {
    if (!p) return;
    nami_rx_dfa_free(p->dfa);
    p->dfa = NULL;
    free(p->insts);
    p->insts = NULL;
    p->num_insts = 0;
    p->cap_insts = 0;
    if (p->classes) {
        for (size_t i = 0; i < p->num_classes; i++) {
            nami_rx_class_free(&p->classes[i]);
        }
        free(p->classes);
        p->classes = NULL;
    }
    p->num_classes = 0;
    p->cap_classes = 0;
}

static bool nami_rx_class_add_range(nami_rx_class_t* c, uint32_t lo, uint32_t hi) {
    if (lo > hi) return false;
    uint32_t a_hi = hi < 127u ? hi : 127u;
    if (lo < 128u) {
        for (uint32_t cp = lo; cp <= a_hi; cp++) {
            if (cp < 64u) c->ascii_lo |= (UINT64_C(1) << cp);
            else c->ascii_hi |= (UINT64_C(1) << (cp - 64u));
        }
    }
    if (hi >= 128u) {
        uint32_t rlo = lo < 128u ? 128u : lo;
        if (c->num_ranges == c->cap_ranges) {
            size_t ncap = c->cap_ranges == 0 ? 4u : c->cap_ranges * 2u;
            nami_rx_range_t* nr = (nami_rx_range_t*)realloc(c->ranges, ncap * sizeof(nami_rx_range_t));
            if (!nr) return false;
            c->ranges = nr;
            c->cap_ranges = ncap;
        }
        c->ranges[c->num_ranges].lo = rlo;
        c->ranges[c->num_ranges].hi = hi;
        c->num_ranges++;
    }
    return true;
}

static bool nami_rx_class_add_digit(nami_rx_class_t* c) {
    return nami_rx_class_add_range(c, '0', '9');
}

static bool nami_rx_class_add_word(nami_rx_class_t* c) {
    return nami_rx_class_add_range(c, '0', '9') &&
           nami_rx_class_add_range(c, 'A', 'Z') &&
           nami_rx_class_add_range(c, 'a', 'z') &&
           nami_rx_class_add_range(c, '_', '_');
}

static bool nami_rx_class_add_space(nami_rx_class_t* c) {
    return nami_rx_class_add_range(c, '\t', '\r') &&
           nami_rx_class_add_range(c, ' ', ' ');
}

static bool nami_rx_class_add_neg_digit(nami_rx_class_t* c) {
    return nami_rx_class_add_range(c, 0u, '0' - 1u) &&
           nami_rx_class_add_range(c, '9' + 1u, 0x10FFFFu);
}

static bool nami_rx_class_add_neg_word(nami_rx_class_t* c) {
    return nami_rx_class_add_range(c, 0u, '0' - 1u) &&
           nami_rx_class_add_range(c, '9' + 1u, 'A' - 1u) &&
           nami_rx_class_add_range(c, 'Z' + 1u, '_' - 1u) &&
           nami_rx_class_add_range(c, '_' + 1u, 'a' - 1u) &&
           nami_rx_class_add_range(c, 'z' + 1u, 0x10FFFFu);
}

static bool nami_rx_class_add_neg_space(nami_rx_class_t* c) {
    return nami_rx_class_add_range(c, 0u, '\t' - 1u) &&
           nami_rx_class_add_range(c, '\r' + 1u, ' ' - 1u) &&
           nami_rx_class_add_range(c, ' ' + 1u, 0x10FFFFu);
}

static bool nami_rx_class_add_posix(nami_rx_class_t* c, const char* name, size_t nlen) {
    if (nlen == 5 && memcmp(name, "alnum", 5) == 0) {
        return nami_rx_class_add_range(c, '0', '9') &&
               nami_rx_class_add_range(c, 'A', 'Z') &&
               nami_rx_class_add_range(c, 'a', 'z');
    }
    if (nlen == 5 && memcmp(name, "alpha", 5) == 0) {
        return nami_rx_class_add_range(c, 'A', 'Z') &&
               nami_rx_class_add_range(c, 'a', 'z');
    }
    if (nlen == 5 && memcmp(name, "ascii", 5) == 0) {
        return nami_rx_class_add_range(c, 0u, 127u);
    }
    if (nlen == 5 && memcmp(name, "blank", 5) == 0) {
        return nami_rx_class_add_range(c, '\t', '\t') &&
               nami_rx_class_add_range(c, ' ', ' ');
    }
    if (nlen == 5 && memcmp(name, "cntrl", 5) == 0) {
        return nami_rx_class_add_range(c, 0u, 31u) &&
               nami_rx_class_add_range(c, 127u, 127u);
    }
    if (nlen == 5 && memcmp(name, "digit", 5) == 0) {
        return nami_rx_class_add_digit(c);
    }
    if (nlen == 5 && memcmp(name, "graph", 5) == 0) {
        return nami_rx_class_add_range(c, 33u, 126u);
    }
    if (nlen == 5 && memcmp(name, "lower", 5) == 0) {
        return nami_rx_class_add_range(c, 'a', 'z');
    }
    if (nlen == 5 && memcmp(name, "print", 5) == 0) {
        return nami_rx_class_add_range(c, 32u, 126u);
    }
    if (nlen == 5 && memcmp(name, "punct", 5) == 0) {
        return nami_rx_class_add_range(c, 33u, 47u) &&
               nami_rx_class_add_range(c, 58u, 64u) &&
               nami_rx_class_add_range(c, 91u, 96u) &&
               nami_rx_class_add_range(c, 123u, 126u);
    }
    if (nlen == 5 && memcmp(name, "space", 5) == 0) {
        return nami_rx_class_add_space(c);
    }
    if (nlen == 5 && memcmp(name, "upper", 5) == 0) {
        return nami_rx_class_add_range(c, 'A', 'Z');
    }
    if (nlen == 4 && memcmp(name, "word", 4) == 0) {
        return nami_rx_class_add_word(c);
    }
    if (nlen == 6 && memcmp(name, "xdigit", 6) == 0) {
        return nami_rx_class_add_range(c, '0', '9') &&
               nami_rx_class_add_range(c, 'A', 'F') &&
               nami_rx_class_add_range(c, 'a', 'f');
    }
    return false;
}

static bool nami_rx_class_match(const nami_rx_class_t* c, uint32_t cp) {
    bool hit = false;
    if (cp < 64u) {
        hit = ((c->ascii_lo >> cp) & 1u) != 0;
    } else if (cp < 128u) {
        hit = ((c->ascii_hi >> (cp - 64u)) & 1u) != 0;
    } else {
        for (size_t i = 0; i < c->num_ranges; i++) {
            if (cp >= c->ranges[i].lo && cp <= c->ranges[i].hi) {
                hit = true;
                break;
            }
        }
    }
    return c->negated ? !hit : hit;
}

static int32_t nami_rx_prog_add_class(nami_rx_prog_t* p, const nami_rx_class_t* src) {
    if (p->num_classes == p->cap_classes) {
        size_t ncap = p->cap_classes == 0 ? 4u : p->cap_classes * 2u;
        nami_rx_class_t* nc = (nami_rx_class_t*)realloc(p->classes, ncap * sizeof(nami_rx_class_t));
        if (!nc) return -1;
        p->classes = nc;
        p->cap_classes = ncap;
    }
    nami_rx_class_t* dst = &p->classes[p->num_classes];
    dst->negated = src->negated;
    dst->ascii_lo = src->ascii_lo;
    dst->ascii_hi = src->ascii_hi;
    dst->ranges = NULL;
    dst->num_ranges = 0;
    dst->cap_ranges = 0;
    if (src->num_ranges > 0) {
        dst->ranges = (nami_rx_range_t*)malloc(src->num_ranges * sizeof(nami_rx_range_t));
        if (!dst->ranges) return -1;
        memcpy(dst->ranges, src->ranges, src->num_ranges * sizeof(nami_rx_range_t));
        dst->num_ranges = src->num_ranges;
        dst->cap_ranges = src->num_ranges;
    }
    return (int32_t)(p->num_classes++);
}

static int32_t nami_rx_prog_emit(nami_rx_prog_t* p, uint8_t op, uint32_t cp, uint32_t arg, int32_t out, int32_t out1) {
    if (p->num_insts >= NAMI_RX_MAX_INSTS) return -1;
    if (p->num_insts == p->cap_insts) {
        size_t ncap = p->cap_insts == 0 ? 32u : p->cap_insts * 2u;
        if (ncap > NAMI_RX_MAX_INSTS) ncap = NAMI_RX_MAX_INSTS;
        nami_rx_inst_t* ni = (nami_rx_inst_t*)realloc(p->insts, ncap * sizeof(nami_rx_inst_t));
        if (!ni) return -1;
        p->insts = ni;
        p->cap_insts = ncap;
    }
    int32_t pc = (int32_t)p->num_insts++;
    p->insts[pc].op = op;
    p->insts[pc].cp = cp;
    p->insts[pc].arg = arg;
    p->insts[pc].out = out;
    p->insts[pc].out1 = out1;
    return pc;
}

/* ===== Lightweight AST (freed immediately after compile) ===== */
enum {
    NAMI_RX_AST_EMPTY = 0,
    NAMI_RX_AST_CHAR,
    NAMI_RX_AST_ANY,
    NAMI_RX_AST_CLASS,
    NAMI_RX_AST_BOL,
    NAMI_RX_AST_EOL,
    NAMI_RX_AST_CONCAT,
    NAMI_RX_AST_ALT,
    NAMI_RX_AST_REPEAT,
    NAMI_RX_AST_GROUP
};

typedef struct nami_rx_ast_s nami_rx_ast_t;
struct nami_rx_ast_s {
    uint8_t kind;
    bool lazy;
    uint32_t cp;
    uint32_t class_idx;
    uint32_t group_idx; /* 0 = non-capturing, >= 1 = capturing */
    uint32_t min_rep;
    int32_t max_rep;    /* -1 = unbounded */
    nami_rx_ast_t* child;
    nami_rx_ast_t** items;
    size_t num_items;
    size_t cap_items;
};

static void nami_rx_ast_free(nami_rx_ast_t* n) {
    if (!n) return;
    if (n->child) nami_rx_ast_free(n->child);
    if (n->items) {
        for (size_t i = 0; i < n->num_items; i++) {
            nami_rx_ast_free(n->items[i]);
        }
        free(n->items);
    }
    free(n);
}

static nami_rx_ast_t* nami_rx_ast_new(uint8_t kind) {
    nami_rx_ast_t* n = (nami_rx_ast_t*)calloc(1, sizeof(nami_rx_ast_t));
    if (!n) return NULL;
    n->kind = kind;
    return n;
}

static bool nami_rx_ast_push(nami_rx_ast_t* parent, nami_rx_ast_t* child) {
    if (parent->num_items == parent->cap_items) {
        size_t ncap = parent->cap_items == 0 ? 4u : parent->cap_items * 2u;
        nami_rx_ast_t** ni = (nami_rx_ast_t**)realloc(parent->items, ncap * sizeof(nami_rx_ast_t*));
        if (!ni) return false;
        parent->items = ni;
        parent->cap_items = ncap;
    }
    parent->items[parent->num_items++] = child;
    return true;
}

typedef struct {
    const uint8_t* pat;
    size_t len;
    size_t pos;
    uint32_t depth;
    nami_rx_prog_t* prog;
    const char* err;
} nami_rx_parser_t;

static void nami_rx_set_err(nami_rx_parser_t* ps, const char* msg) {
    if (!ps->err) ps->err = msg;
}

static bool nami_rx_parse_escape_atom(nami_rx_parser_t* ps, nami_rx_ast_t** out_node) {
    if (ps->pos >= ps->len) {
        nami_rx_set_err(ps, "trailing backslash in regex");
        return false;
    }
    uint32_t cp = 0;
    size_t step = nami_rx_utf8_decode(ps->pat, ps->len, ps->pos, &cp);
    ps->pos += step;
    if (cp >= '1' && cp <= '9') {
        nami_rx_set_err(ps, "backreferences are not supported");
        return false;
    }
    if (cp == 'd' || cp == 'D' || cp == 'w' || cp == 'W' || cp == 's' || cp == 'S') {
        nami_rx_class_t cls;
        memset(&cls, 0, sizeof(cls));
        bool ok = false;
        if (cp == 'd') ok = nami_rx_class_add_digit(&cls);
        else if (cp == 'D') { cls.negated = true; ok = nami_rx_class_add_digit(&cls); }
        else if (cp == 'w') ok = nami_rx_class_add_word(&cls);
        else if (cp == 'W') { cls.negated = true; ok = nami_rx_class_add_word(&cls); }
        else if (cp == 's') ok = nami_rx_class_add_space(&cls);
        else { cls.negated = true; ok = nami_rx_class_add_space(&cls); }
        if (!ok) { nami_rx_class_free(&cls); nami_rx_set_err(ps, "out of memory"); return false; }
        int32_t ci = nami_rx_prog_add_class(ps->prog, &cls);
        nami_rx_class_free(&cls);
        if (ci < 0) { nami_rx_set_err(ps, "out of memory"); return false; }
        nami_rx_ast_t* n = nami_rx_ast_new(NAMI_RX_AST_CLASS);
        if (!n) { nami_rx_set_err(ps, "out of memory"); return false; }
        n->class_idx = (uint32_t)ci;
        *out_node = n;
        return true;
    }
    uint32_t lit = cp;
    switch (cp) {
        case 'n': lit = '\n'; break;
        case 'r': lit = '\r'; break;
        case 't': lit = '\t'; break;
        case 'f': lit = '\f'; break;
        case 'v': lit = '\v'; break;
        case 'a': lit = '\a'; break;
        case '0': lit = 0u; break;
        default: lit = cp; break;
    }
    nami_rx_ast_t* n = nami_rx_ast_new(NAMI_RX_AST_CHAR);
    if (!n) { nami_rx_set_err(ps, "out of memory"); return false; }
    n->cp = lit;
    *out_node = n;
    return true;
}

static bool nami_rx_parse_class_elem(nami_rx_parser_t* ps, uint32_t* out_cp, bool* out_is_shorthand, nami_rx_class_t* cls) {
    *out_is_shorthand = false;
    if (ps->pos >= ps->len) {
        nami_rx_set_err(ps, "unclosed character class");
        return false;
    }
    if (ps->pat[ps->pos] == '\\') {
        ps->pos++;
        if (ps->pos >= ps->len) {
            nami_rx_set_err(ps, "trailing backslash in character class");
            return false;
        }
        uint32_t cp = 0;
        size_t step = nami_rx_utf8_decode(ps->pat, ps->len, ps->pos, &cp);
        ps->pos += step;
        if (cp >= '1' && cp <= '9') {
            nami_rx_set_err(ps, "backreferences are not supported");
            return false;
        }
        if (cp == 'd' || cp == 'D' || cp == 'w' || cp == 'W' || cp == 's' || cp == 'S') {
            bool ok = false;
            if (cp == 'd') ok = nami_rx_class_add_digit(cls);
            else if (cp == 'D') ok = nami_rx_class_add_neg_digit(cls);
            else if (cp == 'w') ok = nami_rx_class_add_word(cls);
            else if (cp == 'W') ok = nami_rx_class_add_neg_word(cls);
            else if (cp == 's') ok = nami_rx_class_add_space(cls);
            else ok = nami_rx_class_add_neg_space(cls);
            if (!ok) { nami_rx_set_err(ps, "out of memory"); return false; }
            *out_is_shorthand = true;
            return true;
        }
        switch (cp) {
            case 'n': *out_cp = '\n'; break;
            case 'r': *out_cp = '\r'; break;
            case 't': *out_cp = '\t'; break;
            case 'f': *out_cp = '\f'; break;
            case 'v': *out_cp = '\v'; break;
            case 'a': *out_cp = '\a'; break;
            case '0': *out_cp = 0u; break;
            default: *out_cp = cp; break;
        }
        return true;
    }
    uint32_t cp = 0;
    size_t step = nami_rx_utf8_decode(ps->pat, ps->len, ps->pos, &cp);
    ps->pos += step;
    *out_cp = cp;
    return true;
}

static bool nami_rx_parse_class(nami_rx_parser_t* ps, nami_rx_ast_t** out_node) {
    nami_rx_class_t cls;
    memset(&cls, 0, sizeof(cls));
    if (ps->pos < ps->len && ps->pat[ps->pos] == '^') {
        cls.negated = true;
        ps->pos++;
    }
    bool first = true;
    while (ps->pos < ps->len) {
        if (ps->pat[ps->pos] == ']' && !first) {
            ps->pos++;
            int32_t ci = nami_rx_prog_add_class(ps->prog, &cls);
            nami_rx_class_free(&cls);
            if (ci < 0) { nami_rx_set_err(ps, "out of memory"); return false; }
            nami_rx_ast_t* n = nami_rx_ast_new(NAMI_RX_AST_CLASS);
            if (!n) { nami_rx_set_err(ps, "out of memory"); return false; }
            n->class_idx = (uint32_t)ci;
            *out_node = n;
            return true;
        }
        first = false;
        /* POSIX bracket class [:name:] */
        if (ps->pat[ps->pos] == '[' && ps->pos + 1 < ps->len && ps->pat[ps->pos + 1] == ':') {
            size_t start = ps->pos + 2;
            size_t end = start;
            while (end + 1 < ps->len && !(ps->pat[end] == ':' && ps->pat[end + 1] == ']')) {
                end++;
            }
            if (end + 1 >= ps->len) {
                nami_rx_class_free(&cls);
                nami_rx_set_err(ps, "unclosed POSIX character class");
                return false;
            }
            if (!nami_rx_class_add_posix(&cls, (const char*)(ps->pat + start), end - start)) {
                nami_rx_class_free(&cls);
                nami_rx_set_err(ps, "invalid POSIX character class");
                return false;
            }
            ps->pos = end + 2;
            continue;
        }
        uint32_t lo = 0;
        bool is_short = false;
        if (!nami_rx_parse_class_elem(ps, &lo, &is_short, &cls)) {
            nami_rx_class_free(&cls);
            return false;
        }
        if (is_short) continue;
        if (ps->pos + 1 < ps->len && ps->pat[ps->pos] == '-' && ps->pat[ps->pos + 1] != ']') {
            ps->pos++; /* consume '-' */
            uint32_t hi = 0;
            bool hi_short = false;
            if (!nami_rx_parse_class_elem(ps, &hi, &hi_short, &cls)) {
                nami_rx_class_free(&cls);
                return false;
            }
            if (hi_short) {
                nami_rx_class_free(&cls);
                nami_rx_set_err(ps, "invalid character range");
                return false;
            }
            if (lo > hi) {
                nami_rx_class_free(&cls);
                nami_rx_set_err(ps, "invalid character range (start > end)");
                return false;
            }
            if (!nami_rx_class_add_range(&cls, lo, hi)) {
                nami_rx_class_free(&cls);
                nami_rx_set_err(ps, "out of memory");
                return false;
            }
        } else {
            if (!nami_rx_class_add_range(&cls, lo, lo)) {
                nami_rx_class_free(&cls);
                nami_rx_set_err(ps, "out of memory");
                return false;
            }
        }
    }
    nami_rx_class_free(&cls);
    nami_rx_set_err(ps, "unclosed character class");
    return false;
}

static bool nami_rx_parse_alt(nami_rx_parser_t* ps, nami_rx_ast_t** out_node);

static bool nami_rx_parse_atom(nami_rx_parser_t* ps, nami_rx_ast_t** out_node) {
    if (ps->pos >= ps->len) return false;
    uint8_t b = ps->pat[ps->pos];
    if (b == '(') {
        ps->pos++;
        if (ps->depth >= NAMI_RX_MAX_DEPTH) {
            nami_rx_set_err(ps, "regex nesting depth exceeded (max 64)");
            return false;
        }
        uint32_t group_idx = 0;
        if (ps->pos < ps->len && ps->pat[ps->pos] == '?') {
            ps->pos++;
            if (ps->pos >= ps->len) {
                nami_rx_set_err(ps, "unsupported group syntax");
                return false;
            }
            uint8_t q = ps->pat[ps->pos];
            if (q == ':') {
                ps->pos++;
                group_idx = 0;
            } else if (q == '=' || q == '!') {
                nami_rx_set_err(ps, "lookaround assertions are not supported");
                return false;
            } else if (q == '<') {
                if (ps->pos + 1 < ps->len && (ps->pat[ps->pos + 1] == '=' || ps->pat[ps->pos + 1] == '!')) {
                    nami_rx_set_err(ps, "lookaround assertions are not supported");
                } else {
                    nami_rx_set_err(ps, "named capturing groups are not supported");
                }
                return false;
            } else {
                nami_rx_set_err(ps, "unsupported group syntax");
                return false;
            }
        } else {
            if (ps->prog->num_groups >= NAMI_RX_MAX_CAPTURES) {
                nami_rx_set_err(ps, "too many capturing groups (max 32)");
                return false;
            }
            group_idx = ++ps->prog->num_groups;
        }
        ps->depth++;
        nami_rx_ast_t* inner = NULL;
        bool ok = nami_rx_parse_alt(ps, &inner);
        ps->depth--;
        if (!ok) {
            nami_rx_ast_free(inner);
            return false;
        }
        if (ps->pos >= ps->len || ps->pat[ps->pos] != ')') {
            nami_rx_ast_free(inner);
            nami_rx_set_err(ps, "unclosed group '('");
            return false;
        }
        ps->pos++;
        nami_rx_ast_t* g = nami_rx_ast_new(NAMI_RX_AST_GROUP);
        if (!g) { nami_rx_ast_free(inner); nami_rx_set_err(ps, "out of memory"); return false; }
        g->group_idx = group_idx;
        g->child = inner;
        *out_node = g;
        return true;
    }
    if (b == '[') {
        ps->pos++;
        return nami_rx_parse_class(ps, out_node);
    }
    if (b == '\\') {
        ps->pos++;
        return nami_rx_parse_escape_atom(ps, out_node);
    }
    if (b == '.') {
        ps->pos++;
        nami_rx_ast_t* n = nami_rx_ast_new(NAMI_RX_AST_ANY);
        if (!n) { nami_rx_set_err(ps, "out of memory"); return false; }
        *out_node = n;
        return true;
    }
    if (b == '^') {
        ps->pos++;
        nami_rx_ast_t* n = nami_rx_ast_new(NAMI_RX_AST_BOL);
        if (!n) { nami_rx_set_err(ps, "out of memory"); return false; }
        *out_node = n;
        return true;
    }
    if (b == '$') {
        ps->pos++;
        nami_rx_ast_t* n = nami_rx_ast_new(NAMI_RX_AST_EOL);
        if (!n) { nami_rx_set_err(ps, "out of memory"); return false; }
        *out_node = n;
        return true;
    }
    if (b == '*' || b == '+' || b == '?') {
        nami_rx_set_err(ps, "dangling quantifier");
        return false;
    }
    uint32_t cp = 0;
    size_t step = nami_rx_utf8_decode(ps->pat, ps->len, ps->pos, &cp);
    ps->pos += step;
    nami_rx_ast_t* n = nami_rx_ast_new(NAMI_RX_AST_CHAR);
    if (!n) { nami_rx_set_err(ps, "out of memory"); return false; }
    n->cp = cp;
    *out_node = n;
    return true;
}

static bool nami_rx_parse_uint(const uint8_t* s, size_t len, size_t* pos, uint32_t* out_val, bool* out_overflow) {
    *out_overflow = false;
    size_t start = *pos;
    uint32_t val = 0;
    while (*pos < len && s[*pos] >= '0' && s[*pos] <= '9') {
        uint32_t d = (uint32_t)(s[*pos] - '0');
        if (val > (NAMI_RX_MAX_INSTS - d) / 10u) {
            *out_overflow = true;
            while (*pos < len && s[*pos] >= '0' && s[*pos] <= '9') (*pos)++;
            return true;
        }
        val = val * 10u + d;
        (*pos)++;
    }
    if (*pos == start) return false;
    *out_val = val;
    return true;
}

static bool nami_rx_parse_repeat(nami_rx_parser_t* ps, nami_rx_ast_t** out_node) {
    nami_rx_ast_t* atom = NULL;
    if (!nami_rx_parse_atom(ps, &atom)) return false;
    if (ps->pos < ps->len) {
        uint8_t b = ps->pat[ps->pos];
        uint32_t min_r = 0;
        int32_t max_r = 0;
        bool has_q = false;
        if (b == '*') {
            ps->pos++;
            min_r = 0; max_r = -1; has_q = true;
        } else if (b == '+') {
            ps->pos++;
            min_r = 1; max_r = -1; has_q = true;
        } else if (b == '?') {
            ps->pos++;
            min_r = 0; max_r = 1; has_q = true;
        } else if (b == '{' && ps->pos + 1 < ps->len && ps->pat[ps->pos + 1] >= '0' && ps->pat[ps->pos + 1] <= '9') {
            size_t save = ps->pos;
            ps->pos++;
            bool ovf = false;
            if (!nami_rx_parse_uint(ps->pat, ps->len, &ps->pos, &min_r, &ovf)) {
                ps->pos = save;
            } else if (ovf) {
                nami_rx_ast_free(atom);
                nami_rx_set_err(ps, "repetition count exceeds limit");
                return false;
            } else if (ps->pos < ps->len && ps->pat[ps->pos] == '}') {
                ps->pos++;
                max_r = (int32_t)min_r;
                has_q = true;
            } else if (ps->pos < ps->len && ps->pat[ps->pos] == ',') {
                ps->pos++;
                if (ps->pos < ps->len && ps->pat[ps->pos] == '}') {
                    ps->pos++;
                    max_r = -1;
                    has_q = true;
                } else {
                    uint32_t mval = 0;
                    if (!nami_rx_parse_uint(ps->pat, ps->len, &ps->pos, &mval, &ovf)) {
                        nami_rx_ast_free(atom);
                        nami_rx_set_err(ps, "invalid repetition quantifier");
                        return false;
                    }
                    if (ovf) {
                        nami_rx_ast_free(atom);
                        nami_rx_set_err(ps, "repetition count exceeds limit");
                        return false;
                    }
                    if (ps->pos >= ps->len || ps->pat[ps->pos] != '}') {
                        nami_rx_ast_free(atom);
                        nami_rx_set_err(ps, "unclosed repetition quantifier '{'");
                        return false;
                    }
                    ps->pos++;
                    if (mval < min_r) {
                        nami_rx_ast_free(atom);
                        nami_rx_set_err(ps, "invalid repetition bounds (max < min)");
                        return false;
                    }
                    max_r = (int32_t)mval;
                    has_q = true;
                }
            } else {
                nami_rx_ast_free(atom);
                nami_rx_set_err(ps, "invalid repetition quantifier");
                return false;
            }
        }
        if (has_q) {
            bool lazy = false;
            if (ps->pos < ps->len && ps->pat[ps->pos] == '?') {
                lazy = true;
                ps->pos++;
            }
            nami_rx_ast_t* rep = nami_rx_ast_new(NAMI_RX_AST_REPEAT);
            if (!rep) { nami_rx_ast_free(atom); nami_rx_set_err(ps, "out of memory"); return false; }
            rep->child = atom;
            rep->min_rep = min_r;
            rep->max_rep = max_r;
            rep->lazy = lazy;
            *out_node = rep;
            return true;
        }
    }
    *out_node = atom;
    return true;
}

static bool nami_rx_parse_concat(nami_rx_parser_t* ps, nami_rx_ast_t** out_node) {
    nami_rx_ast_t* seq = nami_rx_ast_new(NAMI_RX_AST_CONCAT);
    if (!seq) { nami_rx_set_err(ps, "out of memory"); return false; }
    while (ps->pos < ps->len && ps->pat[ps->pos] != '|' && ps->pat[ps->pos] != ')') {
        nami_rx_ast_t* item = NULL;
        if (!nami_rx_parse_repeat(ps, &item)) {
            nami_rx_ast_free(item);
            nami_rx_ast_free(seq);
            return false;
        }
        if (!nami_rx_ast_push(seq, item)) {
            nami_rx_ast_free(item);
            nami_rx_ast_free(seq);
            nami_rx_set_err(ps, "out of memory");
            return false;
        }
    }
    if (seq->num_items == 0) {
        nami_rx_ast_free(seq);
        *out_node = nami_rx_ast_new(NAMI_RX_AST_EMPTY);
        if (!*out_node) { nami_rx_set_err(ps, "out of memory"); return false; }
        return true;
    }
    if (seq->num_items == 1) {
        nami_rx_ast_t* only = seq->items[0];
        seq->items[0] = NULL;
        nami_rx_ast_free(seq);
        *out_node = only;
        return true;
    }
    *out_node = seq;
    return true;
}

static bool nami_rx_parse_alt(nami_rx_parser_t* ps, nami_rx_ast_t** out_node) {
    nami_rx_ast_t* first = NULL;
    if (!nami_rx_parse_concat(ps, &first)) {
        nami_rx_ast_free(first);
        return false;
    }
    if (ps->pos >= ps->len || ps->pat[ps->pos] != '|') {
        *out_node = first;
        return true;
    }
    nami_rx_ast_t* alt = nami_rx_ast_new(NAMI_RX_AST_ALT);
    if (!alt) { nami_rx_ast_free(first); nami_rx_set_err(ps, "out of memory"); return false; }
    if (!nami_rx_ast_push(alt, first)) {
        nami_rx_ast_free(first);
        nami_rx_ast_free(alt);
        nami_rx_set_err(ps, "out of memory");
        return false;
    }
    while (ps->pos < ps->len && ps->pat[ps->pos] == '|') {
        ps->pos++;
        nami_rx_ast_t* branch = NULL;
        if (!nami_rx_parse_concat(ps, &branch)) {
            nami_rx_ast_free(branch);
            nami_rx_ast_free(alt);
            return false;
        }
        if (!nami_rx_ast_push(alt, branch)) {
            nami_rx_ast_free(branch);
            nami_rx_ast_free(alt);
            nami_rx_set_err(ps, "out of memory");
            return false;
        }
    }
    *out_node = alt;
    return true;
}

/* ===== AST -> Pike VM Bytecode Compiler ===== */
typedef struct {
    int32_t start;
    int32_t end_pc; /* single dangling patch target via chain in out/out1? We emit explicit JMP to exit! */
} nami_rx_frag_t;

static bool nami_rx_emit_ast(nami_rx_prog_t* p, const nami_rx_ast_t* n, int32_t next_pc, int32_t* out_entry, const char** err) {
    if (p->num_insts >= NAMI_RX_MAX_INSTS) {
        if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)";
        return false;
    }
    switch (n->kind) {
        case NAMI_RX_AST_EMPTY:
            *out_entry = next_pc;
            return true;
        case NAMI_RX_AST_CHAR: {
            int32_t pc = nami_rx_prog_emit(p, NAMI_RX_OP_CHAR, n->cp, 0, next_pc, -1);
            if (pc < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            *out_entry = pc;
            return true;
        }
        case NAMI_RX_AST_ANY: {
            int32_t pc = nami_rx_prog_emit(p, NAMI_RX_OP_ANY, 0, 0, next_pc, -1);
            if (pc < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            *out_entry = pc;
            return true;
        }
        case NAMI_RX_AST_CLASS: {
            int32_t pc = nami_rx_prog_emit(p, NAMI_RX_OP_CLASS, 0, n->class_idx, next_pc, -1);
            if (pc < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            *out_entry = pc;
            return true;
        }
        case NAMI_RX_AST_BOL: {
            int32_t pc = nami_rx_prog_emit(p, NAMI_RX_OP_BOL, 0, 0, next_pc, -1);
            if (pc < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            *out_entry = pc;
            return true;
        }
        case NAMI_RX_AST_EOL: {
            int32_t pc = nami_rx_prog_emit(p, NAMI_RX_OP_EOL, 0, 0, next_pc, -1);
            if (pc < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            *out_entry = pc;
            return true;
        }
        case NAMI_RX_AST_GROUP: {
            int32_t cur = next_pc;
            if (n->group_idx > 0) {
                cur = nami_rx_prog_emit(p, NAMI_RX_OP_SAVE, 0, n->group_idx * 2u + 1u, cur, -1);
                if (cur < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            }
            if (!nami_rx_emit_ast(p, n->child, cur, &cur, err)) return false;
            if (n->group_idx > 0) {
                cur = nami_rx_prog_emit(p, NAMI_RX_OP_SAVE, 0, n->group_idx * 2u, cur, -1);
                if (cur < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            }
            *out_entry = cur;
            return true;
        }
        case NAMI_RX_AST_CONCAT: {
            int32_t cur = next_pc;
            for (size_t i = n->num_items; i > 0; i--) {
                if (!nami_rx_emit_ast(p, n->items[i - 1], cur, &cur, err)) return false;
            }
            *out_entry = cur;
            return true;
        }
        case NAMI_RX_AST_ALT: {
            int32_t cur = 0;
            if (!nami_rx_emit_ast(p, n->items[n->num_items - 1], next_pc, &cur, err)) return false;
            for (size_t i = n->num_items - 1; i > 0; i--) {
                int32_t left = 0;
                if (!nami_rx_emit_ast(p, n->items[i - 1], next_pc, &left, err)) return false;
                /* Leftmost-first: left branch has higher priority than right branch. */
                cur = nami_rx_prog_emit(p, NAMI_RX_OP_SPLIT, 0, 0, left, cur);
                if (cur < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
            }
            *out_entry = cur;
            return true;
        }
        case NAMI_RX_AST_REPEAT: {
            uint32_t min_r = n->min_rep;
            int32_t max_r = n->max_rep;
            bool lazy = n->lazy;
            int32_t cur = next_pc;

            if (max_r == 0) {
                /* {0} or {0,0}: matches empty string. */
                *out_entry = next_pc;
                return true;
            }
            if (max_r < 0) {
                /* Unbounded tail: e* or e*? */
                int32_t split_pc = nami_rx_prog_emit(p, NAMI_RX_OP_SPLIT, 0, 0, -1, -1);
                if (split_pc < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
                int32_t body_pc = 0;
                if (!nami_rx_emit_ast(p, n->child, split_pc, &body_pc, err)) return false;
                if (lazy) {
                    p->insts[split_pc].out = cur;
                    p->insts[split_pc].out1 = body_pc;
                } else {
                    p->insts[split_pc].out = body_pc;
                    p->insts[split_pc].out1 = cur;
                }
                cur = split_pc;
            } else {
                uint32_t opt_count = (uint32_t)max_r - min_r;
                for (uint32_t i = 0; i < opt_count; i++) {
                    int32_t body_pc = 0;
                    if (!nami_rx_emit_ast(p, n->child, cur, &body_pc, err)) return false;
                    int32_t split_pc = lazy
                        ? nami_rx_prog_emit(p, NAMI_RX_OP_SPLIT, 0, 0, cur, body_pc)
                        : nami_rx_prog_emit(p, NAMI_RX_OP_SPLIT, 0, 0, body_pc, cur);
                    if (split_pc < 0) { if (!*err) *err = "regex exceeds maximum VM instruction limit (16384)"; return false; }
                    cur = split_pc;
                }
            }
            for (uint32_t i = 0; i < min_r; i++) {
                if (!nami_rx_emit_ast(p, n->child, cur, &cur, err)) return false;
            }
            *out_entry = cur;
            return true;
        }
        default:
            if (!*err) *err = "internal regex compiler error";
            return false;
    }
}

/* Extract mandatory literal prefix (only outside alternations and optional repeats). */
static void nami_rx_extract_prefix_walk(const nami_rx_ast_t* n, nami_rx_prog_t* p, bool* keep_going) {
    if (!*keep_going || !n) return;
    switch (n->kind) {
        case NAMI_RX_AST_BOL:
            if (p->prefix_len == 0) p->anchored_start = true;
            else *keep_going = false;
            return;
        case NAMI_RX_AST_CHAR: {
            uint8_t enc[4];
            size_t elen = nami_rx_utf8_encode(n->cp, enc);
            if (p->prefix_len + elen <= NAMI_RX_MAX_PREFIX) {
                memcpy(p->prefix + p->prefix_len, enc, elen);
                p->prefix_len += elen;
            } else {
                *keep_going = false;
            }
            return;
        }
        case NAMI_RX_AST_GROUP:
            nami_rx_extract_prefix_walk(n->child, p, keep_going);
            return;
        case NAMI_RX_AST_CONCAT:
            for (size_t i = 0; i < n->num_items && *keep_going; i++) {
                nami_rx_extract_prefix_walk(n->items[i], p, keep_going);
            }
            return;
        case NAMI_RX_AST_REPEAT:
            if (n->min_rep >= 1 && n->child->kind == NAMI_RX_AST_CHAR) {
                uint8_t enc[4];
                size_t elen = nami_rx_utf8_encode(n->child->cp, enc);
                for (uint32_t i = 0; i < n->min_rep && *keep_going; i++) {
                    if (p->prefix_len + elen <= NAMI_RX_MAX_PREFIX) {
                        memcpy(p->prefix + p->prefix_len, enc, elen);
                        p->prefix_len += elen;
                    } else {
                        *keep_going = false;
                    }
                }
                if (n->max_rep != (int32_t)n->min_rep) *keep_going = false;
            } else {
                *keep_going = false;
            }
            return;
        default:
            *keep_going = false;
            return;
    }
}

static bool nami_rx_compile(const uint8_t* pat, size_t plen, nami_rx_prog_t* out_prog, const char** err_msg) {
    memset(out_prog, 0, sizeof(*out_prog));
    if (plen > NAMI_RX_MAX_PATTERN_LEN) {
        *err_msg = "regex pattern exceeds maximum length (4096 bytes)";
        return false;
    }
    nami_rx_parser_t ps;
    memset(&ps, 0, sizeof(ps));
    ps.pat = pat;
    ps.len = plen;
    ps.prog = out_prog;

    nami_rx_ast_t* root = NULL;
    if (!nami_rx_parse_alt(&ps, &root)) {
        nami_rx_ast_free(root);
        nami_rx_prog_free(out_prog);
        *err_msg = ps.err ? ps.err : "invalid regex pattern";
        return false;
    }
    if (ps.pos < ps.len) {
        nami_rx_ast_free(root);
        nami_rx_prog_free(out_prog);
        *err_msg = (ps.pat[ps.pos] == ')') ? "unmatched closing ')'" : "unexpected character in regex";
        return false;
    }

    bool keep = true;
    nami_rx_extract_prefix_walk(root, out_prog, &keep);

    const char* cerr = NULL;
    int32_t match_pc = nami_rx_prog_emit(out_prog, NAMI_RX_OP_MATCH, 0, 0, -1, -1);
    int32_t end_save = (match_pc >= 0) ? nami_rx_prog_emit(out_prog, NAMI_RX_OP_SAVE, 0, 1u, match_pc, -1) : -1;
    int32_t entry_pc = -1;
    if (end_save < 0 || !nami_rx_emit_ast(out_prog, root, end_save, &entry_pc, &cerr)) {
        nami_rx_ast_free(root);
        nami_rx_prog_free(out_prog);
        *err_msg = cerr ? cerr : "regex exceeds maximum VM instruction limit (16384)";
        return false;
    }
    int32_t start_save = nami_rx_prog_emit(out_prog, NAMI_RX_OP_SAVE, 0, 0u, entry_pc, -1);
    if (start_save < 0) {
        nami_rx_ast_free(root);
        nami_rx_prog_free(out_prog);
        *err_msg = "regex exceeds maximum VM instruction limit (16384)";
        return false;
    }
    /* Move start_save to pc=0 by emitting a JMP at end? Even simpler: store entry_pc?
     * We want pc=0 to be the entry, or just emit an entry field. Wait: let's add a tiny
     * swap or store start_pc by shifting? No, shifting shifts jump targets.
     * Instead, emit the match_pc first and store entry in prog->insts? No, simpler:
     * put a helper field start_pc? Wait: let's reuse insts[0] as a JMP? No, insts[0] is MATCH.
     * Cleanest: put `int32_t start_pc;` on nami_rx_prog_t? No, we can put a dummy check by
     * putting start_pc directly! Actually we don't even have to change the struct layout:
     * reuse `insts[0].out = start_save;` (MATCH never uses `out`!). */
    out_prog->insts[0].out = start_save;
    nami_rx_ast_free(root);

    /* Determine Lazy DFA eligibility (ASCII-only, no BOL/EOL, <= 512 insts). */
    bool dfa_ok = (!out_prog->anchored_start && out_prog->num_insts > 0 && out_prog->num_insts <= NAMI_RX_DFA_MAX_INSTS);
    if (dfa_ok) {
        for (size_t i = 0; i < out_prog->num_insts; i++) {
            const nami_rx_inst_t* inst = &out_prog->insts[i];
            if (inst->op == NAMI_RX_OP_BOL || inst->op == NAMI_RX_OP_EOL) {
                dfa_ok = false;
                break;
            }
            if (inst->op == NAMI_RX_OP_CHAR && inst->cp >= 128u) {
                dfa_ok = false;
                break;
            }
            if (inst->op == NAMI_RX_OP_CLASS && out_prog->classes[inst->arg].num_ranges > 0) {
                dfa_ok = false;
                break;
            }
        }
    }
    out_prog->dfa_eligible = dfa_ok;
    out_prog->dfa_overflow = false;
    out_prog->dfa_empty_match = false;
    out_prog->dfa_start_lo = 0;
    out_prog->dfa_start_hi = 0;
    out_prog->dfa = NULL;
    return true;
}

/* ===== Thread-Local Growable Lazy DFA Cache (16 -> 256 states, ASCII fast-path) ===== */
static uint32_t nami_rx_dfa_hash_bits(const uint64_t* bits, size_t n_words) {
    uint64_t h = UINT64_C(14695981039346656037);
    for (size_t i = 0; i < n_words; i++) {
        h ^= bits[i];
        h *= UINT64_C(1099511628211);
    }
    return (uint32_t)(h ^ (h >> 32)) & (NAMI_RX_DFA_HASH_CAP - 1u);
}

static bool nami_rx_dfa_bits_eq(const uint64_t* a, const uint64_t* b, size_t n_words) {
    for (size_t i = 0; i < n_words; i++) {
        if (a[i] != b[i]) return false;
    }
    return true;
}

static bool nami_rx_dfa_closure(
    const nami_rx_prog_t* prog,
    uint64_t* bits,
    size_t n_words,
    int32_t* stack,
    size_t sp,
    uint8_t* out_is_match
) {
    uint8_t matched = 0;
    size_t n_insts = prog->num_insts;
    while (sp > 0) {
        int32_t pc = stack[--sp];
        if (pc < 0 || (size_t)pc >= n_insts) continue;
        size_t w = (size_t)pc >> 6;
        uint64_t mask = UINT64_C(1) << ((uint32_t)pc & 63u);
        if (bits[w] & mask) continue;
        bits[w] |= mask;
        const nami_rx_inst_t* inst = &prog->insts[pc];
        if (inst->op == NAMI_RX_OP_MATCH) {
            matched = 1;
        } else if (inst->op == NAMI_RX_OP_JMP || inst->op == NAMI_RX_OP_SAVE) {
            if (sp < NAMI_RX_DFA_MAX_INSTS) stack[sp++] = inst->out;
        } else if (inst->op == NAMI_RX_OP_SPLIT) {
            if (sp + 2u <= NAMI_RX_DFA_MAX_INSTS) {
                stack[sp++] = inst->out1;
                stack[sp++] = inst->out;
            }
        }
    }
    *out_is_match = matched;
    (void)n_words;
    return true;
}

static int32_t nami_rx_dfa_intern(nami_rx_prog_t* prog, const uint64_t* bits, uint8_t is_match) {
    nami_rx_dfa_t* d = prog->dfa;
    size_t nw = d->n_words;
    uint32_t slot = nami_rx_dfa_hash_bits(bits, nw);
    for (size_t probe = 0; probe < NAMI_RX_DFA_HASH_CAP; probe++) {
        uint32_t idx = (slot + (uint32_t)probe) & (NAMI_RX_DFA_HASH_CAP - 1u);
        int32_t sid = d->hash[idx];
        if (sid < 0) {
            if (d->count >= NAMI_RX_DFA_MAX_STATES) {
                prog->dfa_overflow = true;
                return NAMI_RX_DFA_OVERFLOW;
            }
            if (d->count >= d->cap) {
                size_t ncap = d->cap * 2u;
                if (ncap > NAMI_RX_DFA_MAX_STATES) ncap = NAMI_RX_DFA_MAX_STATES;
                nami_rx_dfa_state_t* ns = (nami_rx_dfa_state_t*)realloc(d->states, ncap * sizeof(nami_rx_dfa_state_t));
                if (!ns) {
                    prog->dfa_overflow = true;
                    return NAMI_RX_DFA_OVERFLOW;
                }
                d->states = ns;
                d->cap = ncap;
            }
            int32_t new_id = (int32_t)d->count++;
            nami_rx_dfa_state_t* st = &d->states[new_id];
            for (int c = 0; c < 128; c++) st->next[c] = NAMI_RX_DFA_UNKNOWN;
            memset(st->nfa_bits, 0, sizeof(st->nfa_bits));
            memcpy(st->nfa_bits, bits, nw * sizeof(uint64_t));
            st->is_match = is_match;
            d->hash[idx] = new_id;
            return new_id;
        }
        if (nami_rx_dfa_bits_eq(d->states[sid].nfa_bits, bits, nw)) {
            return sid;
        }
    }
    prog->dfa_overflow = true;
    return NAMI_RX_DFA_OVERFLOW;
}

static bool nami_rx_dfa_ensure(nami_rx_prog_t* prog) {
    if (!prog->dfa_eligible || prog->dfa_overflow) return false;
    if (prog->dfa) return true;
    nami_rx_dfa_t* d = (nami_rx_dfa_t*)malloc(sizeof(nami_rx_dfa_t));
    if (!d) { prog->dfa_overflow = true; return false; }
    d->states = (nami_rx_dfa_state_t*)malloc(NAMI_RX_DFA_INIT_CAP * sizeof(nami_rx_dfa_state_t));
    if (!d->states) { free(d); prog->dfa_overflow = true; return false; }
    d->count = 0;
    d->cap = NAMI_RX_DFA_INIT_CAP;
    d->n_words = (prog->num_insts + 63u) >> 6;
    for (size_t i = 0; i < NAMI_RX_DFA_HASH_CAP; i++) d->hash[i] = -1;
    prog->dfa = d;

    uint64_t bits[NAMI_RX_DFA_WORDS];
    memset(bits, 0, d->n_words * sizeof(uint64_t));
    int32_t stack[NAMI_RX_DFA_MAX_INSTS];
    stack[0] = prog->insts[0].out;
    uint8_t is_match = 0;
    nami_rx_dfa_closure(prog, bits, d->n_words, stack, 1, &is_match);
    prog->dfa_empty_match = (is_match != 0);
    if (nami_rx_dfa_intern(prog, bits, is_match) < 0) {
        return false;
    }

    /* Precompute 128-bit ASCII start-byte bitmap from state 0. */
    uint64_t slo = 0, shi = 0;
    for (size_t w = 0; w < d->n_words; w++) {
        uint64_t word = bits[w];
        while (word) {
            uint32_t tz = 0;
            uint64_t tmp = word;
            while ((tmp & 1u) == 0u) { tz++; tmp >>= 1; }
            word &= word - 1u;
            size_t pc = (w << 6) + tz;
            const nami_rx_inst_t* inst = &prog->insts[pc];
            if (inst->op == NAMI_RX_OP_CHAR && inst->cp < 128u) {
                if (inst->cp < 64u) slo |= (UINT64_C(1) << inst->cp);
                else shi |= (UINT64_C(1) << (inst->cp - 64u));
            } else if (inst->op == NAMI_RX_OP_ANY) {
                slo = ~UINT64_C(0);
                shi = ~UINT64_C(0);
            } else if (inst->op == NAMI_RX_OP_CLASS) {
                const nami_rx_class_t* cls = &prog->classes[inst->arg];
                if (cls->negated) {
                    slo |= ~cls->ascii_lo;
                    shi |= ~cls->ascii_hi;
                } else {
                    slo |= cls->ascii_lo;
                    shi |= cls->ascii_hi;
                }
            }
        }
    }
    prog->dfa_start_lo = slo;
    prog->dfa_start_hi = shi;
    return true;
}

static int32_t nami_rx_dfa_step(nami_rx_prog_t* prog, int32_t sid, uint8_t b) {
    nami_rx_dfa_t* d = prog->dfa;
    int32_t nxt = d->states[sid].next[b];
    if (nxt != NAMI_RX_DFA_UNKNOWN) return nxt;

    size_t nw = d->n_words;
    uint64_t next_bits[NAMI_RX_DFA_WORDS];
    memset(next_bits, 0, nw * sizeof(uint64_t));
    int32_t stack[NAMI_RX_DFA_MAX_INSTS];
    size_t sp = 0;

    const uint64_t* cur_bits = d->states[sid].nfa_bits;
    for (size_t w = 0; w < nw; w++) {
        uint64_t word = cur_bits[w];
        while (word) {
            uint32_t tz = 0;
            uint64_t tmp = word;
            while ((tmp & 1u) == 0u) { tz++; tmp >>= 1; }
            word &= word - 1u;
            size_t pc = (w << 6) + tz;
            const nami_rx_inst_t* inst = &prog->insts[pc];
            bool ok = false;
            if (inst->op == NAMI_RX_OP_CHAR) ok = ((uint32_t)b == inst->cp);
            else if (inst->op == NAMI_RX_OP_ANY) ok = true;
            else if (inst->op == NAMI_RX_OP_CLASS) ok = nami_rx_class_match(&prog->classes[inst->arg], (uint32_t)b);
            if (ok && sp < NAMI_RX_DFA_MAX_INSTS) {
                stack[sp++] = inst->out;
            }
        }
    }
    if (sp == 0) {
        d->states[sid].next[b] = NAMI_RX_DFA_DEAD;
        return NAMI_RX_DFA_DEAD;
    }
    uint8_t is_match = 0;
    nami_rx_dfa_closure(prog, next_bits, nw, stack, sp, &is_match);
    int32_t target = nami_rx_dfa_intern(prog, next_bits, is_match);
    if (target < 0) return target;
    d->states[sid].next[b] = target;
    return target;
}

/* Returns: 1 = match found at *out_cand_pos, 0 = definitely no match, -1 = fallback to Pike VM. */
static int nami_rx_dfa_find_start(
    nami_rx_prog_t* prog,
    const uint8_t* data,
    size_t len,
    size_t start_pos,
    size_t* out_cand_pos
) {
    if (!nami_rx_dfa_ensure(prog) || prog->dfa_empty_match) return -1;
    uint64_t slo = prog->dfa_start_lo;
    uint64_t shi = prog->dfa_start_hi;
    if (slo == 0 && shi == 0) return -1;

    size_t pos = start_pos;
    while (pos < len) {
        uint8_t b0 = data[pos];
        if (b0 >= 128u) return -1;
        uint64_t hit = (b0 < 64u) ? (slo & (UINT64_C(1) << b0)) : (shi & (UINT64_C(1) << (b0 - 64u)));
        if (!hit) { pos++; continue; }

        int32_t sid = 0;
        size_t j = pos;
        while (j < len) {
            uint8_t bj = data[j];
            if (bj >= 128u) return -1;
            int32_t nxt = prog->dfa->states[sid].next[bj];
            if (nxt == NAMI_RX_DFA_UNKNOWN) {
                nxt = nami_rx_dfa_step(prog, sid, bj);
                if (nxt == NAMI_RX_DFA_OVERFLOW) return -1;
            }
            if (nxt == NAMI_RX_DFA_DEAD) break;
            sid = nxt;
            j++;
            if (prog->dfa->states[sid].is_match) {
                if (out_cand_pos) *out_cand_pos = pos;
                return 1;
            }
        }
        pos++;
    }
    return 0;
}

/* ===== Literal Prefix Fast-Path ===== */
static size_t nami_rx_find_prefix(const uint8_t* data, size_t len, size_t pos, const uint8_t* pfx, size_t plen, bool* found) {
    *found = false;
    if (plen == 0) { *found = true; return pos; }
    if (pos + plen > len) return len;
    const uint8_t* p = data + pos;
    size_t limit = len - plen + 1 - pos;
    uint8_t first = pfx[0];
    while (limit > 0) {
        const uint8_t* hit = (const uint8_t*)memchr(p, first, limit);
        if (!hit) return len;
        if (plen == 1 || memcmp(hit, pfx, plen) == 0) {
            *found = true;
            return (size_t)(hit - data);
        }
        size_t adv = (size_t)(hit - p) + 1;
        p += adv;
        limit -= adv;
    }
    return len;
}

/* ===== Heap-Allocated Iterative Pike VM (Safe on 1 MB Windows stack) ===== */
typedef struct {
    int32_t* pcs;
    size_t count;
    size_t* saves; /* count * 2 (group 0 start/end) */
} nami_rx_tlist_t;

typedef struct {
    int32_t pc;
    uint8_t phase; /* 0 = enter, 1 = restore save slot */
    uint32_t slot;
    size_t prev_val;
} nami_rx_dfs_t;

static void nami_rx_addthread(
    const nami_rx_prog_t* prog,
    nami_rx_tlist_t* list,
    int32_t start_pc,
    const size_t init_save[2],
    const uint8_t* data,
    size_t len,
    size_t pos,
    uint32_t* visited,
    uint32_t gen,
    nami_rx_dfs_t* stack,
    size_t n_insts
) {
    size_t sp = 0;
    size_t cur_save[2] = { init_save[0], init_save[1] };
    stack[sp++] = (nami_rx_dfs_t){ .pc = start_pc, .phase = 0, .slot = 0, .prev_val = 0 };

    while (sp > 0) {
        nami_rx_dfs_t f = stack[--sp];
        if (f.phase == 1) {
            if (f.slot < 2u) cur_save[f.slot] = f.prev_val;
            continue;
        }
        int32_t pc = f.pc;
        if (pc < 0 || (size_t)pc >= n_insts) continue;
        if (visited[pc] == gen) continue;
        visited[pc] = gen;

        const nami_rx_inst_t* inst = &prog->insts[pc];
        switch (inst->op) {
            case NAMI_RX_OP_JMP:
                if (sp < n_insts * 2u) {
                    stack[sp++] = (nami_rx_dfs_t){ .pc = inst->out, .phase = 0, .slot = 0, .prev_val = 0 };
                }
                break;
            case NAMI_RX_OP_SPLIT:
                /* LIFO: push lower-priority out1 first, then higher-priority out. */
                if (sp + 2u <= n_insts * 2u) {
                    stack[sp++] = (nami_rx_dfs_t){ .pc = inst->out1, .phase = 0, .slot = 0, .prev_val = 0 };
                    stack[sp++] = (nami_rx_dfs_t){ .pc = inst->out,  .phase = 0, .slot = 0, .prev_val = 0 };
                }
                break;
            case NAMI_RX_OP_SAVE:
                if (sp + 2u <= n_insts * 2u) {
                    size_t old_val = (inst->arg < 2u) ? cur_save[inst->arg] : 0;
                    stack[sp++] = (nami_rx_dfs_t){ .pc = 0, .phase = 1, .slot = inst->arg, .prev_val = old_val };
                    if (inst->arg < 2u) cur_save[inst->arg] = pos;
                    stack[sp++] = (nami_rx_dfs_t){ .pc = inst->out, .phase = 0, .slot = 0, .prev_val = 0 };
                }
                break;
            case NAMI_RX_OP_BOL:
                if (pos == 0 && sp < n_insts * 2u) {
                    stack[sp++] = (nami_rx_dfs_t){ .pc = inst->out, .phase = 0, .slot = 0, .prev_val = 0 };
                }
                break;
            case NAMI_RX_OP_EOL:
                if (pos == len && sp < n_insts * 2u) {
                    stack[sp++] = (nami_rx_dfs_t){ .pc = inst->out, .phase = 0, .slot = 0, .prev_val = 0 };
                }
                break;
            default:
                if (list->count < n_insts) {
                    size_t idx = list->count++;
                    list->pcs[idx] = pc;
                    list->saves[idx * 2u] = cur_save[0];
                    list->saves[idx * 2u + 1u] = cur_save[1];
                }
                break;
        }
    }
    (void)data;
}

/* Search for leftmost-first match in data[0..len) starting at >= start_pos.
 * Preserves full (data, len) so ^ only matches at offset 0. */
static bool nami_rx_exec(
    const nami_rx_prog_t* prog,
    const uint8_t* data,
    size_t len,
    size_t start_pos,
    size_t* out_start,
    size_t* out_end
) {
    if (!prog || prog->num_insts == 0 || start_pos > len) return false;
    int32_t entry_pc = prog->insts[0].out;

    /* Anchor ^ fast-path: fail immediately if not at offset 0 or prefix mismatch. */
    if (prog->anchored_start) {
        if (start_pos != 0) return false;
        if (prog->prefix_len > 0) {
            if (len < prog->prefix_len || memcmp(data, prog->prefix, prog->prefix_len) != 0) {
                return false;
            }
        }
    }

    size_t n_insts = prog->num_insts;
    size_t pos = start_pos;
    if (!prog->anchored_start && prog->prefix_len > 0) {
        bool pfound = false;
        pos = nami_rx_find_prefix(data, len, start_pos, prog->prefix, prog->prefix_len, &pfound);
        if (!pfound) return false;
    }

    /* Zero-alloc stack buffers for typical small patterns (<= 64 VM insts);
     * single combined heap allocation for larger compiled patterns. */
    #define NAMI_RX_STACK_INSTS 64u
    int32_t pcs_a_stk[NAMI_RX_STACK_INSTS];
    int32_t pcs_b_stk[NAMI_RX_STACK_INSTS];
    size_t saves_a_stk[NAMI_RX_STACK_INSTS * 2u];
    size_t saves_b_stk[NAMI_RX_STACK_INSTS * 2u];
    uint32_t visited_stk[NAMI_RX_STACK_INSTS];
    nami_rx_dfs_t stack_stk[NAMI_RX_STACK_INSTS * 2u];

    int32_t* pcs_a = pcs_a_stk;
    int32_t* pcs_b = pcs_b_stk;
    size_t* saves_a = saves_a_stk;
    size_t* saves_b = saves_b_stk;
    uint32_t* visited = visited_stk;
    nami_rx_dfs_t* stack = stack_stk;
    void* heap_arena = NULL;

    if (n_insts <= NAMI_RX_STACK_INSTS) {
        memset(visited_stk, 0, n_insts * sizeof(uint32_t));
    } else {
        size_t sz_pcs = n_insts * sizeof(int32_t);
        size_t sz_saves = n_insts * 2u * sizeof(size_t);
        size_t sz_vis = n_insts * sizeof(uint32_t);
        size_t sz_dfs = n_insts * 2u * sizeof(nami_rx_dfs_t);
        size_t off_pcs_a = 0;
        size_t off_pcs_b = (off_pcs_a + sz_pcs + 7u) & ~(size_t)7u;
        size_t off_saves_a = (off_pcs_b + sz_pcs + 7u) & ~(size_t)7u;
        size_t off_saves_b = (off_saves_a + sz_saves + 7u) & ~(size_t)7u;
        size_t off_vis = (off_saves_b + sz_saves + 7u) & ~(size_t)7u;
        size_t off_dfs = (off_vis + sz_vis + 7u) & ~(size_t)7u;
        size_t total = off_dfs + sz_dfs;
        heap_arena = malloc(total);
        if (!heap_arena) return false;
        uint8_t* base = (uint8_t*)heap_arena;
        pcs_a = (int32_t*)(base + off_pcs_a);
        pcs_b = (int32_t*)(base + off_pcs_b);
        saves_a = (size_t*)(base + off_saves_a);
        saves_b = (size_t*)(base + off_saves_b);
        visited = (uint32_t*)(base + off_vis);
        stack = (nami_rx_dfs_t*)(base + off_dfs);
        memset(visited, 0, sz_vis);
    }
    #undef NAMI_RX_STACK_INSTS

    nami_rx_tlist_t cur = { .pcs = pcs_a, .count = 0, .saves = saves_a };
    nami_rx_tlist_t nxt = { .pcs = pcs_b, .count = 0, .saves = saves_b };
    uint32_t gen = 1;
    bool matched = false;
    size_t best_start = 0, best_end = 0;
    const size_t init_save[2] = { 0, 0 };

    for (;;) {
        if (!matched) {
            if (!prog->anchored_start && prog->prefix_len > 0 && cur.count == 0) {
                bool pfound = false;
                pos = nami_rx_find_prefix(data, len, pos, prog->prefix, prog->prefix_len, &pfound);
                if (!pfound) break;
            }
            if (!prog->anchored_start || pos == 0) {
                nami_rx_addthread(prog, &cur, entry_pc, init_save, data, len, pos, visited, gen, stack, n_insts);
            }
        }
        if (cur.count == 0) break;

        uint32_t cp = 0;
        size_t step = 0;
        bool at_end = (pos >= len);
        if (!at_end) {
            step = nami_rx_utf8_decode(data, len, pos, &cp);
        }

        if (++gen == 0) {
            memset(visited, 0, n_insts * sizeof(uint32_t));
            gen = 1;
        }
        nxt.count = 0;

        for (size_t i = 0; i < cur.count; i++) {
            int32_t pc = cur.pcs[i];
            const nami_rx_inst_t* inst = &prog->insts[pc];
            size_t tsave[2] = { cur.saves[i * 2u], cur.saves[i * 2u + 1u] };
            if (inst->op == NAMI_RX_OP_MATCH) {
                matched = true;
                best_start = tsave[0];
                best_end = tsave[1];
                /* Leftmost-first: discard all lower-priority threads in this generation. */
                break;
            }
            if (at_end) continue;
            bool ok = false;
            if (inst->op == NAMI_RX_OP_CHAR) {
                ok = (cp == inst->cp);
            } else if (inst->op == NAMI_RX_OP_ANY) {
                ok = true;
            } else if (inst->op == NAMI_RX_OP_CLASS) {
                ok = nami_rx_class_match(&prog->classes[inst->arg], cp);
            }
            if (ok) {
                nami_rx_addthread(prog, &nxt, inst->out, tsave, data, len, pos + step, visited, gen, stack, n_insts);
            }
        }

        nami_rx_tlist_t tmp = cur;
        cur = nxt;
        nxt = tmp;

        if (at_end) break;
        pos += step;
        if (matched && cur.count == 0) break;
    }

    free(heap_arena);

    if (matched) {
        if (out_start) *out_start = best_start;
        if (out_end) *out_end = best_end;
    }
    return matched;
}

/* ===== 16-slot LRU Cache ===== */
typedef struct {
    char* pattern;
    size_t pattern_len;
    nami_rx_prog_t prog;
    uint64_t stamp;
    int used;
} nami_regex_cache_entry_t;

static NAMI_TLS nami_regex_cache_entry_t nami_regex_cache[NAMI_REGEX_CACHE_CAP];
static NAMI_TLS uint64_t nami_regex_cache_clock = 0;
static NAMI_TLS int nami_regex_cache_atexit_set = 0;

static void nami_regex_cache_cleanup(void) {
    for (int i = 0; i < NAMI_REGEX_CACHE_CAP; i++) {
        if (nami_regex_cache[i].used) {
            nami_rx_prog_free(&nami_regex_cache[i].prog);
            free(nami_regex_cache[i].pattern);
            nami_regex_cache[i].pattern = NULL;
            nami_regex_cache[i].pattern_len = 0;
            nami_regex_cache[i].used = 0;
        }
    }
}

static int nami_regex_get_compiled(const uint8_t* pat, size_t plen, nami_rx_prog_t** out_prog, nami_str_t* err_out) {
    if (!pat) { pat = (const uint8_t*)""; plen = 0; }
    int victim = 0;
    uint64_t min_stamp = UINT64_MAX;
    for (int i = 0; i < NAMI_REGEX_CACHE_CAP; i++) {
        if (nami_regex_cache[i].used) {
            if (nami_regex_cache[i].pattern_len == plen &&
                (plen == 0 || memcmp(nami_regex_cache[i].pattern, pat, plen) == 0)) {
                nami_regex_cache[i].stamp = ++nami_regex_cache_clock;
                *out_prog = &nami_regex_cache[i].prog;
                return 0;
            }
            if (nami_regex_cache[i].stamp < min_stamp) {
                min_stamp = nami_regex_cache[i].stamp;
                victim = i;
            }
        } else {
            victim = i;
            min_stamp = 0;
            break;
        }
    }
    nami_rx_prog_t tmp;
    const char* err_msg = NULL;
    if (!nami_rx_compile(pat, plen, &tmp, &err_msg)) {
        *err_out = nami_str_lit(err_msg ? err_msg : "invalid regex pattern");
        return -1;
    }
    if (!nami_regex_cache_atexit_set) {
        atexit(nami_regex_cache_cleanup);
        nami_regex_cache_atexit_set = 1;
    }
    char* pcopy = (char*)malloc(plen + 1);
    if (!pcopy) {
        nami_rx_prog_free(&tmp);
        *err_out = nami_str_lit("out of memory");
        return -1;
    }
    if (plen > 0) memcpy(pcopy, pat, plen);
    pcopy[plen] = '\0';
    if (nami_regex_cache[victim].used) {
        nami_rx_prog_free(&nami_regex_cache[victim].prog);
        free(nami_regex_cache[victim].pattern);
    }
    nami_regex_cache[victim].pattern = pcopy;
    nami_regex_cache[victim].pattern_len = plen;
    nami_regex_cache[victim].prog = tmp;
    nami_regex_cache[victim].stamp = ++nami_regex_cache_clock;
    nami_regex_cache[victim].used = 1;
    *out_prog = &nami_regex_cache[victim].prog;
    return 0;
}

static void nami_sb_append(char** buf, size_t* len, size_t* cap, const char* data, size_t n) {
    if (*len + n + 1 > *cap) {
        size_t ncap = (*cap == 0) ? 64 : *cap;
        while (ncap < *len + n + 1) ncap *= 2;
        char* nb = (char*)realloc(*buf, ncap);
        if (!nb) return;
        *buf = nb;
        *cap = ncap;
    }
    if (n > 0) memcpy(*buf + *len, data, n);
    *len += n;
    (*buf)[*len] = '\0';
}

/* ===== Public std/regex Functions ===== */
static inline nami_tuple_bool_opt_error_t regexMatch(nami_str_t pattern, nami_str_t text) {
    const char* p = pattern.ptr ? pattern.ptr : "";
    nami_rx_prog_t* prog = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled((const uint8_t*)p, strlen(p), &prog, &em) != 0) {
        return (nami_tuple_bool_opt_error_t){
            .v0 = false,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const char* s = text.ptr ? text.ptr : "";
    size_t slen = strlen(s);
    int dfa_res = nami_rx_dfa_find_start(prog, (const uint8_t*)s, slen, 0, NULL);
    bool m = (dfa_res >= 0) ? (dfa_res == 1) : nami_rx_exec(prog, (const uint8_t*)s, slen, 0, NULL, NULL);
    return (nami_tuple_bool_opt_error_t){
        .v0 = m,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_opt_string_opt_error_t regexFind(nami_str_t pattern, nami_str_t text) {
    const char* p = pattern.ptr ? pattern.ptr : "";
    nami_rx_prog_t* prog = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled((const uint8_t*)p, strlen(p), &prog, &em) != 0) {
        return (nami_tuple_opt_string_opt_error_t){
            .v0 = (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") },
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const char* s = text.ptr ? text.ptr : "";
    size_t slen = strlen(s);
    size_t ms = 0, me = 0;
    if (nami_rx_exec(prog, (const uint8_t*)s, slen, 0, &ms, &me)) {
        size_t len = me - ms;
        char* buf = NULL;
        nami_str_t sub = nami_str_alloc(len + 1, &buf);
        if (buf) {
            if (len > 0) memcpy(buf, s + ms, len);
            buf[len] = '\0';
        }
        return (nami_tuple_opt_string_opt_error_t){
            .v0 = (nami_opt_string_t){ .has_value = true, .value = sub },
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    return (nami_tuple_opt_string_opt_error_t){
        .v0 = (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") },
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_arr_string_opt_error_t regexFindAll(nami_str_t pattern, nami_str_t text) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    const char* p = pattern.ptr ? pattern.ptr : "";
    nami_rx_prog_t* prog = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled((const uint8_t*)p, strlen(p), &prog, &em) != 0) {
        return (nami_tuple_arr_string_opt_error_t){
            .v0 = out,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const uint8_t* s = (const uint8_t*)(text.ptr ? text.ptr : "");
    size_t slen = strlen((const char*)s);
    size_t search_pos = 0;
    size_t last_match_end = SIZE_MAX;

    while (search_pos <= slen) {
        size_t ms = 0, me = 0;
        size_t cand = search_pos;
        int dfa_res = nami_rx_dfa_find_start(prog, s, slen, search_pos, &cand);
        if (dfa_res == 0) break;
        if (dfa_res == 1) {
            /* Confirm exact leftmost-first (start, end) via Pike VM starting at confirmed cand. */
            if (!nami_rx_exec(prog, s + cand, slen - cand, 0, &ms, &me)) break;
            ms += cand;
            me += cand;
        } else {
            if (!nami_rx_exec(prog, s, slen, search_pos, &ms, &me)) break;
        }
        if (ms == me && ms == last_match_end) {
            if (search_pos >= slen) break;
            size_t step = nami_rx_utf8_decode(s, slen, search_pos, NULL);
            search_pos += (step > 0 ? step : 1);
            continue;
        }
        size_t len = me - ms;
        char* buf = NULL;
        nami_str_t sub = nami_str_alloc(len + 1, &buf);
        if (buf) {
            if (len > 0) memcpy(buf, s + ms, len);
            buf[len] = '\0';
        }
        nami_arr_string_t_push(&out, sub);
        nami_str_release(sub);
        last_match_end = me;
        if (ms == me) {
            if (me >= slen) break;
            size_t step = nami_rx_utf8_decode(s, slen, me, NULL);
            search_pos = me + (step > 0 ? step : 1);
        } else {
            search_pos = me;
        }
    }
    return (nami_tuple_arr_string_opt_error_t){
        .v0 = out,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static nami_tuple_string_opt_error_t nami_regex_replace_impl(nami_str_t pattern, nami_str_t text, nami_str_t repl, bool replace_all) {
    const char* p = pattern.ptr ? pattern.ptr : "";
    nami_rx_prog_t* prog = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled((const uint8_t*)p, strlen(p), &prog, &em) != 0) {
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_lit(""),
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const uint8_t* s = (const uint8_t*)(text.ptr ? text.ptr : "");
    const char* r = repl.ptr ? repl.ptr : "";
    size_t rlen = strlen(r);
    size_t slen = strlen((const char*)s);
    size_t emit_pos = 0;
    size_t search_pos = 0;
    size_t last_match_end = SIZE_MAX;
    char* tmp = NULL;
    size_t tlen = 0, tcap = 0;
    bool matched_any = false;

    while (search_pos <= slen) {
        size_t ms = 0, me = 0;
        size_t cand = search_pos;
        int dfa_res = nami_rx_dfa_find_start(prog, s, slen, search_pos, &cand);
        if (dfa_res == 0) break;
        if (dfa_res == 1) {
            /* Confirm exact leftmost-first (start, end) via Pike VM starting at confirmed cand. */
            if (!nami_rx_exec(prog, s + cand, slen - cand, 0, &ms, &me)) break;
            ms += cand;
            me += cand;
        } else {
            if (!nami_rx_exec(prog, s, slen, search_pos, &ms, &me)) break;
        }
        if (ms == me && ms == last_match_end) {
            if (search_pos >= slen) break;
            size_t step = nami_rx_utf8_decode(s, slen, search_pos, NULL);
            search_pos += (step > 0 ? step : 1);
            continue;
        }
        matched_any = true;
        nami_sb_append(&tmp, &tlen, &tcap, (const char*)(s + emit_pos), ms - emit_pos);
        nami_sb_append(&tmp, &tlen, &tcap, r, rlen);
        emit_pos = me;
        last_match_end = me;
        if (!replace_all) break;
        if (ms == me) {
            if (me >= slen) break;
            size_t step = nami_rx_utf8_decode(s, slen, me, NULL);
            search_pos = me + (step > 0 ? step : 1);
        } else {
            search_pos = me;
        }
    }
    if (!matched_any) {
        free(tmp);
        return (nami_tuple_string_opt_error_t){
            .v0 = nami_str_retain(text),
            .v1 = (nami_opt_error_t){ .has_value = false }
        };
    }
    nami_sb_append(&tmp, &tlen, &tcap, (const char*)(s + emit_pos), slen - emit_pos);
    char* out_buf = NULL;
    nami_str_t res = nami_str_alloc(tlen + 1, &out_buf);
    if (out_buf) {
        if (tmp && tlen > 0) memcpy(out_buf, tmp, tlen);
        out_buf[tlen] = '\0';
    }
    free(tmp);
    return (nami_tuple_string_opt_error_t){
        .v0 = res,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static inline nami_tuple_string_opt_error_t regexReplace(nami_str_t pattern, nami_str_t text, nami_str_t repl) {
    return nami_regex_replace_impl(pattern, text, repl, false);
}

static inline nami_tuple_string_opt_error_t regexReplaceAll(nami_str_t pattern, nami_str_t text, nami_str_t repl) {
    return nami_regex_replace_impl(pattern, text, repl, true);
}

static inline nami_tuple_arr_string_opt_error_t regexSplit(nami_str_t pattern, nami_str_t text) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    const char* p = pattern.ptr ? pattern.ptr : "";
    nami_rx_prog_t* prog = NULL;
    nami_str_t em = nami_str_lit("");
    if (nami_regex_get_compiled((const uint8_t*)p, strlen(p), &prog, &em) != 0) {
        return (nami_tuple_arr_string_opt_error_t){
            .v0 = out,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = em } }
        };
    }
    const uint8_t* s = (const uint8_t*)(text.ptr ? text.ptr : "");
    size_t slen = strlen((const char*)s);
    size_t emit_pos = 0;
    size_t search_pos = 0;
    size_t last_match_end = SIZE_MAX;

    while (search_pos <= slen) {
        size_t ms = 0, me = 0;
        size_t cand = search_pos;
        int dfa_res = nami_rx_dfa_find_start(prog, s, slen, search_pos, &cand);
        if (dfa_res == 0) break;
        if (dfa_res == 1) {
            /* Confirm exact leftmost-first (start, end) via Pike VM starting at confirmed cand. */
            if (!nami_rx_exec(prog, s + cand, slen - cand, 0, &ms, &me)) break;
            ms += cand;
            me += cand;
        } else {
            if (!nami_rx_exec(prog, s, slen, search_pos, &ms, &me)) break;
        }
        if (ms == me && ms == last_match_end) {
            if (search_pos >= slen) break;
            size_t step = nami_rx_utf8_decode(s, slen, search_pos, NULL);
            search_pos += (step > 0 ? step : 1);
            continue;
        }
        size_t seg_len = ms - emit_pos;
        char* buf = NULL;
        nami_str_t seg = nami_str_alloc(seg_len + 1, &buf);
        if (buf) {
            if (seg_len > 0) memcpy(buf, s + emit_pos, seg_len);
            buf[seg_len] = '\0';
        }
        nami_arr_string_t_push(&out, seg);
        nami_str_release(seg);
        emit_pos = me;
        last_match_end = me;
        if (ms == me) {
            if (me >= slen) break;
            size_t step = nami_rx_utf8_decode(s, slen, me, NULL);
            search_pos = me + (step > 0 ? step : 1);
        } else {
            search_pos = me;
        }
    }
    size_t rem_len = slen - emit_pos;
    char* buf = NULL;
    nami_str_t seg = nami_str_alloc(rem_len + 1, &buf);
    if (buf) {
        if (rem_len > 0) memcpy(buf, s + emit_pos, rem_len);
        buf[rem_len] = '\0';
    }
    nami_arr_string_t_push(&out, seg);
    nami_str_release(seg);
    return (nami_tuple_arr_string_opt_error_t){
        .v0 = out,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}
"#;

pub(super) const REGEX_RUNTIME_DECLS: &str = r#"
/* ===== std/regex (external libnami_rt.a declarations) ===== */
nami_tuple_bool_opt_error_t regexMatch(nami_str_t pattern, nami_str_t text);
nami_tuple_opt_string_opt_error_t regexFind(nami_str_t pattern, nami_str_t text);
nami_tuple_arr_string_opt_error_t regexFindAll(nami_str_t pattern, nami_str_t text);
nami_tuple_string_opt_error_t regexReplace(nami_str_t pattern, nami_str_t text, nami_str_t repl);
nami_tuple_string_opt_error_t regexReplaceAll(nami_str_t pattern, nami_str_t text, nami_str_t repl);
nami_tuple_arr_string_opt_error_t regexSplit(nami_str_t pattern, nami_str_t text);
"#;

pub fn standalone_regex_runtime_c() -> String {
    let prelude = r#"#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { const char* ptr; int64_t* rc; } nami_str_t;
static inline nami_str_t nami_str_lit(const char* s) { return (nami_str_t){ .ptr = s, .rc = NULL }; }
static inline nami_str_t nami_str_retain(nami_str_t s) { if (s.rc) (*s.rc)++; return s; }
static inline nami_str_t nami_str_alloc(size_t size, char** out_buf) {
    unsigned char* raw = (unsigned char*)malloc(sizeof(int64_t) + size);
    if (!raw) { *out_buf = NULL; return nami_str_lit(""); }
    int64_t* rc = (int64_t*)raw;
    *rc = 1;
    *out_buf = (char*)(raw + sizeof(int64_t));
    return (nami_str_t){ .ptr = *out_buf, .rc = rc };
}
static inline void nami_str_release(nami_str_t s) {
    if (s.rc && --(*s.rc) == 0) free(s.rc);
}
typedef struct { nami_str_t message; } nami_error_t;
typedef struct { bool has_value; nami_str_t value; } nami_opt_string_t;
typedef struct { bool has_value; nami_error_t value; } nami_opt_error_t;
typedef struct { nami_str_t* data; int64_t length; int64_t cap; bool heap; } nami_arr_string_t;
static inline void nami_arr_string_t_push(nami_arr_string_t* a, nami_str_t val) {
    if (!a->heap || a->length >= a->cap) {
        int64_t ncap = a->cap == 0 ? (a->length > 4 ? a->length * 2 : 8) : a->cap * 2;
        if (a->heap) {
            nami_str_t* nd = (nami_str_t*)realloc(a->data, (size_t)ncap * sizeof(nami_str_t));
            if (!nd) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
            a->data = nd;
            a->cap = ncap;
        } else {
            nami_str_t* nd = (nami_str_t*)malloc((size_t)ncap * sizeof(nami_str_t));
            if (!nd) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
            if (a->length > 0 && a->data) {
                memcpy(nd, a->data, (size_t)a->length * sizeof(nami_str_t));
            }
            a->data = nd;
            a->cap = ncap;
            a->heap = true;
        }
    }
    a->data[a->length++] = nami_str_retain(val);
}
typedef struct { bool v0; nami_opt_error_t v1; } nami_tuple_bool_opt_error_t;
typedef struct { nami_str_t v0; nami_opt_error_t v1; } nami_tuple_string_opt_error_t;
typedef struct { nami_opt_string_t v0; nami_opt_error_t v1; } nami_tuple_opt_string_opt_error_t;
typedef struct { nami_arr_string_t v0; nami_opt_error_t v1; } nami_tuple_arr_string_opt_error_t;
"#;
    let body = REGEX_RUNTIME_C
        .replace(
            "static inline nami_tuple_bool_opt_error_t regexMatch(",
            "nami_tuple_bool_opt_error_t regexMatch(",
        )
        .replace(
            "static inline nami_tuple_opt_string_opt_error_t regexFind(",
            "nami_tuple_opt_string_opt_error_t regexFind(",
        )
        .replace(
            "static inline nami_tuple_arr_string_opt_error_t regexFindAll(",
            "nami_tuple_arr_string_opt_error_t regexFindAll(",
        )
        .replace(
            "static inline nami_tuple_string_opt_error_t regexReplace(",
            "nami_tuple_string_opt_error_t regexReplace(",
        )
        .replace(
            "static inline nami_tuple_string_opt_error_t regexReplaceAll(",
            "nami_tuple_string_opt_error_t regexReplaceAll(",
        )
        .replace(
            "static inline nami_tuple_arr_string_opt_error_t regexSplit(",
            "nami_tuple_arr_string_opt_error_t regexSplit(",
        );
    format!("{prelude}\n{body}\n")
}

impl CGenerator {
    pub(super) fn emit_regex_runtime(&mut self) {
        if self.external_runtime {
            self.emitted_external_regex = true;
            self.out.push_str(REGEX_RUNTIME_DECLS);
            self.out.push('\n');
            return;
        }
        self.out.push_str(REGEX_RUNTIME_C);
        self.out.push('\n');
    }
}
