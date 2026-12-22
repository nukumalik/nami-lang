use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write};

use nami_parser::ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, Item, Program, Stmt,
    TemplatePart, TypeExpr, TypeKind, UnaryOp,
};
use nami_types::{Type, infer_mutating_methods, type_key};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenError {
    pub message: String,
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Codegen error: {}", self.message)
    }
}

impl std::error::Error for CodegenError {}

pub fn emit_c(program: &Program) -> Result<String, CodegenError> {
    let mut cg = CGenerator::new();
    cg.generate(program)?;
    Ok(cg.out)
}

struct CGenerator {
    out: String,
    indent: usize,
    structs: HashMap<String, Vec<(String, Type)>>,
    fn_returns: HashMap<String, Type>,
    method_returns: HashMap<(String, String), Type>,
    mutating_methods: HashSet<(String, String)>,
    scopes: Vec<HashMap<String, Type>>,
    narrowed_non_null: HashSet<String>,
    in_main: bool,
    self_is_ptr: bool,
    current_return_ty: Type,
    tmp_counter: usize,
}

impl CGenerator {
    fn new() -> Self {
        Self {
            out: String::new(),
            indent: 0,
            structs: HashMap::new(),
            fn_returns: HashMap::new(),
            method_returns: HashMap::new(),
            mutating_methods: HashSet::new(),
            scopes: Vec::new(),
            narrowed_non_null: HashSet::new(),
            in_main: false,
            self_is_ptr: false,
            current_return_ty: Type::Void,
            tmp_counter: 0,
        }
    }

    fn next_tmp(&mut self, prefix: &str) -> String {
        let id = self.tmp_counter;
        self.tmp_counter += 1;
        format!("_{prefix}_{id}")
    }

