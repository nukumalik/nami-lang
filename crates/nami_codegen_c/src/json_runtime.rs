pub const JSON_RUNTIME_C: &str = r#"
#ifndef NAMI_JSON_TAGS_DEFINED
#define NAMI_JSON_TAGS_DEFINED
enum {
    NAMI_JSON_NULL = 0,
    NAMI_JSON_BOOL = 1,
    NAMI_JSON_INT = 2,
    NAMI_JSON_FLOAT = 3,
    NAMI_JSON_STRING = 4,
    NAMI_JSON_ARRAY = 5,
    NAMI_JSON_OBJECT = 6
};
#endif

static inline JsonValue JsonValue_alloc(int tag) {
    JsonValue box = (JsonValue)calloc(1, sizeof(nami_json_box_t));
    if (!box) {
        fprintf(stderr, "panic: out of memory\n");
        exit(1);
    }
    box->rc = 1;
    box->tag = tag;
#ifdef NAMI_ARC_DEBUG
    nami_arc_live++;
#endif
    return box;
}

static inline JsonValue JsonValue_retain(JsonValue v) {
    if (v) v->rc++;
    return v;
}

static void JsonValue_release(JsonValue* p) {
    if (!p || !*p) return;
    JsonValue box = *p;
    if (--(box->rc) == 0) {
        *p = NULL;
        switch (box->tag) {
            case NAMI_JSON_STRING:
                nami_str_release(box->data.s);
                break;
            case NAMI_JSON_ARRAY:
                if (box->data.arr.items) {
                    for (int64_t i = 0; i < box->length; i++) {
                        JsonValue_release(&box->data.arr.items[i]);
                    }
                    free(box->data.arr.items);
                }
                break;
            case NAMI_JSON_OBJECT:
                if (box->data.obj.keys) {
                    for (int64_t i = 0; i < box->length; i++) {
                        nami_str_release(box->data.obj.keys[i]);
                        JsonValue_release(&box->data.obj.vals[i]);
                    }
                    free(box->data.obj.keys);
                    free(box->data.obj.vals);
                    free(box->data.obj.buckets);
                }
                break;
            default:
                break;
        }
        free(box);
#ifdef NAMI_ARC_DEBUG
        nami_arc_live--;
#endif
    }
}

static inline nami_opt_JsonValue_t nami_opt_JsonValue_t_retain(nami_opt_JsonValue_t o) {
    if (o.has_value) o.value = JsonValue_retain(o.value);
    return o;
}

static inline void nami_opt_JsonValue_t_release(nami_opt_JsonValue_t* o) {
    if (o->has_value) JsonValue_release(&o->value);
}

static inline bool JsonValue_isNull(JsonValue v) {
    return !v || v->tag == NAMI_JSON_NULL;
}

static inline nami_opt_bool_t JsonValue_asBool(JsonValue v) {
    if (v && v->tag == NAMI_JSON_BOOL) return (nami_opt_bool_t){ .has_value = true, .value = v->data.b };
    return (nami_opt_bool_t){ .has_value = false, .value = false };
}

static inline nami_opt_int_t JsonValue_asInt(JsonValue v) {
    if (v && v->tag == NAMI_JSON_INT) return (nami_opt_int_t){ .has_value = true, .value = v->data.i };
    return (nami_opt_int_t){ .has_value = false, .value = 0 };
}

static inline nami_opt_float_t JsonValue_asFloat(JsonValue v) {
    if (v && v->tag == NAMI_JSON_FLOAT) return (nami_opt_float_t){ .has_value = true, .value = v->data.f };
    if (v && v->tag == NAMI_JSON_INT) return (nami_opt_float_t){ .has_value = true, .value = (double)v->data.i };
    return (nami_opt_float_t){ .has_value = false, .value = 0.0 };
}

static inline nami_opt_string_t JsonValue_asString(JsonValue v) {
    if (v && v->tag == NAMI_JSON_STRING) return (nami_opt_string_t){ .has_value = true, .value = v->data.s };
    return (nami_opt_string_t){ .has_value = false, .value = nami_str_lit("") };
}

static inline uint64_t nami_json_hash(const char* s) {
    uint64_t h = UINT64_C(14695981039346656037);
    for (const unsigned char* p = (const unsigned char*)s; *p; p++) {
        h ^= *p;
        h *= UINT64_C(1099511628211);
    }
    return h;
}

