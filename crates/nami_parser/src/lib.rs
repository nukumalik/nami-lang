pub mod ast;

use std::fmt;

use ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, FunctionDecl, Item, Param,
    Program, Stmt, StructField, TemplatePart, TypeDecl, TypeExpr, TypeKind, UnaryOp,
};
use nami_lexer::{Lexer, Span, Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Parse error at {}:{}: {}",
            self.span.line, self.span.col, self.message
        )
    }
}

impl std::error::Error for ParseError {}

pub fn parse(src: &str) -> Result<Program, ParseError> {
    let tokens = Lexer::new(src).tokenize();
    Parser::new(tokens).parse_program()
}

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse_program(&mut self) -> Result<Program, ParseError> {
        let mut items = Vec::new();
        while !self.is_eof() {
            while self.eat(&TokenKind::Semicolon) {}
            if self.is_eof() {
                break;
            }
            items.push(self.parse_item()?);
        }
        Ok(Program { items })
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("lexer always emits Eof"))
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if !self.is_eof() {
            self.pos += 1;
        }
        tok
    }

    fn check(&self, kind: &TokenKind) -> bool {
        &self.peek().kind == kind
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, expected_desc: &str) -> Result<Token, ParseError> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            let tok = self.peek().clone();
            Err(ParseError {
                message: format!("expected {}, found {:?}", expected_desc, tok.kind),
                span: tok.span,
            })
        }
    }

    fn expect_ident(&mut self, context: &str) -> Result<(String, Span), ParseError> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::Ident(name) => Ok((name, tok.span)),
            other => Err(ParseError {
                message: format!("expected identifier for {}, found {:?}", context, other),
                span: tok.span,
            }),
        }
    }

    fn parse_item(&mut self) -> Result<Item, ParseError> {
        match &self.peek().kind {
            TokenKind::Function => Ok(Item::Function(self.parse_function()?)),
            TokenKind::Type => Ok(Item::TypeDecl(self.parse_type_decl()?)),
            other => Err(ParseError {
                message: format!("expected top-level declaration, found {:?}", other),
                span: self.peek().span,
            }),
        }
    }

    fn parse_type_decl(&mut self) -> Result<TypeDecl, ParseError> {
        let kw = self.expect(&TokenKind::Type, "`type`")?;
        let (name, _) = self.expect_ident("type name")?;
        self.expect(&TokenKind::Eq, "`=`")?;
        self.expect(&TokenKind::LBrace, "`{`")?;

        let mut fields = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
            if self.check(&TokenKind::RBrace) || self.is_eof() {
                break;
            }
            let (field_name, f_start) = self.expect_ident("field name")?;
            let (optional, immutable) = if self.eat(&TokenKind::Question) {
                (true, false)
            } else if self.eat(&TokenKind::Bang) {
                (false, true)
            } else {
                (false, false)
            };
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type()?;
            let span = f_start.merge(ty.span);
            fields.push(StructField {
                name: field_name,
                optional,
                immutable,
                ty,
                span,
            });
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
        }

        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(TypeDecl {
            name,
            fields,
            span: kw.span.merge(close.span),
        })
    }

    fn parse_function(&mut self) -> Result<FunctionDecl, ParseError> {
        let fn_tok = self.expect(&TokenKind::Function, "`function`")?;

        // Check for extension method syntax: `function Type.method(self, ...)`
        let (receiver, name) = match self.peek().kind.clone() {
            TokenKind::Int
            | TokenKind::Float
            | TokenKind::Bool
            | TokenKind::StringType => {
                let recv_ty = self.parse_type()?;
                self.expect(&TokenKind::Dot, "`.`")?;
                let (mname, _) = self.expect_ident("method name")?;
                (Some(recv_ty), mname)
            }
            TokenKind::Ident(first_name) => {
                let first_tok = self.advance();
                if self.eat(&TokenKind::Dot) {
                    let recv_ty = TypeExpr {
                        kind: TypeKind::Named(first_name),
                        span: first_tok.span,
                    };
                    let (mname, _) = self.expect_ident("method name")?;
                    (Some(recv_ty), mname)
                } else {
                    (None, first_name)
                }
            }
            other => {
                return Err(ParseError {
                    message: format!("expected function name, found {:?}", other),
                    span: self.peek().span,
                });
            }
        };

        self.expect(&TokenKind::LParen, "`(`")?;

        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let (param_name, param_start) = self.expect_ident("parameter name")?;
                let ty = if params.is_empty()
                    && param_name == "self"
                    && receiver.is_some()
                    && !self.check(&TokenKind::Colon)
                {
                    receiver.clone().unwrap()
                } else {
                    self.expect(&TokenKind::Colon, "`:`")?;
                    self.parse_type()?
                };
                let span = param_start.merge(ty.span);
                params.push(Param {
                    name: param_name,
                    ty,
                    span,
                });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
                if self.check(&TokenKind::RParen) {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;

        let return_type = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };

        let body = self.parse_block()?;
        let span = fn_tok.span.merge(body.span);

        Ok(FunctionDecl {
            receiver,
            name,
            params,
            return_type,
            body,
            span,
        })
    }

    fn parse_type(&mut self) -> Result<TypeExpr, ParseError> {
        let tok = self.advance();
        let mut ty = match tok.kind {
            TokenKind::Int => TypeExpr {
                kind: TypeKind::Int,
                span: tok.span,
            },
            TokenKind::Float => TypeExpr {
                kind: TypeKind::Float,
                span: tok.span,
            },
            TokenKind::Bool => TypeExpr {
                kind: TypeKind::Bool,
                span: tok.span,
            },
            TokenKind::StringType => TypeExpr {
                kind: TypeKind::String,
                span: tok.span,
            },
            TokenKind::Void => TypeExpr {
                kind: TypeKind::Void,
                span: tok.span,
            },
            TokenKind::ErrorType => TypeExpr {
                kind: TypeKind::Error,
                span: tok.span,
            },
            TokenKind::Ident(name) => TypeExpr {
                kind: TypeKind::Named(name),
                span: tok.span,
            },
            TokenKind::LBracket => {
                let mut elems = Vec::new();
                if !self.check(&TokenKind::RBracket) {
                    loop {
                        elems.push(self.parse_type()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        if self.check(&TokenKind::RBracket) {
                            break;
                        }
                    }
                }
                let end_tok = self.expect(&TokenKind::RBracket, "`]`")?;
                TypeExpr {
                    kind: TypeKind::Tuple(elems),
                    span: tok.span.merge(end_tok.span),
                }
            }
            other => {
                return Err(ParseError {
                    message: format!("expected type annotation, found {:?}", other),
                    span: tok.span,
                });
            }
        };

        // Support nullable suffix `T?`
        while self.check(&TokenKind::Question) {
            let q_tok = self.advance();
            let span = ty.span.merge(q_tok.span);
            ty = TypeExpr {
                kind: TypeKind::Nullable(Box::new(ty)),
                span,
            };
        }

        Ok(ty)
    }

    fn parse_block(&mut self) -> Result<Block, ParseError> {
        let open = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            while self.eat(&TokenKind::Semicolon) {}
            if self.check(&TokenKind::RBrace) || self.is_eof() {
                break;
            }
            stmts.push(self.parse_stmt()?);
        }
        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Block {
            stmts,
            span: open.span.merge(close.span),
        })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, ParseError> {
        match &self.peek().kind {
            TokenKind::Const => self.parse_var_decl(false),
            TokenKind::Let => self.parse_var_decl(true),
            TokenKind::Return => self.parse_return(),
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(),
            _ => {
                let expr = self.parse_expr(0)?;
                if self.eat(&TokenKind::Eq) {
                    let value = self.parse_expr(0)?;
                    let end = self.eat_optional_semicolon().unwrap_or(value.span);
                    let span = expr.span.merge(end);
                    Ok(Stmt::Assign {
                        target: expr,
                        value,
                        span,
                    })
                } else {
                    self.eat_optional_semicolon();
                    Ok(Stmt::Expr(expr))
                }
            }
        }
    }

    fn parse_var_decl(&mut self, mutable: bool) -> Result<Stmt, ParseError> {
        let kw = self.advance();
        let pattern = if self.eat(&TokenKind::LBracket) {
            let mut names = Vec::new();
            if !self.check(&TokenKind::RBracket) {
                loop {
                    let (name, _) = self.expect_ident("destructuring binding")?;
                    names.push(name);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    if self.check(&TokenKind::RBracket) {
                        break;
                    }
                }
            }
            self.expect(&TokenKind::RBracket, "`]`")?;
            BindingPattern::Tuple(names)
        } else {
            let (name, _) = self.expect_ident("variable name")?;
            BindingPattern::Ident(name)
        };

        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };

        self.expect(&TokenKind::Eq, "`=`")?;
        let value = self.parse_expr(0)?;
        let end = self.eat_optional_semicolon().unwrap_or(value.span);
        let span = kw.span.merge(end);

        Ok(Stmt::VarDecl {
            mutable,
            pattern,
            ty,
            value,
            span,
        })
    }

    fn parse_return(&mut self) -> Result<Stmt, ParseError> {
        let kw = self.advance();
        if self.check(&TokenKind::Semicolon) {
            let semi = self.advance();
            return Ok(Stmt::Return {
                value: None,
                span: kw.span.merge(semi.span),
            });
        }
        if self.check(&TokenKind::RBrace) || self.is_eof() {
            return Ok(Stmt::Return {
                value: None,
                span: kw.span,
            });
        }
        let value = self.parse_expr(0)?;
        let end = self.eat_optional_semicolon().unwrap_or(value.span);
        Ok(Stmt::Return {
            span: kw.span.merge(end),
            value: Some(value),
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, ParseError> {
        let kw = self.advance();
        self.expect(&TokenKind::LParen, "`(`")?;
        let condition = self.parse_expr(0)?;
        self.expect(&TokenKind::RParen, "`)`")?;
        let then_block = self.parse_block()?;

        let (else_branch, end_span) = if self.eat(&TokenKind::Else) {
            if self.check(&TokenKind::If) {
                let else_if = self.parse_if()?;
                let end = match &else_if {
                    Stmt::If { span, .. } => *span,
                    _ => then_block.span,
                };
                (Some(ElseBranch::If(Box::new(else_if))), end)
            } else {
                let else_block = self.parse_block()?;
                let end = else_block.span;
                (Some(ElseBranch::Block(else_block)), end)
            }
        } else {
            (None, then_block.span)
        };

        Ok(Stmt::If {
            condition,
            then_block,
            else_branch,
            span: kw.span.merge(end_span),
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, ParseError> {
        let kw = self.advance();
        self.expect(&TokenKind::LParen, "`(`")?;
        let condition = self.parse_expr(0)?;
        self.expect(&TokenKind::RParen, "`)`")?;
        let body = self.parse_block()?;
        let span = kw.span.merge(body.span);
        Ok(Stmt::While {
            condition,
            body,
            span,
        })
    }

    fn eat_optional_semicolon(&mut self) -> Option<Span> {
        if self.check(&TokenKind::Semicolon) {
            Some(self.advance().span)
        } else {
            None
        }
    }

    // Pratt parser for expressions
    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_prefix()?;

        loop {
            // Postfix operators: call `(...)`, member `.prop`, index `[expr]`
            match &self.peek().kind {
                TokenKind::LParen => {
                    self.advance();
                    let mut args = Vec::new();
                    if !self.check(&TokenKind::RParen) {
                        loop {
                            args.push(self.parse_expr(0)?);
                            if !self.eat(&TokenKind::Comma) {
                                break;
                            }
                            if self.check(&TokenKind::RParen) {
                                break;
                            }
                        }
                    }
                    let end = self.expect(&TokenKind::RParen, "`)`")?;
                    let span = lhs.span.merge(end.span);
                    lhs = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(lhs),
                            args,
                        },
                        span,
                    };
                    continue;
                }
                TokenKind::Dot => {
                    self.advance();
                    let (property, end_span) = self.expect_ident("member name")?;
                    let span = lhs.span.merge(end_span);
                    lhs = Expr {
                        kind: ExprKind::Member {
                            object: Box::new(lhs),
                            property,
                        },
                        span,
                    };
                    continue;
                }
                TokenKind::LBracket => {
                    self.advance();
                    let index = self.parse_expr(0)?;
                    let end = self.expect(&TokenKind::RBracket, "`]`")?;
                    let span = lhs.span.merge(end.span);
                    lhs = Expr {
                        kind: ExprKind::Index {
                            object: Box::new(lhs),
                            index: Box::new(index),
                        },
                        span,
                    };
                    continue;
                }
                _ => {}
            }

            // Infix binary operators
            let Some((op, l_bp, r_bp)) = infix_binding_power(&self.peek().kind) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            self.advance();
            let rhs = self.parse_expr(r_bp)?;
            let span = lhs.span.merge(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(lhs),
                    op,
                    right: Box::new(rhs),
                },
                span,
            };
        }

        Ok(lhs)
    }

    fn parse_prefix(&mut self) -> Result<Expr, ParseError> {
        let tok = self.advance();
        match tok.kind {
            TokenKind::IntLit(v) => Ok(Expr {
                kind: ExprKind::Int(v),
                span: tok.span,
            }),
            TokenKind::FloatLit(v) => Ok(Expr {
                kind: ExprKind::Float(v),
                span: tok.span,
            }),
            TokenKind::StringLit(v) => Ok(Expr {
                kind: ExprKind::String(v),
                span: tok.span,
            }),
            TokenKind::TemplateStart(head) => {
                let mut parts = Vec::new();
                if !head.is_empty() {
                    parts.push(TemplatePart::Literal(head));
                }
                loop {
                    let expr = self.parse_expr(0)?;
                    parts.push(TemplatePart::Expr(expr));
                    let next = self.advance();
                    match next.kind {
                        TokenKind::TemplateMiddle(mid) => {
                            if !mid.is_empty() {
                                parts.push(TemplatePart::Literal(mid));
                            }
                        }
                        TokenKind::TemplateEnd(tail) => {
                            if !tail.is_empty() {
                                parts.push(TemplatePart::Literal(tail));
                            }
                            return Ok(Expr {
                                kind: ExprKind::Template(parts),
                                span: tok.span.merge(next.span),
                            });
                        }
                        other => {
                            return Err(ParseError {
                                message: format!(
                                    "expected closing `` ` `` or continuation inside template string, found {:?}",
                                    other
                                ),
                                span: next.span,
                            });
                        }
                    }
                }
            }
            TokenKind::True => Ok(Expr {
                kind: ExprKind::Bool(true),
                span: tok.span,
            }),
            TokenKind::False => Ok(Expr {
                kind: ExprKind::Bool(false),
                span: tok.span,
            }),
            TokenKind::Null => Ok(Expr {
                kind: ExprKind::Null,
                span: tok.span,
            }),
            TokenKind::Ident(name) => Ok(Expr {
                kind: ExprKind::Ident(name),
                span: tok.span,
            }),
            // Allow `Error("msg")` constructor call syntax from the v0.1 spec
            TokenKind::ErrorType => Ok(Expr {
                kind: ExprKind::Ident("Error".to_string()),
                span: tok.span,
            }),
            TokenKind::Minus => {
                let expr = self.parse_expr(13)?;
                let span = tok.span.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Bang => {
                let expr = self.parse_expr(13)?;
                let span = tok.span.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::LParen => {
                let expr = self.parse_expr(0)?;
                self.expect(&TokenKind::RParen, "`)`")?;
                Ok(expr)
            }
            TokenKind::LBrace => {
                let mut entries = Vec::new();
                while !self.check(&TokenKind::RBrace) && !self.is_eof() {
                    while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
                    if self.check(&TokenKind::RBrace) || self.is_eof() {
                        break;
                    }
                    let (key, _) = self.expect_ident("object field name")?;
                    self.expect(&TokenKind::Colon, "`:`")?;
                    let value = self.parse_expr(0)?;
                    entries.push((key, value));
                    while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
                }
                let end = self.expect(&TokenKind::RBrace, "`}`")?;
                Ok(Expr {
                    kind: ExprKind::ObjectLit(entries),
                    span: tok.span.merge(end.span),
                })
            }
            TokenKind::LBracket => {
                let mut elems = Vec::new();
                if !self.check(&TokenKind::RBracket) {
                    loop {
                        elems.push(self.parse_expr(0)?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        if self.check(&TokenKind::RBracket) {
                            break;
                        }
                    }
                }
                let end = self.expect(&TokenKind::RBracket, "`]`")?;
                Ok(Expr {
                    kind: ExprKind::Tuple(elems),
                    span: tok.span.merge(end.span),
                })
            }
            other => Err(ParseError {
                message: format!("expected expression, found {:?}", other),
                span: tok.span,
            }),
        }
    }
}

fn infix_binding_power(kind: &TokenKind) -> Option<(BinaryOp, u8, u8)> {
    let entry = match kind {
        TokenKind::DoubleQuestion => (BinaryOp::Coalesce, 2, 1), // right-assoc
        TokenKind::OrOr => (BinaryOp::Or, 3, 4),
        TokenKind::AndAnd => (BinaryOp::And, 5, 6),
        TokenKind::EqEq => (BinaryOp::Eq, 7, 8),
        TokenKind::BangEq => (BinaryOp::NotEq, 7, 8),
        TokenKind::Lt => (BinaryOp::Lt, 9, 10),
        TokenKind::LtEq => (BinaryOp::LtEq, 9, 10),
        TokenKind::Gt => (BinaryOp::Gt, 9, 10),
        TokenKind::GtEq => (BinaryOp::GtEq, 9, 10),
        TokenKind::Plus => (BinaryOp::Add, 11, 12),
        TokenKind::Minus => (BinaryOp::Sub, 11, 12),
        TokenKind::Star => (BinaryOp::Mul, 13, 14),
        TokenKind::Slash => (BinaryOp::Div, 13, 14),
        TokenKind::Percent => (BinaryOp::Mod, 13, 14),
        _ => return None,
    };
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hello_nm() {
        let src = r#"
function add(a: int, b: int): int {
  return a + b;
}

function main(): void {
  const sum = add(10, 32);
  println(sum);
}
"#;
        let program = parse(src).expect("should parse hello.nm");
        assert_eq!(program.items.len(), 2);

        let Item::Function(add_fn) = &program.items[0] else {
            panic!("expected function item");
        };
        assert_eq!(add_fn.name, "add");
        assert_eq!(add_fn.params.len(), 2);
        assert_eq!(add_fn.return_type.as_ref().unwrap().kind, TypeKind::Int);
        assert!(matches!(add_fn.body.stmts[0], Stmt::Return { .. }));

        let Item::Function(main_fn) = &program.items[1] else {
            panic!("expected function item");
        };
        assert_eq!(main_fn.name, "main");
        assert_eq!(main_fn.return_type.as_ref().unwrap().kind, TypeKind::Void);
        assert_eq!(main_fn.body.stmts.len(), 2);
    }

    #[test]
    fn parses_go_style_error_handling() {
        let src = r#"
function parseAge(input: string): [int, Error?] {
  const n = toInt(input);
  if (n == null) {
    return [0, Error("angka tidak valid")];
  }
  return [n, null];
}

function main(): void {
  const [age, err] = parseAge("25");
  if (err != null) {
    println(err.message);
    return;
  }
  println(age);
}
"#;
        let program = parse(src).expect("should parse Go-style error handling");
        assert_eq!(program.items.len(), 2);

        let Item::Function(parse_age) = &program.items[0] else {
            panic!("expected function item");
        };
        let ret = &parse_age.return_type.as_ref().unwrap().kind;
        let TypeKind::Tuple(elems) = ret else {
            panic!("expected tuple return type, got {:?}", ret);
        };
        assert_eq!(elems.len(), 2);
        assert_eq!(elems[0].kind, TypeKind::Int);
        assert!(matches!(
            &elems[1].kind,
            TypeKind::Nullable(inner) if inner.kind == TypeKind::Error
        ));

        let Item::Function(main_fn) = &program.items[1] else {
            panic!("expected function item");
        };
        assert!(matches!(
            &main_fn.body.stmts[0],
            Stmt::VarDecl {
                mutable: false,
                pattern: BindingPattern::Tuple(names),
                ..
            } if names == &vec!["age".to_string(), "err".to_string()]
        ));
    }

    #[test]
    fn respects_operator_precedence() {
        let src = r#"
function calc(): int {
  return 1 + 2 * 3;
}
"#;
        let program = parse(src).expect("should parse");
        let Item::Function(f) = &program.items[0] else {
            panic!("expected function item");
        };
        let Stmt::Return { value: Some(expr), .. } = &f.body.stmts[0] else {
            panic!("expected return expression");
        };
        let ExprKind::Binary { op, left, right } = &expr.kind else {
            panic!("expected binary expr");
        };
        assert_eq!(*op, BinaryOp::Add);
        assert!(matches!(left.kind, ExprKind::Int(1)));
        assert!(matches!(
            &right.kind,
            ExprKind::Binary { op: BinaryOp::Mul, .. }
        ));
    }

    #[test]
    fn reports_error_with_location() {
        let err = parse("function broken( { }").unwrap_err();
        assert_eq!(err.span.line, 1);
        assert!(err.message.contains("identifier"));
    }

    #[test]
    fn parses_template_string_expression() {
        let src = r#"
function greeting(name: string): string {
  return `Hello, ${name}!`;
}
"#;
        let program = parse(src).expect("should parse template string");
        let Item::Function(f) = &program.items[0] else {
            panic!("expected function item");
        };
        let Stmt::Return { value: Some(expr), .. } = &f.body.stmts[0] else {
            panic!("expected return expression");
        };
        let ExprKind::Template(parts) = &expr.kind else {
            panic!("expected template expr, got {:?}", expr.kind);
        };
        assert_eq!(parts.len(), 3);
        assert!(matches!(&parts[0], TemplatePart::Literal(s) if s == "Hello, "));
        assert!(matches!(&parts[1], TemplatePart::Expr(e) if matches!(&e.kind, ExprKind::Ident(n) if n == "name")));
        assert!(matches!(&parts[2], TemplatePart::Literal(s) if s == "!"));
    }

    #[test]
    fn supports_optional_semicolons_and_go_style_rules() {
        let ok = r#"
function add(a: int, b: int): int {
  return a + b
}

function main(): void {
  const x = add(
    10,
    32
  )
  let y = 1; y = y + 1
  if (y == 2) {
    println(x)
  } else {
    println(0)
  }
}
"#;
        assert!(parse(ok).is_ok());

        // `return\n42` splits into empty return followed by expression 42
        let split_return = parse("function f(): void {\n  return\n  42\n}").unwrap();
        let Item::Function(f) = &split_return.items[0] else {
            panic!("expected function item");
        };
        assert_eq!(f.body.stmts.len(), 2);
        assert!(matches!(f.body.stmts[0], Stmt::Return { value: None, .. }));

        // `}\nelse {` is rejected (must be `} else {` like Go)
        let bad_else = "function f(ok: bool): void {\n  if (ok) {\n    println(1)\n  }\n  else {\n    println(2)\n  }\n}";
        assert!(parse(bad_else).is_err());
    }

    #[test]
    fn parses_type_struct_and_object_literal() {
        let src = r#"
type User = {
  id: int
  name: string
  email?: string
}

function makeUser(): User {
  const u: User = {
    id: 1,
    name: "Nami",
    email: null
  }
  return u
}
"#;
        let program = parse(src).expect("should parse struct and object literal");
        assert_eq!(program.items.len(), 2);
        let Item::TypeDecl(td) = &program.items[0] else {
            panic!("expected TypeDecl");
        };
        assert_eq!(td.name, "User");
        assert_eq!(td.fields.len(), 3);
        assert!(td.fields[2].optional);
    }

    #[test]
    fn parses_immutable_field_and_methods() {
        let src = r#"
type User = {
  id!: int
  name: string
  email?: string
}

function User.greeting(self): string {
  return `Hello, ${self.name}`
}

function int.double(self): int {
  return self * 2
}
"#;
        let program = parse(src).expect("should parse immutable field and methods");
        let Item::TypeDecl(td) = &program.items[0] else {
            panic!("expected TypeDecl");
        };
        assert!(td.fields[0].immutable);
        assert!(!td.fields[1].immutable);
        assert!(td.fields[2].optional);

        let Item::Function(m1) = &program.items[1] else {
            panic!("expected method");
        };
        assert_eq!(m1.name, "greeting");
        assert!(matches!(
            m1.receiver.as_ref().unwrap().kind,
            TypeKind::Named(ref n) if n == "User"
        ));
        assert_eq!(m1.params[0].name, "self");

        let Item::Function(m2) = &program.items[2] else {
            panic!("expected primitive method");
        };
        assert_eq!(m2.name, "double");
        assert_eq!(m2.receiver.as_ref().unwrap().kind, TypeKind::Int);
    }
}