    fn generate(&mut self, program: &Program) -> Result<(), CodegenError> {
        self.mutating_methods = infer_mutating_methods(program);

        // Register builtins + user function return types
        self.fn_returns
            .insert("toInt".to_string(), Type::Nullable(Box::new(Type::Int)));
        self.fn_returns.insert("Error".to_string(), Type::Error);
        self.fn_returns.insert("println".to_string(), Type::Void);

        let mut tuple_types: BTreeSet<String> = BTreeSet::new();
        let mut tuple_defs: Vec<(String, Vec<Type>)> = Vec::new();
        let mut struct_order: Vec<String> = Vec::new();

        for item in &program.items {
            match item {
                Item::TypeDecl(td) => {
                    let mut fields = Vec::with_capacity(td.fields.len());
                    for f in &td.fields {
                        let base = resolve_type(&f.ty);
                        let final_ty = if f.optional && !matches!(base, Type::Nullable(_)) {
                            Type::Nullable(Box::new(base))
                        } else {
                            base
                        };
                        fields.push((f.name.clone(), final_ty));
                    }
                    struct_order.push(td.name.clone());
                    self.structs.insert(td.name.clone(), fields);
                }
                Item::Function(func) => {
                    let ret = func
                        .return_type
                        .as_ref()
                        .map(resolve_type)
                        .unwrap_or(Type::Void);
                    if let Type::Tuple(ref elems) = ret {
                        let name = c_type_name(&ret)?;
                        if tuple_types.insert(name.clone()) {
                            tuple_defs.push((name, elems.clone()));
                        }
                    }
                    for p in &func.params {
                        let p_ty = resolve_type(&p.ty);
                        if let Type::Tuple(ref elems) = p_ty {
                            let name = c_type_name(&p_ty)?;
                            if tuple_types.insert(name.clone()) {
                                tuple_defs.push((name, elems.clone()));
                            }
                        }
                    }
                    if let Some(ref recv_expr) = func.receiver {
                        let recv_key = type_key(&resolve_type(recv_expr));
                        self.method_returns.insert((recv_key, func.name.clone()), ret);
                    } else {
                        self.fn_returns.insert(func.name.clone(), ret);
                    }
                }
            }
        }

        writeln!(self.out, "#include <errno.h>").unwrap();
        writeln!(self.out, "#include <inttypes.h>").unwrap();
        writeln!(self.out, "#include <math.h>").unwrap();
        writeln!(self.out, "#include <stdarg.h>").unwrap();
        writeln!(self.out, "#include <stdbool.h>").unwrap();
        writeln!(self.out, "#include <stdint.h>").unwrap();
        writeln!(self.out, "#include <stdio.h>").unwrap();
        writeln!(self.out, "#include <stdlib.h>").unwrap();
        writeln!(self.out).unwrap();

        // Core runtime types (stack value types)
        writeln!(
            self.out,
            "typedef struct {{ const char* message; }} nami_error_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; int64_t value; }} nami_opt_int_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; double value; }} nami_opt_float_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; bool value; }} nami_opt_bool_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; const char* value; }} nami_opt_string_t;"
        )
        .unwrap();
        writeln!(
            self.out,
            "typedef struct {{ bool has_value; nami_error_t value; }} nami_opt_error_t;"
        )
        .unwrap();

        for (name, elems) in &tuple_defs {
            let fields: Result<Vec<String>, CodegenError> = elems
                .iter()
                .enumerate()
                .map(|(i, ty)| Ok(format!("{} v{i};", c_type_name(ty)?)))
                .collect();
            writeln!(self.out, "typedef struct {{ {} }} {name};", fields?.join(" ")).unwrap();
        }
        for s_name in &struct_order {
            let fields = self.structs.get(s_name).unwrap();
            let rendered: Result<Vec<String>, CodegenError> = fields
                .iter()
                .map(|(fname, fty)| Ok(format!("{} {fname};", c_type_name(fty)?)))
                .collect();
            writeln!(self.out, "typedef struct {{ {} }} {s_name};", rendered?.join(" ")).unwrap();
        }
        writeln!(self.out).unwrap();

        // Builtin helpers (pure ISO C11)
        writeln!(
            self.out,
            "static inline int64_t nami_opt_int_or(nami_opt_int_t o, int64_t fb) {{ return o.has_value ? o.value : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline double nami_opt_float_or(nami_opt_float_t o, double fb) {{ return o.has_value ? o.value : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline bool nami_opt_bool_or(nami_opt_bool_t o, bool fb) {{ return o.has_value ? o.value : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline const char* nami_opt_string_or(nami_opt_string_t o, const char* fb) {{ return o.has_value ? o.value : fb; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_int_t toInt(const char* s) {{"
        )
        .unwrap();
        writeln!(
            self.out,
            "    if (!s || *s == '\\0') return (nami_opt_int_t){{ .has_value = false, .value = 0 }};"
        )
        .unwrap();
        writeln!(self.out, "    char* end = NULL;").unwrap();
        writeln!(self.out, "    errno = 0;").unwrap();
        writeln!(self.out, "    long long val = strtoll(s, &end, 10);").unwrap();
        writeln!(
            self.out,
            "    if (errno != 0 || end == s || *end != '\\0') return (nami_opt_int_t){{ .has_value = false, .value = 0 }};"
        )
        .unwrap();
        writeln!(
            self.out,
            "    return (nami_opt_int_t){{ .has_value = true, .value = (int64_t)val }};"
        )
        .unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(
            self.out,
            "static inline nami_opt_float_t toFloat(const char* s) {{"
        )
        .unwrap();
        writeln!(
            self.out,
            "    if (!s || *s == '\\0') return (nami_opt_float_t){{ .has_value = false, .value = 0.0 }};"
        )
        .unwrap();
        writeln!(self.out, "    char* end = NULL;").unwrap();
        writeln!(self.out, "    errno = 0;").unwrap();
        writeln!(self.out, "    double val = strtod(s, &end);").unwrap();
        writeln!(
            self.out,
            "    if (errno != 0 || end == s || *end != '\\0') return (nami_opt_float_t){{ .has_value = false, .value = 0.0 }};"
        )
        .unwrap();
        writeln!(
            self.out,
            "    return (nami_opt_float_t){{ .has_value = true, .value = val }};"
        )
        .unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(self.out).unwrap();

        // TODO: manage returned buffer lifetime via compile-time ARC lowering pass
        writeln!(
            self.out,
            "static const char* nami_format(const char* fmt, ...) {{"
        )
        .unwrap();
        writeln!(self.out, "    va_list args, args_copy;").unwrap();
        writeln!(self.out, "    va_start(args, fmt);").unwrap();
        writeln!(self.out, "    va_copy(args_copy, args);").unwrap();
        writeln!(self.out, "    int len = vsnprintf(NULL, 0, fmt, args);").unwrap();
        writeln!(self.out, "    va_end(args);").unwrap();
        writeln!(
            self.out,
            "    if (len < 0) {{ va_end(args_copy); return \"\"; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "    char* buf = (char*)malloc((size_t)len + 1);"
        )
        .unwrap();
        writeln!(
            self.out,
            "    if (!buf) {{ va_end(args_copy); return \"\"; }}"
        )
        .unwrap();
        writeln!(
            self.out,
            "    vsnprintf(buf, (size_t)len + 1, fmt, args_copy);"
        )
        .unwrap();
        writeln!(self.out, "    va_end(args_copy);").unwrap();
        writeln!(self.out, "    return buf;").unwrap();
        writeln!(self.out, "}}").unwrap();
        writeln!(self.out).unwrap();

        // Forward declarations for non-main user functions
        let mut has_non_main = false;
        for item in &program.items {
            let Item::Function(func) = item else {
                continue;
            };
            if func.name == "main" {
                continue;
            }
            let sig = self.format_fn_signature(func)?;
            writeln!(self.out, "{sig};").unwrap();
            has_non_main = true;
        }
        if has_non_main {
            writeln!(self.out).unwrap();
        }

        // Emit function definitions
        let mut first_fn = true;
        for item in &program.items {
            let Item::Function(func) = item else {
                continue;
            };
            if !first_fn {
                writeln!(self.out).unwrap();
            }
            first_fn = false;
            self.emit_function(func)?;
        }

        Ok(())
    }

