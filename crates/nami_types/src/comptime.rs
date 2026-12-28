//! Sandboxed pure `comptime` expression evaluator, struct field reflection metadata,
//! and refinement/range constraint validators for `v1.4.0` (RFC 0004).

use nami_parser::ast::{BinaryOp, Expr, ExprKind, UnaryOp};

use crate::StructFieldInfo;

pub const COMPTIME_MAX_STEPS: usize = 10_000;
pub const COMPTIME_MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub enum ComptimeValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    String(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComptimeError {
    StepLimitExceeded,
    DepthLimitExceeded,
    DivisionByZero,
    UnsupportedExpr(&'static str),
    TypeMismatch(&'static str),
    ConstraintViolation(String),
}

/// Pure metadata exposed to `comptime` struct reflection (`fieldsOf<T>()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldMeta {
    pub name: String,
    pub type_name: String,
    pub optional: bool,
    pub immutable: bool,
}

impl FieldMeta {
    pub fn from_struct_field(f: &StructFieldInfo) -> Self {
        Self {
            name: f.name.clone(),
            type_name: f.ty.to_string(),
            optional: matches!(f.ty, crate::Type::Nullable(_)),
            immutable: f.immutable,
        }
    }
}

/// Refinement constraint for bounded numeric and string types (RFC 0004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refinement {
    IntRange { min: i64, max: i64 },
    StringMinLen(usize),
    StringMaxLen(usize),
}

impl Refinement {
    pub fn check_int(&self, value: i64) -> Result<(), ComptimeError> {
        match self {
            Refinement::IntRange { min, max } => {
                if value < *min || value > *max {
                    Err(ComptimeError::ConstraintViolation(format!(
                        "value {value} is outside allowed range {min}..{max}"
                    )))
                } else {
                    Ok(())
                }
            }
            _ => Err(ComptimeError::TypeMismatch(
                "string length refinement cannot validate an integer",
            )),
        }
    }

    pub fn check_str(&self, value: &str) -> Result<(), ComptimeError> {
        let len = value.len();
        match self {
            Refinement::StringMinLen(min) => {
                if len < *min {
                    Err(ComptimeError::ConstraintViolation(format!(
                        "string length {len} is less than minimum {min}"
                    )))
                } else {
                    Ok(())
                }
            }
            Refinement::StringMaxLen(max) => {
                if len > *max {
                    Err(ComptimeError::ConstraintViolation(format!(
                        "string length {len} exceeds maximum {max}"
                    )))
                } else {
                    Ok(())
                }
            }
            _ => Err(ComptimeError::TypeMismatch(
                "integer range refinement cannot validate a string",
            )),
        }
    }
}

pub struct ComptimeEvaluator {
    steps: usize,
    max_steps: usize,
    max_depth: usize,
}

impl Default for ComptimeEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl ComptimeEvaluator {
    pub fn new() -> Self {
        Self {
            steps: 0,
            max_steps: COMPTIME_MAX_STEPS,
            max_depth: COMPTIME_MAX_DEPTH,
        }
    }

    pub fn with_limits(max_steps: usize, max_depth: usize) -> Self {
        Self {
            steps: 0,
            max_steps,
            max_depth,
        }
    }

    pub fn eval(&mut self, expr: &Expr) -> Result<ComptimeValue, ComptimeError> {
        self.eval_inner(expr, 0)
    }

    fn tick(&mut self, depth: usize) -> Result<(), ComptimeError> {
        if depth > self.max_depth {
            return Err(ComptimeError::DepthLimitExceeded);
        }
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(ComptimeError::StepLimitExceeded);
        }
        Ok(())
    }

    fn eval_inner(&mut self, expr: &Expr, depth: usize) -> Result<ComptimeValue, ComptimeError> {
        self.tick(depth)?;
        match &expr.kind {
            ExprKind::Int(n) => Ok(ComptimeValue::Int(*n)),
            ExprKind::Float(f) => Ok(ComptimeValue::Float(*f)),
            ExprKind::Bool(b) => Ok(ComptimeValue::Bool(*b)),
            ExprKind::String(s) => Ok(ComptimeValue::String(s.clone())),
            ExprKind::Unary { op, expr: inner } => {
                let v = self.eval_inner(inner, depth + 1)?;
                match (op, v) {
                    (UnaryOp::Neg, ComptimeValue::Int(n)) => {
                        Ok(ComptimeValue::Int(n.wrapping_neg()))
                    }
                    (UnaryOp::Neg, ComptimeValue::Float(f)) => Ok(ComptimeValue::Float(-f)),
                    (UnaryOp::Not, ComptimeValue::Bool(b)) => Ok(ComptimeValue::Bool(!b)),
                    _ => Err(ComptimeError::TypeMismatch("invalid unary operand")),
                }
            }
            ExprKind::Binary { left, op, right } => {
                let l = self.eval_inner(left, depth + 1)?;
                let r = self.eval_inner(right, depth + 1)?;
                match (op, l, r) {
                    (BinaryOp::Add, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Int(a.wrapping_add(b)))
                    }
                    (BinaryOp::Sub, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Int(a.wrapping_sub(b)))
                    }
                    (BinaryOp::Mul, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Int(a.wrapping_mul(b)))
                    }
                    (BinaryOp::Div, ComptimeValue::Int(_), ComptimeValue::Int(0)) => {
                        Err(ComptimeError::DivisionByZero)
                    }
                    (BinaryOp::Div, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Int(a.wrapping_div(b)))
                    }
                    (BinaryOp::Mod, ComptimeValue::Int(_), ComptimeValue::Int(0)) => {
                        Err(ComptimeError::DivisionByZero)
                    }
                    (BinaryOp::Mod, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Int(a.wrapping_rem(b)))
                    }
                    (BinaryOp::Add, ComptimeValue::String(a), ComptimeValue::String(b)) => {
                        Ok(ComptimeValue::String(format!("{a}{b}")))
                    }
                    (BinaryOp::Eq, a, b) => Ok(ComptimeValue::Bool(a == b)),
                    (BinaryOp::NotEq, a, b) => Ok(ComptimeValue::Bool(a != b)),
                    (BinaryOp::Lt, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Bool(a < b))
                    }
                    (BinaryOp::LtEq, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Bool(a <= b))
                    }
                    (BinaryOp::Gt, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Bool(a > b))
                    }
                    (BinaryOp::GtEq, ComptimeValue::Int(a), ComptimeValue::Int(b)) => {
                        Ok(ComptimeValue::Bool(a >= b))
                    }
                    (BinaryOp::And, ComptimeValue::Bool(a), ComptimeValue::Bool(b)) => {
                        Ok(ComptimeValue::Bool(a && b))
                    }
                    (BinaryOp::Or, ComptimeValue::Bool(a), ComptimeValue::Bool(b)) => {
                        Ok(ComptimeValue::Bool(a || b))
                    }
                    _ => Err(ComptimeError::TypeMismatch("unsupported binary operation")),
                }
            }
            _ => Err(ComptimeError::UnsupportedExpr(
                "expression not supported in pure comptime context",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nami_parser::parse;

    fn parse_first_init(src: &str) -> Expr {
        let prog = parse(src).unwrap();
        let nami_parser::ast::Item::Function(f) = &prog.items[0] else {
            panic!("expected function");
        };
        let nami_parser::ast::Stmt::VarDecl { value, .. } = &f.body.stmts[0] else {
            panic!("expected var decl");
        };
        value.clone()
    }

    #[test]
    fn evaluates_pure_comptime_arithmetic_and_strings() {
        let expr = parse_first_init("function m(): void { const x = (2 + 3) * 4 - 1 }");
        let mut ev = ComptimeEvaluator::new();
        assert_eq!(ev.eval(&expr), Ok(ComptimeValue::Int(19)));

        let s_expr = parse_first_init("function m(): void { const s = \"na\" + \"mi\" }");
        assert_eq!(
            ev.eval(&s_expr),
            Ok(ComptimeValue::String("nami".to_string()))
        );
    }

    #[test]
    fn enforces_step_budget_and_div_by_zero() {
        let expr = parse_first_init("function m(): void { const x = 1 + 2 + 3 + 4 }");
        let mut tight = ComptimeEvaluator::with_limits(2, 64);
        assert_eq!(tight.eval(&expr), Err(ComptimeError::StepLimitExceeded));

        let div0 = parse_first_init("function m(): void { const x = 10 / 0 }");
        let mut ev = ComptimeEvaluator::new();
        assert_eq!(ev.eval(&div0), Err(ComptimeError::DivisionByZero));
    }

    #[test]
    fn validates_refinement_ranges_and_string_lengths() {
        let port = Refinement::IntRange { min: 1, max: 65535 };
        assert!(port.check_int(8080).is_ok());
        assert!(port.check_int(0).is_err());
        assert!(port.check_int(70000).is_err());

        let non_empty = Refinement::StringMinLen(1);
        assert!(non_empty.check_str("nami").is_ok());
        assert!(non_empty.check_str("").is_err());
    }
}