static void nami_json_obj_rehash(JsonValue obj, int64_t new_bcap) {
    int64_t* nb = (int64_t*)malloc((size_t)new_bcap * sizeof(int64_t));
    if (!nb) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
    for (int64_t i = 0; i < new_bcap; i++) nb[i] = -1;
    uint64_t mask = (uint64_t)(new_bcap - 1);
    for (int64_t i = 0; i < obj->length; i++) {
        size_t idx = (size_t)(nami_json_hash(obj->data.obj.keys[i].ptr) & mask);
        while (nb[idx] != -1) idx = (idx + 1) & (size_t)mask;
        nb[idx] = i;
    }
    free(obj->data.obj.buckets);
    obj->data.obj.buckets = nb;
    obj->data.obj.bucket_cap = new_bcap;
}

static inline nami_opt_JsonValue_t JsonValue_get(JsonValue v, nami_str_t key) {
    if (v && v->tag == NAMI_JSON_OBJECT && v->length > 0) {
        if (v->data.obj.bucket_cap > 0 && v->data.obj.buckets) {
            uint64_t mask = (uint64_t)(v->data.obj.bucket_cap - 1);
            size_t idx = (size_t)(nami_json_hash(key.ptr) & mask);
            while (true) {
                int64_t slot = v->data.obj.buckets[idx];
                if (slot == -1) break;
                if (strcmp(v->data.obj.keys[slot].ptr, key.ptr) == 0) {
                    return (nami_opt_JsonValue_t){ .has_value = true, .value = v->data.obj.vals[slot] };
                }
                idx = (idx + 1) & (size_t)mask;
            }
        } else {
            for (int64_t i = 0; i < v->length; i++) {
                if (strcmp(v->data.obj.keys[i].ptr, key.ptr) == 0) {
                    return (nami_opt_JsonValue_t){ .has_value = true, .value = v->data.obj.vals[i] };
                }
            }
        }
    }
    return (nami_opt_JsonValue_t){ .has_value = false, .value = NULL };
}

static inline nami_opt_JsonValue_t JsonValue_at(JsonValue v, int64_t idx) {
    if (v && v->tag == NAMI_JSON_ARRAY && idx >= 0 && idx < v->length) {
        return (nami_opt_JsonValue_t){ .has_value = true, .value = v->data.arr.items[idx] };
    }
    return (nami_opt_JsonValue_t){ .has_value = false, .value = NULL };
}

static void nami_json_arr_push(JsonValue arr, JsonValue item) {
    if (arr->length >= arr->data.arr.cap) {
        int64_t ncap = arr->data.arr.cap == 0 ? 8 : arr->data.arr.cap * 2;
        JsonValue* ni = (JsonValue*)realloc(arr->data.arr.items, (size_t)ncap * sizeof(JsonValue));
        if (!ni) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
        arr->data.arr.items = ni;
        arr->data.arr.cap = ncap;
    }
    arr->data.arr.items[arr->length++] = item;
}