    fn format_fn_signature(&self, func: &FunctionDecl) -> Result<String, CodegenError> {
        let ret_ty = func
            .return_type
            .as_ref()
            .map(resolve_type)
            .unwrap_or(Type::Void);
        let c_ret = c_type_name(&ret_ty)?;
        let (c_name, is_mutating_method) = if let Some(ref recv_expr) = func.receiver {
            let recv_key = type_key(&resolve_type(recv_expr));
            let is_mut = self
                .mutating_methods
                .contains(&(recv_key.clone(), func.name.clone()));
            (format!("{recv_key}_{}", func.name), is_mut)
        } else {
            (func.name.clone(), false)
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

    fn emit_function(&mut self, func: &FunctionDecl) -> Result<(), CodegenError> {
        self.in_main = func.receiver.is_none() && func.name == "main";
        self.self_is_ptr = func.receiver.as_ref().is_some_and(|r| {
            let recv_key = type_key(&resolve_type(r));
            self.mutating_methods
                .contains(&(recv_key, func.name.clone()))
        });
        self.current_return_ty = func
            .return_type
            .as_ref()
            .map(resolve_type)
            .unwrap_or(Type::Void);
        self.narrowed_non_null.clear();

        if self.in_main {
            writeln!(self.out, "int main(void) {{").unwrap();
        } else {
            let sig = self.format_fn_signature(func)?;
            writeln!(self.out, "{sig} {{").unwrap();
        }

        self.indent += 1;
        self.push_scope();
        for p in &func.params {
            self.define(p.name.clone(), resolve_type(&p.ty));
        }

        self.emit_block_stmts(&func.body)?;

        if self.in_main {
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

    fn emit_block_stmts(&mut self, block: &Block) -> Result<bool, CodegenError> {
        let mut always_returns = false;
        for stmt in &block.stmts {
            if self.emit_stmt(stmt)? {
                always_returns = true;
            }
        }
        Ok(always_returns)
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<bool, CodegenError> {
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
                        let inferred = self.infer_expr(value);
                        let final_ty = ty.as_ref().map(resolve_type).unwrap_or(inferred);
                        let decl = format_var_decl(*mutable, &final_ty, name)?;
                        let val_c = self.emit_expr_as(value, Some(&final_ty))?;
                        self.write_indent();
                        writeln!(self.out, "{decl} = {val_c};").unwrap();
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
                            let decl = format_var_decl(*mutable, &elem_ty, name)?;
                            self.write_indent();
                            writeln!(self.out, "{decl} = {tmp}.v{idx};").unwrap();
                            self.define(name.clone(), elem_ty);
                        }
                    }
                }
                Ok(false)
            }
            Stmt::Assign { target, value, .. } => {
                let target_ty = self.infer_expr(target);
                let lhs = self.emit_expr(target)?;
                let rhs = self.emit_expr_as(value, Some(&target_ty))?;
                self.write_indent();
                writeln!(self.out, "{lhs} = {rhs};").unwrap();
                Ok(false)
            }
            Stmt::Return { value, .. } => {
                self.write_indent();
                if self.in_main {
                    writeln!(self.out, "return 0;").unwrap();
                } else if let Some(expr) = value {
                    let expected = self.current_return_ty.clone();
                    let val_c = self.emit_expr_as(expr, Some(&expected))?;
                    writeln!(self.out, "return {val_c};").unwrap();
                } else {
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
                if let Some((var, is_eq_null)) = null_check {
                    if then_returns && !else_returns && is_eq_null {
                        self.narrowed_non_null.insert(var);
                    } else if !then_returns && else_returns && !is_eq_null {
                        self.narrowed_non_null.insert(var);
                    }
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
                self.emit_block_stmts(body)?;
                self.pop_scope();
                self.indent -= 1;
                self.write_indent();
                writeln!(self.out, "}}").unwrap();
                Ok(false)
            }
            Stmt::Expr(expr) => {
                if let ExprKind::Call { callee, args } = &expr.kind
                    && let ExprKind::Ident(name) = &callee.kind
                    && name == "println"
                {
                    if args.len() != 1 {
                        return Err(CodegenError {
                            message: format!("println expects 1 argument, got {}", args.len()),
                        });
                    }
                    self.emit_println(&args[0])?;
                    return Ok(false);
                }
                let expr_c = self.emit_expr(expr)?;
                self.write_indent();
                writeln!(self.out, "{expr_c};").unwrap();
                Ok(false)
            }
        }
    }

    fn emit_println(&mut self, arg: &Expr) -> Result<(), CodegenError> {
        let ty = self.infer_expr(arg);
        let arg_c = self.emit_expr(arg)?;
        self.write_indent();
        match ty {
            Type::Int => writeln!(self.out, "printf(\"%\" PRId64 \"\\n\", {arg_c});").unwrap(),
            Type::Float => writeln!(self.out, "printf(\"%g\\n\", {arg_c});").unwrap(),
            Type::Bool => {
                writeln!(
                    self.out,
                    "printf(\"%s\\n\", ({arg_c}) ? \"true\" : \"false\");"
                )
                .unwrap()
            }
            Type::String => writeln!(self.out, "printf(\"%s\\n\", {arg_c});").unwrap(),
            other => {
                return Err(CodegenError {
                    message: format!("println codegen does not support type `{other}` yet"),
                });
            }
        }
        Ok(())
    }

    fn emit_expr_as(&self, expr: &Expr, expected: Option<&Type>) -> Result<String, CodegenError> {
        if let Some(exp) = expected {
            match exp {
                Type::Nullable(inner) => {
                    let opt_ty = c_type_name(exp)?;
                    if matches!(expr.kind, ExprKind::Null) {
                        return Ok(format!("({opt_ty}){{ .has_value = false }}"));
                    }
                    let actual = self.infer_expr(expr);
                    if !matches!(actual, Type::Nullable(_)) {
                        let inner_c = self.emit_expr_as(expr, Some(inner))?;
                        return Ok(format!(
                            "({opt_ty}){{ .has_value = true, .value = {inner_c} }}"
                        ));
                    }
                }
                Type::Tuple(exp_elems) => {
                    if let ExprKind::Tuple(expr_elems) = &expr.kind {
                        let tuple_ty = c_type_name(exp)?;
                        let mut parts = Vec::with_capacity(expr_elems.len());
                        for (i, (e, t)) in expr_elems.iter().zip(exp_elems.iter()).enumerate() {
                            parts.push(format!(".v{i} = {}", self.emit_expr_as(e, Some(t))?));
                        }
                        return Ok(format!("({tuple_ty}){{ {} }}", parts.join(", ")));
                    }
                }
                Type::Named(struct_name) => {
                    if let ExprKind::ObjectLit(entries) = &expr.kind {
                        let fields = self.structs.get(struct_name).ok_or_else(|| CodegenError {
                            message: format!("unknown struct type `{struct_name}`"),
                        })?;
                        let mut parts = Vec::with_capacity(fields.len());
                        for (fname, fty) in fields {
                            if let Some((_, val_expr)) = entries.iter().find(|(k, _)| k == fname) {
                                let val_c = self.emit_expr_as(val_expr, Some(fty))?;
                                parts.push(format!(".{fname} = {val_c}"));
                            } else if matches!(fty, Type::Nullable(_)) {
                                let opt_ty = c_type_name(fty)?;
                                parts.push(format!(".{fname} = ({opt_ty}){{ .has_value = false }}"));
                            }
                        }
                        return Ok(format!("({struct_name}){{ {} }}", parts.join(", ")));
                    }
                }
                _ => {}
            }
        }
        self.emit_expr(expr)
    }

    fn emit_expr(&self, expr: &Expr) -> Result<String, CodegenError> {
        match &expr.kind {
            ExprKind::Int(v) => Ok(format!("INT64_C({v})")),
            ExprKind::Float(v) => {
                let s = format!("{v}");
                if s.contains('.') || s.contains('e') || s.contains('E') {
                    Ok(s)
                } else {
                    Ok(format!("{s}.0"))
                }
            }
            ExprKind::Bool(v) => Ok(if *v { "true" } else { "false" }.to_string()),
            ExprKind::String(s) => Ok(escape_c_string(s)),
            ExprKind::Template(parts) => {
                let mut fmt_buf = String::new();
                let mut args = Vec::new();
                for part in parts {
                    match part {
                        TemplatePart::Literal(lit) => {
                            for ch in lit.chars() {
                                match ch {
                                    '%' => fmt_buf.push_str("%%"),
                                    '"' => fmt_buf.push_str("\\\""),
                                    '\\' => fmt_buf.push_str("\\\\"),
                                    '\n' => fmt_buf.push_str("\\n"),
                                    '\t' => fmt_buf.push_str("\\t"),
                                    '\r' => fmt_buf.push_str("\\r"),
                                    other => fmt_buf.push(other),
                                }
                            }
                        }
                        TemplatePart::Expr(inner) => {
                            let ty = self.infer_expr(inner);
                            let expr_c = self.emit_expr(inner)?;
                            match ty {
                                Type::Int => {
                                    fmt_buf.push_str("%\" PRId64 \"");
                                    args.push(expr_c);
                                }
                                Type::Float => {
                                    fmt_buf.push_str("%g");
                                    args.push(expr_c);
                                }
                                Type::Bool => {
                                    fmt_buf.push_str("%s");
                                    args.push(format!("({expr_c}) ? \"true\" : \"false\""));
                                }
                                Type::String => {
                                    fmt_buf.push_str("%s");
                                    args.push(expr_c);
                                }
                                other => {
                                    return Err(CodegenError {
                                        message: format!(
                                            "template interpolation codegen does not support type `{other}`"
                                        ),
                                    });
                                }
                            }
                        }
                    }
                }
                if args.is_empty() {
                    Ok(format!("\"{fmt_buf}\""))
                } else {
                    Ok(format!("nami_format(\"{fmt_buf}\", {})", args.join(", ")))
                }
            }
            ExprKind::Null => Ok("NULL".to_string()),
            ExprKind::Ident(name) => {
                if self.narrowed_non_null.contains(name) {
                    Ok(format!("{name}.value"))
                } else {
                    Ok(name.clone())
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let op_str = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                };
                Ok(format!("({op_str}{})", self.emit_expr(inner)?))
            }
            ExprKind::Binary { left, op, right } => {
                // Handle nullable checks: `x == null` / `x != null`
                if matches!(op, BinaryOp::Eq | BinaryOp::NotEq) {
                    match (&left.kind, &right.kind) {
                        (ExprKind::Ident(name), ExprKind::Null)
                        | (ExprKind::Null, ExprKind::Ident(name)) => {
                            let is_eq = matches!(op, BinaryOp::Eq);
                            return Ok(if is_eq {
                                format!("(!{name}.has_value)")
                            } else {
                                format!("({name}.has_value)")
                            });
                        }
                        _ => {}
                    }
                }

                // Handle null-coalescing `lhs ?? rhs`
                if *op == BinaryOp::Coalesce {
                    let lt = self.infer_expr(left);
                    let lhs_c = self.emit_expr(left)?;
                    let rhs_c = self.emit_expr(right)?;
                    let helper = match lt {
                        Type::Nullable(inner) => match *inner {
                            Type::Int => "nami_opt_int_or",
                            Type::Float => "nami_opt_float_or",
                            Type::Bool => "nami_opt_bool_or",
                            Type::String => "nami_opt_string_or",
                            other => {
                                return Err(CodegenError {
                                    message: format!("`??` codegen does not support `{other}?` yet"),
                                });
                            }
                        },
                        other => {
                            return Err(CodegenError {
                                message: format!("left side of `??` must be nullable, got `{other}`"),
                            });
                        }
                    };
                    return Ok(format!("{helper}({lhs_c}, {rhs_c})"));
                }

                let op_str = match op {
                    BinaryOp::Or => "||",
                    BinaryOp::And => "&&",
                    BinaryOp::Eq => "==",
                    BinaryOp::NotEq => "!=",
                    BinaryOp::Lt => "<",
                    BinaryOp::LtEq => "<=",
                    BinaryOp::Gt => ">",
                    BinaryOp::GtEq => ">=",
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Mod => "%",
                    BinaryOp::Coalesce => unreachable!(),
                };
                Ok(format!(
                    "({} {op_str} {})",
                    self.emit_expr(left)?,
                    self.emit_expr(right)?
                ))
            }
            ExprKind::Call { callee, args } => {
                // Method call: `obj.method(args...)` -> `Type_method(obj, args...)` or `Type_method(&obj, args...)`
                if let ExprKind::Member { object, property } = &callee.kind {
                    let obj_ty = self.infer_expr(object);
                    let recv_key = type_key(&obj_ty);
                    let is_mut = self
                        .mutating_methods
                        .contains(&(recv_key.clone(), property.clone()));
                    let obj_c = self.emit_expr(object)?;
                    let recv_arg = if is_mut {
                        if self.self_is_ptr && matches!(&object.kind, ExprKind::Ident(n) if n == "self")
                        {
                            obj_c
                        } else {
                            format!("&{obj_c}")
                        }
                    } else if self.self_is_ptr
                        && matches!(&object.kind, ExprKind::Ident(n) if n == "self")
                    {
                        format!("(*{obj_c})")
                    } else {
                        obj_c
                    };
                    let mut rendered = Vec::with_capacity(1 + args.len());
                    rendered.push(recv_arg);
                    for arg in args {
                        rendered.push(self.emit_expr(arg)?);
                    }
                    return Ok(format!("{recv_key}_{property}({})", rendered.join(", ")));
                }

                let ExprKind::Ident(name) = &callee.kind else {
                    return Err(CodegenError {
                        message: "only direct function calls are supported".to_string(),
                    });
                };
                if name == "Error" && args.len() == 1 {
                    let msg = self.emit_expr(&args[0])?;
                    return Ok(format!("(nami_error_t){{ .message = {msg} }}"));
                }
                if args.len() == 1 {
                    let arg_ty = self.infer_expr(&args[0]);
                    match name.as_str() {
                        "toInt" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::String => Ok(format!("toInt({arg_c})")),
                                Type::Float => Ok(format!("((int64_t)({arg_c}))")),
                                Type::Int => Ok(format!("({arg_c})")),
                                Type::Bool => Ok(format!("(({arg_c}) ? INT64_C(1) : INT64_C(0))")),
                                other => Err(CodegenError {
                                    message: format!("toInt codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toFloat" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::String => Ok(format!("toFloat({arg_c})")),
                                Type::Int => Ok(format!("((double)({arg_c}))")),
                                Type::Float => Ok(format!("({arg_c})")),
                                Type::Bool => Ok(format!("(({arg_c}) ? 1.0 : 0.0)")),
                                other => Err(CodegenError {
                                    message: format!("toFloat codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toString" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Int => Ok(format!("nami_format(\"%\" PRId64, {arg_c})")),
                                Type::Float => Ok(format!("nami_format(\"%g\", {arg_c})")),
                                Type::Bool => {
                                    Ok(format!("(({arg_c}) ? \"true\" : \"false\")"))
                                }
                                Type::String => Ok(format!("({arg_c})")),
                                other => Err(CodegenError {
                                    message: format!("toString codegen does not support `{other}`"),
                                }),
                            };
                        }
                        "toBool" => {
                            let arg_c = self.emit_expr(&args[0])?;
                            return match arg_ty {
                                Type::Int => Ok(format!("(({arg_c}) != INT64_C(0))")),
                                Type::Float => {
                                    Ok(format!("(({arg_c}) != 0.0 && !isnan({arg_c}))"))
                                }
                                Type::String => Ok(format!("(({arg_c})[0] != '\\0')")),
                                Type::Bool => Ok(format!("({arg_c})")),
                                other => Err(CodegenError {
                                    message: format!("toBool codegen does not support `{other}`"),
                                }),
                            };
                        }
                        _ => {}
                    }
                }
                let mut rendered = Vec::with_capacity(args.len());
                for arg in args {
                    rendered.push(self.emit_expr(arg)?);
                }
                Ok(format!("{name}({})", rendered.join(", ")))
            }
            ExprKind::Member { object, property } => {
                let obj_c = self.emit_expr(object)?;
                if self.self_is_ptr && matches!(&object.kind, ExprKind::Ident(n) if n == "self") {
                    Ok(format!("{obj_c}->{property}"))
                } else {
                    Ok(format!("{obj_c}.{property}"))
                }
            }
            ExprKind::Tuple(_) | ExprKind::ObjectLit(_) | ExprKind::Index { .. } => {
                Err(CodegenError {
                    message: "standalone tuple/object/index codegen is not implemented yet"
                        .to_string(),
                })
            }
        }
    }

    fn infer_expr(&self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::Int(_) => Type::Int,
            ExprKind::Float(_) => Type::Float,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::String(_) | ExprKind::Template(_) => Type::String,
            ExprKind::Null => Type::Null,
            ExprKind::Ident(name) => {
                let ty = self.lookup(name).unwrap_or(Type::Unknown);
                if self.narrowed_non_null.contains(name) {
                    ty.unwrap_nullable()
                } else {
                    ty
                }
            }
            ExprKind::Tuple(elems) => Type::Tuple(elems.iter().map(|e| self.infer_expr(e)).collect()),
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Neg => self.infer_expr(inner),
                UnaryOp::Not => Type::Bool,
            },
            ExprKind::Binary { left, op, .. } => match op {
                BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::Lt
                | BinaryOp::LtEq
                | BinaryOp::Gt
                | BinaryOp::GtEq
                | BinaryOp::And
                | BinaryOp::Or => Type::Bool,
                BinaryOp::Coalesce => self.infer_expr(left).unwrap_nullable(),
                _ => self.infer_expr(left),
            },
            ExprKind::Call { callee, args } => {
                if let ExprKind::Member { object, property } = &callee.kind {
                    let obj_ty = self.infer_expr(object);
                    let recv_key = type_key(&obj_ty);
                    return self
                        .method_returns
                        .get(&(recv_key, property.clone()))
                        .cloned()
                        .unwrap_or(Type::Unknown);
                }
                if let ExprKind::Ident(name) = &callee.kind {
                    if name == "Error" {
                        return Type::Error;
                    }
                    if args.len() == 1 {
                        let arg_ty = self.infer_expr(&args[0]);
                        match name.as_str() {
                            "toInt" => {
                                return if arg_ty == Type::String {
                                    Type::Nullable(Box::new(Type::Int))
                                } else {
                                    Type::Int
                                };
                            }
                            "toFloat" => {
                                return if arg_ty == Type::String {
                                    Type::Nullable(Box::new(Type::Float))
                                } else {
                                    Type::Float
                                };
                            }
                            "toString" => return Type::String,
                            "toBool" => return Type::Bool,
                            _ => {}
                        }
                    }
                    return self.fn_returns.get(name).cloned().unwrap_or(Type::Unknown);
                }
                Type::Unknown
            }
            ExprKind::Member { object, property } => {
                let obj = self.infer_expr(object);
                match (obj, property.as_str()) {
                    (Type::Error, "message") => Type::String,
                    (Type::Named(struct_name), prop) => self
                        .structs
                        .get(&struct_name)
                        .and_then(|fields| fields.iter().find(|(n, _)| n == prop))
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Type::Unknown),
                    _ => Type::Unknown,
                }
            }
            _ => Type::Unknown,
        }
    }

    fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, ty: Type) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }
}

fn resolve_type(ty: &TypeExpr) -> Type {
    match &ty.kind {
        TypeKind::Int => Type::Int,
        TypeKind::Float => Type::Float,
        TypeKind::Bool => Type::Bool,
        TypeKind::String => Type::String,
        TypeKind::Void => Type::Void,
        TypeKind::Error => Type::Error,
        TypeKind::Named(name) => Type::Named(name.clone()),
        TypeKind::Nullable(inner) => Type::Nullable(Box::new(resolve_type(inner))),
        TypeKind::Tuple(elems) => Type::Tuple(elems.iter().map(resolve_type).collect()),
    }
}

fn c_type_name(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("int64_t".to_string()),
        Type::Float => Ok("double".to_string()),
        Type::Bool => Ok("bool".to_string()),
        Type::String => Ok("const char*".to_string()),
        Type::Void => Ok("void".to_string()),
        Type::Error => Ok("nami_error_t".to_string()),
        Type::Named(name) => Ok(name.clone()),
        Type::Nullable(inner) => match inner.as_ref() {
            Type::Int => Ok("nami_opt_int_t".to_string()),
            Type::Float => Ok("nami_opt_float_t".to_string()),
            Type::Bool => Ok("nami_opt_bool_t".to_string()),
            Type::String => Ok("nami_opt_string_t".to_string()),
            Type::Error => Ok("nami_opt_error_t".to_string()),
            other => Err(CodegenError {
                message: format!("C codegen does not support nullable type `{other}?` yet"),
            }),
        },
        Type::Tuple(elems) => {
            let mut parts = Vec::with_capacity(elems.len());
            for e in elems {
                parts.push(c_mangle_part(e)?);
            }
            Ok(format!("nami_tuple_{}_t", parts.join("_")))
        }
        other => Err(CodegenError {
            message: format!("C codegen does not support type `{other}` yet"),
        }),
    }
}

