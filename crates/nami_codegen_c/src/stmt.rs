use super::*;

impl CGenerator {
    pub(super) fn emit_hof_var_decl(
        &mut self,
        name: &str,
        value: &Expr,
    ) -> Result<Option<Type>, CodegenError> {
        let ExprKind::Call { callee, args } = &value.kind else {
            return Ok(None);
        };
        let ExprKind::Member { object, property } = &callee.kind else {
            return Ok(None);
        };
        if !matches!(property.as_str(), "map" | "filter" | "find") || args.len() != 1 {
            return Ok(None);
        }
        let ExprKind::Arrow { param, body } = &args[0].kind else {
            return Ok(None);
        };
        let obj_ty = self.infer_expr(object);
        let Type::Array(elem_ty) = obj_ty.clone() else {
            return Ok(None);
        };
        let raw_obj_c = self.emit_expr(object)?;
        let (obj_c, owned_obj_tmp): (String, Option<(String, String)>) =
            if !is_borrowed_expr(object) && !matches!(object.kind, ExprKind::Ident(_)) {
                let src_arr_c = c_type_name(&obj_ty)?;
                let tmp = self.next_tmp("hof_src");
                self.write_indent();
                writeln!(self.out, "{src_arr_c} {tmp} = {raw_obj_c};").unwrap();
                (tmp.clone(), Some((src_arr_c, tmp)))
            } else {
                (raw_obj_c, None)
            };
        let idx_tmp = self.next_tmp("i");

        let res = match property.as_str() {
            "map" => {
                let out_elem_ty =
                    self.infer_expr_with_bindings(body, &[(param.clone(), (*elem_ty).clone())]);
                let out_arr_ty = Type::Array(Box::new(out_elem_ty.clone()));
                let arr_c = c_type_name(&out_arr_ty)?;
                self.extra_array_defs
                    .push((arr_c.clone(), out_elem_ty.clone()));
                let out_elem_c = c_type_name(&out_elem_ty)?;
                let _ = out_elem_c;
                self.write_indent();
                writeln!(
                    self.out,
                    "{arr_c} {name} = ({arr_c}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }};"
                )
                .unwrap();
                self.write_indent();
                writeln!(self.out, "{arr_c}_reserve(&{name}, {obj_c}.length);").unwrap();
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                let decl = format_var_decl(false, &elem_ty, param)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                self.define(param.clone(), (*elem_ty).clone());
                let body_c = self.emit_expr(body)?;
                if out_elem_ty == Type::String
                    && !is_borrowed_expr(body)
                    && !matches!(body.kind, ExprKind::String(_))
                {
                    let tmp = self.next_tmp("mstr");
                    self.write_indent();
                    writeln!(self.out, "const nami_str_t {tmp} = {body_c};").unwrap();
                    self.write_indent();
                    writeln!(self.out, "{name}.data[{idx_tmp}] = {tmp};").unwrap();
                } else {
                    let stored = self.retain_expr_for_type(&out_elem_ty, &body_c)?;
                    self.write_indent();
                    writeln!(self.out, "{name}.data[{idx_tmp}] = {stored};").unwrap();
                }
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.write_indent();
                writeln!(self.out, "{name}.length = {obj_c}.length;").unwrap();
                self.track_owned_var(name.to_string(), out_arr_ty.clone());
                self.define(name.to_string(), out_arr_ty.clone());
                Ok(Some(out_arr_ty))
            }
            "filter" => {
                let out_arr_ty = Type::Array(elem_ty.clone());
                let arr_c = c_type_name(&out_arr_ty)?;
                self.extra_array_defs
                    .push((arr_c.clone(), (*elem_ty).clone()));
                self.write_indent();
                writeln!(
                    self.out,
                    "{arr_c} {name} = ({arr_c}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }};"
                )
                .unwrap();
                self.write_indent();
                writeln!(self.out, "{arr_c}_reserve(&{name}, {obj_c}.length);").unwrap();
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                let decl = format_var_decl(false, &elem_ty, param)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                self.define(param.clone(), (*elem_ty).clone());
                let cond_c = self.emit_expr(body)?;
                let stored_param = self.retain_expr_for_type(&elem_ty, param)?;
                self.write_indent();
                writeln!(
                    self.out,
                    "if ({cond_c}) {{ {name}.data[{name}.length++] = {stored_param}; }}"
                )
                .unwrap();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.track_owned_var(name.to_string(), out_arr_ty.clone());
                self.define(name.to_string(), out_arr_ty.clone());
                Ok(Some(out_arr_ty))
            }
            "find" => {
                let opt_ty = Type::Nullable(elem_ty.clone());
                let opt_c = c_type_name(&opt_ty)?;
                self.write_indent();
                writeln!(
                    self.out,
                    "{opt_c} {name} = ({opt_c}){{ .has_value = false }};"
                )
                .unwrap();
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                let decl = format_var_decl(false, &elem_ty, param)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                self.define(param.clone(), (*elem_ty).clone());
                let cond_c = self.emit_expr(body)?;
                self.write_indent();
                writeln!(
                    self.out,
                    "if ({cond_c}) {{ {name} = ({opt_c}){{ .has_value = true, .value = {param} }}; break; }}"
                )
                .unwrap();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.define(name.to_string(), opt_ty.clone());
                Ok(Some(opt_ty))
            }
            _ => Ok(None),
        };
        if let Some((src_arr_c, tmp)) = owned_obj_tmp {
            self.write_indent();
            writeln!(self.out, "{src_arr_c}_free(&{tmp});").unwrap();
        }
        res
    }

    pub(super) fn format_fn_signature(&self, func: &FunctionDecl) -> Result<String, CodegenError> {
        let ret_ty = func
            .return_type
            .as_ref()
            .map(resolve_type)
            .unwrap_or(Type::Void);
        let c_ret = c_type_name(&ret_ty)?;
        let (c_name, is_mutating_method) = if let Some(ref recv_expr) = func.receiver {
            let recv_key = type_key(&resolve_type(recv_expr));
            let is_mut = !self.ref_types.contains(&recv_key)
                && self
                    .mutating_methods
                    .contains(&(recv_key.clone(), func.name.clone()));
            (format!("{recv_key}_{}", func.name), is_mut)
        } else {
            (c_fn_name(&func.name), false)
        };
        let mut params = Vec::new();
        for (idx, p) in func.params.iter().enumerate() {
            let p_ty = resolve_type(&p.ty);
            let base = c_type_name(&p_ty)?;
            if func.receiver.is_some() && idx == 0 && p.name == "self" {
                if is_mutating_method {
                    params.push(format!("{base}* self"));
                } else {
                    params.push(format!("{base} self"));
                }
            } else {
                params.push(format!("{base} {}", p.name));
            }
        }
        let param_list = if params.is_empty() {
            "void".to_string()
        } else {
            params.join(", ")
        };
        Ok(format!("{c_ret} {c_name}({param_list})"))
    }

    fn is_sleep_zero_await(stmt: &Stmt) -> bool {
        if let Stmt::Expr(e) = stmt
            && let ExprKind::Await { expr: inner } = &e.kind
            && let ExprKind::Call { callee, args } = &inner.kind
            && args.len() == 1
            && matches!(args[0].kind, ExprKind::Int(0))
        {
            return match &callee.kind {
                ExprKind::Ident(name) => name == "sleepAsync",
                ExprKind::Member { property, .. } => property == "sleepAsync",
                _ => false,
            };
        }
        false
    }

    fn try_emit_coro_function(&mut self, func: &FunctionDecl) -> Result<bool, CodegenError> {
        if self.in_main || !func.is_async || func.receiver.is_some() {
            return Ok(false);
        }
        let ret_ty = func
            .return_type
            .as_ref()
            .map(resolve_type)
            .unwrap_or(Type::Void);
        let Type::Promise(inner_ty) = &ret_ty else {
            return Ok(false);
        };
        let inner_scalar_or_void = matches!(
            **inner_ty,
            Type::Int
                | Type::I32
                | Type::U8
                | Type::U32
                | Type::U64
                | Type::Float
                | Type::F32
                | Type::Bool
                | Type::Void
        );
        if !inner_scalar_or_void {
            return Ok(false);
        }
        // Only lower straight-line async functions with at least one `await sleepAsync(0)`
        // whose locals are simple scalars or `string` (ARC-dropped in `nami_coro_*_drop`).
        let mut await_count = 0usize;
        let mut locals: Vec<(String, Type, &Expr)> = Vec::new();
        let mut ret_expr: Option<&Expr> = None;
        self.push_scope();
        for p in &func.params {
            self.define(p.name.clone(), resolve_type(&p.ty));
        }
        for (i, stmt) in func.body.stmts.iter().enumerate() {
            if Self::is_sleep_zero_await(stmt) {
                await_count += 1;
                continue;
            }
            match stmt {
                Stmt::VarDecl {
                    pattern: BindingPattern::Ident(name),
                    ty,
                    value,
                    ..
                } => {
                    let lt = ty
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or_else(|| self.infer_expr(value));
                    if !matches!(
                        lt,
                        Type::Int
                            | Type::I32
                            | Type::U8
                            | Type::U32
                            | Type::U64
                            | Type::Float
                            | Type::F32
                            | Type::Bool
                            | Type::String
                    ) {
                        self.pop_scope();
                        return Ok(false);
                    }
                    self.define(name.clone(), lt.clone());
                    locals.push((name.clone(), lt, value));
                }
                Stmt::Return {
                    value: expr_opt, ..
                } if i + 1 == func.body.stmts.len() => {
                    ret_expr = expr_opt.as_ref();
                }
                _ => {
                    self.pop_scope();
                    return Ok(false);
                }
            }
        }
        self.pop_scope();
        if await_count == 0 {
            return Ok(false);
        }
        if func
            .params
            .iter()
            .any(|p| self.type_has_heap(&resolve_type(&p.ty)))
        {
            return Ok(false);
        }

        let c_fn = c_fn_name(&func.name);
        let frame_ty = format!("nami_coro_{}", func.name);
        let c_ret_promise = c_type_name(&ret_ty)?;
        let has_result = **inner_ty != Type::Void;
        let c_result_ty = if has_result {
            c_type_name(inner_ty)?
        } else {
            "int".to_string()
        };

        // 1. Coroutine frame struct
        writeln!(self.out, "typedef struct {{").unwrap();
        writeln!(self.out, "    int state;").unwrap();
        writeln!(self.out, "    int done;").unwrap();
        for p in &func.params {
            let ct = c_type_name(&resolve_type(&p.ty))?;
            writeln!(self.out, "    {ct} {};", p.name).unwrap();
        }
        for (lname, lty, _) in &locals {
            let ct = c_type_name(lty)?;
            writeln!(self.out, "    {ct} {lname};").unwrap();
        }
        if has_result {
            writeln!(self.out, "    {c_result_ty} result;").unwrap();
        }
        writeln!(self.out, "}} {frame_ty}_t;").unwrap();

        // 2. Deterministic ARC drop helper
        writeln!(self.out, "static void {frame_ty}_drop({frame_ty}_t* _f) {{").unwrap();
        let mut any_drop = false;
        for (lname, lty, _) in &locals {
            if *lty == Type::String {
                writeln!(self.out, "    nami_str_release(_f->{lname});").unwrap();
                writeln!(self.out, "    _f->{lname} = nami_str_lit(\"\");").unwrap();
                any_drop = true;
            }
        }
        if !any_drop {
            writeln!(self.out, "    (void)_f;").unwrap();
        }
        writeln!(self.out, "}}").unwrap();

        // 3. Stackless poll state machine (`switch (_f->state)`)
        writeln!(self.out, "static void {frame_ty}_poll(void* _raw) {{").unwrap();
        writeln!(self.out, "    {frame_ty}_t* _f = ({frame_ty}_t*)_raw;").unwrap();
        self.push_scope();
        let prev_in_coro = self.in_coro_params.clone();
        self.in_coro_params.clear();
        for p in &func.params {
            self.define(p.name.clone(), resolve_type(&p.ty));
            self.in_coro_params.insert(p.name.clone());
        }
        writeln!(self.out, "    switch (_f->state) {{").unwrap();
        let mut cur_state = 0usize;
        writeln!(self.out, "        case {cur_state}:").unwrap();
        for stmt in &func.body.stmts {
            if Self::is_sleep_zero_await(stmt) {
                cur_state += 1;
                writeln!(self.out, "            _f->state = {cur_state};").unwrap();
                writeln!(
                    self.out,
                    "            nami_microtask_push({frame_ty}_poll, _f);"
                )
                .unwrap();
                writeln!(self.out, "            return;").unwrap();
                writeln!(self.out, "        case {cur_state}:").unwrap();
                continue;
            }
            match stmt {
                Stmt::VarDecl {
                    pattern: BindingPattern::Ident(name),
                    ty,
                    value,
                    ..
                } => {
                    let lt = ty
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or_else(|| self.infer_expr(value));
                    let val_c = self.emit_expr(value)?;
                    writeln!(self.out, "            _f->{name} = {val_c};").unwrap();
                    self.define(name.clone(), lt);
                    self.in_coro_params.insert(name.clone());
                }
                Stmt::Return { .. } => {}
                _ => {}
            }
        }
        if let Some(re) = ret_expr {
            let rv = self.emit_expr(re)?;
            writeln!(self.out, "            _f->result = {rv};").unwrap();
        }
        writeln!(self.out, "            _f->done = 1;").unwrap();
        writeln!(self.out, "            {frame_ty}_drop(_f);").unwrap();
        writeln!(self.out, "            return;").unwrap();
        writeln!(self.out, "        default:").unwrap();
        writeln!(self.out, "            _f->done = 1;").unwrap();
        writeln!(self.out, "            return;").unwrap();
        writeln!(self.out, "    }}").unwrap();
        self.in_coro_params = prev_in_coro;
        self.pop_scope();
        writeln!(self.out, "}}").unwrap();

        // 4. Wrapper returning Promise<T> driven via cooperative FIFO microtask queue
        let param_sig: Vec<String> = func
            .params
            .iter()
            .map(|p| Ok(format!("{} {}", c_type_name(&resolve_type(&p.ty))?, p.name)))
            .collect::<Result<_, CodegenError>>()?;
        writeln!(
            self.out,
            "{c_ret_promise} {c_fn}({}) {{",
            if param_sig.is_empty() {
                "void".to_string()
            } else {
                param_sig.join(", ")
            }
        )
        .unwrap();
        writeln!(self.out, "    {frame_ty}_t _f = {{ 0 }};").unwrap();
        for p in &func.params {
            writeln!(self.out, "    _f.{} = {};", p.name, p.name).unwrap();
        }
        writeln!(self.out, "    nami_microtask_push({frame_ty}_poll, &_f);").unwrap();
        writeln!(
            self.out,
            "    while (!_f.done) {{ nami_microtask_drain(); }}"
        )
        .unwrap();
        if has_result {
            writeln!(
                self.out,
                "    return ({c_ret_promise}){{ .resolved = 1, .value = _f.result }};"
            )
            .unwrap();
        } else {
            writeln!(self.out, "    return ({c_ret_promise}){{ .resolved = 1 }};").unwrap();
        }
        writeln!(self.out, "}}").unwrap();
        Ok(true)
    }