static void nami_json_obj_set(JsonValue obj, nami_str_t key, JsonValue val) {
    uint64_t h = 0;
    if (obj->data.obj.bucket_cap > 0 && obj->data.obj.buckets) {
        h = nami_json_hash(key.ptr);
        uint64_t mask = (uint64_t)(obj->data.obj.bucket_cap - 1);
        size_t idx = (size_t)(h & mask);
        while (true) {
            int64_t slot = obj->data.obj.buckets[idx];
            if (slot == -1) break;
            if (strcmp(obj->data.obj.keys[slot].ptr, key.ptr) == 0) {
                nami_str_release(key);
                JsonValue_release(&obj->data.obj.vals[slot]);
                obj->data.obj.vals[slot] = val;
                return;
            }
            idx = (idx + 1) & (size_t)mask;
        }
    } else {
        for (int64_t i = 0; i < obj->length; i++) {
            if (strcmp(obj->data.obj.keys[i].ptr, key.ptr) == 0) {
                nami_str_release(key);
                JsonValue_release(&obj->data.obj.vals[i]);
                obj->data.obj.vals[i] = val;
                return;
            }
        }
    }
    if (obj->length >= obj->data.obj.cap) {
        int64_t ncap = obj->data.obj.cap == 0 ? 8 : obj->data.obj.cap * 2;
        nami_str_t* nk = (nami_str_t*)realloc(obj->data.obj.keys, (size_t)ncap * sizeof(nami_str_t));
        JsonValue* nv = (JsonValue*)realloc(obj->data.obj.vals, (size_t)ncap * sizeof(JsonValue));
        if (!nk || !nv) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
        obj->data.obj.keys = nk;
        obj->data.obj.vals = nv;
        obj->data.obj.cap = ncap;
    }
    int64_t new_slot = obj->length;
    obj->data.obj.keys[new_slot] = key;
    obj->data.obj.vals[new_slot] = val;
    obj->length++;
    if (obj->data.obj.bucket_cap == 0) {
        if (obj->length > 8) {
            nami_json_obj_rehash(obj, 16);
        }
    } else if (obj->length * 10 >= obj->data.obj.bucket_cap * 7) {
        nami_json_obj_rehash(obj, obj->data.obj.bucket_cap * 2);
    } else {
        uint64_t mask = (uint64_t)(obj->data.obj.bucket_cap - 1);
        size_t idx = (size_t)(h & mask);
        while (obj->data.obj.buckets[idx] != -1) idx = (idx + 1) & (size_t)mask;
        obj->data.obj.buckets[idx] = new_slot;
    }
}

typedef struct {
    char* data;
    size_t len;
    size_t cap;
    char stack[256];
} nami_jbuf_t;

static inline void nami_jbuf_init(nami_jbuf_t* b) {
    b->data = b->stack;
    b->len = 0;
    b->cap = sizeof(b->stack);
}

static inline void nami_jbuf_free(nami_jbuf_t* b) {
    if (b->data != b->stack) free(b->data);
}

static void nami_jbuf_reserve(nami_jbuf_t* b, size_t extra) {
    if (b->len + extra + 1 <= b->cap) return;
    size_t ncap = b->cap == 0 ? 64 : b->cap;
    while (ncap < b->len + extra + 1) ncap *= 2;
    if (b->data == b->stack) {
        char* nd = (char*)malloc(ncap);
        if (!nd) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
        if (b->len > 0) memcpy(nd, b->stack, b->len);
        b->data = nd;
        b->cap = ncap;
    } else {
        char* nd = (char*)realloc(b->data, ncap);
        if (!nd) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
        b->data = nd;
        b->cap = ncap;
    }
}

static inline void nami_jbuf_push(nami_jbuf_t* b, char ch) {
    if (b->len + 1 >= b->cap) {
        nami_jbuf_reserve(b, 1);
    }
    b->data[b->len++] = ch;
}

static inline void nami_jbuf_append_mem(nami_jbuf_t* b, const char* s, size_t n) {
    if (b->len + n + 1 > b->cap) {
        nami_jbuf_reserve(b, n);
    }
    memcpy(b->data + b->len, s, n);
    b->len += n;
}

static inline void nami_jbuf_append_cstr(nami_jbuf_t* b, const char* s) {
    nami_jbuf_append_mem(b, s, strlen(s));
}

static void nami_jbuf_append_utf8(nami_jbuf_t* b, uint32_t cp) {
    char tmp[4];
    if (cp <= 0x7F) {
        tmp[0] = (char)cp;
        nami_jbuf_append_mem(b, tmp, 1);
    } else if (cp <= 0x7FF) {
        tmp[0] = (char)(0xC0 | (cp >> 6));
        tmp[1] = (char)(0x80 | (cp & 0x3F));
        nami_jbuf_append_mem(b, tmp, 2);
    } else if (cp <= 0xFFFF) {
        tmp[0] = (char)(0xE0 | (cp >> 12));
        tmp[1] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[2] = (char)(0x80 | (cp & 0x3F));
        nami_jbuf_append_mem(b, tmp, 3);
    } else {
        tmp[0] = (char)(0xF0 | (cp >> 18));
        tmp[1] = (char)(0x80 | ((cp >> 12) & 0x3F));
        tmp[2] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[3] = (char)(0x80 | (cp & 0x3F));
        nami_jbuf_append_mem(b, tmp, 4);
    }
}

