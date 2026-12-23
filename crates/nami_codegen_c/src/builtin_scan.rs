use nami_parser::ast::{Block, ElseBranch, Expr, ExprKind, Item, Program, Stmt};

#[derive(Default)]
pub struct UsedBuiltins {
    pub read_file: bool,
    pub write_file: bool,
    pub args: bool,
    pub split: bool,
    pub json: bool,
    pub env: bool,
    pub file_exists: bool,
    pub remove_file: bool,
    pub cwd: bool,
    pub http: bool,
    pub uses_async: bool,
    pub fmt_spec: bool,
}

pub fn collect_used_builtins(program: &Program) -> UsedBuiltins {
    let mut used = UsedBuiltins::default();
    for item in &program.items {
        match item {
            Item::Function(func) => {
                if func.is_async {
                    used.uses_async = true;
                }
                scan_block(&func.body, &mut used);
            }
            Item::TestDecl(td) => scan_block(&td.body, &mut used),
            _ => {}
        }
    }
    used
}

fn scan_block(block: &Block, used: &mut UsedBuiltins) {
    for stmt in &block.stmts {
        scan_stmt(stmt, used);
    }
}

fn scan_stmt(stmt: &Stmt, used: &mut UsedBuiltins) {
    match stmt {
        Stmt::VarDecl { value, .. } => scan_expr(value, used),
        Stmt::Assign { target, value, .. } => {
            scan_expr(target, used);
            scan_expr(value, used);
        }
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                scan_expr(v, used);
            }
        }
        Stmt::Expr(expr) => scan_expr(expr, used),
        Stmt::If {
            condition,
            then_block,
            else_branch,
            ..
        } => {
            scan_expr(condition, used);
            scan_block(then_block, used);
            match else_branch {
                Some(ElseBranch::Block(b)) => scan_block(b, used),
                Some(ElseBranch::If(s)) => scan_stmt(s, used),
                None => {}
            }
        }
        Stmt::While {
            condition, body, ..
        } => {
            scan_expr(condition, used);
            scan_block(body, used);
        }
        Stmt::ForOf { iterable, body, .. } => {
            scan_expr(iterable, used);
            scan_block(body, used);
        }
        Stmt::ForClassic {
            init,
            condition,
            update,
            body,
            ..
        } => {
            if let Some(i) = init {
                scan_stmt(i, used);
            }
            if let Some(c) = condition {
                scan_expr(c, used);
            }
            if let Some(u) = update {
                scan_stmt(u, used);
            }
            scan_block(body, used);
        }
        Stmt::Break { .. } | Stmt::Continue { .. } => {}
    }
}

fn scan_expr(expr: &Expr, used: &mut UsedBuiltins) {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            match &callee.kind {
                ExprKind::Ident(name) => match name.as_str() {
                    "readFile" => used.read_file = true,
                    "writeFile" => used.write_file = true,
                    "args" => used.args = true,
                    "parseJSON" | "toJSON" => used.json = true,
                    "env" => used.env = true,
                    "fileExists" => used.file_exists = true,
                    "removeFile" => used.remove_file = true,
                    "cwd" => used.cwd = true,
                    "httpGet" | "httpPost" => used.http = true,
                    "sleepAsync" | "readFileAsync" => used.uses_async = true,
                    _ => {}
                },
                ExprKind::Member { property, .. } if property == "split" => {
                    used.split = true;
                }
                _ => {}
            }
            scan_expr(callee, used);
            for arg in args {
                scan_expr(arg, used);
            }
        }
        ExprKind::Template(parts) => {
            for p in parts {
                if let nami_parser::ast::TemplatePart::Expr { expr: e, format } = p {
                    if format.is_some() {
                        used.fmt_spec = true;
                    }
                    scan_expr(e, used);
                }
            }
        }
        ExprKind::Await { expr: inner } => {
            used.uses_async = true;
            scan_expr(inner, used);
        }
        ExprKind::Unary { expr: inner, .. } | ExprKind::Try { expr: inner } => {
            scan_expr(inner, used);
        }
        ExprKind::Binary { left, right, .. } => {
            scan_expr(left, used);
            scan_expr(right, used);
        }
        ExprKind::Member { object, .. } | ExprKind::OptionalMember { object, .. } => {
            scan_expr(object, used);
        }
        ExprKind::Index { object, index } => {
            scan_expr(object, used);
            scan_expr(index, used);
        }
        ExprKind::Tuple(elems) => {
            for e in elems {
                scan_expr(e, used);
            }
        }
        ExprKind::ObjectLit(entries) => {
            for (_, v) in entries {
                scan_expr(v, used);
            }
        }
        ExprKind::Switch { subject, arms } => {
            scan_expr(subject, used);
            for arm in arms {
                scan_expr(&arm.body, used);
            }
        }
        ExprKind::Arrow { body, .. } => scan_expr(body, used),
        ExprKind::Closure { body, .. } => scan_block(body, used),
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::String(_)
        | ExprKind::Null
        | ExprKind::Ident(_) => {}
    }
}