    pub(super) fn emit_function(&mut self, func: &FunctionDecl) -> Result<(), CodegenError> {
        self.in_main = func.receiver.is_none() && func.name == "main";
        if self.try_emit_coro_function(func)? {
            return Ok(());
        }
        self.self_is_ptr = func.receiver.as_ref().is_some_and(|r| {
            let recv_key = type_key(&resolve_type(r));
            self.ref_types.contains(&recv_key)
                || self
                    .mutating_methods
                    .contains(&(recv_key, func.name.clone()))
        });
        self.current_return_ty = func
            .return_type
            .as_ref()
            .map(resolve_type)
            .unwrap_or(Type::Void);
        self.narrowed_non_null.clear();

        if self.in_main {
            writeln!(self.out, "int main(int _nami_argc, char** _nami_argv) {{").unwrap();
            writeln!(self.out, "    nami_argc = _nami_argc;").unwrap();
            writeln!(self.out, "    nami_argv = _nami_argv;").unwrap();
        } else {
            let sig = self.format_fn_signature(func)?;
            writeln!(self.out, "{sig} {{").unwrap();
        }

        self.indent += 1;
        self.push_scope();
        for p in &func.params {
            self.define(p.name.clone(), resolve_type(&p.ty));
        }

        let always_returns = self.emit_block_stmts(&func.body)?;
        if !always_returns {
            self.emit_top_scope_releases();
        }

        if self.in_main {
            if self.uses_async {
                self.write_indent();
                writeln!(self.out, "nami_async_shutdown();").unwrap();
            }
            writeln!(self.out, "#ifdef NAMI_ARC_DEBUG").unwrap();
            self.write_indent();
            writeln!(
                self.out,
                "fprintf(stderr, \"ARC_LIVE=%\" PRId64 \"\\n\", nami_arc_live);"
            )
            .unwrap();
            writeln!(self.out, "#endif").unwrap();
            self.write_indent();
            writeln!(self.out, "return 0;").unwrap();
        }

        self.pop_scope();
        self.indent -= 1;
        writeln!(self.out, "}}").unwrap();
        self.in_main = false;
        self.self_is_ptr = false;
        self.narrowed_non_null.clear();
        Ok(())
    }

