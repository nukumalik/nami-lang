//! Internal ANF/IR ownership & temporary-release planning pass for `nami_codegen_c`.
//!
//! This module stays internal to `nami_codegen_c` (per v1.0.3 architecture decision)
//! and can later be extracted into a shared `nami_ir` crate if QBE/WASM backends need it.

#![allow(dead_code)]

use nami_parser::ast::{Expr, ExprKind};
use nami_types::Type;

/// Ownership state of an lowered ANF temporary or local binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// Caller owns a strong reference and must release it unless moved.
    Owned,
    /// Non-owning view; must not be released by this frame.
    Borrowed,
    /// Freshly produced temporary (e.g. `toJSON(doc)` passed to `jsonResponse`).
    Temp,
}

/// An atomic ARC lifetime event in lowered ANF order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ArcOp {
    Retain(String),
    Release(String),
    Move { from: String, to: String },
}

/// Metadata for one ANF temporary slot created during call/branch/return lowering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnfTemp {
    pub name: String,
    pub ty: Type,
    pub ownership: Ownership,
    pub moved: bool,
}

impl AnfTemp {
    pub(crate) fn needs_release(&self) -> bool {
        !self.moved && matches!(self.ownership, Ownership::Owned | Ownership::Temp)
    }
}

/// Lowered release schedule for a single statement or return expression.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct AnfPlan {
    pub temps: Vec<AnfTemp>,
}

impl AnfPlan {
    pub(crate) fn push(&mut self, name: String, ty: Type, ownership: Ownership) -> usize {
        let idx = self.temps.len();
        self.temps.push(AnfTemp {
            name,
            ty,
            ownership,
            moved: false,
        });
        idx
    }

    pub(crate) fn mark_moved(&mut self, name: &str) {
        for temp in self.temps.iter_mut().rev() {
            if temp.name == name && !temp.moved {
                temp.moved = true;
                return;
            }
        }
    }

    /// Returns temporary indices to release in strict LIFO order.
    pub(crate) fn release_indices(&self) -> Vec<usize> {
        self.temps
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(idx, t)| t.needs_release().then_some(idx))
            .collect()
    }
}

/// Eliminates adjacent redundant `Retain(x)` / `Release(x)` pairs on the same binding.
/// Returns the number of eliminated operations.
pub(crate) fn elide_redundant_retain_release(ops: &mut Vec<ArcOp>) -> usize {
    let mut removed = 0;
    let mut i = 0;
    while i + 1 < ops.len() {
        let is_pair = matches!(
            (&ops[i], &ops[i + 1]),
            (ArcOp::Retain(a), ArcOp::Release(b)) if a == b
        );
        if is_pair {
            ops.remove(i + 1);
            ops.remove(i);
            removed += 2;
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    removed
}

/// Returns `true` when an expression contains a nested call/conditional that may
/// allocate a temporary heap value needing deterministic cleanup before returning.
pub(crate) fn has_nested_call_or_branch(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Call { args, .. } => args.iter().any(|a| {
            matches!(
                a.kind,
                ExprKind::Call { .. }
                    | ExprKind::Switch { .. }
                    | ExprKind::JsonDecode { .. }
                    | ExprKind::Template(_)
                    | ExprKind::Binary { .. }
            )
        }),
        ExprKind::Switch { arms, .. } => {
            arms.iter().any(|arm| has_nested_call_or_branch(&arm.body))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifo_release_order_skips_borrowed_and_moved() {
        let mut plan = AnfPlan::default();
        plan.push("doc".into(), Type::String, Ownership::Borrowed);
        plan.push("json_tmp".into(), Type::String, Ownership::Temp);
        plan.push("resp_tmp".into(), Type::String, Ownership::Owned);
        plan.mark_moved("resp_tmp");

        assert_eq!(plan.release_indices(), vec![1]);
    }

    #[test]
    fn peephole_elides_adjacent_retain_release_pairs() {
        let mut ops = vec![
            ArcOp::Retain("a".into()),
            ArcOp::Retain("b".into()),
            ArcOp::Release("b".into()),
            ArcOp::Release("a".into()),
            ArcOp::Release("c".into()),
        ];
        let removed = elide_redundant_retain_release(&mut ops);
        assert_eq!(removed, 4);
        assert_eq!(ops, vec![ArcOp::Release("c".into())]);
    }
}