typedef struct {
    const char* p;
    const char* end;
    int depth;
    const char* err;
} nami_jparser_t;

static inline void nami_jp_ws(nami_jparser_t* jp) {
    while (jp->p < jp->end) {
        char c = *jp->p;
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r') jp->p++;
        else break;
    }
}

static inline int nami_jp_hex4(nami_jparser_t* jp, uint32_t* out) {
    if (jp->end - jp->p < 4) return 0;
    uint32_t v = 0;
    for (int i = 0; i < 4; i++) {
        char c = jp->p[i];
        v <<= 4;
        if (c >= '0' && c <= '9') v |= (uint32_t)(c - '0');
        else if (c >= 'a' && c <= 'f') v |= (uint32_t)(c - 'a' + 10);
        else if (c >= 'A' && c <= 'F') v |= (uint32_t)(c - 'A' + 10);
        else return 0;
    }
    jp->p += 4;
    *out = v;
    return 1;
}

static bool nami_jp_parse_str_raw(nami_jparser_t* jp, nami_str_t* out) {
    if (jp->p >= jp->end || *jp->p != '"') {
        jp->err = "expected '\"'";
        return false;
    }
    jp->p++;
    const char* start = jp->p;
    const char* scan = start;
    while (scan < jp->end) {
        unsigned char c = (unsigned char)*scan;
        if (c == '"') {
            size_t len = (size_t)(scan - start);
            char* sbuf = NULL;
            nami_str_t s = nami_str_alloc(len + 1, &sbuf);
            if (sbuf) {
                if (len > 0) memcpy(sbuf, start, len);
                sbuf[len] = '\0';
            }
            jp->p = scan + 1;
            *out = s;
            return true;
        }
        if (c == '\\' || c < 0x20) break;
        scan++;
    }
    nami_jbuf_t buf;
    nami_jbuf_init(&buf);
    if (scan > start) {
        nami_jbuf_append_mem(&buf, start, (size_t)(scan - start));
        jp->p = scan;
    }
    while (jp->p < jp->end) {
        unsigned char ch = (unsigned char)*jp->p++;
        if (ch == '"') {
            char* sbuf = NULL;
            nami_str_t s = nami_str_alloc(buf.len + 1, &sbuf);
            if (sbuf) {
                if (buf.len > 0) memcpy(sbuf, buf.data, buf.len);
                sbuf[buf.len] = '\0';
            }
            nami_jbuf_free(&buf);
            *out = s;
            return true;
        }
        if (ch < 0x20) {
            nami_jbuf_free(&buf);
            jp->err = "unescaped control character in JSON string";
            return false;
        }
        if (ch == '\\') {
            if (jp->p >= jp->end) {
                nami_jbuf_free(&buf);
                jp->err = "unterminated escape sequence in JSON string";
                return false;
            }
            char esc = *jp->p++;
            switch (esc) {
                case '"': nami_jbuf_push(&buf, '"'); break;
                case '\\': nami_jbuf_push(&buf, '\\'); break;
                case '/': nami_jbuf_push(&buf, '/'); break;
                case 'b': nami_jbuf_push(&buf, '\b'); break;
                case 'f': nami_jbuf_push(&buf, '\f'); break;
                case 'n': nami_jbuf_push(&buf, '\n'); break;
                case 'r': nami_jbuf_push(&buf, '\r'); break;
                case 't': nami_jbuf_push(&buf, '\t'); break;
                case 'u': {
                    uint32_t cp = 0;
                    if (!nami_jp_hex4(jp, &cp)) {
                        nami_jbuf_free(&buf);
                        jp->err = "invalid \\u escape in JSON string";
                        return false;
                    }
                    if (cp >= 0xD800 && cp <= 0xDBFF) {
                        if (jp->end - jp->p >= 2 && jp->p[0] == '\\' && jp->p[1] == 'u') {
                            jp->p += 2;
                            uint32_t low = 0;
                            if (!nami_jp_hex4(jp, &low) || low < 0xDC00 || low > 0xDFFF) {
                                nami_jbuf_free(&buf);
                                jp->err = "invalid unicode surrogate pair in JSON string";
                                return false;
                            }
                            cp = 0x10000 + (((cp - 0xD800) << 10) | (low - 0xDC00));
                        } else {
                            nami_jbuf_free(&buf);
                            jp->err = "unpaired unicode high surrogate in JSON string";
                            return false;
                        }
                    } else if (cp >= 0xDC00 && cp <= 0xDFFF) {
                        nami_jbuf_free(&buf);
                        jp->err = "unpaired unicode low surrogate in JSON string";
                        return false;
                    }
                    nami_jbuf_append_utf8(&buf, cp);
                    break;
                }
                default:
                    nami_jbuf_free(&buf);
                    jp->err = "invalid escape character in JSON string";
                    return false;
            }
        } else {
            nami_jbuf_push(&buf, (char)ch);
        }
    }
    nami_jbuf_free(&buf);
    jp->err = "unterminated JSON string";
    return false;
}