    pub(super) fn emit_block_stmts(&mut self, block: &Block) -> Result<bool, CodegenError> {
        let mut always_returns = false;
        let mut idx = 0;
        while idx < block.stmts.len() {
            let stmt = &block.stmts[idx];
            // Zero-copy split line scanner fusion (Pattern A):
            // `const lines = src.split("<1char>"); [scalar decls not referencing lines]; for (const line of lines) { ... }`
            if let Stmt::VarDecl {
                mutable: false,
                pattern: BindingPattern::Ident(arr_name),
                value: arr_val,
                ..
            } = stmt
                && let Some((src_name, sep_ch)) = self.match_single_char_split(arr_val)
            {
                let mut look = idx + 1;
                while look < block.stmts.len() {
                    if let Stmt::VarDecl { value, pattern, .. } = &block.stmts[look] {
                        let shadows = matches!(pattern, BindingPattern::Ident(id) if id == arr_name || id == &src_name);
                        if !shadows && !expr_refs_ident(value, arr_name) {
                            look += 1;
                            continue;
                        }
                    }
                    break;
                }
                if look < block.stmts.len()
                    && let Stmt::ForOf {
                        mutable: false,
                        binding,
                        iterable,
                        body: for_body,
                        ..
                    } = &block.stmts[look]
                    && matches!(&iterable.kind, ExprKind::Ident(id) if id == arr_name)
                    && !stmt_list_refs_ident(&block.stmts[look + 1..], arr_name)
                    && binding != &src_name
                    && !block_assigns_ident(for_body, &src_name)
                    && block_uses_sv_safely(for_body, binding)
                {
                    for s in &block.stmts[idx + 1..look] {
                        self.emit_stmt(s)?;
                    }
                    self.emit_split_view_loop(&src_name, sep_ch, binding, for_body)?;
                    idx = look + 1;
                    continue;
                }
            }
            // Zero-copy split line scanner fusion (Pattern B):
            // `for (const line of src.split("<1char>")) { ... }`
            if let Stmt::ForOf {
                mutable: false,
                binding,
                iterable,
                body: for_body,
                ..
            } = stmt
                && let Some((src_name, sep_ch)) = self.match_single_char_split(iterable)
                && binding != &src_name
                && !block_assigns_ident(for_body, &src_name)
                && block_uses_sv_safely(for_body, binding)
            {
                self.emit_split_view_loop(&src_name, sep_ch, binding, for_body)?;
                idx += 1;
                continue;
            }
            // General 3-stage zero-alloc HOF fusion:
            // `const a = src.filter(p => c); const b = a.map(q => e); let acc = init; for (const v of b) { acc = acc + v }`
            if idx + 3 < block.stmts.len()
                && let Stmt::VarDecl {
                    mutable: false,
                    pattern: BindingPattern::Ident(f_name),
                    value: f_val,
                    ..
                } = stmt
                && let Stmt::VarDecl {
                    mutable: false,
                    pattern: BindingPattern::Ident(m_name),
                    value: m_val,
                    ..
                } = &block.stmts[idx + 1]
                && let Stmt::VarDecl {
                    mutable: true,
                    pattern: BindingPattern::Ident(acc_name),
                    value: acc_init,
                    ..
                } = &block.stmts[idx + 2]
                && let Stmt::ForOf {
                    binding: v_name,
                    iterable,
                    body: for_body,
                    ..
                } = &block.stmts[idx + 3]
                && !stmt_list_refs_ident(&block.stmts[idx + 2..], f_name)
                && !stmt_list_refs_ident(&block.stmts[idx + 4..], m_name)
                && matches!(&iterable.kind, ExprKind::Ident(id) if id == m_name)
                && for_body.stmts.len() == 1
                && let Stmt::Assign {
                    target, value: rhs, ..
                } = &for_body.stmts[0]
                && matches!(&target.kind, ExprKind::Ident(id) if id == acc_name)
                && let ExprKind::Binary {
                    left: bl,
                    op: BinaryOp::Add,
                    right: br,
                } = &rhs.kind
                && matches!(&bl.kind, ExprKind::Ident(id) if id == acc_name)
                && matches!(&br.kind, ExprKind::Ident(id) if id == v_name)
                && let ExprKind::Call {
                    callee: fc,
                    args: fa,
                } = &f_val.kind
                && let ExprKind::Member {
                    object: src_obj,
                    property: fp,
                } = &fc.kind
                && fp == "filter"
                && matches!(src_obj.kind, ExprKind::Ident(_))
                && fa.len() == 1
                && let ExprKind::Arrow {
                    param: f_param,
                    body: f_cond,
                } = &fa[0].kind
                && let ExprKind::Call {
                    callee: mc,
                    args: ma,
                } = &m_val.kind
                && let ExprKind::Member {
                    object: m_obj,
                    property: mp,
                } = &mc.kind
                && mp == "map"
                && ma.len() == 1
                && matches!(&m_obj.kind, ExprKind::Ident(id) if id == f_name)
                && let ExprKind::Arrow {
                    param: m_param,
                    body: m_body,
                } = &ma[0].kind
                && let Type::Array(elem_ty) = self.infer_expr(src_obj)
                && !self.type_has_heap(&elem_ty)
            {
                let out_elem_ty =
                    self.infer_expr_with_bindings(m_body, &[(m_param.clone(), (*elem_ty).clone())]);
                let acc_ty = self.infer_expr(acc_init);
                if matches!(acc_ty, Type::Int | Type::Float) && out_elem_ty == acc_ty {
                    let src_c = self.emit_expr(src_obj)?;
                    let init_c = self.emit_expr(acc_init)?;
                    let acc_decl = format_var_decl(true, &acc_ty, acc_name)?;
                    let idx_tmp = self.next_tmp("i");
                    let n_tmp = self.next_tmp("n");
                    let d_tmp = self.next_tmp("d");
                    let elem_c = c_type_name(&elem_ty)?;
                    self.write_indent();
                    writeln!(self.out, "{acc_decl} = {init_c};").unwrap();
                    self.define(acc_name.clone(), acc_ty);
                    self.write_indent();
                    writeln!(self.out, "const int64_t {n_tmp} = {src_c}.length;").unwrap();
                    self.write_indent();
                    writeln!(self.out, "const {elem_c}* {d_tmp} = {src_c}.data;").unwrap();
                    self.write_indent();
                    writeln!(
                        self.out,
                        "for (int64_t {idx_tmp} = 0; {idx_tmp} < {n_tmp}; {idx_tmp}++) {{"
                    )
                    .unwrap();
                    self.indent += 1;
                    self.push_scope();
                    let f_decl = format_var_decl(false, &elem_ty, f_param)?;
                    self.write_indent();
                    writeln!(self.out, "{f_decl} = {d_tmp}[{idx_tmp}];").unwrap();
                    self.define(f_param.clone(), (*elem_ty).clone());
                    let cond_c = self.emit_expr(f_cond)?;
                    self.write_indent();
                    writeln!(self.out, "if ({cond_c}) {{").unwrap();
                    self.indent += 1;
                    self.push_scope();
                    if m_param != f_param {
                        let m_decl = format_var_decl(false, &elem_ty, m_param)?;
                        self.write_indent();
                        writeln!(self.out, "{m_decl} = {f_param};").unwrap();
                    }
                    self.define(m_param.clone(), (*elem_ty).clone());
                    let body_c = self.emit_expr(m_body)?;
                    self.write_indent();
                    writeln!(self.out, "{acc_name} = ({acc_name} + ({body_c}));").unwrap();
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                    idx += 4;
                    continue;
                }
            }
            // General HOF fusion: fuse adjacent `const a = src.filter(p => c); const b = a.map(q => e);`
            // when `a` is never referenced afterwards and element types are stack scalars.
            if idx + 1 < block.stmts.len()
                && let Stmt::VarDecl {
                    mutable: false,
                    pattern: BindingPattern::Ident(f_name),
                    value: f_val,
                    ..
                } = stmt
                && let Stmt::VarDecl {
                    mutable: false,
                    pattern: BindingPattern::Ident(m_name),
                    value: m_val,
                    ..
                } = &block.stmts[idx + 1]
                && !stmt_list_refs_ident(&block.stmts[idx + 2..], f_name)
                && let ExprKind::Call {
                    callee: fc,
                    args: fa,
                } = &f_val.kind
                && let ExprKind::Member {
                    object: src_obj,
                    property: fp,
                } = &fc.kind
                && fp == "filter"
                && matches!(src_obj.kind, ExprKind::Ident(_))
                && fa.len() == 1
                && let ExprKind::Arrow {
                    param: f_param,
                    body: f_cond,
                } = &fa[0].kind
                && let ExprKind::Call {
                    callee: mc,
                    args: ma,
                } = &m_val.kind
                && let ExprKind::Member {
                    object: m_obj,
                    property: mp,
                } = &mc.kind
                && mp == "map"
                && ma.len() == 1
                && matches!(&m_obj.kind, ExprKind::Ident(id) if id == f_name)
                && let ExprKind::Arrow {
                    param: m_param,
                    body: m_body,
                } = &ma[0].kind
                && let Type::Array(elem_ty) = self.infer_expr(src_obj)
                && !self.type_has_heap(&elem_ty)
            {
                let out_elem_ty =
                    self.infer_expr_with_bindings(m_body, &[(m_param.clone(), (*elem_ty).clone())]);
                if !self.type_has_heap(&out_elem_ty) {
                    let src_c = self.emit_expr(src_obj)?;
                    let out_arr_ty = Type::Array(Box::new(out_elem_ty.clone()));
                    let arr_c = c_type_name(&out_arr_ty)?;
                    self.extra_array_defs
                        .push((arr_c.clone(), out_elem_ty.clone()));
                    let idx_tmp = self.next_tmp("i");
                    self.write_indent();
                    writeln!(
                        self.out,
                        "{arr_c} {m_name} = ({arr_c}){{ .data = NULL, .length = 0, .cap = 0, .heap = false }};"
                    )
                    .unwrap();
                    self.write_indent();
                    writeln!(self.out, "{arr_c}_reserve(&{m_name}, {src_c}.length);").unwrap();
                    self.write_indent();
                    writeln!(
                        self.out,
                        "for (int64_t {idx_tmp} = 0; {idx_tmp} < {src_c}.length; {idx_tmp}++) {{"
                    )
                    .unwrap();
                    self.indent += 1;
                    self.push_scope();
                    let f_decl = format_var_decl(false, &elem_ty, f_param)?;
                    self.write_indent();
                    writeln!(self.out, "{f_decl} = {src_c}.data[{idx_tmp}];").unwrap();
                    self.define(f_param.clone(), (*elem_ty).clone());
                    let cond_c = self.emit_expr(f_cond)?;
                    self.write_indent();
                    writeln!(self.out, "if ({cond_c}) {{").unwrap();
                    self.indent += 1;
                    self.push_scope();
                    if m_param != f_param {
                        let m_decl = format_var_decl(false, &elem_ty, m_param)?;
                        self.write_indent();
                        writeln!(self.out, "{m_decl} = {f_param};").unwrap();
                    }
                    self.define(m_param.clone(), (*elem_ty).clone());
                    let body_c = self.emit_expr(m_body)?;
                    self.write_indent();
                    writeln!(self.out, "{m_name}.data[{m_name}.length++] = {body_c};").unwrap();
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                    self.track_owned_var(m_name.clone(), out_arr_ty.clone());
                    self.define(m_name.clone(), out_arr_ty);
                    idx += 2;
                    continue;
                }
            }
            // Conservative last-use move elision: when `const b = a` moves an owned
            // variable from the current top scope and `a` is never referenced again in
            // the remaining statements (and we are not inside a loop), transfer ownership
            // directly without emitting a redundant `retain` + `release` pair.
            if self.loop_arc_markers.is_empty()
                && let Stmt::VarDecl {
                    mutable: false,
                    pattern: BindingPattern::Ident(new_name),
                    ty,
                    value,
                    ..
                } = stmt
                && let ExprKind::Ident(src_name) = &value.kind
                && new_name != src_name
                && self.is_owned_in_top_scope(src_name)
                && !stmt_list_refs_ident(&block.stmts[idx + 1..], src_name)
            {
                let inferred = self.infer_expr(value);
                let final_ty = ty.as_ref().map(resolve_type).unwrap_or(inferred.clone());
                if final_ty == inferred && self.type_has_heap(&final_ty) {
                    let decl = if final_ty != Type::String {
                        format!("{} {new_name}", c_type_name(&final_ty)?)
                    } else {
                        format_var_decl(false, &final_ty, new_name)?
                    };
                    self.write_indent();
                    writeln!(self.out, "{decl} = {src_name};").unwrap();
                    self.untrack_owned_in_top_scope(src_name);
                    self.track_owned_var(new_name.clone(), final_ty.clone());
                    self.define(new_name.clone(), final_ty);
                    idx += 1;
                    continue;
                }
            }
            if self.emit_stmt(stmt)? {
                always_returns = true;
            }
            idx += 1;
        }
        Ok(always_returns)
    }

