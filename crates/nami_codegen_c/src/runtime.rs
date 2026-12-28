use super::*;

impl CGenerator {
    pub(super) fn emit_array_typedef(
        &mut self,
        arr_name: &str,
        elem_ty: &Type,
        emitted: &mut BTreeSet<String>,
        opt_types: &mut BTreeSet<String>,
    ) -> Result<(), CodegenError> {
        if !emitted.insert(arr_name.to_string()) {
            return Ok(());
        }
        let elem_c = c_type_name(elem_ty)?;
        if let Type::Named(n) = elem_ty {
            opt_types.insert(n.clone());
        }
        writeln!(
            self.out,
            "struct {arr_name}_s {{ {elem_c}* data; int64_t length; int64_t cap; bool heap; }};"
        )
        .unwrap();
        Ok(())
    }

    pub(super) fn emit_map_typedef(
        &mut self,
        map_name: &str,
        key_ty: &Type,
        val_ty: &Type,
        emitted: &mut BTreeSet<String>,
        opt_types: &mut BTreeSet<String>,
    ) -> Result<(), CodegenError> {
        if !emitted.insert(map_name.to_string()) {
            return Ok(());
        }
        let key_c = c_type_name(key_ty)?;
        let val_c = c_type_name(val_ty)?;
        if let Type::Named(n) = val_ty {
            opt_types.insert(n.clone());
        }
        writeln!(
            self.out,
            "typedef struct {{ uint8_t state; uint32_t hash; {key_c} key; {val_c} value; }} {map_name}_entry_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "struct {map_name}_s {{ {map_name}_entry_t* entries; int64_t length; int64_t cap; }};"
        )
        .unwrap();
        Ok(())
    }