static JsonValue nami_jp_parse_value(nami_jparser_t* jp);

static JsonValue nami_jp_parse_number(nami_jparser_t* jp) {
    const char* start = jp->p;
    bool is_float = false;
    if (jp->p < jp->end && *jp->p == '-') jp->p++;
    if (jp->p >= jp->end) { jp->err = "invalid JSON number"; return NULL; }
    if (*jp->p == '0') {
        jp->p++;
    } else if (*jp->p >= '1' && *jp->p <= '9') {
        while (jp->p < jp->end && *jp->p >= '0' && *jp->p <= '9') jp->p++;
    } else {
        jp->err = "invalid JSON number";
        return NULL;
    }
    if (jp->p < jp->end && *jp->p == '.') {
        is_float = true;
        jp->p++;
        if (jp->p >= jp->end || *jp->p < '0' || *jp->p > '9') {
            jp->err = "invalid JSON fraction";
            return NULL;
        }
        while (jp->p < jp->end && *jp->p >= '0' && *jp->p <= '9') jp->p++;
    }
    if (jp->p < jp->end && (*jp->p == 'e' || *jp->p == 'E')) {
        is_float = true;
        jp->p++;
        if (jp->p < jp->end && (*jp->p == '+' || *jp->p == '-')) jp->p++;
        if (jp->p >= jp->end || *jp->p < '0' || *jp->p > '9') {
            jp->err = "invalid JSON exponent";
            return NULL;
        }
        while (jp->p < jp->end && *jp->p >= '0' && *jp->p <= '9') jp->p++;
    }
    size_t len = (size_t)(jp->p - start);
    char* tmp = (char*)malloc(len + 1);
    if (!tmp) { fprintf(stderr, "panic: out of memory\n"); exit(1); }
    memcpy(tmp, start, len);
    tmp[len] = '\0';
    errno = 0;
    if (!is_float) {
        char* endp = NULL;
        long long iv = strtoll(tmp, &endp, 10);
        if (errno == 0 && endp == tmp + len) {
            free(tmp);
            JsonValue v = JsonValue_alloc(NAMI_JSON_INT);
            v->data.i = (int64_t)iv;
            return v;
        }
    }
    errno = 0;
    char* endp = NULL;
    double fv = strtod(tmp, &endp);
    free(tmp);
    if (errno == ERANGE || endp != tmp + len) {
        jp->err = "JSON number out of range";
        return NULL;
    }
    JsonValue v = JsonValue_alloc(NAMI_JSON_FLOAT);
    v->data.f = fv;
    return v;
}