    pub(super) fn emit_stmt(&mut self, stmt: &Stmt) -> Result<bool, CodegenError> {
        match stmt {
            Stmt::VarDecl {
                mutable,
                pattern,
                ty,
                value,
                ..
            } => {
                match pattern {
                    BindingPattern::Ident(name) => {
                        if self.emit_hof_var_decl(name, value)?.is_some() {
                            return Ok(false);
                        }
                        if let ExprKind::Try { expr: inner } = &value.kind {
                            let inner_ty = self.infer_expr(inner);
                            let inner_c = self.emit_expr(inner)?;
                            let tmp = self.next_tmp("try");
                            let inner_c_ty = c_type_name(&inner_ty)?;
                            self.write_indent();
                            writeln!(self.out, "const {inner_c_ty} {tmp} = {inner_c};").unwrap();

                            let unwrapped_ty = match &inner_ty {
                                Type::Tuple(elems)
                                    if elems.len() == 2
                                        && matches!(&elems[1], Type::Nullable(e) if **e == Type::Error) =>
                                {
                                    let ret_ty = self.current_return_ty.clone();
                                    let ret_c = c_type_name(&ret_ty)?;
                                    let zero_c = match &ret_ty {
                                        Type::Tuple(r) => c_zero_value(&r[0])?,
                                        _ => "0".to_string(),
                                    };
                                    self.write_indent();
                                    writeln!(self.out, "if ({tmp}.v1.has_value) {{").unwrap();
                                    self.indent += 1;
                                    self.emit_all_releases(None);
                                    self.write_indent();
                                    writeln!(
                                        self.out,
                                        "return ({ret_c}){{ .v0 = {zero_c}, .v1 = {tmp}.v1 }};"
                                    )
                                    .unwrap();
                                    self.indent -= 1;
                                    self.write_indent();
                                    writeln!(self.out, "}}").unwrap();

                                    let val_ty = elems[0].clone();
                                    let decl = format_var_decl(*mutable, &val_ty, name)?;
                                    self.write_indent();
                                    writeln!(self.out, "{decl} = {tmp}.v0;").unwrap();
                                    val_ty
                                }
                                Type::Nullable(unwrapped) => {
                                    let is_niche = matches!(
                                        unwrapped.as_ref(),
                                        Type::Named(n)
                                            if self.ref_types.contains(n) && n != "JsonValue"
                                    );
                                    let ret_is_niche = self.is_niche_opt(&self.current_return_ty);
                                    let ret_c = c_type_name(&self.current_return_ty)?;
                                    self.write_indent();
                                    if is_niche {
                                        writeln!(self.out, "if ({tmp} == NULL) {{").unwrap();
                                    } else {
                                        writeln!(self.out, "if (!{tmp}.has_value) {{").unwrap();
                                    }
                                    self.indent += 1;
                                    self.emit_all_releases(None);
                                    self.write_indent();
                                    if ret_is_niche {
                                        writeln!(self.out, "return NULL;").unwrap();
                                    } else {
                                        writeln!(
                                            self.out,
                                            "return ({ret_c}){{ .has_value = false }};"
                                        )
                                        .unwrap();
                                    }
                                    self.indent -= 1;
                                    self.write_indent();
                                    writeln!(self.out, "}}").unwrap();

                                    let val_ty = (**unwrapped).clone();
                                    let decl = format_var_decl(*mutable, &val_ty, name)?;
                                    self.write_indent();
                                    if is_niche {
                                        writeln!(self.out, "{decl} = {tmp};").unwrap();
                                    } else {
                                        writeln!(self.out, "{decl} = {tmp}.value;").unwrap();
                                    }
                                    val_ty
                                }
                                other => {
                                    return Err(CodegenError {
                                        message: format!(
                                            "`?` codegen does not support type `{other}`"
                                        ),
                                    });
                                }
                            };
                            self.track_owned_var(name.clone(), unwrapped_ty.clone());
                            self.define(name.clone(), unwrapped_ty);
                            return Ok(false);
                        }
                        if let ExprKind::Switch { subject, arms } = &value.kind {
                            let inferred = self.infer_expr(value);
                            let final_ty = ty.as_ref().map(resolve_type).unwrap_or(inferred);
                            let base_c = c_type_name(&final_ty)?;
                            self.write_indent();
                            writeln!(self.out, "{base_c} {name};").unwrap();
                            self.emit_switch_stmt(
                                subject,
                                arms,
                                SwitchTarget::AssignVar(name.clone()),
                            )?;
                            self.track_owned_var(name.clone(), final_ty.clone());
                            self.define(name.clone(), final_ty);
                            return Ok(false);
                        }
                        let inferred = self.infer_expr(value);
                        let final_ty = ty.as_ref().map(resolve_type).unwrap_or(inferred.clone());
                        let decl = if (self.type_has_heap(&final_ty) && final_ty != Type::String)
                            || matches!(final_ty, Type::Promise(_))
                        {
                            format!("{} {name}", c_type_name(&final_ty)?)
                        } else {
                            format_var_decl(*mutable, &final_ty, name)?
                        };
                        let (raw_val_c, hoisted_temps) =
                            if let ExprKind::Template(parts) = &value.kind {
                                self.emit_template_with_temps(parts)?
                            } else {
                                let prev = self.allow_temp_hoist;
                                self.allow_temp_hoist = true;
                                let r = self.emit_expr_as(value, Some(&final_ty))?;
                                self.allow_temp_hoist = prev;
                                (r, Vec::new())
                            };
                        let val_c = if self.needs_retain_after_emit_as(value, &inferred, &final_ty)
                        {
                            self.retain_expr_for_type(&final_ty, &raw_val_c)?
                        } else {
                            raw_val_c
                        };
                        self.write_indent();
                        writeln!(self.out, "{decl} = {val_c};").unwrap();
                        self.flush_temp_releases();
                        for t in hoisted_temps.into_iter().rev() {
                            self.write_indent();
                            writeln!(self.out, "nami_str_release({t});").unwrap();
                        }
                        self.track_owned_var(name.clone(), final_ty.clone());
                        self.define(name.clone(), final_ty);
                    }
                    BindingPattern::Tuple(names) => {
                        let val_ty = self.infer_expr(value);
                        let Type::Tuple(ref elems) = val_ty else {
                            return Err(CodegenError {
                                message: format!(
                                    "cannot destructure non-tuple type `{val_ty}` in C codegen"
                                ),
                            });
                        };
                        let tuple_c_ty = c_type_name(&val_ty)?;
                        let tmp = self.next_tmp("tuple");
                        let val_c = self.emit_expr_as(value, Some(&val_ty))?;
                        self.write_indent();
                        writeln!(self.out, "const {tuple_c_ty} {tmp} = {val_c};").unwrap();

                        for (idx, name) in names.iter().enumerate() {
                            let elem_ty = elems[idx].clone();
                            let decl = if self.type_has_heap(&elem_ty) && elem_ty != Type::String {
                                format!("{} {name}", c_type_name(&elem_ty)?)
                            } else {
                                format_var_decl(*mutable, &elem_ty, name)?
                            };
                            self.write_indent();
                            writeln!(self.out, "{decl} = {tmp}.v{idx};").unwrap();
                            self.track_owned_var(name.clone(), elem_ty.clone());
                            self.define(name.clone(), elem_ty);
                        }
                    }
                }
                Ok(false)
            }
            Stmt::Assign { target, value, .. } => {
                if let ExprKind::Index { object, index } = &target.kind {
                    let obj_c = self.emit_expr(object)?;
                    let idx_c = self.emit_expr(index)?;
                    let compound_op = if let ExprKind::Binary { left, op, right } = &value.kind
                        && matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul)
                        && let ExprKind::Index {
                            object: lo,
                            index: li,
                        } = &left.kind
                        && expr_same_simple(object, lo)
                        && expr_same_simple(index, li)
                    {
                        Some((*op, right.as_ref()))
                    } else {
                        None
                    };
                    if let Some((op, rhs)) = compound_op {
                        let rhs_c = self.emit_expr(rhs)?;
                        let tmp_idx = self.next_tmp("idx");
                        let op_str = match op {
                            BinaryOp::Add => "+=",
                            BinaryOp::Sub => "-=",
                            BinaryOp::Mul => "*=",
                            _ => unreachable!(),
                        };
                        self.write_indent();
                        writeln!(self.out, "const int64_t {tmp_idx} = {idx_c};").unwrap();
                        self.write_indent();
                        writeln!(
                            self.out,
                            "if ((uint64_t){tmp_idx} >= (uint64_t){obj_c}.length) nami_oob();"
                        )
                        .unwrap();
                        self.write_indent();
                        writeln!(self.out, "{obj_c}.data[{tmp_idx}] {op_str} ({rhs_c});").unwrap();
                        return Ok(false);
                    }
                    let val_c = self.emit_expr(value)?;
                    let tmp_idx = self.next_tmp("idx");
                    self.write_indent();
                    writeln!(self.out, "const int64_t {tmp_idx} = {idx_c};").unwrap();
                    self.write_indent();
                    writeln!(
                        self.out,
                        "if ((uint64_t){tmp_idx} >= (uint64_t){obj_c}.length) nami_oob();"
                    )
                    .unwrap();
                    self.write_indent();
                    writeln!(self.out, "{obj_c}.data[{tmp_idx}] = {val_c};").unwrap();
                    return Ok(false);
                }
                let target_ty = self.infer_expr(target);
                let value_ty = self.infer_expr(value);
                let lhs = self.emit_expr(target)?;
                let prev_hoist = self.allow_temp_hoist;
                self.allow_temp_hoist = true;
                let raw_rhs = self.emit_expr_as(value, Some(&target_ty))?;
                self.allow_temp_hoist = prev_hoist;
                let needs_release = self.type_has_heap(&target_ty)
                    && (matches!(&target.kind, ExprKind::Member { .. })
                        || matches!(&target.kind, ExprKind::Ident(var_name) if self.is_owned_var(var_name)));
                if needs_release {
                    let rhs = if self.needs_retain_after_emit_as(value, &value_ty, &target_ty) {
                        self.retain_expr_for_type(&target_ty, &raw_rhs)?
                    } else {
                        raw_rhs
                    };
                    let tmp = self.next_tmp("assign");
                    let target_c = c_type_name(&target_ty)?;
                    self.write_indent();
                    writeln!(self.out, "const {target_c} {tmp} = {rhs};").unwrap();
                    if let Some(rel) = self.release_stmt_for_type(&target_ty, &lhs)? {
                        self.write_indent();
                        writeln!(self.out, "{rel}").unwrap();
                    }
                    self.write_indent();
                    writeln!(self.out, "{lhs} = {tmp};").unwrap();
                    self.flush_temp_releases();
                    return Ok(false);
                }
                self.write_indent();
                writeln!(self.out, "{lhs} = {raw_rhs};").unwrap();
                self.flush_temp_releases();
                Ok(false)
            }
            Stmt::Return { value, .. } => {
                if !self.in_main
                    && let Some(expr) = value
                    && let ExprKind::Switch { subject, arms } = &expr.kind
                {
                    self.emit_switch_stmt(subject, arms, SwitchTarget::Return)?;
                    return Ok(true);
                }
                if self.in_main {
                    self.emit_all_releases(None);
                    if self.uses_async {
                        self.write_indent();
                        writeln!(self.out, "nami_async_shutdown();").unwrap();
                    }
                    writeln!(self.out, "#ifdef NAMI_ARC_DEBUG").unwrap();
                    self.write_indent();
                    writeln!(
                        self.out,
                        "fprintf(stderr, \"ARC_LIVE=%\" PRId64 \"\\n\", nami_arc_live);"
                    )
                    .unwrap();
                    writeln!(self.out, "#endif").unwrap();
                    self.write_indent();
                    writeln!(self.out, "return 0;").unwrap();
                } else if let Type::Promise(inner) = self.current_return_ty.clone() {
                    let pname = c_type_name(&Type::Promise(inner.clone()))?;
                    if let Some(expr) = value {
                        let prev_hoist = self.allow_temp_hoist;
                        self.allow_temp_hoist = true;
                        let val_c = self.emit_expr_as(expr, Some(&inner))?;
                        self.allow_temp_hoist = prev_hoist;
                        let init = if self.type_has_heap(&inner) && is_borrowed_expr(expr) {
                            self.retain_expr_for_type(&inner, &val_c)?
                        } else {
                            val_c
                        };
                        let tmp = self.next_tmp("pret");
                        let inner_c = c_type_name(&inner)?;
                        self.write_indent();
                        writeln!(self.out, "const {inner_c} {tmp} = {init};").unwrap();
                        self.flush_temp_releases();
                        self.emit_all_releases(None);
                        self.write_indent();
                        writeln!(
                            self.out,
                            "return ({pname}){{ .job = NULL, .resolved = 1, .value = {tmp} }};"
                        )
                        .unwrap();
                    } else {
                        self.emit_all_releases(None);
                        self.write_indent();
                        writeln!(
                            self.out,
                            "return ({pname}){{ .job = NULL, .resolved = 1 }};"
                        )
                        .unwrap();
                    }
                } else if let Some(expr) = value {
                    let expected = self.current_return_ty.clone();
                    let is_tuple_ret = self.type_has_heap(&expected)
                        && matches!(&expr.kind, ExprKind::Tuple(elems)
                            if matches!(&expected, Type::Tuple(elem_tys) if elems.len() == elem_tys.len()));
                    let prev_hoist = self.allow_temp_hoist;
                    self.allow_temp_hoist = !is_tuple_ret;
                    let val_c = self.emit_expr_as(expr, Some(&expected))?;
                    self.allow_temp_hoist = prev_hoist;
                    if self.type_has_heap(&expected) {
                        if let ExprKind::Ident(var_name) = &expr.kind {
                            let actual = self.infer_expr(expr);
                            if self.is_owned_var(var_name) && actual == expected {
                                // Move ownership out to caller without extra retain/release!
                                self.flush_temp_releases();
                                self.emit_all_releases(Some(var_name));
                                self.write_indent();
                                writeln!(self.out, "return {val_c};").unwrap();
                            } else {
                                let retained = if actual == expected {
                                    self.retain_expr_for_type(&expected, &val_c)?
                                } else {
                                    // `emit_expr_as` already wrapped & retained (e.g. T -> T? or ref -> weak).
                                    val_c
                                };
                                let ret_tmp = self.next_tmp("ret");
                                let ret_c = c_type_name(&expected)?;
                                self.write_indent();
                                writeln!(self.out, "const {ret_c} {ret_tmp} = {retained};")
                                    .unwrap();
                                self.flush_temp_releases();
                                self.emit_all_releases(None);
                                self.write_indent();
                                writeln!(self.out, "return {ret_tmp};").unwrap();
                            }
                        } else {
                            let tmp = self.next_tmp("ret");
                            let ret_c = c_type_name(&expected)?;
                            let init = if let ExprKind::Tuple(elems) = &expr.kind
                                && let Type::Tuple(elem_tys) = &expected
                                && elems.len() == elem_tys.len()
                            {
                                // Tuple literal: every borrowed heap element (local, field, index)
                                // must be retained before scope releases run, otherwise the caller
                                // receives dangling pointers (use-after-free / double-free).
                                let prev_hoist = self.allow_temp_hoist;
                                self.allow_temp_hoist = true;
                                let mut parts = Vec::with_capacity(elems.len());
                                for (i, (e, t)) in elems.iter().zip(elem_tys.iter()).enumerate() {
                                    let mut c = self.emit_expr_as(e, Some(t))?;
                                    if self.type_has_heap(t) && is_borrowed_expr(e) {
                                        c = self.retain_expr_for_type(t, &c)?;
                                    }
                                    parts.push(format!(".v{i} = {c}"));
                                }
                                self.allow_temp_hoist = prev_hoist;
                                format!("({ret_c}){{ {} }}", parts.join(", "))
                            } else if is_borrowed_expr(expr) {
                                self.retain_expr_for_type(&expected, &val_c)?
                            } else {
                                val_c
                            };
                            self.write_indent();
                            writeln!(self.out, "const {ret_c} {tmp} = {init};").unwrap();
                            self.flush_temp_releases();
                            self.emit_all_releases(None);
                            self.write_indent();
                            writeln!(self.out, "return {tmp};").unwrap();
                        }
                    } else if (self.owned_scopes.iter().any(|s| !s.is_empty())
                        || !self.pending_temp_releases.is_empty())
                        && !matches!(expected, Type::Void)
                    {
                        let tmp = self.next_tmp("ret");
                        let ret_c = c_type_name(&expected)?;
                        self.write_indent();
                        writeln!(self.out, "const {ret_c} {tmp} = {val_c};").unwrap();
                        self.flush_temp_releases();
                        self.emit_all_releases(None);
                        self.write_indent();
                        writeln!(self.out, "return {tmp};").unwrap();
                    } else {
                        self.flush_temp_releases();
                        self.emit_all_releases(None);
                        self.write_indent();
                        writeln!(self.out, "return {val_c};").unwrap();
                    }
                } else {
                    self.emit_all_releases(None);
                    self.write_indent();
                    writeln!(self.out, "return;").unwrap();
                }
                Ok(true)
            }
            Stmt::If {
                condition,
                then_block,
                else_branch,
                ..
            } => {
                let null_check = extract_null_check(condition);
                let cond_c = self.emit_expr(condition)?;
                self.write_indent();
                writeln!(self.out, "if ({cond_c}) {{").unwrap();

                let saved_narrow = self.narrowed_non_null.clone();
                if let Some((ref var, is_eq_null)) = null_check
                    && !is_eq_null
                {
                    self.narrowed_non_null.insert(var.clone());
                }
                self.indent += 1;
                self.push_scope();
                let then_returns = self.emit_block_stmts(then_block)?;
                if !then_returns {
                    self.emit_top_scope_releases();
                }
                self.pop_scope();
                self.indent -= 1;

                self.narrowed_non_null = saved_narrow.clone();
                self.write_indent();
                let else_returns = match else_branch {
                    None => {
                        writeln!(self.out, "}}").unwrap();
                        false
                    }
                    Some(ElseBranch::Block(else_block)) => {
                        if let Some((ref var, is_eq_null)) = null_check
                            && is_eq_null
                        {
                            self.narrowed_non_null.insert(var.clone());
                        }
                        writeln!(self.out, "}} else {{").unwrap();
                        self.indent += 1;
                        self.push_scope();
                        let r = self.emit_block_stmts(else_block)?;
                        if !r {
                            self.emit_top_scope_releases();
                        }
                        self.pop_scope();
                        self.indent -= 1;
                        self.write_indent();
                        writeln!(self.out, "}}").unwrap();
                        r
                    }
                    Some(ElseBranch::If(else_if)) => {
                        if let Some((ref var, is_eq_null)) = null_check
                            && is_eq_null
                        {
                            self.narrowed_non_null.insert(var.clone());
                        }
                        write!(self.out, "}} else ").unwrap();
                        let saved_indent = self.indent;
                        self.indent = 0;
                        let r = self.emit_stmt(else_if)?;
                        self.indent = saved_indent;
                        r
                    }
                };

                self.narrowed_non_null = saved_narrow;
                let then_exits = then_returns || block_always_exits(then_block);
                let else_exits = else_returns
                    || match else_branch {
                        Some(ElseBranch::Block(b)) => block_always_exits(b),
                        Some(ElseBranch::If(s)) => stmt_always_exits(s),
                        None => false,
                    };
                if let Some((var, is_eq_null)) = null_check
                    && ((then_exits && !else_exits && is_eq_null)
                        || (!then_exits && else_exits && !is_eq_null))
                {
                    self.narrowed_non_null.insert(var);
                }

                Ok(then_returns && else_returns)
            }
            Stmt::While {
                condition, body, ..
            } => {
                let cond_c = self.emit_expr(condition)?;
                self.write_indent();
                writeln!(self.out, "while ({cond_c}) {{").unwrap();
                self.indent += 1;
                self.push_scope();
                self.loop_arc_markers.push(self.owned_scopes.len() - 1);
                self.loop_continue_labels.push(None);
                let body_returns = self.emit_block_stmts(body)?;
                if !body_returns {
                    self.emit_top_scope_releases();
                }
                self.loop_continue_labels.pop();
                self.loop_arc_markers.pop();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(false)
            }
            Stmt::ForOf {
                mutable,
                binding,
                iterable,
                body,
                ..
            } => {
                let iter_ty = self.infer_expr(iterable);
                let elem_ty = match iter_ty {
                    Type::Array(inner) => *inner,
                    other => {
                        return Err(CodegenError {
                            message: format!("for..of codegen requires array type, got `{other}`"),
                        });
                    }
                };
                let iter_c = self.emit_expr(iterable)?;
                let idx_tmp = self.next_tmp("i");
                self.write_indent();
                writeln!(
                    self.out,
                    "for (int64_t {idx_tmp} = 0; {idx_tmp} < {iter_c}.length; {idx_tmp}++) {{"
                )
                .unwrap();
                self.indent += 1;
                self.push_scope();
                self.loop_arc_markers.push(self.owned_scopes.len() - 1);
                self.loop_continue_labels.push(None);
                let decl = format_var_decl(*mutable, &elem_ty, binding)?;
                self.write_indent();
                writeln!(self.out, "{decl} = {iter_c}.data[{idx_tmp}];").unwrap();
                self.define(binding.clone(), elem_ty);
                let body_returns = self.emit_block_stmts(body)?;
                if !body_returns {
                    self.emit_top_scope_releases();
                }
                self.loop_continue_labels.pop();
                self.loop_arc_markers.pop();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(false)
            }
            Stmt::ForClassic {
                init,
                condition,
                update,
                body,
                ..
            } => {
                if self.try_emit_axpy_for_loop(init, condition, update, body)? {
                    return Ok(false);
                }
                let cont_label = self.next_tmp("cont");
                self.write_indent();
                writeln!(self.out, "{{").unwrap();
                self.indent += 1;
                self.push_scope();
                if let Some(init_stmt) = init {
                    self.emit_stmt(init_stmt)?;
                }
                let cond_c = if let Some(c) = condition {
                    self.emit_expr(c)?
                } else {
                    "true".to_string()
                };
                self.write_indent();
                writeln!(self.out, "while ({cond_c}) {{").unwrap();
                self.indent += 1;
                self.push_scope();
                self.loop_arc_markers.push(self.owned_scopes.len() - 1);
                self.loop_continue_labels.push(Some(cont_label.clone()));
                let body_returns = self.emit_block_stmts(body)?;
                if !body_returns {
                    self.emit_top_scope_releases();
                }
                self.loop_continue_labels.pop();
                self.loop_arc_markers.pop();
                self.pop_scope();
                self.write_indent();
                writeln!(self.out, "{cont_label}: ;").unwrap();
                if let Some(upd_stmt) = update {
                    self.emit_stmt(upd_stmt)?;
                }
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                self.emit_top_scope_releases();
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(false)
            }
            Stmt::Break { .. } => {
                self.emit_loop_releases();
                self.write_indent();
                writeln!(self.out, "break;").unwrap();
                Ok(false)
            }
            Stmt::Continue { .. } => {
                self.emit_loop_releases();
                self.write_indent();
                if let Some(Some(label)) = self.loop_continue_labels.last() {
                    writeln!(self.out, "goto {label};").unwrap();
                } else {
                    writeln!(self.out, "continue;").unwrap();
                }
                Ok(false)
            }
            Stmt::Arena { body, .. } => {
                self.write_indent();
                writeln!(self.out, "{{").unwrap();
                self.indent += 1;
                let terminated = self.emit_block_stmts(body)?;
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(terminated)
            }
            Stmt::Expr(expr) => {
                if let ExprKind::Call { callee, args } = &expr.kind
                    && let ExprKind::Ident(fn_name) = &callee.kind
                {
                    if fn_name == "assert" {
                        let cond_c = self.emit_expr(&args[0])?;
                        let msg_c = if args.len() == 2 {
                            format!("({}).ptr", self.emit_expr(&args[1])?)
                        } else {
                            "\"assertion failed\"".to_string()
                        };
                        self.write_indent();
                        writeln!(self.out, "if (!({cond_c})) {{").unwrap();
                        self.indent += 1;
                        self.write_indent();
                        writeln!(
                            self.out,
                            "fprintf(stderr, \"  assert failed: %s\\n\", {msg_c});"
                        )
                        .unwrap();
                        if self.in_test_fn {
                            self.write_indent();
                            writeln!(self.out, "nami_test_failed = true;").unwrap();
                            self.emit_all_releases(None);
                            self.write_indent();
                            writeln!(self.out, "return;").unwrap();
                        } else {
                            self.write_indent();
                            writeln!(self.out, "exit(1);").unwrap();
                        }
                        self.indent -= 1;
                        self.write_indent();
                        writeln!(self.out, "}}").unwrap();
                        return Ok(false);
                    }
                    if fn_name == "assertEq" {
                        let lt = self.infer_expr(&args[0]);
                        let lhs_c = self.emit_expr(&args[0])?;
                        let rhs_c = self.emit_expr(&args[1])?;
                        let tmp_l = self.next_tmp("aeq_l");
                        let tmp_r = self.next_tmp("aeq_r");
                        let ty_c = c_type_name(&lt)?;
                        self.write_indent();
                        writeln!(self.out, "const {ty_c} {tmp_l} = {lhs_c};").unwrap();
                        self.write_indent();
                        writeln!(self.out, "const {ty_c} {tmp_r} = {rhs_c};").unwrap();
                        let (neq_expr, fmt_fail) = match lt {
                            Type::String => (
                                format!("strcmp({tmp_l}.ptr, {tmp_r}.ptr) != 0"),
                                format!(
                                    "fprintf(stderr, \"  assertEq failed: got \\\"%s\\\", expected \\\"%s\\\"\\n\", {tmp_l}.ptr, {tmp_r}.ptr);"
                                ),
                            ),
                            Type::Int => (
                                format!("{tmp_l} != {tmp_r}"),
                                format!(
                                    "fprintf(stderr, \"  assertEq failed: got %\" PRId64 \", expected %\" PRId64 \"\\n\", {tmp_l}, {tmp_r});"
                                ),
                            ),
                            Type::Float => (
                                format!("{tmp_l} != {tmp_r}"),
                                format!(
                                    "fprintf(stderr, \"  assertEq failed: got %g, expected %g\\n\", {tmp_l}, {tmp_r});"
                                ),
                            ),
                            Type::Bool => (
                                format!("{tmp_l} != {tmp_r}"),
                                format!(
                                    "fprintf(stderr, \"  assertEq failed: got %s, expected %s\\n\", ({tmp_l}) ? \"true\" : \"false\", ({tmp_r}) ? \"true\" : \"false\");"
                                ),
                            ),
                            _ => (
                                "false".to_string(),
                                "fprintf(stderr, \"  assertEq failed\\n\");".to_string(),
                            ),
                        };
                        self.write_indent();
                        writeln!(self.out, "if ({neq_expr}) {{").unwrap();
                        self.indent += 1;
                        self.write_indent();
                        writeln!(self.out, "{fmt_fail}").unwrap();
                        if self.in_test_fn {
                            self.write_indent();
                            writeln!(self.out, "nami_test_failed = true;").unwrap();
                            self.emit_all_releases(None);
                            self.write_indent();
                            writeln!(self.out, "return;").unwrap();
                        } else {
                            self.write_indent();
                            writeln!(self.out, "exit(1);").unwrap();
                        }
                        self.indent -= 1;
                        self.write_indent();
                        writeln!(self.out, "}}").unwrap();
                        return Ok(false);
                    }
                }
                if let ExprKind::Call { callee, args } = &expr.kind
                    && let ExprKind::Member { object, property } = &callee.kind
                    && property == "forEach"
                    && args.len() == 1
                    && let ExprKind::Arrow { param, body } = &args[0].kind
                    && let Type::Array(elem_ty) = self.infer_expr(object)
                {
                    let obj_c = self.emit_expr(object)?;
                    let idx_tmp = self.next_tmp("i");
                    self.write_indent();
                    writeln!(
                        self.out,
                        "for (int64_t {idx_tmp} = 0; {idx_tmp} < {obj_c}.length; {idx_tmp}++) {{"
                    )
                    .unwrap();
                    self.indent += 1;
                    self.push_scope();
                    let decl = format_var_decl(false, &elem_ty, param)?;
                    self.write_indent();
                    writeln!(self.out, "{decl} = {obj_c}.data[{idx_tmp}];").unwrap();
                    self.define(param.clone(), (*elem_ty).clone());
                    if let ExprKind::Call {
                        callee: bc,
                        args: ba,
                    } = &body.kind
                        && let ExprKind::Ident(bn) = &bc.kind
                        && bn == "println"
                        && ba.len() == 1
                    {
                        self.emit_println(&ba[0])?;
                    } else {
                        let bc = self.emit_expr(body)?;
                        self.write_indent();
                        writeln!(self.out, "{bc};").unwrap();
                    }
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                    return Ok(false);
                }
                if let ExprKind::Switch { subject, arms } = &expr.kind {
                    self.emit_switch_stmt(subject, arms, SwitchTarget::Discard)?;
                    return Ok(false);
                }
                if let ExprKind::Call { callee, args } = &expr.kind
                    && let Some((name, stream, nl)) = (match &callee.kind {
                        ExprKind::Ident(name)
                            if matches!(
                                name.as_str(),
                                "println" | "print" | "eprintln" | "eprint"
                            ) && (name == "println"
                                || self.imported_std.get(name).map(String::as_str)
                                    == Some("std/io")) =>
                        {
                            Some(name.as_str())
                        }
                        ExprKind::Member { object, property }
                            if matches!(
                                property.as_str(),
                                "println" | "print" | "eprintln" | "eprint"
                            ) =>
                        {
                            if let ExprKind::Ident(ns) = &object.kind
                                && self.std_namespaces.get(ns).map(String::as_str) == Some("std/io")
                            {
                                Some(property.as_str())
                            } else {
                                None
                            }
                        }
                        _ => None,
                    })
                    .map(|n| match n {
                        "println" => (n, "stdout", true),
                        "print" => (n, "stdout", false),
                        "eprintln" => (n, "stderr", true),
                        _ => (n, "stderr", false),
                    })
                {
                    if args.len() != 1 {
                        return Err(CodegenError {
                            message: format!("{name} expects 1 argument, got {}", args.len()),
                        });
                    }
                    self.emit_print_stream(&args[0], stream, nl)?;
                    return Ok(false);
                }
                let expr_ty = self.infer_expr(expr);
                let prev_hoist = self.allow_temp_hoist;
                self.allow_temp_hoist = true;
                let expr_c = self.emit_expr(expr)?;
                self.allow_temp_hoist = prev_hoist;
                if self.type_has_heap(&expr_ty)
                    && matches!(expr.kind, ExprKind::Call { .. })
                    && !is_borrowed_expr(expr)
                {
                    let tmp = self.next_tmp("disc");
                    let c_ty = c_type_name(&expr_ty)?;
                    self.write_indent();
                    writeln!(self.out, "{c_ty} {tmp} = {expr_c};").unwrap();
                    if let Some(rel) = self.release_stmt_for_type(&expr_ty, &tmp)? {
                        self.write_indent();
                        writeln!(self.out, "{rel}").unwrap();
                    }
                } else {
                    self.write_indent();
                    writeln!(self.out, "{expr_c};").unwrap();
                }
                self.flush_temp_releases();
                Ok(false)
            }
        }
    }

    pub(super) fn emit_switch_stmt(
        &mut self,
        subject: &Expr,
        arms: &[SwitchArm],
        target: SwitchTarget,
    ) -> Result<(), CodegenError> {
        let subj_ty = self.infer_expr(subject);

        let emit_arm_body =
            |this: &mut Self, body: &Expr, use_break: bool| -> Result<(), CodegenError> {
                match &target {
                    SwitchTarget::Return => {
                        let ret_ty = this.infer_expr(body);
                        let val_c = this.emit_expr(body)?;
                        if ret_ty == Type::String {
                            let tmp = this.next_tmp("swret");
                            let init = if is_borrowed_expr(body) {
                                format!("nami_str_retain({val_c})")
                            } else {
                                val_c
                            };
                            this.write_indent();
                            writeln!(this.out, "const nami_str_t {tmp} = {init};").unwrap();
                            this.emit_all_releases(None);
                            this.write_indent();
                            writeln!(this.out, "return {tmp};").unwrap();
                        } else {
                            this.emit_all_releases(None);
                            this.write_indent();
                            writeln!(this.out, "return {val_c};").unwrap();
                        }
                    }
                    SwitchTarget::AssignVar(var_name) => {
                        let arm_ty = this.infer_expr(body);
                        let raw_c = this.emit_expr(body)?;
                        let val_c = if arm_ty == Type::String && is_borrowed_expr(body) {
                            format!("nami_str_retain({raw_c})")
                        } else {
                            raw_c
                        };
                        this.write_indent();
                        writeln!(this.out, "{var_name} = {val_c};").unwrap();
                        if use_break {
                            this.write_indent();
                            writeln!(this.out, "break;").unwrap();
                        }
                    }
                    SwitchTarget::Discard => {
                        if let ExprKind::Call { callee, args } = &body.kind
                            && let ExprKind::Ident(fn_name) = &callee.kind
                            && fn_name == "println"
                            && args.len() == 1
                        {
                            this.emit_println(&args[0])?;
                        } else {
                            let val_c = this.emit_expr(body)?;
                            this.write_indent();
                            writeln!(this.out, "{val_c};").unwrap();
                        }
                        if use_break {
                            this.write_indent();
                            writeln!(this.out, "break;").unwrap();
                        }
                    }
                }
                Ok(())
            };

        // Primitive `switch` (`int`, `i32`, `u8`, `bool`, `string`).
        if matches!(
            subj_ty,
            Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64 | Type::Bool | Type::String
        ) {
            let subj_c = self.emit_expr(subject)?;
            let tmp_subj = self.next_tmp("sw");
            let needs_release = subj_ty == Type::String;
            self.write_indent();
            writeln!(self.out, "{{").unwrap();
            self.indent += 1;
            self.push_scope();

            let decl = format_var_decl(true, &subj_ty, &tmp_subj)?;
            if needs_release {
                let init = if is_borrowed_expr(subject) {
                    format!("nami_str_retain({subj_c})")
                } else {
                    subj_c
                };
                self.write_indent();
                writeln!(self.out, "{decl} = {init};").unwrap();
                self.track_owned_var(tmp_subj.clone(), Type::String);
            } else {
                self.write_indent();
                writeln!(self.out, "{decl} = {subj_c};").unwrap();
            }

            if arms.len() == 1 && matches!(arms[0].pattern, SwitchPattern::Default) {
                emit_arm_body(self, &arms[0].body, false)?;
            } else if matches!(
                subj_ty,
                Type::Int | Type::I32 | Type::U8 | Type::U32 | Type::U64 | Type::Bool
            ) && arms.iter().all(|a| {
                matches!(
                    a.pattern,
                    SwitchPattern::Int(_) | SwitchPattern::Bool(_) | SwitchPattern::Default
                )
            }) {
                self.write_indent();
                writeln!(self.out, "switch ((int64_t){tmp_subj}) {{").unwrap();
                self.indent += 1;
                for arm in arms {
                    match &arm.pattern {
                        SwitchPattern::Int(v) => {
                            let lit = if *v == i64::MIN {
                                "INT64_MIN".to_string()
                            } else {
                                format!("INT64_C({v})")
                            };
                            self.write_indent();
                            writeln!(self.out, "case {lit}: {{").unwrap();
                        }
                        SwitchPattern::Bool(b) => {
                            let lit = if *b { "1" } else { "0" };
                            self.write_indent();
                            writeln!(self.out, "case {lit}: {{").unwrap();
                        }
                        SwitchPattern::Default => {
                            self.write_indent();
                            writeln!(self.out, "default: {{").unwrap();
                        }
                        _ => unreachable!(),
                    }
                    self.indent += 1;
                    self.push_scope();
                    let use_break = !matches!(target, SwitchTarget::Return);
                    emit_arm_body(self, &arm.body, use_break)?;
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                }
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
            } else {
                for (i, arm) in arms.iter().enumerate() {
                    let kw = if i == 0 { "if" } else { "else if" };
                    match &arm.pattern {
                        SwitchPattern::Int(v) => {
                            let lit = if *v == i64::MIN {
                                "INT64_MIN".to_string()
                            } else {
                                format!("INT64_C({v})")
                            };
                            self.write_indent();
                            writeln!(self.out, "{kw} ((int64_t){tmp_subj} == {lit}) {{").unwrap();
                        }
                        SwitchPattern::Bool(b) => {
                            let lit = if *b { "true" } else { "false" };
                            self.write_indent();
                            writeln!(self.out, "{kw} ({tmp_subj} == {lit}) {{").unwrap();
                        }
                        SwitchPattern::String(s) => {
                            let esc = escape_c_string(s);
                            self.write_indent();
                            writeln!(
                                self.out,
                                "{kw} ({tmp_subj}.ptr != NULL && strcmp({tmp_subj}.ptr, {esc}) == 0) {{"
                            )
                            .unwrap();
                        }
                        SwitchPattern::Default => {
                            self.write_indent();
                            writeln!(self.out, "else {{").unwrap();
                        }
                        SwitchPattern::Variant { .. } => {
                            return Err(CodegenError {
                                message: format!(
                                    "unexpected variant pattern in switch on `{subj_ty}`"
                                ),
                            });
                        }
                    }
                    self.indent += 1;
                    self.push_scope();
                    emit_arm_body(self, &arm.body, false)?;
                    self.pop_scope();
                    self.indent -= 1;
                    self.write_indent();
                    writeln!(self.out, "}}").unwrap();
                }
            }

            // Release retained string subject on normal exit path.
            self.emit_top_scope_releases();
            self.pop_scope();
            self.indent -= 1;
            self.write_indent();
            writeln!(self.out, "}}").unwrap();
            return Ok(());
        }

        let Type::Named(union_name) = subj_ty else {
            return Err(CodegenError {
                message: format!(
                    "switch subject must be a union or primitive type, got `{subj_ty}`"
                ),
            });
        };
        let union_info = self
            .unions
            .get(&union_name)
            .cloned()
            .ok_or_else(|| CodegenError {
                message: format!("unknown union type `{union_name}`"),
            })?;
        let subj_c = self.emit_expr(subject)?;
        let tmp_subj = self.next_tmp("sw");
        self.write_indent();
        writeln!(self.out, "const {union_name} {tmp_subj} = {subj_c};").unwrap();
        self.write_indent();
        writeln!(self.out, "switch ({tmp_subj}.tag) {{").unwrap();
        self.indent += 1;

        for arm in arms {
            match &arm.pattern {
                SwitchPattern::Variant {
                    tag_value,
                    bindings,
                    ..
                } => {
                    let (idx, variant) = union_info
                        .variants
                        .iter()
                        .enumerate()
                        .find(|(_, v)| &v.tag_value == tag_value)
                        .ok_or_else(|| CodegenError {
                            message: format!("unknown variant in switch on `{union_name}`"),
                        })?;

                    self.write_indent();
                    writeln!(self.out, "case {idx}: {{").unwrap();
                    self.indent += 1;
                    self.push_scope();
                    for b_name in bindings {
                        if let Some((_, fty)) = variant.fields.iter().find(|(n, _)| n == b_name) {
                            let decl = format_var_decl(false, fty, b_name)?;
                            self.write_indent();
                            writeln!(self.out, "{decl} = {tmp_subj}.data.v{idx}.{b_name};")
                                .unwrap();
                            self.define(b_name.clone(), fty.clone());
                        }
                    }
                    emit_arm_body(self, &arm.body, true)?;
                    self.pop_scope();
                }
                SwitchPattern::Default => {
                    self.write_indent();
                    writeln!(self.out, "default: {{").unwrap();
                    self.indent += 1;
                    self.push_scope();
                    emit_arm_body(self, &arm.body, true)?;
                    self.pop_scope();
                }
                _ => {
                    return Err(CodegenError {
                        message: format!(
                            "expected variant or default pattern in switch on `{union_name}`"
                        ),
                    });
                }
            }
            self.indent -= 1;
            self.write_indent();
            writeln!(self.out, "}}").unwrap();
        }

        self.indent -= 1;
        self.write_indent();
        writeln!(self.out, "}}").unwrap();
        Ok(())
    }
}
fn stmt_list_refs_ident(stmts: &[Stmt], name: &str) -> bool {
    stmts.iter().any(|s| stmt_refs_ident(s, name))
}