    pub(super) fn emit_array_runtime_helpers(
        &mut self,
        arr_name: &str,
        elem_ty: &Type,
    ) -> Result<(), CodegenError> {
        let elem_c = c_type_name(elem_ty)?;
        let opt_c = c_type_name(&Type::Nullable(Box::new(elem_ty.clone())))
            .unwrap_or_else(|_| String::new());
        let push_assign = format!(
            "a->data[a->length++] = {};",
            self.retain_expr_for_type(elem_ty, "val")?
        );
        let unshift_assign = format!(
            "a->data[0] = {}; a->length++;",
            self.retain_expr_for_type(elem_ty, "val")?
        );
        let release_all = match self.release_stmt_for_type(elem_ty, "a->data[i]")? {
            Some(stmt) => format!("for (int64_t i = 0; i < a->length; i++) {{ {stmt} }} "),
            None => String::new(),
        };
        let clone_elem = self.retain_expr_for_type(elem_ty, "a.data[i]")?;
        writeln!(
            self.out,
            "static inline {elem_c} {arr_name}_get({arr_name} a, int64_t i) {{ if ((uint64_t)i >= (uint64_t)a.length) nami_oob(); return a.data[i]; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static void {arr_name}_reserve({arr_name}* a, int64_t need) {{ if (a->heap && a->cap >= need) return; if (need <= 0) return; int64_t ncap = need > 8 ? need : 8; if (a->heap) {{ {elem_c}* nd = ({elem_c}*)realloc(a->data, (size_t)ncap * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} a->data = nd; a->cap = ncap; }} else {{ {elem_c}* nd = ({elem_c}*)malloc((size_t)ncap * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} if (a->length > 0 && a->data) {{ memcpy(nd, a->data, (size_t)a->length * sizeof({elem_c})); }} a->data = nd; a->cap = ncap; a->heap = true;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {arr_name}_push({arr_name}* a, {elem_c} val) {{ if (!a->heap || a->length >= a->cap) {{ int64_t ncap = a->cap == 0 ? (a->length > 4 ? a->length * 2 : 8) : a->cap * 2; if (a->heap) {{ {elem_c}* nd = ({elem_c}*)realloc(a->data, (size_t)ncap * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} a->data = nd; a->cap = ncap; }} else {{ {elem_c}* nd = ({elem_c}*)malloc((size_t)ncap * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} if (a->length > 0 && a->data) {{ memcpy(nd, a->data, (size_t)a->length * sizeof({elem_c})); }} a->data = nd; a->cap = ncap; a->heap = true;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    }} }} {push_assign} }}"
        )
        .unwrap();
        if !opt_c.is_empty() {
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_pop({arr_name}* a) {{ if (a->length == 0) return ({opt_c}){{ .has_value = false }}; return ({opt_c}){{ .has_value = true, .value = a->data[--a->length] }}; }}"
            )
            .unwrap();
        }
        writeln!(
            self.out,
            "static inline void {arr_name}_free({arr_name}* a) {{ if (a->heap && a->data) {{ {release_all}free(a->data); a->data = NULL; a->cap = 0; a->heap = false;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static {arr_name} {arr_name}_clone({arr_name} a) {{ {arr_name} out = ({arr_name}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; if (a.length == 0) return out; {elem_c}* nd = ({elem_c}*)malloc((size_t)a.length * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }}\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    for (int64_t i = 0; i < a.length; i++) {{ nd[i] = {clone_elem}; }} out.data = nd; out.length = a.length; out.cap = a.length; out.heap = true; return out; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool {arr_name}_isEmpty({arr_name} a) {{ return a.length == 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {arr_name}_clear({arr_name}* a) {{ {release_all}a->length = 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {arr_name}_reverse({arr_name}* a) {{ for (int64_t l = 0, r = a->length - 1; l < r; l++, r--) {{ {elem_c} tmp = a->data[l]; a->data[l] = a->data[r]; a->data[r] = tmp; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static void {arr_name}_unshift({arr_name}* a, {elem_c} val) {{ if (!a->heap || a->length >= a->cap) {{ int64_t ncap = a->cap == 0 ? (a->length > 4 ? a->length * 2 : 8) : a->cap * 2; {elem_c}* nd = ({elem_c}*)malloc((size_t)ncap * sizeof({elem_c})); if (!nd) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} if (a->length > 0 && a->data) {{ memcpy(nd + 1, a->data, (size_t)a->length * sizeof({elem_c})); }} if (a->heap) {{ free(a->data); }} else {{\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    }} a->data = nd; a->cap = ncap; a->heap = true; }} else if (a->length > 0) {{ memmove(a->data + 1, a->data, (size_t)a->length * sizeof({elem_c})); }} {unshift_assign} }}"
        )
        .unwrap();
        if !opt_c.is_empty() {
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_first({arr_name} a) {{ if (a.length == 0) return ({opt_c}){{ .has_value = false }}; return ({opt_c}){{ .has_value = true, .value = a.data[0] }}; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_last({arr_name} a) {{ if (a.length == 0) return ({opt_c}){{ .has_value = false }}; return ({opt_c}){{ .has_value = true, .value = a.data[a.length - 1] }}; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline {opt_c} {arr_name}_shift({arr_name}* a) {{ if (a->length == 0) return ({opt_c}){{ .has_value = false }}; {elem_c} first = a->data[0]; a->length--; if (a->length > 0) {{ memmove(a->data, a->data + 1, (size_t)a->length * sizeof({elem_c})); }} return ({opt_c}){{ .has_value = true, .value = first }}; }}"
            )
            .unwrap();
        }
        if matches!(elem_ty, Type::Int | Type::Float | Type::Bool | Type::String) {
            let eq_expr = if *elem_ty == Type::String {
                "strcmp(a.data[i].ptr, val.ptr) == 0"
            } else {
                "a.data[i] == val"
            };
            writeln!(
                self.out,
                "static inline bool {arr_name}_contains({arr_name} a, {elem_c} val) {{ for (int64_t i = 0; i < a.length; i++) {{ if ({eq_expr}) return true; }} return false; }}"
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline nami_opt_int_t {arr_name}_indexOf({arr_name} a, {elem_c} val) {{ for (int64_t i = 0; i < a.length; i++) {{ if ({eq_expr}) return (nami_opt_int_t){{ .has_value = true, .value = i }}; }} return (nami_opt_int_t){{ .has_value = false }}; }}"
            )
            .unwrap();
        }
        if *elem_ty == Type::String {
            writeln!(
                self.out,
                "static nami_str_t {arr_name}_join({arr_name} a, nami_str_t sep) {{ if (a.length == 0) return nami_str_lit(\"\"); size_t slen = strlen(sep.ptr); size_t total = 1; for (int64_t i = 0; i < a.length; i++) {{ total += strlen(a.data[i].ptr); if (i > 0) total += slen; }} char* buf = NULL; nami_str_t res = nami_str_alloc(total, &buf); if (!buf) return res; char* p = buf; for (int64_t i = 0; i < a.length; i++) {{ if (i > 0 && slen > 0) {{ memcpy(p, sep.ptr, slen); p += slen; }} size_t elen = strlen(a.data[i].ptr); memcpy(p, a.data[i].ptr, elen); p += elen; }} *p = '\\0'; return res; }}"
            )
            .unwrap();
        }
        Ok(())
    }

    pub(super) fn emit_map_runtime_helpers(
        &mut self,
        map_name: &str,
        key_ty: &Type,
        val_ty: &Type,
    ) -> Result<(), CodegenError> {
        let key_c = c_type_name(key_ty)?;
        let val_c = c_type_name(val_ty)?;
        let arr_k = c_type_name(&Type::Array(Box::new(key_ty.clone())))?;
        let arr_v = c_type_name(&Type::Array(Box::new(val_ty.clone())))?;
        let opt_v = if matches!(val_ty, Type::Nullable(_)) {
            c_type_name(val_ty)?
        } else {
            c_type_name(&Type::Nullable(Box::new(val_ty.clone())))?
        };
        let hash_expr = match key_ty {
            Type::String => "nami_hash_str(key)",
            Type::Int => "nami_hash_int(key)",
            Type::Bool => "nami_hash_bool(key)",
            other => {
                return Err(CodegenError {
                    message: format!("unsupported map key type `{other}` in C codegen"),
                });
            }
        };
        let key_eq = match key_ty {
            Type::String => "strcmp(e->key.ptr, key.ptr) == 0",
            _ => "e->key == key",
        };
        let retain_k = self.retain_expr_for_type(key_ty, "key")?;
        let release_k = match self.release_stmt_for_type(key_ty, "e->key")? {
            Some(stmt) => format!("{stmt} "),
            None => String::new(),
        };
        let retain_val = self.retain_expr_for_type(val_ty, "val")?;
        let release_v = match self.release_stmt_for_type(val_ty, "e->value")? {
            Some(stmt) => format!("{stmt} "),
            None => String::new(),
        };
        let opt_return_hit = if matches!(val_ty, Type::Nullable(_)) {
            "return e->value;".to_string()
        } else {
            format!("return ({opt_v}){{ .has_value = true, .value = e->value }};")
        };

        writeln!(
            self.out,
            "static void {map_name}_grow({map_name}* m, int64_t new_cap) {{ {map_name}_entry_t* ne = ({map_name}_entry_t*)calloc((size_t)new_cap, sizeof({map_name}_entry_t)); if (!ne) {{ fprintf(stderr, \"panic: out of memory\\n\"); exit(1); }} size_t nmask = (size_t)(new_cap - 1); for (int64_t i = 0; i < m->cap; i++) {{ if (m->entries[i].state == 1) {{ size_t idx = (size_t)m->entries[i].hash & nmask; while (ne[idx].state == 1) {{ idx = (idx + 1) & nmask; }} ne[idx] = m->entries[i]; }} }} if (!m->entries) {{\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    }} free(m->entries); m->entries = ne; m->cap = new_cap; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {map_name}_set({map_name}* m, {key_c} key, {val_c} val) {{ if (m->cap == 0 || (m->length + 1) * 5 >= m->cap * 4) {{ int64_t ncap = m->cap == 0 ? 8 : m->cap * 2; {map_name}_grow(m, ncap); }} size_t mask = (size_t)(m->cap - 1); uint32_t h = (uint32_t)({hash_expr}); size_t idx = (size_t)h & mask; size_t first_tomb = (size_t)-1; while (true) {{ {map_name}_entry_t* e = &m->entries[idx]; if (e->state == 0) {{ size_t dst = (first_tomb != (size_t)-1) ? first_tomb : idx; m->entries[dst].state = 1; m->entries[dst].hash = h; m->entries[dst].key = {retain_k}; m->entries[dst].value = {retain_val}; m->length++; return; }} if (e->state == 1 && e->hash == h && ({key_eq})) {{ {release_v}e->value = {retain_val}; return; }} if (e->state == 2 && first_tomb == (size_t)-1) {{ first_tomb = idx; }} idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {opt_v} {map_name}_get({map_name} m, {key_c} key) {{ if (m.cap == 0 || m.length == 0) return ({opt_v}){{ .has_value = false }}; size_t mask = (size_t)(m.cap - 1); uint32_t h = (uint32_t)({hash_expr}); size_t idx = (size_t)h & mask; while (true) {{ {map_name}_entry_t* e = &m.entries[idx]; if (e->state == 0) return ({opt_v}){{ .has_value = false }}; if (e->state == 1 && e->hash == h && ({key_eq})) {{ {opt_return_hit} }} idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool {map_name}_has({map_name} m, {key_c} key) {{ if (m.cap == 0 || m.length == 0) return false; size_t mask = (size_t)(m.cap - 1); uint32_t h = (uint32_t)({hash_expr}); size_t idx = (size_t)h & mask; while (true) {{ {map_name}_entry_t* e = &m.entries[idx]; if (e->state == 0) return false; if (e->state == 1 && e->hash == h && ({key_eq})) return true; idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool {map_name}_delete({map_name}* m, {key_c} key) {{ if (m->cap == 0 || m->length == 0) return false; size_t mask = (size_t)(m->cap - 1); uint32_t h = (uint32_t)({hash_expr}); size_t idx = (size_t)h & mask; while (true) {{ {map_name}_entry_t* e = &m->entries[idx]; if (e->state == 0) return false; if (e->state == 1 && e->hash == h && ({key_eq})) {{ {release_k}{release_v}e->state = 2; m->length--; return true; }} idx = (idx + 1) & mask; }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {map_name}_clear({map_name}* m) {{ if (!m->entries) return; for (int64_t i = 0; i < m->cap; i++) {{ {map_name}_entry_t* e = &m->entries[i]; if (e->state == 1) {{ {release_k}{release_v}}} e->state = 0; }} m->length = 0; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void {map_name}_free({map_name}* m) {{ if (m->entries) {{ for (int64_t i = 0; i < m->cap; i++) {{ {map_name}_entry_t* e = &m->entries[i]; if (e->state == 1) {{ {release_k}{release_v}}} }} free(m->entries); m->entries = NULL; m->length = 0; m->cap = 0;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {map_name} {map_name}_clone({map_name} m) {{ {map_name} out = ({map_name}){{ .entries = NULL, .length = 0, .cap = 0 }}; if (m.length == 0) return out; {map_name}_grow(&out, m.cap); for (int64_t i = 0; i < m.cap; i++) {{ if (m.entries[i].state == 1) {{ {map_name}_set(&out, m.entries[i].key, m.entries[i].value); }} }} return out; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {arr_k} {map_name}_keys({map_name} m) {{ {arr_k} out = ({arr_k}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; for (int64_t i = 0; i < m.cap; i++) {{ if (m.entries[i].state == 1) {{ {arr_k}_push(&out, m.entries[i].key); }} }} return out; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline {arr_v} {map_name}_values({map_name} m) {{ {arr_v} out = ({arr_v}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }}; for (int64_t i = 0; i < m.cap; i++) {{ if (m.entries[i].state == 1) {{ {arr_v}_push(&out, m.entries[i].value); }} }} return out; }}"
        )
        .unwrap();
        Ok(())
    }

    pub(super) fn emit_composite_arc_helpers(
        &mut self,
        tuple_defs: &[(String, Vec<Type>)],
        struct_order: &[String],
        union_order: &[String],
        array_defs: &[(String, Type)],
        map_defs: &[(String, Type, Type)],
        opt_struct_types: &BTreeSet<String>,
    ) -> Result<(), CodegenError> {
        // Error
        writeln!(
            self.out,
            "static inline nami_error_t nami_error_t_retain(nami_error_t e) {{ e.message = nami_str_retain(e.message); return e; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_error_t_release(nami_error_t* e) {{ nami_str_release(e->message); }}"
        )
        .unwrap();
        // Builtin heap optionals
        writeln!(
            self.out,
            "static inline nami_opt_string_t nami_opt_string_t_retain(nami_opt_string_t o) {{ if (o.has_value) o.value = nami_str_retain(o.value); return o; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_opt_string_t_release(nami_opt_string_t* o) {{ if (o->has_value) nami_str_release(o->value); }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_error_t nami_opt_error_t_retain(nami_opt_error_t o) {{ if (o.has_value) o.value = nami_error_t_retain(o.value); return o; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline void nami_opt_error_t_release(nami_opt_error_t* o) {{ if (o->has_value) nami_error_t_release(&o->value); }}"
        )
        .unwrap();

        // Tuples
        for (name, elems) in tuple_defs {
            if !elems.iter().any(|e| self.type_has_heap(e)) {
                continue;
            }
            let mut retain_stmts = Vec::new();
            let mut release_stmts = Vec::new();
            for (i, ety) in elems.iter().enumerate() {
                if self.type_has_heap(ety) {
                    let r_expr = self.retain_expr_for_type(ety, &format!("v.v{i}"))?;
                    retain_stmts.push(format!("v.v{i} = {r_expr};"));
                    if let Some(rel) = self.release_stmt_for_type(ety, &format!("v->v{i}"))? {
                        release_stmts.push(rel);
                    }
                }
            }
            writeln!(
                self.out,
                "static inline {name} {name}_retain({name} v) {{ {} return v; }}",
                retain_stmts.join(" ")
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline void {name}_release({name}* v) {{ {} }}",
                release_stmts.join(" ")
            )
            .unwrap();
        }

        // Structs & ref types
        for s_name in struct_order {
            let fields = self.structs.get(s_name).unwrap().clone();
            if self.ref_types.contains(s_name) {
                let mut release_stmts = Vec::new();
                for (fname, fty) in &fields {
                    if let Some(rel) = self.release_stmt_for_type(fty, &format!("box->{fname}"))? {
                        release_stmts.push(rel);
                    }
                }
                writeln!(
                    self.out,
                    "#if !defined(NAMI_ARC_DEBUG) && !defined(NAMI_NO_POOL)\n#ifndef NAMI_TLS\n#ifdef _MSC_VER\n#define NAMI_TLS __declspec(thread)\n#else\n#define NAMI_TLS _Thread_local\n#endif\n#endif\nstatic NAMI_TLS {s_name} {s_name}_freelist = NULL;\n#endif\nstatic inline {s_name} {s_name}_new({s_name}_box init) {{\n#if !defined(NAMI_ARC_DEBUG) && !defined(NAMI_NO_POOL)\n    {s_name} box = {s_name}_freelist;\n    if (box) {{ memcpy(&{s_name}_freelist, box, sizeof(void*)); }} else {{ box = ({s_name})malloc(sizeof({s_name}_box)); if (!box) nami_oom(); }}\n#else\n    {s_name} box = ({s_name})malloc(sizeof({s_name}_box)); if (!box) nami_oom();\n#endif\n    *box = init; box->strong_rc = 1; box->weak_rc = 1;\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live++;\n#endif\n    return box; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline {s_name} {s_name}_retain({s_name} v) {{ if (v) v->strong_rc++; return v; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static void {s_name}_release({s_name}* v) {{ if (*v && --((*v)->strong_rc) == 0) {{ {s_name} box = *v; *v = NULL; {} if (--(box->weak_rc) == 0) {{\n#if !defined(NAMI_ARC_DEBUG) && !defined(NAMI_NO_POOL)\n    memcpy(box, &{s_name}_freelist, sizeof(void*)); {s_name}_freelist = box;\n#else\n    free(box);\n#endif\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} }} }}",
                    release_stmts.join(" ")
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_from_strong({s_name} p) {{ if (p) p->weak_rc++; return (nami_weak_{s_name}_t){{ .ptr = p }}; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline nami_weak_{s_name}_t nami_weak_{s_name}_t_retain(nami_weak_{s_name}_t w) {{ if (w.ptr) w.ptr->weak_rc++; return w; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_weak_{s_name}_t_release(nami_weak_{s_name}_t* w) {{ if (w->ptr) {{ if (--(w->ptr->weak_rc) == 0) {{\n#if !defined(NAMI_ARC_DEBUG) && !defined(NAMI_NO_POOL)\n    memcpy(w->ptr, &{s_name}_freelist, sizeof(void*)); {s_name}_freelist = w->ptr;\n#else\n    free(w->ptr);\n#endif\n#ifdef NAMI_ARC_DEBUG\n    nami_arc_live--;\n#endif\n    }} w->ptr = NULL; }} }}"
                )
                .unwrap();
                if s_name == "JsonValue" {
                    writeln!(
                        self.out,
                        "static inline nami_opt_{s_name}_t nami_weak_{s_name}_t_load(nami_weak_{s_name}_t w) {{ if (w.ptr && w.ptr->strong_rc > 0) {{ w.ptr->strong_rc++; return (nami_opt_{s_name}_t){{ .has_value = true, .value = w.ptr }}; }} return (nami_opt_{s_name}_t){{ .has_value = false, .value = NULL }}; }}"
                    )
                    .unwrap();
                    writeln!(
                        self.out,
                        "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o) {{ if (o.has_value) o.value = {s_name}_retain(o.value); return o; }}"
                    )
                    .unwrap();
                    writeln!(
                        self.out,
                        "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o) {{ if (o->has_value) {s_name}_release(&o->value); }}"
                    )
                    .unwrap();
                } else {
                    writeln!(
                        self.out,
                        "static inline nami_opt_{s_name}_t nami_weak_{s_name}_t_load(nami_weak_{s_name}_t w) {{ if (w.ptr && w.ptr->strong_rc > 0) {{ w.ptr->strong_rc++; return w.ptr; }} return NULL; }}"
                    )
                    .unwrap();
                    writeln!(
                        self.out,
                        "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o) {{ return {s_name}_retain(o); }}"
                    )
                    .unwrap();
                    writeln!(
                        self.out,
                        "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o) {{ {s_name}_release(o); }}"
                    )
                    .unwrap();
                }
                continue;
            }
            if !fields.iter().any(|(_, fty)| self.type_has_heap(fty)) {
                continue;
            }
            let mut retain_stmts = Vec::new();
            let mut release_stmts = Vec::new();
            for (fname, fty) in &fields {
                if self.type_has_heap(fty) {
                    let r_expr = self.retain_expr_for_type(fty, &format!("v.{fname}"))?;
                    retain_stmts.push(format!("v.{fname} = {r_expr};"));
                    if let Some(rel) = self.release_stmt_for_type(fty, &format!("v->{fname}"))? {
                        release_stmts.push(rel);
                    }
                }
            }
            writeln!(
                self.out,
                "static inline {s_name} {s_name}_retain({s_name} v) {{ {} return v; }}",
                retain_stmts.join(" ")
            )
            .unwrap();
            writeln!(
                self.out,
                "static void {s_name}_release({s_name}* v) {{ {} }}",
                release_stmts.join(" ")
            )
            .unwrap();
            if opt_struct_types.contains(s_name) {
                writeln!(
                    self.out,
                    "static inline nami_opt_{s_name}_t nami_opt_{s_name}_t_retain(nami_opt_{s_name}_t o) {{ if (o.has_value) o.value = {s_name}_retain(o.value); return o; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{s_name}_t_release(nami_opt_{s_name}_t* o) {{ if (o->has_value) {s_name}_release(&o->value); }}"
                )
                .unwrap();
            }
        }

        // Unions
        for u_name in union_order {
            let info = self.unions.get(u_name).unwrap().clone();
            if !info
                .variants
                .iter()
                .any(|v| v.fields.iter().any(|(_, fty)| self.type_has_heap(fty)))
            {
                continue;
            }
            let mut retain_cases = Vec::new();
            let mut release_cases = Vec::new();
            for (idx, v) in info.variants.iter().enumerate() {
                let mut r_body = Vec::new();
                let mut rel_body = Vec::new();
                for (fname, fty) in &v.fields {
                    if self.type_has_heap(fty) {
                        let r_expr =
                            self.retain_expr_for_type(fty, &format!("v.data.v{idx}.{fname}"))?;
                        r_body.push(format!("v.data.v{idx}.{fname} = {r_expr};"));
                        if let Some(rel) =
                            self.release_stmt_for_type(fty, &format!("v->data.v{idx}.{fname}"))?
                        {
                            rel_body.push(rel);
                        }
                    }
                }
                if !r_body.is_empty() {
                    retain_cases.push(format!("case {idx}: {} break;", r_body.join(" ")));
                }
                if !rel_body.is_empty() {
                    release_cases.push(format!("case {idx}: {} break;", rel_body.join(" ")));
                }
            }
            writeln!(
                self.out,
                "static inline {u_name} {u_name}_retain({u_name} v) {{ switch (v.tag) {{ {} default: break; }} return v; }}",
                retain_cases.join(" ")
            )
            .unwrap();
            writeln!(
                self.out,
                "static inline void {u_name}_release({u_name}* v) {{ switch (v->tag) {{ {} default: break; }} }}",
                release_cases.join(" ")
            )
            .unwrap();
        }

        // Optional wrappers for arrays & maps
        for (arr_name, elem_ty) in array_defs {
            let arr_opt_key = format!("arr_{}", c_mangle_part(elem_ty)?);
            if opt_struct_types.contains(&arr_opt_key) {
                writeln!(
                    self.out,
                    "static inline nami_opt_{arr_opt_key}_t nami_opt_{arr_opt_key}_t_retain(nami_opt_{arr_opt_key}_t o) {{ if (o.has_value) o.value = {arr_name}_clone(o.value); return o; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{arr_opt_key}_t_release(nami_opt_{arr_opt_key}_t* o) {{ if (o->has_value) {arr_name}_free(&o->value); }}"
                )
                .unwrap();
            }
        }
        for (map_name, key_ty, val_ty) in map_defs {
            let map_opt_key = format!("map_{}_{}", c_mangle_part(key_ty)?, c_mangle_part(val_ty)?);
            if opt_struct_types.contains(&map_opt_key) {
                writeln!(
                    self.out,
                    "static inline nami_opt_{map_opt_key}_t nami_opt_{map_opt_key}_t_retain(nami_opt_{map_opt_key}_t o) {{ if (o.has_value) o.value = {map_name}_clone(o.value); return o; }}"
                )
                .unwrap();
                writeln!(
                    self.out,
                    "static inline void nami_opt_{map_opt_key}_t_release(nami_opt_{map_opt_key}_t* o) {{ if (o->has_value) {map_name}_free(&o->value); }}"
                )
                .unwrap();
            }
        }

        Ok(())
    }

    pub(super) fn emit_io_extra_runtime(&mut self) {
        writeln!(
            self.out,
            "static inline nami_opt_string_t readLine(void) {{"
        )
        .unwrap();
        writeln!(self.out, "    size_t cap = 128;").unwrap();
        writeln!(self.out, "    size_t len = 0;").unwrap();
        writeln!(self.out, "    char* buf = (char*)malloc(cap);").unwrap();
        writeln!(self.out, "    if (!buf) return (nami_opt_string_t){{ .has_value = false, .value = nami_str_lit(\"\") }};").unwrap();
        writeln!(self.out, "    int c;").unwrap();
        writeln!(self.out, "    while ((c = fgetc(stdin)) != EOF) {{").unwrap();
        writeln!(self.out, "        if (c == '\\n') break;").unwrap();
        writeln!(self.out, "        if (len + 1 >= cap) {{").unwrap();
        writeln!(self.out, "            size_t ncap = cap * 2;").unwrap();
        writeln!(
            self.out,
            "            char* nbuf = (char*)realloc(buf, ncap);"
        )
        .unwrap();
        writeln!(self.out, "            if (!nbuf) {{ free(buf); return (nami_opt_string_t){{ .has_value = false, .value = nami_str_lit(\"\") }}; }}").unwrap();
        writeln!(self.out, "            buf = nbuf; cap = ncap;").unwrap();
        writeln!(self.out, "        }}").unwrap();
        writeln!(self.out, "        buf[len++] = (char)c;").unwrap();
        writeln!(self.out, "    }}").unwrap();
        writeln!(self.out, "    if (ferror(stdin)) {{ free(buf); return (nami_opt_string_t){{ .has_value = false, .value = nami_str_lit(\"\") }}; }}").unwrap();
        writeln!(self.out, "    if (c == EOF && len == 0) {{ free(buf); return (nami_opt_string_t){{ .has_value = false, .value = nami_str_lit(\"\") }}; }}").unwrap();
        writeln!(self.out, "    if (len > 0 && buf[len - 1] == '\\r') len--;").unwrap();
        writeln!(self.out, "    char* out_buf = NULL;").unwrap();
        writeln!(
            self.out,
            "    nami_str_t res = nami_str_alloc(len + 1, &out_buf);"
        )
        .unwrap();
        writeln!(
            self.out,
            "    if (out_buf) {{ if (len > 0) memcpy(out_buf, buf, len); out_buf[len] = '\\0'; }}"
        )
        .unwrap();
        writeln!(self.out, "    free(buf);").unwrap();
        writeln!(
            self.out,
            "    return (nami_opt_string_t){{ .has_value = true, .value = res }};"
        )
        .unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(self.out, "static inline nami_str_t readAllStdin(void) {{").unwrap();
        writeln!(self.out, "    size_t cap = 4096;").unwrap();
        writeln!(self.out, "    size_t len = 0;").unwrap();
        writeln!(self.out, "    char* buf = (char*)malloc(cap);").unwrap();
        writeln!(self.out, "    if (!buf) return nami_str_lit(\"\");").unwrap();
        writeln!(self.out, "    for (;;) {{").unwrap();
        writeln!(self.out, "        if (cap - len < 1024) {{").unwrap();
        writeln!(self.out, "            size_t ncap = cap * 2;").unwrap();
        writeln!(
            self.out,
            "            char* nbuf = (char*)realloc(buf, ncap);"
        )
        .unwrap();
        writeln!(
            self.out,
            "            if (!nbuf) {{ free(buf); return nami_str_lit(\"\"); }}"
        )
        .unwrap();
        writeln!(self.out, "            buf = nbuf; cap = ncap;").unwrap();
        writeln!(self.out, "        }}").unwrap();
        writeln!(
            self.out,
            "        size_t n = fread(buf + len, 1, cap - len - 1, stdin);"
        )
        .unwrap();
        writeln!(self.out, "        len += n;").unwrap();
        writeln!(self.out, "        if (n == 0) break;").unwrap();
        writeln!(self.out, "    }}").unwrap();
        writeln!(
            self.out,
            "    if (ferror(stdin)) {{ free(buf); return nami_str_lit(\"\"); }}"
        )
        .unwrap();
        writeln!(self.out, "    char* out_buf = NULL;").unwrap();
        writeln!(
            self.out,
            "    nami_str_t res = nami_str_alloc(len + 1, &out_buf);"
        )
        .unwrap();
        writeln!(
            self.out,
            "    if (out_buf) {{ if (len > 0) memcpy(out_buf, buf, len); out_buf[len] = '\\0'; }}"
        )
        .unwrap();
        writeln!(self.out, "    free(buf);").unwrap();
        writeln!(self.out, "    return res;").unwrap();
        writeln!(self.out, "}}").unwrap();
    }

    pub(super) fn emit_strings_utf8_runtime(&mut self) {
        let code = r#"
static inline size_t nami_utf8_next(const unsigned char* s, size_t len, size_t pos, int64_t* out_cp) {
    if (pos >= len) { if (out_cp) *out_cp = -1; return 0; }
    unsigned char b0 = s[pos];
    if (b0 < 0x80) {
        if (out_cp) *out_cp = (int64_t)b0;
        return 1;
    }
    if ((b0 & 0xE0) == 0xC0 && pos + 1 < len) {
        unsigned char b1 = s[pos + 1];
        if ((b1 & 0xC0) == 0x80) {
            int64_t cp = ((int64_t)(b0 & 0x1F) << 6) | (int64_t)(b1 & 0x3F);
            if (cp >= 0x80) { if (out_cp) *out_cp = cp; return 2; }
        }
    } else if ((b0 & 0xF0) == 0xE0 && pos + 2 < len) {
        unsigned char b1 = s[pos + 1], b2 = s[pos + 2];
        if ((b1 & 0xC0) == 0x80 && (b2 & 0xC0) == 0x80) {
            int64_t cp = ((int64_t)(b0 & 0x0F) << 12) | ((int64_t)(b1 & 0x3F) << 6) | (int64_t)(b2 & 0x3F);
            if (cp >= 0x800 && !(cp >= 0xD800 && cp <= 0xDFFF)) { if (out_cp) *out_cp = cp; return 3; }
        }
    } else if ((b0 & 0xF8) == 0xF0 && pos + 3 < len) {
        unsigned char b1 = s[pos + 1], b2 = s[pos + 2], b3 = s[pos + 3];
        if ((b1 & 0xC0) == 0x80 && (b2 & 0xC0) == 0x80 && (b3 & 0xC0) == 0x80) {
            int64_t cp = ((int64_t)(b0 & 0x07) << 18) | ((int64_t)(b1 & 0x3F) << 12) | ((int64_t)(b2 & 0x3F) << 6) | (int64_t)(b3 & 0x3F);
            if (cp >= 0x10000 && cp <= 0x10FFFF) { if (out_cp) *out_cp = cp; return 4; }
        }
    }
    if (out_cp) *out_cp = 0xFFFD;
    return 1;
}

static inline int64_t nami_str_charCount(nami_str_t str) {
    const unsigned char* s = (const unsigned char*)str.ptr;
    size_t len = strlen(str.ptr);
    size_t pos = 0;
    int64_t count = 0;
    while (pos < len) {
        size_t step = nami_utf8_next(s, len, pos, NULL);
        if (step == 0) break;
        pos += step;
        count++;
    }
    return count;
}

static inline nami_arr_string_t nami_str_chars(nami_str_t str) {
    nami_arr_string_t out = (nami_arr_string_t){ .data = NULL, .length = 0, .cap = 0, .heap = false };
    const unsigned char* s = (const unsigned char*)str.ptr;
    size_t len = strlen(str.ptr);
    size_t pos = 0;
    while (pos < len) {
        size_t step = nami_utf8_next(s, len, pos, NULL);
        if (step == 0) break;
        char* buf = NULL;
        nami_str_t ch = nami_str_alloc(step + 1, &buf);
        if (buf) { memcpy(buf, s + pos, step); buf[step] = '\0'; }
        nami_arr_string_t_push(&out, ch);
        nami_str_release(ch);
        pos += step;
    }
    return out;
}

static inline nami_opt_int_t nami_str_codePointAt(nami_str_t str, int64_t idx) {
    if (idx < 0) return (nami_opt_int_t){ .has_value = false, .value = 0 };
    const unsigned char* s = (const unsigned char*)str.ptr;
    size_t len = strlen(str.ptr);
    size_t pos = 0;
    int64_t cur = 0;
    while (pos < len) {
        int64_t cp = 0;
        size_t step = nami_utf8_next(s, len, pos, &cp);
        if (step == 0) break;
        if (cur == idx) return (nami_opt_int_t){ .has_value = true, .value = cp };
        pos += step;
        cur++;
    }
    return (nami_opt_int_t){ .has_value = false, .value = 0 };
}

static inline nami_str_t nami_str_slice(nami_str_t str, int64_t start, int64_t end) {
    if (start < 0) start = 0;
    if (end < 0) end = 0;
    if (start >= end) return nami_str_lit("");
    const unsigned char* s = (const unsigned char*)str.ptr;
    size_t len = strlen(str.ptr);
    size_t pos = 0, b_start = len, b_end = len;
    int64_t cur = 0;
    while (pos < len) {
        if (cur == start) b_start = pos;
        if (cur == end) { b_end = pos; break; }
        size_t step = nami_utf8_next(s, len, pos, NULL);
        if (step == 0) break;
        pos += step;
        cur++;
    }
    if (cur <= start) return nami_str_lit("");
    if (b_end > len) b_end = len;
    if (b_start >= b_end) return nami_str_lit("");
    size_t n = b_end - b_start;
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(n + 1, &buf);
    if (buf) { memcpy(buf, s + b_start, n); buf[n] = '\0'; }
    return res;
}

static inline int64_t nami_str_indexOf(nami_str_t str, nami_str_t needle) {
    size_t nlen = strlen(needle.ptr);
    if (nlen == 0) return 0;
    const char* hit = strstr(str.ptr, needle.ptr);
    if (!hit) return -1;
    size_t target = (size_t)(hit - str.ptr);
    const unsigned char* s = (const unsigned char*)str.ptr;
    size_t len = strlen(str.ptr);
    size_t pos = 0;
    int64_t cur = 0;
    while (pos < target && pos < len) {
        size_t step = nami_utf8_next(s, len, pos, NULL);
        if (step == 0) break;
        pos += step;
        cur++;
    }
    return cur;
}

static inline nami_str_t fromCodePoint(int64_t cp) {
    if (cp < 0 || cp > 0x10FFFF || (cp >= 0xD800 && cp <= 0xDFFF)) {
        return nami_str_lit("");
    }
    char tmp[5];
    size_t n = 0;
    if (cp < 0x80) {
        tmp[0] = (char)cp; n = 1;
    } else if (cp < 0x800) {
        tmp[0] = (char)(0xC0 | (cp >> 6));
        tmp[1] = (char)(0x80 | (cp & 0x3F));
        n = 2;
    } else if (cp < 0x10000) {
        tmp[0] = (char)(0xE0 | (cp >> 12));
        tmp[1] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[2] = (char)(0x80 | (cp & 0x3F));
        n = 3;
    } else {
        tmp[0] = (char)(0xF0 | (cp >> 18));
        tmp[1] = (char)(0x80 | ((cp >> 12) & 0x3F));
        tmp[2] = (char)(0x80 | ((cp >> 6) & 0x3F));
        tmp[3] = (char)(0x80 | (cp & 0x3F));
        n = 4;
    }
    tmp[n] = '\0';
    char* buf = NULL;
    nami_str_t res = nami_str_alloc(n + 1, &buf);
    if (buf) memcpy(buf, tmp, n + 1);
    return res;
}
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }

    pub(super) fn emit_math_runtime(&mut self) {
        let code = r#"
static inline double nami_std_abs(double x) { return fabs(x); }
static inline int64_t nami_std_absInt(int64_t x) { return x < 0 ? (int64_t)((uint64_t)0 - (uint64_t)x) : x; }
static inline double nami_std_floor(double x) { return floor(x); }
static inline double nami_std_ceil(double x) { return ceil(x); }
static inline double nami_std_round(double x) { return round(x); }
static inline double nami_std_sqrt(double x) { return sqrt(x); }
static inline double nami_std_pow(double x, double y) { return pow(x, y); }
static inline double nami_std_min(double a, double b) { return fmin(a, b); }
static inline double nami_std_max(double a, double b) { return fmax(a, b); }
static inline int64_t nami_std_minInt(int64_t a, int64_t b) { return a < b ? a : b; }
static inline int64_t nami_std_maxInt(int64_t a, int64_t b) { return a > b ? a : b; }
static inline double nami_std_clamp(double x, double lo, double hi) {
    if (isnan(x) || isnan(lo) || isnan(hi)) return x + lo + hi;
    if (lo > hi) return lo;
    if (x < lo) return lo;
    if (x > hi) return hi;
    return x;
}
static inline double nami_std_sin(double x) { return sin(x); }
static inline double nami_std_cos(double x) { return cos(x); }
static inline double nami_std_tan(double x) { return tan(x); }
static inline double nami_std_log(double x) { return log(x); }
static inline double nami_std_exp(double x) { return exp(x); }
static inline double nami_std_pi(void) { return 3.14159265358979323846; }
static inline double nami_std_e(void) { return 2.71828182845904523536; }
"#;
        self.out.push_str(code);
        self.out.push('\n');
    }
}
