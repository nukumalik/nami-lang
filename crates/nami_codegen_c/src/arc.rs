use super::*;

impl CGenerator {
    pub(super) fn type_has_heap(&self, ty: &Type) -> bool {
        let mut visited = HashSet::new();
        self.type_has_heap_inner(ty, &mut visited)
    }

    pub(super) fn type_has_heap_inner(&self, ty: &Type, visited: &mut HashSet<String>) -> bool {
        match ty {
            Type::String
            | Type::Error
            | Type::Array(_)
            | Type::Map(_, _)
            | Type::Weak(_)
            | Type::Fn(_, _) => true,
            Type::Nullable(inner) => self.type_has_heap_inner(inner, visited),
            Type::Tuple(elems) => elems.iter().any(|e| self.type_has_heap_inner(e, visited)),
            Type::Named(name) => {
                if self.ref_types.contains(name) {
                    return true;
                }
                if !visited.insert(name.clone()) {
                    return false;
                }
                if let Some(fields) = self.structs.get(name) {
                    return fields
                        .iter()
                        .any(|(_, fty)| self.type_has_heap_inner(fty, visited));
                }
                if let Some(uinfo) = self.unions.get(name) {
                    return uinfo.variants.iter().any(|v| {
                        v.fields
                            .iter()
                            .any(|(_, fty)| self.type_has_heap_inner(fty, visited))
                    });
                }
                false
            }
            _ => false,
        }
    }

    pub(super) fn needs_retain_after_emit_as(
        &self,
        expr: &Expr,
        actual: &Type,
        expected: &Type,
    ) -> bool {
        if !self.type_has_heap(expected) || !is_borrowed_expr(expr) {
            return false;
        }
        // `emit_expr_as` already retains/downgrades/loads when converting into Weak or Nullable.
        if matches!(expected, Type::Weak(_)) {
            return false;
        }
        if matches!(expected, Type::Nullable(_)) && actual != expected {
            return false;
        }
        true
    }

    pub(super) fn retain_expr_for_type(
        &self,
        ty: &Type,
        expr: &str,
    ) -> Result<String, CodegenError> {
        if !self.type_has_heap(ty) {
            return Ok(expr.to_string());
        }
        match ty {
            Type::String => Ok(format!("nami_str_retain({expr})")),
            Type::Array(_) | Type::Map(_, _) => Ok(format!("{}_clone({expr})", c_type_name(ty)?)),
            Type::Error
            | Type::Nullable(_)
            | Type::Weak(_)
            | Type::Tuple(_)
            | Type::Named(_)
            | Type::Fn(_, _) => Ok(format!("{}_retain({expr})", c_type_name(ty)?)),
            _ => Ok(expr.to_string()),
        }
    }

    pub(super) fn release_stmt_for_type(
        &self,
        ty: &Type,
        expr: &str,
    ) -> Result<Option<String>, CodegenError> {
        if !self.type_has_heap(ty) {
            return Ok(None);
        }
        match ty {
            Type::String => Ok(Some(format!("nami_str_release({expr});"))),
            Type::Array(_) | Type::Map(_, _) => {
                Ok(Some(format!("{}_free(&{expr});", c_type_name(ty)?)))
            }
            Type::Error
            | Type::Nullable(_)
            | Type::Weak(_)
            | Type::Tuple(_)
            | Type::Named(_)
            | Type::Fn(_, _) => Ok(Some(format!("{}_release(&{expr});", c_type_name(ty)?))),
            _ => Ok(None),
        }
    }

    pub(super) fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.owned_scopes.push(Vec::new());
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
        self.owned_scopes.pop();
    }

    pub(super) fn track_owned_var(&mut self, name: String, ty: Type) {
        if self.type_has_heap(&ty)
            && let Some(scope) = self.owned_scopes.last_mut()
        {
            scope.push((name, ty));
        }
    }

    pub(super) fn is_owned_var(&self, name: &str) -> bool {
        self.owned_scopes
            .iter()
            .rev()
            .any(|scope| scope.iter().any(|(v, _)| v == name))
    }

    pub(super) fn is_owned_in_top_scope(&self, name: &str) -> bool {
        self.owned_scopes
            .last()
            .is_some_and(|scope| scope.iter().any(|(v, _)| v == name))
    }

    pub(super) fn untrack_owned_in_top_scope(&mut self, name: &str) -> bool {
        if let Some(scope) = self.owned_scopes.last_mut()
            && let Some(pos) = scope.iter().rposition(|(v, _)| v == name)
        {
            scope.remove(pos);
            return true;
        }
        false
    }

    pub(super) fn emit_top_scope_releases(&mut self) {
        if let Some(vars) = self.owned_scopes.last().cloned() {
            for (v, ty) in vars.iter().rev() {
                if let Ok(Some(stmt)) = self.release_stmt_for_type(ty, v) {
                    self.write_indent();
                    writeln!(self.out, "{stmt}").unwrap();
                }
            }
        }
    }

    pub(super) fn emit_loop_releases(&mut self) {
        let Some(&marker) = self.loop_arc_markers.last() else {
            return;
        };
        let scopes = self.owned_scopes.clone();
        for scope in scopes[marker..].iter().rev() {
            for (v, ty) in scope.iter().rev() {
                if let Ok(Some(stmt)) = self.release_stmt_for_type(ty, v) {
                    self.write_indent();
                    writeln!(self.out, "{stmt}").unwrap();
                }
            }
        }
    }

    pub(super) fn emit_all_releases(&mut self, skip_var: Option<&str>) {
        let scopes = self.owned_scopes.clone();
        for scope in scopes.iter().rev() {
            for (v, ty) in scope.iter().rev() {
                if skip_var == Some(v.as_str()) {
                    continue;
                }
                if let Ok(Some(stmt)) = self.release_stmt_for_type(ty, v) {
                    self.write_indent();
                    writeln!(self.out, "{stmt}").unwrap();
                }
            }
        }
    }

    pub(super) fn define(&mut self, name: String, ty: Type) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, ty);
        }
    }

    pub(super) fn lookup(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }
}