fn block_refs_ident(block: &Block, name: &str) -> bool {
    stmt_list_refs_ident(&block.stmts, name)
}

fn stmt_refs_ident(stmt: &Stmt, name: &str) -> bool {
    match stmt {
        Stmt::VarDecl { value, .. } => expr_refs_ident(value, name),
        Stmt::Assign { target, value, .. } => {
            expr_refs_ident(target, name) || expr_refs_ident(value, name)
        }
        Stmt::Return { value, .. } => value.as_ref().is_some_and(|e| expr_refs_ident(e, name)),
        Stmt::Expr(expr) => expr_refs_ident(expr, name),
        Stmt::If {
            condition,
            then_block,
            else_branch,
            ..
        } => {
            expr_refs_ident(condition, name)
                || block_refs_ident(then_block, name)
                || match else_branch {
                    Some(ElseBranch::Block(b)) => block_refs_ident(b, name),
                    Some(ElseBranch::If(s)) => stmt_refs_ident(s, name),
                    None => false,
                }
        }
        Stmt::While {
            condition, body, ..
        } => expr_refs_ident(condition, name) || block_refs_ident(body, name),
        Stmt::ForOf { iterable, body, .. } => {
            expr_refs_ident(iterable, name) || block_refs_ident(body, name)
        }
        Stmt::ForClassic {
            init,
            condition,
            update,
            body,
            ..
        } => {
            init.as_deref().is_some_and(|s| stmt_refs_ident(s, name))
                || condition.as_ref().is_some_and(|e| expr_refs_ident(e, name))
                || update.as_deref().is_some_and(|s| stmt_refs_ident(s, name))
                || block_refs_ident(body, name)
        }
        Stmt::Break { .. } | Stmt::Continue { .. } => false,
        Stmt::Arena { body, .. } => block_refs_ident(body, name),
    }
}