fn c_mangle_part(ty: &Type) -> Result<String, CodegenError> {
    match ty {
        Type::Int => Ok("int".to_string()),
        Type::Float => Ok("float".to_string()),
        Type::Bool => Ok("bool".to_string()),
        Type::String => Ok("string".to_string()),
        Type::Error => Ok("error".to_string()),
        Type::Nullable(inner) => Ok(format!("opt_{}", c_mangle_part(inner)?)),
        other => Err(CodegenError {
            message: format!("unsupported tuple element type `{other}`"),
        }),
    }
}

fn format_var_decl(mutable: bool, ty: &Type, name: &str) -> Result<String, CodegenError> {
    let base = c_type_name(ty)?;
    if mutable {
        Ok(format!("{base} {name}"))
    } else if base == "const char*" {
        Ok(format!("const char* const {name}"))
    } else {
        Ok(format!("const {base} {name}"))
    }
}

fn extract_null_check(expr: &Expr) -> Option<(String, bool)> {
    let ExprKind::Binary { left, op, right } = &expr.kind else {
        return None;
    };
    let is_eq_null = match op {
        BinaryOp::Eq => true,
        BinaryOp::NotEq => false,
        _ => return None,
    };
    match (&left.kind, &right.kind) {
        (ExprKind::Ident(name), ExprKind::Null) => Some((name.clone(), is_eq_null)),
        (ExprKind::Null, ExprKind::Ident(name)) => Some((name.clone(), is_eq_null)),
        _ => None,
    }
}