static JsonValue nami_jp_parse_value(nami_jparser_t* jp) {
    if (++jp->depth > 256) {
        jp->err = "JSON nesting depth exceeded";
        return NULL;
    }
    nami_jp_ws(jp);
    if (jp->p >= jp->end) {
        jp->err = "unexpected end of JSON input";
        jp->depth--;
        return NULL;
    }
    char c = *jp->p;
    JsonValue res = NULL;
    if (c == 'n') {
        if (jp->end - jp->p >= 4 && memcmp(jp->p, "null", 4) == 0) {
            jp->p += 4;
            res = JsonValue_alloc(NAMI_JSON_NULL);
        } else {
            jp->err = "invalid JSON token";
        }
    } else if (c == 't') {
        if (jp->end - jp->p >= 4 && memcmp(jp->p, "true", 4) == 0) {
            jp->p += 4;
            res = JsonValue_alloc(NAMI_JSON_BOOL);
            res->data.b = true;
        } else {
            jp->err = "invalid JSON token";
        }
    } else if (c == 'f') {
        if (jp->end - jp->p >= 5 && memcmp(jp->p, "false", 5) == 0) {
            jp->p += 5;
            res = JsonValue_alloc(NAMI_JSON_BOOL);
            res->data.b = false;
        } else {
            jp->err = "invalid JSON token";
        }
    } else if (c == '"') {
        nami_str_t s = nami_str_lit("");
        if (nami_jp_parse_str_raw(jp, &s)) {
            res = JsonValue_alloc(NAMI_JSON_STRING);
            res->data.s = s;
        }
    } else if (c == '[') {
        jp->p++;
        JsonValue arr = JsonValue_alloc(NAMI_JSON_ARRAY);
        nami_jp_ws(jp);
        if (jp->p < jp->end && *jp->p == ']') {
            jp->p++;
            res = arr;
        } else {
            while (true) {
                JsonValue elem = nami_jp_parse_value(jp);
                if (!elem) {
                    JsonValue_release(&arr);
                    break;
                }
                nami_json_arr_push(arr, elem);
                nami_jp_ws(jp);
                if (jp->p < jp->end && *jp->p == ',') {
                    jp->p++;
                    continue;
                }
                if (jp->p < jp->end && *jp->p == ']') {
                    jp->p++;
                    res = arr;
                    break;
                }
                jp->err = "expected ',' or ']' in JSON array";
                JsonValue_release(&arr);
                break;
            }
        }
    } else if (c == '{') {
        jp->p++;
        JsonValue obj = JsonValue_alloc(NAMI_JSON_OBJECT);
        nami_jp_ws(jp);
        if (jp->p < jp->end && *jp->p == '}') {
            jp->p++;
            res = obj;
        } else {
            while (true) {
                nami_jp_ws(jp);
                nami_str_t key = nami_str_lit("");
                if (!nami_jp_parse_str_raw(jp, &key)) {
                    JsonValue_release(&obj);
                    break;
                }
                nami_jp_ws(jp);
                if (jp->p >= jp->end || *jp->p != ':') {
                    nami_str_release(key);
                    jp->err = "expected ':' after JSON object key";
                    JsonValue_release(&obj);
                    break;
                }
                jp->p++;
                JsonValue val = nami_jp_parse_value(jp);
                if (!val) {
                    nami_str_release(key);
                    JsonValue_release(&obj);
                    break;
                }
                nami_json_obj_set(obj, key, val);
                nami_jp_ws(jp);
                if (jp->p < jp->end && *jp->p == ',') {
                    jp->p++;
                    continue;
                }
                if (jp->p < jp->end && *jp->p == '}') {
                    jp->p++;
                    res = obj;
                    break;
                }
                jp->err = "expected ',' or '}' in JSON object";
                JsonValue_release(&obj);
                break;
            }
        }
    } else if (c == '-' || (c >= '0' && c <= '9')) {
        res = nami_jp_parse_number(jp);
    } else {
        jp->err = "unexpected character in JSON input";
    }
    jp->depth--;
    return res;
}

static nami_tuple_JsonValue_opt_error_t parseJSON(nami_str_t src) {
    const char* s = src.ptr ? src.ptr : "";
    nami_jparser_t jp = { s, s + strlen(s), 0, NULL };
    JsonValue val = nami_jp_parse_value(&jp);
    if (!val) {
        return (nami_tuple_JsonValue_opt_error_t){
            .v0 = NULL,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit(jp.err ? jp.err : "invalid JSON") } }
        };
    }
    nami_jp_ws(&jp);
    if (jp.p != jp.end) {
        JsonValue_release(&val);
        return (nami_tuple_JsonValue_opt_error_t){
            .v0 = NULL,
            .v1 = (nami_opt_error_t){ .has_value = true, .value = (nami_error_t){ .message = nami_str_lit("trailing characters after JSON value") } }
        };
    }
    return (nami_tuple_JsonValue_opt_error_t){
        .v0 = val,
        .v1 = (nami_opt_error_t){ .has_value = false }
    };
}