fn expr_refs_ident(expr: &Expr, name: &str) -> bool {
    match &expr.kind {
        ExprKind::Ident(n) => n == name,
        ExprKind::JsonDecode { arg, .. } => expr_refs_ident(arg, name),
        ExprKind::Call { callee, args } => {
            expr_refs_ident(callee, name) || args.iter().any(|a| expr_refs_ident(a, name))
        }
        ExprKind::Template(parts) => parts.iter().any(|p| match p {
            TemplatePart::Expr { expr: e, .. } => expr_refs_ident(e, name),
            TemplatePart::Literal(_) => false,
        }),
        ExprKind::Unary { expr: inner, .. }
        | ExprKind::Try { expr: inner }
        | ExprKind::Await { expr: inner } => expr_refs_ident(inner, name),
        ExprKind::Binary { left, right, .. } => {
            expr_refs_ident(left, name) || expr_refs_ident(right, name)
        }
        ExprKind::Member { object, .. } | ExprKind::OptionalMember { object, .. } => {
            expr_refs_ident(object, name)
        }
        ExprKind::Index { object, index } => {
            expr_refs_ident(object, name) || expr_refs_ident(index, name)
        }
        ExprKind::Tuple(elems) => elems.iter().any(|e| expr_refs_ident(e, name)),
        ExprKind::ObjectLit(entries) => entries.iter().any(|(_, v)| expr_refs_ident(v, name)),
        ExprKind::Switch { subject, arms } => {
            expr_refs_ident(subject, name) || arms.iter().any(|a| expr_refs_ident(&a.body, name))
        }
        ExprKind::Arrow { body, .. } => expr_refs_ident(body, name),
        ExprKind::Closure { body, .. } => block_refs_ident(body, name),
        ExprKind::Int(_)
        | ExprKind::UInt(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::String(_)
        | ExprKind::Null => false,
    }
}

impl CGenerator {
    fn match_single_char_split(&self, expr: &Expr) -> Option<(String, u8)> {
        if let ExprKind::Call { callee, args } = &expr.kind
            && let ExprKind::Member { object, property } = &callee.kind
            && property == "split"
            && args.len() == 1
            && let ExprKind::Ident(src_name) = &object.kind
            && self.lookup(src_name) == Some(Type::String)
            && let ExprKind::String(sep) = &args[0].kind
            && sep.len() == 1
            && sep.as_bytes()[0] != 0
        {
            Some((src_name.clone(), sep.as_bytes()[0]))
        } else {
            None
        }
    }

    fn emit_split_view_loop(
        &mut self,
        src_name: &str,
        sep_ch: u8,
        binding: &str,
        body: &Block,
    ) -> Result<(), CodegenError> {
        let p_tmp = self.next_tmp("svp");
        let end_tmp = self.next_tmp("svend");
        let nl_tmp = self.next_tmp("svnl");
        let lend_tmp = self.next_tmp("svle");
        let len_tmp = self.next_tmp("svlen");
        let sep_lit = match sep_ch {
            b'\n' => "'\\n'".to_string(),
            b'\r' => "'\\r'".to_string(),
            b'\t' => "'\\t'".to_string(),
            b'\\' => "'\\\\'".to_string(),
            b'\'' => "'\\''".to_string(),
            c if c.is_ascii_graphic() || c == b' ' => format!("'{}'", c as char),
            c => format!("(char){c}"),
        };
        self.write_indent();
        writeln!(self.out, "{{").unwrap();
        self.indent += 1;
        self.write_indent();
        writeln!(
            self.out,
            "const char* {p_tmp} = {src_name}.ptr ? {src_name}.ptr : \"\";"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "const char* {end_tmp} = {p_tmp} + strlen({p_tmp});"
        )
        .unwrap();
        self.write_indent();
        writeln!(self.out, "while (1) {{").unwrap();
        self.indent += 1;
        self.write_indent();
        writeln!(
            self.out,
            "const char* {nl_tmp} = (const char*)memchr({p_tmp}, {sep_lit}, (size_t)({end_tmp} - {p_tmp}));"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "const char* {lend_tmp} = {nl_tmp} ? {nl_tmp} : {end_tmp};"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "const int64_t {len_tmp} = (int64_t)({lend_tmp} - {p_tmp});"
        )
        .unwrap();
        self.push_scope();
        self.loop_arc_markers.push(self.owned_scopes.len() - 1);
        self.loop_continue_labels.push(None);
        self.define(binding.to_string(), Type::String);
        let prev_sv = self
            .sv_views
            .insert(binding.to_string(), (p_tmp.clone(), len_tmp));
        let body_returns = self.emit_block_stmts(body)?;
        if let Some(prev) = prev_sv {
            self.sv_views.insert(binding.to_string(), prev);
        } else {
            self.sv_views.remove(binding);
        }
        if !body_returns {
            self.emit_top_scope_releases();
        }
        self.loop_continue_labels.pop();
        self.loop_arc_markers.pop();
        self.pop_scope();
        self.write_indent();
        writeln!(self.out, "if (!{nl_tmp}) break;").unwrap();
        self.write_indent();
        writeln!(self.out, "{p_tmp} = {nl_tmp} + 1;").unwrap();
        self.indent -= 1;
        self.write_indent();
        writeln!(self.out, "}}").unwrap();
        self.indent -= 1;
        self.write_indent();
        writeln!(self.out, "}}").unwrap();
        Ok(())
    }

    fn try_emit_axpy_for_loop(
        &mut self,
        init: &Option<Box<Stmt>>,
        condition: &Option<Expr>,
        update: &Option<Box<Stmt>>,
        body: &Block,
    ) -> Result<bool, CodegenError> {
        let Some(Stmt::VarDecl {
            mutable: true,
            pattern: BindingPattern::Ident(j_name),
            value: init_val,
            ..
        }) = init.as_deref()
        else {
            return Ok(false);
        };
        if !matches!(&init_val.kind, ExprKind::Int(0)) {
            return Ok(false);
        }
        let Some(Expr {
            kind:
                ExprKind::Binary {
                    left: cl,
                    op: BinaryOp::Lt,
                    right: cr,
                },
            ..
        }) = condition
        else {
            return Ok(false);
        };
        if !matches!(&cl.kind, ExprKind::Ident(id) if id == j_name) {
            return Ok(false);
        }
        let ExprKind::Ident(bound_name) = &cr.kind else {
            return Ok(false);
        };
        let Some(Stmt::Assign {
            target: ut,
            value: uv,
            ..
        }) = update.as_deref()
        else {
            return Ok(false);
        };
        if !matches!(&ut.kind, ExprKind::Ident(id) if id == j_name) {
            return Ok(false);
        }
        let ExprKind::Binary {
            left: ul,
            op: BinaryOp::Add,
            right: ur,
        } = &uv.kind
        else {
            return Ok(false);
        };
        if !matches!(&ul.kind, ExprKind::Ident(id) if id == j_name)
            || !matches!(&ur.kind, ExprKind::Int(1))
        {
            return Ok(false);
        }
        if body.stmts.len() != 1 {
            return Ok(false);
        }
        let Stmt::Assign { target, value, .. } = &body.stmts[0] else {
            return Ok(false);
        };
        let ExprKind::Index {
            object: c_obj,
            index: c_idx,
        } = &target.kind
        else {
            return Ok(false);
        };
        let ExprKind::Ident(c_name) = &c_obj.kind else {
            return Ok(false);
        };
        let Some(Type::Array(c_elem)) = self.lookup(c_name) else {
            return Ok(false);
        };
        if !matches!(*c_elem, Type::Float | Type::F32 | Type::Int | Type::I32) {
            return Ok(false);
        }
        let Some(c_base) = match_base_plus_idx(c_idx, j_name) else {
            return Ok(false);
        };
        let ExprKind::Binary {
            left: add_l,
            op: BinaryOp::Add,
            right: add_r,
        } = &value.kind
        else {
            return Ok(false);
        };
        let ExprKind::Index {
            object: lo,
            index: li,
        } = &add_l.kind
        else {
            return Ok(false);
        };
        if !expr_same_simple(c_obj, lo) || !expr_same_simple(c_idx, li) {
            return Ok(false);
        }
        let ExprKind::Binary {
            left: ml,
            op: BinaryOp::Mul,
            right: mr,
        } = &add_r.kind
        else {
            return Ok(false);
        };
        let (scalar_name, b_name, b_base) = if let ExprKind::Ident(s) = &ml.kind
            && let ExprKind::Index {
                object: bo,
                index: bi,
            } = &mr.kind
            && let ExprKind::Ident(bn) = &bo.kind
            && let Some(bb) = match_base_plus_idx(bi, j_name)
        {
            (s.clone(), bn.clone(), bb)
        } else if let ExprKind::Ident(s) = &mr.kind
            && let ExprKind::Index {
                object: bo,
                index: bi,
            } = &ml.kind
            && let ExprKind::Ident(bn) = &bo.kind
            && let Some(bb) = match_base_plus_idx(bi, j_name)
        {
            (s.clone(), bn.clone(), bb)
        } else {
            return Ok(false);
        };
        if self.lookup(&b_name) != Some(Type::Array(c_elem.clone()))
            || self.lookup(&scalar_name) != Some((*c_elem).clone())
        {
            return Ok(false);
        }
        let elem_c = c_type_name(&c_elem)?;
        let c_ptr = self.next_tmp("cd");
        let b_ptr = self.next_tmp("bd");
        let n_tmp = self.next_tmp("n");
        let j_tmp = self.next_tmp("j");
        self.write_indent();
        writeln!(self.out, "{{").unwrap();
        self.indent += 1;
        self.write_indent();
        writeln!(self.out, "const int64_t {n_tmp} = {bound_name};").unwrap();
        self.write_indent();
        writeln!(self.out, "if ({n_tmp} > 0) {{").unwrap();
        self.indent += 1;
        self.write_indent();
        writeln!(
            self.out,
            "if ((uint64_t){c_base} >= (uint64_t){c_name}.length || (uint64_t)({c_base} + {n_tmp} - 1) >= (uint64_t){c_name}.length) nami_oob();"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "if ((uint64_t){b_base} >= (uint64_t){b_name}.length || (uint64_t)({b_base} + {n_tmp} - 1) >= (uint64_t){b_name}.length) nami_oob();"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "{elem_c}* const {c_ptr} = {c_name}.data + {c_base};"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "const {elem_c}* const {b_ptr} = {b_name}.data + {b_base};"
        )
        .unwrap();
        self.write_indent();
        writeln!(
            self.out,
            "for (int64_t {j_tmp} = 0; {j_tmp} < {n_tmp}; {j_tmp}++) {{"
        )
        .unwrap();
        self.indent += 1;
        self.write_indent();
        writeln!(
            self.out,
            "{c_ptr}[{j_tmp}] += {scalar_name} * {b_ptr}[{j_tmp}];"
        )
        .unwrap();
        self.indent -= 1;
        self.write_indent();
        writeln!(self.out, "}}").unwrap();
        self.indent -= 1;
        self.write_indent();
        writeln!(self.out, "}}").unwrap();
        self.indent -= 1;
        self.write_indent();
        writeln!(self.out, "}}").unwrap();
        Ok(true)
    }
}

fn match_base_plus_idx(expr: &Expr, idx_name: &str) -> Option<String> {
    if let ExprKind::Binary {
        left,
        op: BinaryOp::Add,
        right,
    } = &expr.kind
    {
        if let ExprKind::Ident(b) = &left.kind
            && matches!(&right.kind, ExprKind::Ident(id) if id == idx_name)
        {
            return Some(b.clone());
        }
        if let ExprKind::Ident(b) = &right.kind
            && matches!(&left.kind, ExprKind::Ident(id) if id == idx_name)
        {
            return Some(b.clone());
        }
    }
    None
}

fn expr_same_simple(a: &Expr, b: &Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Ident(x), ExprKind::Ident(y)) => x == y,
        (ExprKind::Int(x), ExprKind::Int(y)) => x == y,
        (
            ExprKind::Binary {
                left: l1,
                op: o1,
                right: r1,
            },
            ExprKind::Binary {
                left: l2,
                op: o2,
                right: r2,
            },
        ) => o1 == o2 && expr_same_simple(l1, l2) && expr_same_simple(r1, r2),
        _ => false,
    }
}

