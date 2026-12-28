use super::*;

pub fn type_key(ty: &Type) -> String {
    match ty {
        Type::Int => "int".to_string(),
        Type::I32 => "i32".to_string(),
        Type::U8 => "u8".to_string(),
        Type::U32 => "u32".to_string(),
        Type::U64 => "u64".to_string(),
        Type::Float => "float".to_string(),
        Type::F32 => "f32".to_string(),
        Type::Bool => "bool".to_string(),
        Type::String => "string".to_string(),
        Type::Void => "void".to_string(),
        Type::Ptr => "ptr".to_string(),
        Type::Error => "Error".to_string(),
        Type::Null => "null".to_string(),
        Type::Named(name) => name.clone(),
        other => other.to_string(),
    }
}

/// Automatically infers which extension methods mutate `self` (direct field assignment
/// or calling another mutating method on `self`). Shared by `nami_types` and `nami_codegen_c`.
pub fn infer_mutating_methods(program: &Program) -> HashSet<(String, String)> {
    let mut mutating = HashSet::new();
    let methods: Vec<(&FunctionDecl, String)> = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Function(func) => func
                .receiver
                .as_ref()
                .map(|r| (func, type_key(&resolve_type(r)))),
            _ => None,
        })
        .collect();

    loop {
        let mut changed = false;
        for (func, recv_key) in &methods {
            let key = (recv_key.clone(), func.name.clone());
            if mutating.contains(&key) {
                continue;
            }
            if block_mutates_self(&func.body, recv_key, &mutating) {
                mutating.insert(key);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    mutating
}

fn block_mutates_self(block: &Block, recv_key: &str, mutating: &HashSet<(String, String)>) -> bool {
    block
        .stmts
        .iter()
        .any(|s| stmt_mutates_self(s, recv_key, mutating))
}

fn stmt_mutates_self(stmt: &Stmt, recv_key: &str, mutating: &HashSet<(String, String)>) -> bool {
    match stmt {
        Stmt::Assign { target, value, .. } => {
            root_ident(target) == Some("self") || expr_mutates_self(value, recv_key, mutating)
        }
        Stmt::VarDecl { value, .. } => expr_mutates_self(value, recv_key, mutating),
        Stmt::Return { value: Some(v), .. } => expr_mutates_self(v, recv_key, mutating),
        Stmt::Return { value: None, .. } => false,
        Stmt::If {
            condition,
            then_block,
            else_branch,
            ..
        } => {
            expr_mutates_self(condition, recv_key, mutating)
                || block_mutates_self(then_block, recv_key, mutating)
                || match else_branch {
                    Some(ElseBranch::Block(b)) => block_mutates_self(b, recv_key, mutating),
                    Some(ElseBranch::If(s)) => stmt_mutates_self(s, recv_key, mutating),
                    None => false,
                }
        }
        Stmt::While {
            condition, body, ..
        } => {
            expr_mutates_self(condition, recv_key, mutating)
                || block_mutates_self(body, recv_key, mutating)
        }
        Stmt::ForOf { iterable, body, .. } => {
            expr_mutates_self(iterable, recv_key, mutating)
                || block_mutates_self(body, recv_key, mutating)
        }
        Stmt::ForClassic {
            init,
            condition,
            update,
            body,
            ..
        } => {
            init.as_deref()
                .is_some_and(|s| stmt_mutates_self(s, recv_key, mutating))
                || condition
                    .as_ref()
                    .is_some_and(|e| expr_mutates_self(e, recv_key, mutating))
                || update
                    .as_deref()
                    .is_some_and(|s| stmt_mutates_self(s, recv_key, mutating))
                || block_mutates_self(body, recv_key, mutating)
        }
        Stmt::Expr(e) => expr_mutates_self(e, recv_key, mutating),
        Stmt::Break { .. } | Stmt::Continue { .. } => false,
        Stmt::Arena { body, .. } => block_mutates_self(body, recv_key, mutating),
    }
}

fn expr_mutates_self(expr: &Expr, recv_key: &str, mutating: &HashSet<(String, String)>) -> bool {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            if let ExprKind::Member { object, property } = &callee.kind
                && matches!(&object.kind, ExprKind::Ident(n) if n == "self")
                && mutating.contains(&(recv_key.to_string(), property.clone()))
            {
                return true;
            }
            expr_mutates_self(callee, recv_key, mutating)
                || args
                    .iter()
                    .any(|a| expr_mutates_self(a, recv_key, mutating))
        }
        ExprKind::Unary { expr: inner, .. } => expr_mutates_self(inner, recv_key, mutating),
        ExprKind::Binary { left, right, .. } => {
            expr_mutates_self(left, recv_key, mutating)
                || expr_mutates_self(right, recv_key, mutating)
        }
        ExprKind::Member { object, .. }
        | ExprKind::OptionalMember { object, .. }
        | ExprKind::Try { expr: object }
        | ExprKind::Await { expr: object }
        | ExprKind::Arrow { body: object, .. } => expr_mutates_self(object, recv_key, mutating),
        ExprKind::Closure { body, .. } => block_mutates_self(body, recv_key, mutating),
        ExprKind::Tuple(elems) => elems
            .iter()
            .any(|e| expr_mutates_self(e, recv_key, mutating)),
        ExprKind::ObjectLit(entries) => entries
            .iter()
            .any(|(_, v)| expr_mutates_self(v, recv_key, mutating)),
        ExprKind::Switch { subject, arms } => {
            expr_mutates_self(subject, recv_key, mutating)
                || arms
                    .iter()
                    .any(|a| expr_mutates_self(&a.body, recv_key, mutating))
        }
        ExprKind::Template(parts) => parts.iter().any(|p| match p {
            TemplatePart::Expr { expr: e, .. } => expr_mutates_self(e, recv_key, mutating),
            TemplatePart::Literal(_) => false,
        }),
        _ => false,
    }
}