fn escape_c_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nami_parser::parse;
    use nami_types::check;

    #[test]
    fn emits_c_for_hello_nm() {
        let src = r#"
function add(a: int, b: int): int {
  return a + b
}

function main(): void {
  const sum = add(10, 32)
  println(sum)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("int64_t add(int64_t a, int64_t b);"));
        assert!(c.contains("int main(void) {"));
        assert!(c.contains("const int64_t sum = add(INT64_C(10), INT64_C(32));"));
        assert!(c.contains("printf(\"%\" PRId64 \"\\n\", sum);"));
        assert!(c.contains("return 0;"));
    }

    #[test]
    fn emits_println_for_string_bool_and_float() {
        let src = r#"
function main(): void {
  const msg = "halo\nnami"
  const ok = true
  const pi = 3.14
  println(msg)
  println(ok)
  println(pi)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("const char* const msg = \"halo\\nnami\";"));
        assert!(c.contains("printf(\"%s\\n\", msg);"));
        assert!(c.contains("printf(\"%s\\n\", (ok) ? \"true\" : \"false\");"));
        assert!(c.contains("printf(\"%g\\n\", pi);"));
    }

    #[test]
    fn emits_nami_format_for_template_strings() {
        let src = r#"
function greeting(name: string): string {
  return `Hello, ${name}!`
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("nami_format(\"Hello, %s!\", name)"));
    }

    #[test]
    fn emits_go_style_error_handling_and_coalesce() {
        let src = r#"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input)
  if (n == null) {
    return [0, Error("angka tidak valid")]
  }
  return [n, null]
}