fn block_assigns_ident(block: &Block, name: &str) -> bool {
    block.stmts.iter().any(|s| stmt_assigns_ident(s, name))
}

fn stmt_assigns_ident(stmt: &Stmt, name: &str) -> bool {
    match stmt {
        Stmt::Assign { target, .. } => matches!(&target.kind, ExprKind::Ident(id) if id == name),
        Stmt::If {
            then_block,
            else_branch,
            ..
        } => {
            block_assigns_ident(then_block, name)
                || match else_branch {
                    Some(ElseBranch::Block(b)) => block_assigns_ident(b, name),
                    Some(ElseBranch::If(s)) => stmt_assigns_ident(s, name),
                    None => false,
                }
        }
        Stmt::While { body, .. } | Stmt::ForOf { body, .. } => block_assigns_ident(body, name),
        Stmt::ForClassic { update, body, .. } => {
            update
                .as_deref()
                .is_some_and(|u| stmt_assigns_ident(u, name))
                || block_assigns_ident(body, name)
        }
        _ => false,
    }
}

fn block_uses_sv_safely(block: &Block, name: &str) -> bool {
    block.stmts.iter().all(|s| stmt_uses_sv_safely(s, name))
}

fn stmt_uses_sv_safely(stmt: &Stmt, name: &str) -> bool {
    match stmt {
        Stmt::VarDecl { value, .. } => expr_uses_sv_safely(value, name),
        Stmt::Assign { target, value, .. } => {
            expr_uses_sv_safely(target, name) && expr_uses_sv_safely(value, name)
        }
        Stmt::Return { value, .. } => value.as_ref().is_none_or(|v| expr_uses_sv_safely(v, name)),
        Stmt::Expr(e) => expr_uses_sv_safely(e, name),
        Stmt::If {
            condition,
            then_block,
            else_branch,
            ..
        } => {
            expr_uses_sv_safely(condition, name)
                && block_uses_sv_safely(then_block, name)
                && match else_branch {
                    Some(ElseBranch::Block(b)) => block_uses_sv_safely(b, name),
                    Some(ElseBranch::If(s)) => stmt_uses_sv_safely(s, name),
                    None => true,
                }
        }
        Stmt::While {
            condition, body, ..
        } => expr_uses_sv_safely(condition, name) && block_uses_sv_safely(body, name),
        Stmt::ForOf { iterable, body, .. } => {
            expr_uses_sv_safely(iterable, name) && block_uses_sv_safely(body, name)
        }
        Stmt::ForClassic {
            init,
            condition,
            update,
            body,
            ..
        } => {
            init.as_deref().is_none_or(|s| stmt_uses_sv_safely(s, name))
                && condition
                    .as_ref()
                    .is_none_or(|e| expr_uses_sv_safely(e, name))
                && update
                    .as_deref()
                    .is_none_or(|s| stmt_uses_sv_safely(s, name))
                && block_uses_sv_safely(body, name)
        }
        Stmt::Break { .. } => true,
        // Conservatively bail out on continue inside split-view loop (would skip pointer advance).
        Stmt::Continue { .. } => false,
        Stmt::Arena { body, .. } => block_uses_sv_safely(body, name),
    }
}