static void nami_jbuf_write_escaped_str(nami_jbuf_t* b, const char* s) {
    nami_jbuf_push(b, '"');
    const unsigned char* run_start = (const unsigned char*)s;
    const unsigned char* p = run_start;
    while (*p) {
        unsigned char c = *p;
        if (c == '"' || c == '\\' || c < 0x20) {
            if (p > run_start) {
                nami_jbuf_append_mem(b, (const char*)run_start, (size_t)(p - run_start));
            }
            switch (c) {
                case '"': nami_jbuf_append_mem(b, "\\\"", 2); break;
                case '\\': nami_jbuf_append_mem(b, "\\\\", 2); break;
                case '\b': nami_jbuf_append_mem(b, "\\b", 2); break;
                case '\f': nami_jbuf_append_mem(b, "\\f", 2); break;
                case '\n': nami_jbuf_append_mem(b, "\\n", 2); break;
                case '\r': nami_jbuf_append_mem(b, "\\r", 2); break;
                case '\t': nami_jbuf_append_mem(b, "\\t", 2); break;
                default: {
                    char esc[8];
                    int n = snprintf(esc, sizeof(esc), "\\u%04x", (unsigned)c);
                    if (n > 0) nami_jbuf_append_mem(b, esc, (size_t)n);
                    break;
                }
            }
            run_start = p + 1;
        }
        p++;
    }
    if (p > run_start) {
        nami_jbuf_append_mem(b, (const char*)run_start, (size_t)(p - run_start));
    }
    nami_jbuf_push(b, '"');
}

static void nami_jbuf_append_int(nami_jbuf_t* b, int64_t val) {
    char tmp[32];
    char* end = tmp + sizeof(tmp);
    char* p = end;
    uint64_t u;
    bool neg = val < 0;
    if (neg) {
        u = (uint64_t)(-(val + 1)) + 1;
    } else {
        u = (uint64_t)val;
    }
    do {
        *--p = (char)('0' + (u % 10));
        u /= 10;
    } while (u != 0);
    if (neg) *--p = '-';
    nami_jbuf_append_mem(b, p, (size_t)(end - p));
}

static void nami_json_write_value(nami_jbuf_t* b, JsonValue v) {
    if (!v || v->tag == NAMI_JSON_NULL) {
        nami_jbuf_append_mem(b, "null", 4);
        return;
    }
    switch (v->tag) {
        case NAMI_JSON_BOOL:
            if (v->data.b) nami_jbuf_append_mem(b, "true", 4);
            else nami_jbuf_append_mem(b, "false", 5);
            break;
        case NAMI_JSON_INT:
            nami_jbuf_append_int(b, v->data.i);
            break;
        case NAMI_JSON_FLOAT: {
            char tmp[64];
            int n = snprintf(tmp, sizeof(tmp), "%.17g", v->data.f);
            if (n > 0) nami_jbuf_append_mem(b, tmp, (size_t)n);
            break;
        }
        case NAMI_JSON_STRING:
            nami_jbuf_write_escaped_str(b, v->data.s.ptr);
            break;
        case NAMI_JSON_ARRAY:
            nami_jbuf_push(b, '[');
            for (int64_t i = 0; i < v->length; i++) {
                if (i > 0) nami_jbuf_push(b, ',');
                nami_json_write_value(b, v->data.arr.items[i]);
            }
            nami_jbuf_push(b, ']');
            break;
        case NAMI_JSON_OBJECT:
            nami_jbuf_push(b, '{');
            for (int64_t i = 0; i < v->length; i++) {
                if (i > 0) nami_jbuf_push(b, ',');
                nami_jbuf_write_escaped_str(b, v->data.obj.keys[i].ptr);
                nami_jbuf_push(b, ':');
                nami_json_write_value(b, v->data.obj.vals[i]);
            }
            nami_jbuf_push(b, '}');
            break;
        default:
            nami_jbuf_append_mem(b, "null", 4);
            break;
    }
}

static nami_str_t toJSON(JsonValue v) {
    nami_jbuf_t buf;
    nami_jbuf_init(&buf);
    nami_json_write_value(&buf, v);
    char* out_buf = NULL;
    nami_str_t res = nami_str_alloc(buf.len + 1, &out_buf);
    if (out_buf) {
        if (buf.len > 0) memcpy(out_buf, buf.data, buf.len);
        out_buf[buf.len] = '\0';
    }
    nami_jbuf_free(&buf);
    return res;
}
"#;