function main(): void {
  const [age, err] = parseAge("25")
  if (err != null) {
    println(`Gagal: ${err.message}`)
    return
  }
  println(`Umur: ${age}`)
  const fallback = toInt("abc") ?? 99
  println(fallback)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("typedef struct { int64_t v0; nami_opt_error_t v1; } nami_tuple_int_opt_error_t;"));
        assert!(c.contains("if ((!n.has_value)) {"));
        assert!(c.contains("if ((err.has_value)) {"));
        assert!(c.contains("err.value.message"));
        assert!(c.contains("nami_opt_int_or(toInt(\"abc\"), INT64_C(99))"));
    }

    #[test]
    fn emits_conversion_builtins() {
        let src = r#"
function main(): void {
  const i = toInt(3.9)
  const f = toFloat("3.5") ?? 0.0
  const s = toString(i)
  const b = toBool("hi")
  println(`${i} ${f} ${s} ${b}`)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("((int64_t)(3.9))"));
        assert!(c.contains("nami_opt_float_or(toFloat(\"3.5\"), 0.0)"));
        assert!(c.contains("nami_format(\"%\" PRId64, i)"));
        assert!(c.contains("((\"hi\")[0] != '\\0')"));
    }

    #[test]
    fn emits_struct_typedef_and_object_literal() {
        let src = r#"
type User = {
  id: int
  name: string
  email?: string
}

function main(): void {
  const u: User = { id: 1, name: "Nami" }
  println(`${u.id}: ${u.name}`)
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("typedef struct { int64_t id; const char* name; nami_opt_string_t email; } User;"));
        assert!(c.contains("(User){ .id = INT64_C(1), .name = \"Nami\", .email = (nami_opt_string_t){ .has_value = false } }"));
    }

    #[test]
    fn emits_extension_methods_value_and_pointer_self() {
        let src = r#"
type User = {
  id!: int
  name: string
}

function User.greeting(self): string {
  return `Hello, ${self.name}`
}

function User.rename(self, next: string): void {
  self.name = next
}

function int.double(self): int {
  return self * 2
}

function main(): void {
  let bob: User = { id: 1, name: "Bob" }
  bob.rename("Robert")
  println(bob.greeting())
  const n = 21
  println(n.double())
}
"#;
        let program = parse(src).unwrap();
        check(&program).unwrap();
        let c = emit_c(&program).unwrap();
        assert!(c.contains("const char* User_greeting(User self)"));
        assert!(c.contains("void User_rename(User* self, const char* next)"));
        assert!(c.contains("self->name = next;"));
        assert!(c.contains("User_rename(&bob, \"Robert\");"));
        assert!(c.contains("User_greeting(bob)"));
        assert!(c.contains("int64_t int_double(int64_t self)"));
        assert!(c.contains("int_double(n)"));
    }
}