fn expr_uses_sv_safely(expr: &Expr, name: &str) -> bool {
    match &expr.kind {
        ExprKind::Ident(id) => id != name,
        ExprKind::Member { object, property } => {
            if matches!(&object.kind, ExprKind::Ident(id) if id == name) {
                return property == "length";
            }
            expr_uses_sv_safely(object, name)
        }
        ExprKind::Call { callee, args } => {
            if let ExprKind::Member { object, property } = &callee.kind
                && matches!(&object.kind, ExprKind::Ident(id) if id == name)
            {
                return matches!(property.as_str(), "includes" | "startsWith" | "endsWith")
                    && args.len() == 1
                    && args.iter().all(|a| expr_uses_sv_safely(a, name));
            }
            expr_uses_sv_safely(callee, name) && args.iter().all(|a| expr_uses_sv_safely(a, name))
        }
        ExprKind::Unary { expr: inner, .. }
        | ExprKind::Try { expr: inner }
        | ExprKind::Await { expr: inner } => expr_uses_sv_safely(inner, name),
        ExprKind::Binary { left, right, .. } => {
            expr_uses_sv_safely(left, name) && expr_uses_sv_safely(right, name)
        }
        ExprKind::OptionalMember { object, .. } => expr_uses_sv_safely(object, name),
        ExprKind::Index { object, index } => {
            expr_uses_sv_safely(object, name) && expr_uses_sv_safely(index, name)
        }
        ExprKind::Tuple(elems) => elems.iter().all(|e| expr_uses_sv_safely(e, name)),
        ExprKind::ObjectLit(entries) => entries.iter().all(|(_, v)| expr_uses_sv_safely(v, name)),
        ExprKind::Template(parts) => parts.iter().all(|p| match p {
            TemplatePart::Expr { expr: e, .. } => expr_uses_sv_safely(e, name),
            TemplatePart::Literal(_) => true,
        }),
        ExprKind::Switch { subject, arms } => {
            expr_uses_sv_safely(subject, name)
                && arms.iter().all(|a| expr_uses_sv_safely(&a.body, name))
        }
        ExprKind::Arrow { body, .. } => expr_uses_sv_safely(body, name),
        ExprKind::Closure { body, .. } => block_uses_sv_safely(body, name),
        ExprKind::JsonDecode { arg, .. } => expr_uses_sv_safely(arg, name),
        ExprKind::Int(_)
        | ExprKind::UInt(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::String(_)
        | ExprKind::Null => true,
    }
}