pub(crate) fn expr_to_tag_value(expr: &Expr) -> Option<TagValue> {
    match &expr.kind {
        ExprKind::Bool(b) => Some(TagValue::Bool(*b)),
        ExprKind::String(s) => Some(TagValue::String(s.clone())),
        _ => None,
    }
}

pub(crate) fn format_tag(tag: &TagValue) -> String {
    match tag {
        TagValue::Bool(b) => b.to_string(),
        TagValue::String(s) => format!("\"{s}\""),
    }
}

pub fn block_always_exits(block: &Block) -> bool {
    block.stmts.iter().any(stmt_always_exits)
}

pub fn stmt_always_exits(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Return { .. } | Stmt::Break { .. } | Stmt::Continue { .. } => true,
        Stmt::Arena { body, .. } => block_always_exits(body),
        Stmt::Expr(expr) => matches!(
            &expr.kind,
            ExprKind::Call { callee, .. }
                if matches!(&callee.kind, ExprKind::Ident(n) if n == "exit")
        ),
        Stmt::If {
            then_block,
            else_branch: Some(ElseBranch::Block(else_block)),
            ..
        } => block_always_exits(then_block) && block_always_exits(else_block),
        Stmt::If {
            then_block,
            else_branch: Some(ElseBranch::If(else_if)),
            ..
        } => block_always_exits(then_block) && stmt_always_exits(else_if),
        _ => false,
    }
}

pub fn resolve_type(ty: &TypeExpr) -> Type {
    match &ty.kind {
        TypeKind::Int => Type::Int,
        TypeKind::I32 => Type::I32,
        TypeKind::U8 => Type::U8,
        TypeKind::U32 => Type::U32,
        TypeKind::U64 => Type::U64,
        TypeKind::Float => Type::Float,
        TypeKind::F32 => Type::F32,
        TypeKind::Bool => Type::Bool,
        TypeKind::String => Type::String,
        TypeKind::Void => Type::Void,
        TypeKind::Ptr => Type::Ptr,
        TypeKind::Error => Type::Error,
        TypeKind::Named(name) => Type::Named(name.clone()),
        TypeKind::Qualified { namespace, name } => {
            if let Some(canon) = crate::stdlib::canonical_std_type_for_qualified(namespace, name) {
                Type::Named(canon.to_string())
            } else {
                Type::Named(name.clone())
            }
        }
        TypeKind::Generic(name, args) => {
            let parts: Vec<String> = args.iter().map(|a| resolve_type(a).to_string()).collect();
            Type::Named(format!("{name}__{}", parts.join("__")))
        }
        TypeKind::Nullable(inner) => Type::Nullable(Box::new(resolve_type(inner))),
        TypeKind::Weak(inner) => Type::Weak(Box::new(resolve_type(inner))),
        TypeKind::Array(inner) => Type::Array(Box::new(resolve_type(inner))),
        TypeKind::Map(k, v) => Type::Map(Box::new(resolve_type(k)), Box::new(resolve_type(v))),
        TypeKind::Promise(inner) => Type::Promise(Box::new(resolve_type(inner))),
        TypeKind::Tuple(elems) => Type::Tuple(elems.iter().map(resolve_type).collect()),
        TypeKind::Fn(params, ret) => Type::Fn(
            params.iter().map(resolve_type).collect(),
            Box::new(resolve_type(ret)),
        ),
    }
}

pub(crate) fn is_assignable(actual: &Type, expected: &Type) -> bool {
    if actual == expected || *actual == Type::Unknown || *expected == Type::Unknown {
        return true;
    }
    if *expected == Type::AnyBuiltin {
        return true;
    }
    match (actual, expected) {
        (Type::Null, Type::Nullable(_)) | (Type::Null, Type::Weak(_)) => true,
        (Type::Weak(a), Type::Nullable(b)) if a == b => true,
        (other, Type::Nullable(inner)) => is_assignable(other, inner),
        (Type::Weak(a), Type::Weak(b)) => a == b,
        (Type::Nullable(a), Type::Weak(b)) if a == b => true,
        (other, Type::Weak(inner)) if other == inner.as_ref() => true,
        (Type::Tuple(a), Type::Tuple(b)) if a.len() == b.len() => {
            a.iter().zip(b.iter()).all(|(x, y)| is_assignable(x, y))
        }
        _ => false,
    }
}

/// Extracts `(var_name, is_eq_null)` from `x == null`, `null == x`, `x != null`, `null != x`.
pub fn extract_null_check(expr: &Expr) -> Option<(String, bool)> {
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

pub(crate) fn root_ident(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Ident(name) => Some(name.as_str()),
        ExprKind::Member { object, .. } => root_ident(object),
        _ => None,
    }
}

/// Computes Levenshtein edit distance for short identifier typo suggestions.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

pub(crate) fn closest_match<'a>(
    needle: &str,
    candidates: impl Iterator<Item = &'a str>,
) -> Option<&'a str> {
    let max_dist = match needle.len() {
        0..=2 => 1,
        3..=5 => 2,
        _ => 3,
    };
    let mut best: Option<(&'a str, usize)> = None;
    for cand in candidates {
        if cand == needle {
            continue;
        }
        let d = edit_distance(needle, cand);
        if d <= max_dist && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((cand, d));
        }
    }
    best.map(|(s, _)| s)
}