pub const JSON_RUNTIME_DECLS_C: &str = r#"
JsonValue JsonValue_retain(JsonValue v);
void JsonValue_release(JsonValue* p);
nami_opt_JsonValue_t nami_opt_JsonValue_t_retain(nami_opt_JsonValue_t o);
void nami_opt_JsonValue_t_release(nami_opt_JsonValue_t* o);
bool JsonValue_isNull(JsonValue v);
nami_opt_bool_t JsonValue_asBool(JsonValue v);
nami_opt_int_t JsonValue_asInt(JsonValue v);
nami_opt_float_t JsonValue_asFloat(JsonValue v);
nami_opt_string_t JsonValue_asString(JsonValue v);
nami_opt_JsonValue_t JsonValue_get(JsonValue v, nami_str_t key);
nami_opt_JsonValue_t JsonValue_at(JsonValue v, int64_t idx);
nami_tuple_JsonValue_opt_error_t parseJSON(nami_str_t src);
nami_str_t toJSON(JsonValue v);
"#;

pub fn standalone_json_runtime_c() -> String {
    let prelude = r#"#include <ctype.h>
#include <errno.h>
#include <inttypes.h>
#include <math.h>
#include <stdbool.h>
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
typedef struct { bool has_value; int64_t value; } nami_opt_int_t;
typedef struct { bool has_value; double value; } nami_opt_float_t;
typedef struct { bool has_value; bool value; } nami_opt_bool_t;
typedef struct { bool has_value; nami_str_t value; } nami_opt_string_t;
typedef struct { bool has_value; nami_error_t value; } nami_opt_error_t;
typedef struct nami_json_box_s nami_json_box_t;
typedef nami_json_box_t* JsonValue;
typedef struct { bool has_value; JsonValue value; } nami_opt_JsonValue_t;
struct nami_json_box_s { int64_t rc; int tag; int64_t length; union { bool b; int64_t i; double f; nami_str_t s; struct { JsonValue* items; int64_t cap; } arr; struct { nami_str_t* keys; JsonValue* vals; int64_t cap; int64_t* buckets; int64_t bucket_cap; } obj; } data; };
typedef struct { JsonValue v0; nami_opt_error_t v1; } nami_tuple_JsonValue_opt_error_t;
"#;
    let body = JSON_RUNTIME_C
        .replace(
            "static inline JsonValue JsonValue_retain(",
            "JsonValue JsonValue_retain(",
        )
        .replace("static void JsonValue_release(", "void JsonValue_release(")
        .replace(
            "static inline nami_opt_JsonValue_t nami_opt_JsonValue_t_retain(",
            "nami_opt_JsonValue_t nami_opt_JsonValue_t_retain(",
        )
        .replace(
            "static inline void nami_opt_JsonValue_t_release(",
            "void nami_opt_JsonValue_t_release(",
        )
        .replace(
            "static inline bool JsonValue_isNull(",
            "bool JsonValue_isNull(",
        )
        .replace(
            "static inline nami_opt_bool_t JsonValue_asBool(",
            "nami_opt_bool_t JsonValue_asBool(",
        )
        .replace(
            "static inline nami_opt_int_t JsonValue_asInt(",
            "nami_opt_int_t JsonValue_asInt(",
        )
        .replace(
            "static inline nami_opt_float_t JsonValue_asFloat(",
            "nami_opt_float_t JsonValue_asFloat(",
        )
        .replace(
            "static inline nami_opt_string_t JsonValue_asString(",
            "nami_opt_string_t JsonValue_asString(",
        )
        .replace(
            "static inline nami_opt_JsonValue_t JsonValue_get(",
            "nami_opt_JsonValue_t JsonValue_get(",
        )
        .replace(
            "static inline nami_opt_JsonValue_t JsonValue_at(",
            "nami_opt_JsonValue_t JsonValue_at(",
        )
        .replace(
            "static nami_tuple_JsonValue_opt_error_t parseJSON(",
            "nami_tuple_JsonValue_opt_error_t parseJSON(",
        )
        .replace("static nami_str_t toJSON(", "nami_str_t toJSON(");
    format!("{prelude}\n{body}\n")
}
