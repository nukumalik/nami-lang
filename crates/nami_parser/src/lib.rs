pub mod ast;

use std::fmt;

use ast::{
    BinaryOp, BindingPattern, Block, ElseBranch, Expr, ExprKind, ExternBlockDecl, ExternFnDecl,
    FunctionDecl, ImportCDecl, ImportDecl, InterfaceDecl, InterfaceMethod, Item, Param, Program,
    Stmt, StructField, SwitchArm, SwitchPattern, TagValue, TemplatePart, TestDecl, TypeDecl,
    TypeExpr, TypeKind, TypeParam, UnaryOp, UnionDecl, UnionVariant,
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
    Parser::new_with_src(tokens, src).parse_program()
}

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    src: Option<String>,
    pending_gt: bool,
    last_gt_span: Span,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self::new_inner(tokens, None)
    }

    pub fn new_with_src(tokens: Vec<Token>, src: &str) -> Self {
        Self::new_inner(tokens, Some(src.to_string()))
    }

    fn new_inner(mut tokens: Vec<Token>, src: Option<String>) -> Self {
        if !matches!(tokens.last().map(|t| &t.kind), Some(TokenKind::Eof)) {
            tokens.push(Token {
                kind: TokenKind::Eof,
                span: Span {
                    line: 1,
                    col: 1,
                    start: 0,
                    end: 0,
                },
            });
        }
        Self {
            tokens,
            pos: 0,
            src,
            pending_gt: false,
            last_gt_span: Span {
                line: 1,
                col: 1,
                start: 0,
                end: 0,
            },
        }
    }

    fn check_gt_in_type(&self) -> bool {
        self.pending_gt || self.check(&TokenKind::Gt) || self.check(&TokenKind::Shr)
    }

    fn expect_gt_in_type(&mut self) -> Result<Span, ParseError> {
        if self.pending_gt {
            self.pending_gt = false;
            return Ok(self.last_gt_span);
        }
        if self.check(&TokenKind::Gt) {
            return Ok(self.advance().span);
        }
        if self.check(&TokenKind::Shr) {
            let tok = self.advance();
            self.pending_gt = true;
            self.last_gt_span = tok.span;
            return Ok(tok.span);
        }
        let tok = self.peek().clone();
        Err(ParseError {
            message: format!("expected `>`, found {:?}", tok.kind),
            span: tok.span,
        })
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
        if self.check(&TokenKind::Import) {
            return self.parse_import_or_import_c();
        }
        if self.check(&TokenKind::Test) {
            return Ok(Item::TestDecl(self.parse_test()?));
        }
        let exported = self.eat(&TokenKind::Export);
        match &self.peek().kind {
            TokenKind::Async => {
                self.advance();
                Ok(Item::Function(self.parse_function(exported, true)?))
            }
            TokenKind::Function => Ok(Item::Function(self.parse_function(exported, false)?)),
            TokenKind::Ref => {
                let ref_tok = self.advance();
                self.parse_type_or_union(exported, Some(ref_tok.span))
            }
            TokenKind::Type => self.parse_type_or_union(exported, None),
            TokenKind::Interface => Ok(Item::InterfaceDecl(self.parse_interface(exported)?)),
            TokenKind::Extern => Ok(Item::ExternBlock(self.parse_extern(exported)?)),
            other => Err(ParseError {
                message: format!("expected top-level declaration, found {:?}", other),
                span: self.peek().span,
            }),
        }
    }

    fn parse_extern(&mut self, exported: bool) -> Result<ExternBlockDecl, ParseError> {
        let kw = self.expect(&TokenKind::Extern, "`extern`")?;
        let abi_tok = self.advance();
        let abi = match abi_tok.kind {
            TokenKind::StringLit(s) => s,
            other => {
                return Err(ParseError {
                    message: format!(
                        "expected ABI string literal (e.g. \"C\"), found {:?}",
                        other
                    ),
                    span: abi_tok.span,
                });
            }
        };
        if abi != "C" {
            return Err(ParseError {
                message: format!("unsupported extern ABI `\"{abi}\"` (only `\"C\"` is supported)"),
                span: abi_tok.span,
            });
        }

        if self.check(&TokenKind::Function) {
            let fn_decl = self.parse_extern_fn(exported)?;
            let span = kw.span.merge(fn_decl.span);
            return Ok(ExternBlockDecl {
                abi,
                header: None,
                link: None,
                functions: vec![fn_decl],
                span,
            });
        }

        self.expect(&TokenKind::LBrace, "`{` or `function`")?;
        let mut header: Option<String> = None;
        let mut link: Option<String> = None;
        let mut functions = Vec::new();

        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
            if self.check(&TokenKind::RBrace) || self.is_eof() {
                break;
            }
            if self.check(&TokenKind::Export) || self.check(&TokenKind::Function) {
                let fn_exported = self.eat(&TokenKind::Export) || exported;
                functions.push(self.parse_extern_fn(fn_exported)?);
            } else {
                let (key, kspan) = self.expect_ident("extern metadata key (`header` or `link`)")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                let val_tok = self.advance();
                let val = match val_tok.kind {
                    TokenKind::StringLit(s) => s,
                    other => {
                        return Err(ParseError {
                            message: format!(
                                "expected string literal for extern `{key}`, found {:?}",
                                other
                            ),
                            span: val_tok.span,
                        });
                    }
                };
                match key.as_str() {
                    "header" => {
                        if header.is_some() {
                            return Err(ParseError {
                                message: "duplicate `header` in extern \"C\" block".to_string(),
                                span: kspan,
                            });
                        }
                        if val.is_empty()
                            || val.contains("..")
                            || val.chars().any(|c| {
                                c.is_whitespace()
                                    || c.is_control()
                                    || matches!(c, '"' | '\'' | '<' | '>' | '\\')
                            })
                        {
                            return Err(ParseError {
                                message: format!("invalid C header path `{val}` in extern block"),
                                span: val_tok.span,
                            });
                        }
                        header = Some(val);
                    }
                    "link" => {
                        if link.is_some() {
                            return Err(ParseError {
                                message: "duplicate `link` in extern \"C\" block".to_string(),
                                span: kspan,
                            });
                        }
                        if val.is_empty()
                            || val.starts_with('-')
                            || !val.chars().all(|c| {
                                c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-')
                            })
                        {
                            return Err(ParseError {
                                message: format!(
                                    "invalid link library name `{val}` in extern block"
                                ),
                                span: val_tok.span,
                            });
                        }
                        link = Some(val);
                    }
                    other => {
                        return Err(ParseError {
                            message: format!(
                                "unknown extern \"C\" metadata key `{other}` (expected `header` or `link`)"
                            ),
                            span: kspan,
                        });
                    }
                }
            }
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
        }

        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ExternBlockDecl {
            abi,
            header,
            link,
            functions,
            span: kw.span.merge(close.span),
        })
    }

    fn parse_extern_fn(&mut self, exported: bool) -> Result<ExternFnDecl, ParseError> {
        let kw = self.expect(&TokenKind::Function, "`function`")?;
        let (name, _) = self.expect_ident("extern function name")?;
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        while !self.check(&TokenKind::RParen) && !self.is_eof() {
            let (pname, pspan) = self.expect_ident("parameter name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type()?;
            let span = pspan.merge(ty.span);
            params.push(Param {
                name: pname,
                ty,
                is_view: false,
                span,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let rparen = self.expect(&TokenKind::RParen, "`)`")?;
        let return_type = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        if self.check(&TokenKind::LBrace) {
            return Err(ParseError {
                message: "extern \"C\" function declaration cannot have a body".to_string(),
                span: self.peek().span,
            });
        }
        let end = return_type.as_ref().map(|t| t.span).unwrap_or(rparen.span);
        let semi_end = self.eat_optional_semicolon().unwrap_or(end);
        Ok(ExternFnDecl {
            exported,
            name,
            params,
            return_type,
            span: kw.span.merge(semi_end),
        })
    }

    fn parse_test(&mut self) -> Result<TestDecl, ParseError> {
        let kw = self.expect(&TokenKind::Test, "`test`")?;
        let name_tok = self.advance();
        let name = match name_tok.kind {
            TokenKind::StringLit(s) => s,
            other => {
                return Err(ParseError {
                    message: format!("expected test name string literal, found {:?}", other),
                    span: name_tok.span,
                });
            }
        };
        let body = self.parse_block()?;
        let end = body.span;
        Ok(TestDecl {
            name,
            body,
            span: kw.span.merge(end),
        })
    }

    fn parse_import_or_import_c(&mut self) -> Result<Item, ParseError> {
        let kw = self.expect(&TokenKind::Import, "`import`")?;
        if matches!(&self.peek().kind, TokenKind::Ident(s) if s == "c") {
            let _c_tok = self.advance();
            let header_tok = self.advance();
            let header = match header_tok.kind {
                TokenKind::StringLit(s) => s,
                other => {
                    return Err(ParseError {
                        message: format!("expected C header path string, found {:?}", other),
                        span: header_tok.span,
                    });
                }
            };
            let mut alias = None;
            let mut link = None;
            let mut end = header_tok.span;
            if matches!(&self.peek().kind, TokenKind::Ident(s) if s == "as") {
                let _ = self.advance();
                let (name, span) = self.expect_ident("C import namespace alias")?;
                alias = Some(name);
                end = span;
            }
            if matches!(&self.peek().kind, TokenKind::Ident(s) if s == "link") {
                let _ = self.advance();
                let lib_tok = self.advance();
                match lib_tok.kind {
                    TokenKind::StringLit(s) => {
                        link = Some(s);
                        end = lib_tok.span;
                    }
                    other => {
                        return Err(ParseError {
                            message: format!(
                                "expected library name string after `link`, found {:?}",
                                other
                            ),
                            span: lib_tok.span,
                        });
                    }
                }
            }
            let end = self.eat_optional_semicolon().unwrap_or(end);
            return Ok(Item::ImportC(ImportCDecl {
                header,
                alias,
                link,
                span: kw.span.merge(end),
            }));
        }
        Ok(Item::Import(self.parse_import_after_kw(kw.span)?))
    }

    fn parse_import_after_kw(&mut self, kw_span: Span) -> Result<ImportDecl, ParseError> {
        let mut names = Vec::new();
        let mut namespace = None;
        if self.eat(&TokenKind::Star) {
            let (as_kw, as_span) = self.expect_ident("`as`")?;
            if as_kw != "as" {
                return Err(ParseError {
                    message: format!("expected `as` after `*` in import, found `{as_kw}`"),
                    span: as_span,
                });
            }
            let (ns, _) = self.expect_ident("namespace alias")?;
            namespace = Some(ns);
        } else {
            self.expect(&TokenKind::LBrace, "`{`")?;
            while !self.check(&TokenKind::RBrace) && !self.is_eof() {
                while self.eat(&TokenKind::Comma) {}
                if self.check(&TokenKind::RBrace) {
                    break;
                }
                let (name, _) = self.expect_ident("imported symbol name")?;
                names.push(name);
                while self.eat(&TokenKind::Comma) {}
            }
            self.expect(&TokenKind::RBrace, "`}`")?;
        }
        self.expect(&TokenKind::From, "`from`")?;
        let path_tok = self.advance();
        let path = match path_tok.kind {
            TokenKind::StringLit(s) => s,
            other => {
                return Err(ParseError {
                    message: format!("expected module path string, found {:?}", other),
                    span: path_tok.span,
                });
            }
        };
        let end = self.eat_optional_semicolon().unwrap_or(path_tok.span);
        Ok(ImportDecl {
            names,
            namespace,
            path,
            span: kw_span.merge(end),
        })
    }

    fn parse_interface(&mut self, exported: bool) -> Result<InterfaceDecl, ParseError> {
        let kw = self.expect(&TokenKind::Interface, "`interface`")?;
        let (name, _) = self.expect_ident("interface name")?;
        self.expect(&TokenKind::LBrace, "`{`")?;

        let mut fields = Vec::new();
        let mut methods = Vec::new();

        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
            if self.check(&TokenKind::RBrace) || self.is_eof() {
                break;
            }
            let (member_name, m_start) = self.expect_ident("interface member name")?;
            if self.eat(&TokenKind::LParen) {
                let mut params = Vec::new();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        let (p_name, p_start) = self.expect_ident("parameter name")?;
                        if params.is_empty() && p_name == "self" && !self.check(&TokenKind::Colon) {
                            // receiver `self` is implicit
                        } else {
                            self.expect(&TokenKind::Colon, "`:`")?;
                            let p_ty = self.parse_type()?;
                            let p_span = p_start.merge(p_ty.span);
                            params.push(Param {
                                name: p_name,
                                ty: p_ty,
                                is_view: false,
                                span: p_span,
                            });
                        }
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        if self.check(&TokenKind::RParen) {
                            break;
                        }
                    }
                }
                let rp = self.expect(&TokenKind::RParen, "`)`")?;
                let (return_type, end_span) = if self.eat(&TokenKind::Colon) {
                    let rt = self.parse_type()?;
                    let s = rt.span;
                    (Some(rt), s)
                } else {
                    (None, rp.span)
                };
                methods.push(InterfaceMethod {
                    name: member_name,
                    params,
                    return_type,
                    span: m_start.merge(end_span),
                });
            } else {
                self.expect(&TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                fields.push((member_name, ty));
            }
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
        }

        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(InterfaceDecl {
            exported,
            name,
            fields,
            methods,
            span: kw.span.merge(close.span),
        })
    }

    fn parse_type_params(&mut self) -> Result<Vec<TypeParam>, ParseError> {
        if !self.eat(&TokenKind::Lt) {
            return Ok(Vec::new());
        }
        let mut params = Vec::new();
        loop {
            let (name, start_span) = self.expect_ident("type parameter name")?;
            let (bound, end_span) = if self.eat(&TokenKind::Colon) {
                let (b, bspan) = self.expect_ident("interface bound name")?;
                (Some(b), bspan)
            } else {
                (None, start_span)
            };
            params.push(TypeParam {
                name,
                bound,
                span: start_span.merge(end_span),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            if self.check(&TokenKind::Gt) {
                break;
            }
        }
        self.expect(&TokenKind::Gt, "`>`")?;
        Ok(params)
    }

    fn parse_type_or_union(
        &mut self,
        exported: bool,
        ref_span: Option<Span>,
    ) -> Result<Item, ParseError> {
        let kw = self.expect(&TokenKind::Type, "`type`")?;
        let is_ref = ref_span.is_some();
        let decl_start = ref_span.unwrap_or(kw.span);
        let (name, _) = self.expect_ident("type name")?;
        let type_params = self.parse_type_params()?;
        self.expect(&TokenKind::Eq, "`=`")?;

        // Leading `|` always indicates a discriminated union declaration
        if self.eat(&TokenKind::Pipe) {
            if is_ref {
                return Err(ParseError {
                    message: "`ref type` is only supported for struct types, not unions"
                        .to_string(),
                    span: decl_start.merge(kw.span),
                });
            }
            return self.parse_union_variants(exported, decl_start, name);
        }

        // Peek inside `{ ... }` by parsing fields/tags cleanly:
        // If we encounter `|` after the first `{ ... }`, or any field has a literal tag (`true`/`false`/string),
        // treat this declaration as a discriminated union.
        let open = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut struct_fields: Vec<StructField> = Vec::new();
        let mut union_tag: Option<(String, TagValue)> = None;
        let mut union_fields: Vec<(String, TypeExpr)> = Vec::new();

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

            // Detect literal discriminant tag (`ok: true`, `ok: false`, `kind: "loading"`)
            let tag_val = match self.peek().kind.clone() {
                TokenKind::True => {
                    self.advance();
                    Some(TagValue::Bool(true))
                }
                TokenKind::False => {
                    self.advance();
                    Some(TagValue::Bool(false))
                }
                TokenKind::StringLit(s) => {
                    self.advance();
                    Some(TagValue::String(s))
                }
                _ => None,
            };

            if let Some(tv) = tag_val {
                if union_tag.is_some() {
                    return Err(ParseError {
                        message: "union variant can only have one literal tag field".to_string(),
                        span: f_start,
                    });
                }
                union_tag = Some((field_name, tv));
            } else {
                let ty = self.parse_type()?;
                let span = f_start.merge(ty.span);
                union_fields.push((field_name.clone(), ty.clone()));
                struct_fields.push(StructField {
                    name: field_name,
                    optional,
                    immutable,
                    ty,
                    span,
                });
            }
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
        }

        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        if let Some((tag_field, tag_value)) = union_tag {
            if is_ref {
                return Err(ParseError {
                    message: "`ref type` is only supported for struct types, not unions"
                        .to_string(),
                    span: decl_start.merge(close.span),
                });
            }
            let mut variants = vec![UnionVariant {
                tag_field,
                tag_value,
                fields: union_fields,
                span: open.span.merge(close.span),
            }];
            loop {
                self.skip_semis_before_pipe();
                if !self.eat(&TokenKind::Pipe) {
                    break;
                }
                variants.push(self.parse_union_variant()?);
            }
            let end_span = variants.last().map(|v| v.span).unwrap_or(close.span);
            Ok(Item::UnionDecl(UnionDecl {
                exported,
                name,
                variants,
                span: decl_start.merge(end_span),
            }))
        } else {
            Ok(Item::TypeDecl(TypeDecl {
                exported,
                is_ref,
                name,
                type_params,
                fields: struct_fields,
                span: decl_start.merge(close.span),
            }))
        }
    }

    fn skip_semis_before_pipe(&mut self) {
        let mut idx = self.pos;
        while idx < self.tokens.len() && self.tokens[idx].kind == TokenKind::Semicolon {
            idx += 1;
        }
        if idx < self.tokens.len() && self.tokens[idx].kind == TokenKind::Pipe {
            self.pos = idx;
        }
    }

    fn parse_union_variants(
        &mut self,
        exported: bool,
        kw_span: Span,
        name: String,
    ) -> Result<Item, ParseError> {
        let mut variants = Vec::new();
        variants.push(self.parse_union_variant()?);
        loop {
            self.skip_semis_before_pipe();
            if !self.eat(&TokenKind::Pipe) {
                break;
            }
            variants.push(self.parse_union_variant()?);
        }
        let end_span = variants.last().map(|v| v.span).unwrap_or(kw_span);
        Ok(Item::UnionDecl(UnionDecl {
            exported,
            name,
            variants,
            span: kw_span.merge(end_span),
        }))
    }

    fn parse_union_variant(&mut self) -> Result<UnionVariant, ParseError> {
        let open = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut tag: Option<(String, TagValue)> = None;
        let mut fields = Vec::new();

        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
            if self.check(&TokenKind::RBrace) || self.is_eof() {
                break;
            }
            let (field_name, f_start) = self.expect_ident("variant field name")?;
            self.expect(&TokenKind::Colon, "`:`")?;

            let tag_val = match self.peek().kind.clone() {
                TokenKind::True => {
                    self.advance();
                    Some(TagValue::Bool(true))
                }
                TokenKind::False => {
                    self.advance();
                    Some(TagValue::Bool(false))
                }
                TokenKind::StringLit(s) => {
                    self.advance();
                    Some(TagValue::String(s))
                }
                _ => None,
            };

            if let Some(tv) = tag_val {
                if tag.is_some() {
                    return Err(ParseError {
                        message: "union variant can only have one literal tag field".to_string(),
                        span: f_start,
                    });
                }
                tag = Some((field_name, tv));
            } else {
                let ty = self.parse_type()?;
                fields.push((field_name, ty));
            }
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
        }

        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        let Some((tag_field, tag_value)) = tag else {
            return Err(ParseError {
                message: "union variant must include a literal tag field (e.g. `ok: true` or `kind: \"ok\"`)".to_string(),
                span: open.span.merge(close.span),
            });
        };

        Ok(UnionVariant {
            tag_field,
            tag_value,
            fields,
            span: open.span.merge(close.span),
        })
    }

    fn parse_function(
        &mut self,
        exported: bool,
        is_async: bool,
    ) -> Result<FunctionDecl, ParseError> {
        let fn_tok = self.expect(&TokenKind::Function, "`function`")?;

        // Check for extension method syntax: `function Type.method(self, ...)`
        let (receiver, name) = match self.peek().kind.clone() {
            TokenKind::Int | TokenKind::Float | TokenKind::Bool | TokenKind::StringType => {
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

        let type_params = if receiver.is_none() {
            self.parse_type_params()?
        } else {
            Vec::new()
        };

        self.expect(&TokenKind::LParen, "`(`")?;

        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let (param_name, param_start) = self.expect_ident("parameter name")?;
                let mut is_view = false;
                let ty = if params.is_empty()
                    && param_name == "self"
                    && receiver.is_some()
                    && !self.check(&TokenKind::Colon)
                {
                    receiver.clone().unwrap()
                } else {
                    self.expect(&TokenKind::Colon, "`:`")?;
                    if matches!(&self.peek().kind, TokenKind::Ident(s) if s == "view") {
                        let _ = self.advance();
                        is_view = true;
                    }
                    self.parse_type()?
                };
                let span = param_start.merge(ty.span);
                params.push(Param {
                    name: param_name,
                    ty,
                    is_view,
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
            exported,
            is_async,
            receiver,
            name,
            type_params,
            params,
            return_type,
            body,
            span,
        })
    }

    fn try_parse_fn_type(&mut self, start_span: Span) -> Result<TypeExpr, ParseError> {
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                params.push(self.parse_type()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
                if self.check(&TokenKind::RParen) {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        self.expect(&TokenKind::Arrow, "`=>`")?;
        let ret = self.parse_type()?;
        let span = start_span.merge(ret.span);
        Ok(TypeExpr {
            kind: TypeKind::Fn(params, Box::new(ret)),
            span,
        })
    }

    fn try_parse_closure(&mut self, start_span: Span) -> Option<Expr> {
        let saved = self.pos;
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            loop {
                let TokenKind::Ident(pname) = self.peek().kind.clone() else {
                    self.pos = saved;
                    return None;
                };
                let ptok = self.advance();
                if !self.eat(&TokenKind::Colon) {
                    self.pos = saved;
                    return None;
                }
                let Ok(pty) = self.parse_type() else {
                    self.pos = saved;
                    return None;
                };
                let pspan = ptok.span.merge(pty.span);
                params.push(Param {
                    name: pname,
                    ty: pty,
                    is_view: false,
                    span: pspan,
                });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
                if self.check(&TokenKind::RParen) {
                    break;
                }
            }
        }
        if !self.eat(&TokenKind::RParen) {
            self.pos = saved;
            return None;
        }
        let return_type = if self.eat(&TokenKind::Colon) {
            match self.parse_type() {
                Ok(rt) => Some(rt),
                Err(_) => {
                    self.pos = saved;
                    return None;
                }
            }
        } else {
            None
        };
        if !self.eat(&TokenKind::Arrow) {
            self.pos = saved;
            return None;
        }
        let body = if self.check(&TokenKind::LBrace) {
            match self.parse_block() {
                Ok(b) => b,
                Err(_) => {
                    self.pos = saved;
                    return None;
                }
            }
        } else {
            match self.parse_expr(0) {
                Ok(e) => {
                    let s = e.span;
                    Block {
                        stmts: vec![Stmt::Return {
                            value: Some(e),
                            span: s,
                        }],
                        span: s,
                    }
                }
                Err(_) => {
                    self.pos = saved;
                    return None;
                }
            }
        };
        let end = body.span;
        Some(Expr {
            kind: ExprKind::Closure {
                params,
                return_type,
                body,
            },
            span: start_span.merge(end),
        })
    }

    fn parse_type(&mut self) -> Result<TypeExpr, ParseError> {
        if matches!(self.peek().kind, TokenKind::Weak) {
            let weak_tok = self.advance();
            let inner = self.parse_type()?;
            let span = weak_tok.span.merge(inner.span);
            let target = match inner.kind {
                TypeKind::Nullable(t) => *t,
                _ => inner,
            };
            return Ok(TypeExpr {
                kind: TypeKind::Weak(Box::new(target)),
                span,
            });
        }
        let tok = self.advance();
        let mut ty = match tok.kind {
            TokenKind::Int => TypeExpr {
                kind: TypeKind::Int,
                span: tok.span,
            },
            TokenKind::I32 => TypeExpr {
                kind: TypeKind::I32,
                span: tok.span,
            },
            TokenKind::U8 => TypeExpr {
                kind: TypeKind::U8,
                span: tok.span,
            },
            TokenKind::U32 => TypeExpr {
                kind: TypeKind::U32,
                span: tok.span,
            },
            TokenKind::U64 => TypeExpr {
                kind: TypeKind::U64,
                span: tok.span,
            },
            TokenKind::Float => TypeExpr {
                kind: TypeKind::Float,
                span: tok.span,
            },
            TokenKind::F32 => TypeExpr {
                kind: TypeKind::F32,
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
            TokenKind::Ptr => TypeExpr {
                kind: TypeKind::Ptr,
                span: tok.span,
            },
            TokenKind::ErrorType => TypeExpr {
                kind: TypeKind::Error,
                span: tok.span,
            },
            TokenKind::Ident(name) if name == "Map" && self.check(&TokenKind::Lt) => {
                self.advance(); // consume `<`
                let key_ty = self.parse_type()?;
                self.expect(&TokenKind::Comma, "`,`")?;
                let val_ty = self.parse_type()?;
                let end_span = self.expect_gt_in_type()?;
                TypeExpr {
                    kind: TypeKind::Map(Box::new(key_ty), Box::new(val_ty)),
                    span: tok.span.merge(end_span),
                }
            }
            TokenKind::Ident(name) if name == "Promise" && self.check(&TokenKind::Lt) => {
                self.advance(); // consume `<`
                let inner_ty = self.parse_type()?;
                let end_span = self.expect_gt_in_type()?;
                TypeExpr {
                    kind: TypeKind::Promise(Box::new(inner_ty)),
                    span: tok.span.merge(end_span),
                }
            }
            TokenKind::Ident(name)
                if name != "Map" && name != "Promise" && self.check(&TokenKind::Lt) =>
            {
                self.advance(); // consume `<`
                let mut type_args = Vec::new();
                loop {
                    type_args.push(self.parse_type()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    if self.check_gt_in_type() {
                        break;
                    }
                }
                let end_span = self.expect_gt_in_type()?;
                TypeExpr {
                    kind: TypeKind::Generic(name, type_args),
                    span: tok.span.merge(end_span),
                }
            }
            TokenKind::Ident(name) if self.check(&TokenKind::Dot) => {
                self.advance(); // consume `.`
                let (member, end_span) = self.expect_ident("qualified type name")?;
                TypeExpr {
                    kind: TypeKind::Qualified {
                        namespace: name,
                        name: member,
                    },
                    span: tok.span.merge(end_span),
                }
            }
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
            TokenKind::LParen => {
                let saved = self.pos;
                if let Ok(fn_ty) = self.try_parse_fn_type(tok.span) {
                    fn_ty
                } else {
                    self.pos = saved;
                    return Err(ParseError {
                        message: format!("expected type annotation, found {:?}", tok.kind),
                        span: tok.span,
                    });
                }
            }
            other => {
                return Err(ParseError {
                    message: format!("expected type annotation, found {:?}", other),
                    span: tok.span,
                });
            }
        };

        // Support postfix array `T[]` and nullable `T?` suffixes
        loop {
            if self.check(&TokenKind::Question) {
                let q_tok = self.advance();
                let span = ty.span.merge(q_tok.span);
                ty = TypeExpr {
                    kind: TypeKind::Nullable(Box::new(ty)),
                    span,
                };
            } else if self.check(&TokenKind::LBracket) {
                self.advance();
                let end_tok = self.expect(&TokenKind::RBracket, "`]`")?;
                let span = ty.span.merge(end_tok.span);
                ty = TypeExpr {
                    kind: TypeKind::Array(Box::new(ty)),
                    span,
                };
            } else {
                break;
            }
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
            TokenKind::For => self.parse_for(),
            TokenKind::Break => {
                let tok = self.advance();
                let end = self.eat_optional_semicolon().unwrap_or(tok.span);
                Ok(Stmt::Break {
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Continue => {
                let tok = self.advance();
                let end = self.eat_optional_semicolon().unwrap_or(tok.span);
                Ok(Stmt::Continue {
                    span: tok.span.merge(end),
                })
            }
            TokenKind::Ident(s)
                if s == "arena"
                    && matches!(
                        self.tokens.get(self.pos + 1).map(|t| &t.kind),
                        Some(TokenKind::LBrace)
                    ) =>
            {
                let kw = self.advance();
                let body = self.parse_block()?;
                Ok(Stmt::Arena {
                    span: kw.span.merge(body.span),
                    body,
                })
            }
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

    fn parse_for(&mut self) -> Result<Stmt, ParseError> {
        let kw = self.advance();
        self.expect(&TokenKind::LParen, "`(`")?;

        // Check for `for (const x of arr)` / `for (let x of arr)`
        if (self.check(&TokenKind::Const) || self.check(&TokenKind::Let))
            && matches!(
                self.tokens.get(self.pos + 1).map(|t| &t.kind),
                Some(TokenKind::Ident(_))
            )
            && matches!(self.tokens.get(self.pos + 2).map(|t| &t.kind), Some(TokenKind::Ident(s)) if s == "of")
        {
            let mutable = self.check(&TokenKind::Let);
            self.advance(); // const / let
            let (binding, _) = self.expect_ident("loop variable")?;
            self.advance(); // `of`
            let iterable = self.parse_expr(0)?;
            self.expect(&TokenKind::RParen, "`)`")?;
            let body = self.parse_block()?;
            let span = kw.span.merge(body.span);
            return Ok(Stmt::ForOf {
                mutable,
                binding,
                iterable,
                body,
                span,
            });
        }

        // Classic C-style: `for (init; cond; update) { ... }`
        let init = if self.eat(&TokenKind::Semicolon) {
            None
        } else {
            let s = self.parse_stmt()?;
            Some(Box::new(s))
        };
        let condition = if self.eat(&TokenKind::Semicolon) {
            None
        } else {
            let e = self.parse_expr(0)?;
            self.expect(&TokenKind::Semicolon, "`;`")?;
            Some(e)
        };
        let update = if self.check(&TokenKind::RParen) {
            None
        } else {
            let expr = self.parse_expr(0)?;
            if self.eat(&TokenKind::Eq) {
                let value = self.parse_expr(0)?;
                let span = expr.span.merge(value.span);
                Some(Box::new(Stmt::Assign {
                    target: expr,
                    value,
                    span,
                }))
            } else {
                Some(Box::new(Stmt::Expr(expr)))
            }
        };
        self.expect(&TokenKind::RParen, "`)`")?;
        let body = self.parse_block()?;
        let span = kw.span.merge(body.span);
        Ok(Stmt::ForClassic {
            init,
            condition,
            update,
            body,
            span,
        })
    }

    fn parse_switch(&mut self, kw_span: Span) -> Result<Expr, ParseError> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let subject = self.parse_expr(0)?;
        self.expect(&TokenKind::RParen, "`)`")?;
        self.expect(&TokenKind::LBrace, "`{`")?;

        let mut arms = Vec::new();
        let mut saw_default = false;
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
            if self.check(&TokenKind::RBrace) || self.is_eof() {
                break;
            }
            if saw_default {
                let err_span = self.peek().span;
                return Err(ParseError {
                    message: "`default` arm must be the last arm in a `switch` expression"
                        .to_string(),
                    span: err_span,
                });
            }

            if self.check(&TokenKind::Default) {
                let def_tok = self.advance();
                self.expect(&TokenKind::Arrow, "`=>`")?;
                let body = self.parse_expr(0)?;
                let arm_span = def_tok.span.merge(body.span);
                arms.push(SwitchArm {
                    pattern: SwitchPattern::Default,
                    body,
                    span: arm_span,
                });
                saw_default = true;
                while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
                continue;
            }

            let case_tok = self.expect(&TokenKind::Case, "`case` or `default`")?;
            let pattern = match &self.peek().kind {
                TokenKind::LBrace => {
                    self.advance();
                    let mut tag: Option<(String, TagValue)> = None;
                    let mut bindings = Vec::new();

                    while !self.check(&TokenKind::RBrace) && !self.is_eof() {
                        while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
                        if self.check(&TokenKind::RBrace) || self.is_eof() {
                            break;
                        }
                        let (field_name, f_start) = self.expect_ident("pattern field")?;
                        if self.eat(&TokenKind::Colon) {
                            let tv = match self.advance().kind {
                                TokenKind::True => TagValue::Bool(true),
                                TokenKind::False => TagValue::Bool(false),
                                TokenKind::StringLit(s) => TagValue::String(s),
                                other => {
                                    return Err(ParseError {
                                        message: format!(
                                            "expected literal tag (`true`, `false`, or string), found {:?}",
                                            other
                                        ),
                                        span: f_start,
                                    });
                                }
                            };
                            tag = Some((field_name, tv));
                        } else {
                            bindings.push(field_name);
                        }
                        while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
                    }

                    self.expect(&TokenKind::RBrace, "`}`")?;
                    let Some((tag_field, tag_value)) = tag else {
                        return Err(ParseError {
                            message:
                                "switch case pattern must include a literal tag field (e.g. `ok: true`)"
                                    .to_string(),
                            span: case_tok.span,
                        });
                    };
                    SwitchPattern::Variant {
                        tag_field,
                        tag_value,
                        bindings,
                    }
                }
                TokenKind::IntLit(_) => {
                    let TokenKind::IntLit(v) = self.advance().kind else {
                        unreachable!()
                    };
                    SwitchPattern::Int(v)
                }
                TokenKind::IntLitLarge(_) => {
                    let tok = self.advance();
                    return Err(ParseError {
                        message: "integer literal exceeds 64-bit signed range".to_string(),
                        span: tok.span,
                    });
                }
                TokenKind::Minus => {
                    let minus_tok = self.advance();
                    match self.advance() {
                        Token {
                            kind: TokenKind::IntLit(v),
                            ..
                        } => {
                            let neg = if v == 0 { 0 } else { -v };
                            SwitchPattern::Int(neg)
                        }
                        Token {
                            kind: TokenKind::IntLitLarge(s),
                            ..
                        } if s == "9223372036854775808" => SwitchPattern::Int(i64::MIN),
                        other => {
                            return Err(ParseError {
                                message: format!(
                                    "expected integer literal after `-` in switch case, found {:?}",
                                    other.kind
                                ),
                                span: minus_tok.span.merge(other.span),
                            });
                        }
                    }
                }
                TokenKind::StringLit(_) => {
                    let TokenKind::StringLit(s) = self.advance().kind else {
                        unreachable!()
                    };
                    SwitchPattern::String(s)
                }
                TokenKind::True => {
                    self.advance();
                    SwitchPattern::Bool(true)
                }
                TokenKind::False => {
                    self.advance();
                    SwitchPattern::Bool(false)
                }
                other => {
                    return Err(ParseError {
                        message: format!(
                            "expected switch pattern (`{{ ... }}`, int, string, or bool literal), found {:?}",
                            other
                        ),
                        span: self.peek().span,
                    });
                }
            };

            self.expect(&TokenKind::Arrow, "`=>`")?;
            let body = self.parse_expr(0)?;
            let arm_span = case_tok.span.merge(body.span);
            arms.push(SwitchArm {
                pattern,
                body,
                span: arm_span,
            });
            while self.eat(&TokenKind::Semicolon) || self.eat(&TokenKind::Comma) {}
        }

        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Expr {
            kind: ExprKind::Switch {
                subject: Box::new(subject),
                arms,
            },
            span: kw_span.merge(close.span),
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
                TokenKind::Lt
                    if matches!(&lhs.kind, ExprKind::Ident(n) if n == "decode")
                        || matches!(
                            &lhs.kind,
                            ExprKind::Member { property, .. } if property == "decode"
                        ) =>
                {
                    self.advance(); // consume `<`
                    let target_type = self.parse_type()?;
                    self.expect(&TokenKind::Gt, "`>`")?;
                    self.expect(&TokenKind::LParen, "`(`")?;
                    let arg = self.parse_expr(0)?;
                    let end = self.expect(&TokenKind::RParen, "`)`")?;
                    let span = lhs.span.merge(end.span);
                    lhs = Expr {
                        kind: ExprKind::JsonDecode {
                            target_type,
                            arg: Box::new(arg),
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
                TokenKind::QuestionDot => {
                    self.advance();
                    let (property, end_span) = self.expect_ident("optional member name")?;
                    let span = lhs.span.merge(end_span);
                    lhs = Expr {
                        kind: ExprKind::OptionalMember {
                            object: Box::new(lhs),
                            property,
                        },
                        span,
                    };
                    continue;
                }
                TokenKind::Question => {
                    let q_tok = self.advance();
                    let span = lhs.span.merge(q_tok.span);
                    lhs = Expr {
                        kind: ExprKind::Try {
                            expr: Box::new(lhs),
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
            TokenKind::IntLitLarge(s) => match s.parse::<u64>() {
                Ok(v) => Ok(Expr {
                    kind: ExprKind::UInt(v),
                    span: tok.span,
                }),
                Err(_) => Err(ParseError {
                    message: "integer literal exceeds 64-bit unsigned range".to_string(),
                    span: tok.span,
                }),
            },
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
                    let format = if self.check(&TokenKind::Colon) {
                        let colon_tok = self.advance();
                        let spec_start = colon_tok.span.end;
                        while !matches!(
                            self.peek().kind,
                            TokenKind::TemplateMiddle(_)
                                | TokenKind::TemplateEnd(_)
                                | TokenKind::Eof
                        ) {
                            let spec_tok = self.advance();
                            if !matches!(
                                spec_tok.kind,
                                TokenKind::Dot
                                    | TokenKind::IntLit(_)
                                    | TokenKind::FloatLit(_)
                                    | TokenKind::Ident(_)
                            ) {
                                return Err(ParseError {
                                    message: format!(
                                        "invalid token {:?} in template format specifier",
                                        spec_tok.kind
                                    ),
                                    span: spec_tok.span,
                                });
                            }
                        }
                        let close_tok = self.peek();
                        if matches!(close_tok.kind, TokenKind::Eof) {
                            return Err(ParseError {
                                message: "unterminated template format specifier".to_string(),
                                span: colon_tok.span,
                            });
                        }
                        let spec_end = close_tok.span.start;
                        let raw_spec = if let Some(src) = &self.src {
                            src.get(spec_start..spec_end).unwrap_or("").to_string()
                        } else {
                            return Err(ParseError {
                                message:
                                    "format specifiers require source text in Parser::new_with_src"
                                        .to_string(),
                                span: colon_tok.span,
                            });
                        };
                        if raw_spec.is_empty() {
                            return Err(ParseError {
                                message: "empty format specifier after `:`".to_string(),
                                span: colon_tok.span,
                            });
                        }
                        if raw_spec.chars().any(|c| c.is_whitespace()) {
                            return Err(ParseError {
                                message: format!(
                                    "whitespace is not allowed in format specifier `{raw_spec}`"
                                ),
                                span: Span {
                                    line: colon_tok.span.line,
                                    col: colon_tok.span.col,
                                    start: spec_start,
                                    end: spec_end,
                                },
                            });
                        }
                        Some(raw_spec)
                    } else {
                        None
                    };
                    parts.push(TemplatePart::Expr { expr, format });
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
            TokenKind::Ident(name) => {
                if self.eat(&TokenKind::Arrow) {
                    let body = self.parse_expr(0)?;
                    let span = tok.span.merge(body.span);
                    Ok(Expr {
                        kind: ExprKind::Arrow {
                            param: name,
                            body: Box::new(body),
                        },
                        span,
                    })
                } else {
                    Ok(Expr {
                        kind: ExprKind::Ident(name),
                        span: tok.span,
                    })
                }
            }
            // Allow `Error("msg")` constructor call syntax from the v0.1 spec
            TokenKind::ErrorType => Ok(Expr {
                kind: ExprKind::Ident("Error".to_string()),
                span: tok.span,
            }),
            TokenKind::Await => {
                let expr = self.parse_expr(23)?;
                let span = tok.span.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Await {
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Minus => {
                if let TokenKind::IntLitLarge(s) = &self.peek().kind
                    && s == "9223372036854775808"
                {
                    let lit_tok = self.advance();
                    return Ok(Expr {
                        kind: ExprKind::Int(i64::MIN),
                        span: tok.span.merge(lit_tok.span),
                    });
                }
                let expr = self.parse_expr(23)?;
                let span = tok.span.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Tilde => {
                let operand = self.parse_expr(23)?;
                let span = tok.span.merge(operand.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::BitNot,
                        expr: Box::new(operand),
                    },
                    span,
                })
            }
            TokenKind::Bang => {
                let expr = self.parse_expr(23)?;
                let span = tok.span.merge(expr.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Not,
                        expr: Box::new(expr),
                    },
                    span,
                })
            }
            TokenKind::Switch => self.parse_switch(tok.span),
            TokenKind::LParen => {
                // Support `(x) => expr` single-param arrow syntax
                if let Some(TokenKind::Ident(name)) = self.tokens.get(self.pos).map(|t| &t.kind)
                    && matches!(
                        self.tokens.get(self.pos + 1).map(|t| &t.kind),
                        Some(TokenKind::RParen)
                    )
                    && matches!(
                        self.tokens.get(self.pos + 2).map(|t| &t.kind),
                        Some(TokenKind::Arrow)
                    )
                {
                    let param = name.clone();
                    self.advance(); // ident
                    self.advance(); // `)`
                    self.advance(); // `=>`
                    let body = self.parse_expr(0)?;
                    let span = tok.span.merge(body.span);
                    return Ok(Expr {
                        kind: ExprKind::Arrow {
                            param,
                            body: Box::new(body),
                        },
                        span,
                    });
                }
                if let Some(closure) = self.try_parse_closure(tok.span) {
                    return Ok(closure);
                }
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
        TokenKind::Pipe => (BinaryOp::BitOr, 7, 8),
        TokenKind::Caret => (BinaryOp::BitXor, 9, 10),
        TokenKind::Amp => (BinaryOp::BitAnd, 11, 12),
        TokenKind::EqEq => (BinaryOp::Eq, 13, 14),
        TokenKind::BangEq => (BinaryOp::NotEq, 13, 14),
        TokenKind::Lt => (BinaryOp::Lt, 15, 16),
        TokenKind::LtEq => (BinaryOp::LtEq, 15, 16),
        TokenKind::Gt => (BinaryOp::Gt, 15, 16),
        TokenKind::GtEq => (BinaryOp::GtEq, 15, 16),
        TokenKind::Shl => (BinaryOp::Shl, 17, 18),
        TokenKind::Shr => (BinaryOp::Shr, 17, 18),
        TokenKind::Plus => (BinaryOp::Add, 19, 20),
        TokenKind::Minus => (BinaryOp::Sub, 19, 20),
        TokenKind::Star => (BinaryOp::Mul, 21, 22),
        TokenKind::Slash => (BinaryOp::Div, 21, 22),
        TokenKind::Percent => (BinaryOp::Mod, 21, 22),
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
        let Stmt::Return {
            value: Some(expr), ..
        } = &f.body.stmts[0]
        else {
            panic!("expected return expression");
        };
        let ExprKind::Binary { op, left, right } = &expr.kind else {
            panic!("expected binary expr");
        };
        assert_eq!(*op, BinaryOp::Add);
        assert!(matches!(left.kind, ExprKind::Int(1)));
        assert!(matches!(
            &right.kind,
            ExprKind::Binary {
                op: BinaryOp::Mul,
                ..
            }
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
        let Stmt::Return {
            value: Some(expr), ..
        } = &f.body.stmts[0]
        else {
            panic!("expected return expression");
        };
        let ExprKind::Template(parts) = &expr.kind else {
            panic!("expected template expr, got {:?}", expr.kind);
        };
        assert_eq!(parts.len(), 3);
        assert!(matches!(&parts[0], TemplatePart::Literal(s) if s == "Hello, "));
        assert!(
            matches!(&parts[1], TemplatePart::Expr { expr: e, format: None } if matches!(&e.kind, ExprKind::Ident(n) if n == "name"))
        );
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

    #[test]
    fn parses_discriminated_union_and_switch() {
        let src = r#"
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

function handle(res: ApiResult): string {
  return switch (res) {
    case { ok: true, value } => `OK: ${value}`,
    case { ok: false, error } => `Error: ${error}`,
  }
}
"#;
        let program = parse(src).expect("should parse union and switch");
        let Item::UnionDecl(u) = &program.items[0] else {
            panic!("expected UnionDecl");
        };
        assert_eq!(u.name, "ApiResult");
        assert_eq!(u.variants.len(), 2);
        assert_eq!(u.variants[0].tag_value, TagValue::Bool(true));
        assert_eq!(u.variants[1].tag_value, TagValue::Bool(false));

        let Item::Function(f) = &program.items[1] else {
            panic!("expected Function");
        };
        let Stmt::Return {
            value: Some(expr), ..
        } = &f.body.stmts[0]
        else {
            panic!("expected return switch");
        };
        let ExprKind::Switch { arms, .. } = &expr.kind else {
            panic!("expected Switch expr");
        };
        assert_eq!(arms.len(), 2);
        assert!(matches!(
            &arms[0].pattern,
            SwitchPattern::Variant { bindings, .. } if bindings == &vec!["value".to_string()]
        ));
        assert!(matches!(
            &arms[1].pattern,
            SwitchPattern::Variant { bindings, .. } if bindings == &vec!["error".to_string()]
        ));
    }

    #[test]
    fn parses_format_specifiers_preserving_leading_zeros() {
        let src = r#"
function main(): void {
  const s = `pi=${pi:.2f} id=${n:04d} hex=${n:x} bin=${n:08b}`
}
"#;
        let program = parse(src).expect("should parse format specifiers");
        let Item::Function(f) = &program.items[0] else {
            panic!("expected Function");
        };
        let Stmt::VarDecl { value, .. } = &f.body.stmts[0] else {
            panic!("expected VarDecl");
        };
        let ExprKind::Template(parts) = &value.kind else {
            panic!("expected Template");
        };
        let specs: Vec<Option<&str>> = parts
            .iter()
            .filter_map(|p| match p {
                TemplatePart::Expr { format, .. } => Some(format.as_deref()),
                TemplatePart::Literal(_) => None,
            })
            .collect();
        assert_eq!(
            specs,
            vec![Some(".2f"), Some("04d"), Some("x"), Some("08b")]
        );

        // Nested template with format spec
        assert!(parse("function f(n: int): string { return `${`id=${n:04d}`}` }").is_ok());

        // Whitespace and empty specs are rejected
        assert!(parse("function f(n: int): string { return `${n: 04d}` }").is_err());
        assert!(parse("function f(n: int): string { return `${n:04d }` }").is_err());
        assert!(parse("function f(n: int): string { return `${n:}` }").is_err());
    }

    #[test]
    fn parses_primitive_switch_i64_min_and_default_last() {
        let src = r#"
function classify(code: int): string {
  return switch (code) {
    case 200 => "ok"
    case -1 => "err"
    case -0 => "zero"
    case -9223372036854775808 => "min"
    default => "other"
  }
}
"#;
        let program = parse(src).expect("should parse primitive switch");
        let Item::Function(f) = &program.items[0] else {
            panic!("expected Function");
        };
        let Stmt::Return {
            value: Some(expr), ..
        } = &f.body.stmts[0]
        else {
            panic!("expected return");
        };
        let ExprKind::Switch { arms, .. } = &expr.kind else {
            panic!("expected Switch");
        };
        assert_eq!(arms.len(), 5);
        assert_eq!(arms[0].pattern, SwitchPattern::Int(200));
        assert_eq!(arms[1].pattern, SwitchPattern::Int(-1));
        assert_eq!(arms[2].pattern, SwitchPattern::Int(0));
        assert_eq!(arms[3].pattern, SwitchPattern::Int(i64::MIN));
        assert_eq!(arms[4].pattern, SwitchPattern::Default);

        // `case` after `default` is rejected
        let bad = r#"
function f(x: int): int {
  return switch (x) {
    default => 0
    case 1 => 1
  }
}
"#;
        assert!(parse(bad).is_err());
    }

    #[test]
    fn parses_extern_c_single_and_block_with_ptr() {
        let single = parse("extern \"C\" function my_free(p: ptr?): void").unwrap();
        let Item::ExternBlock(eb) = &single.items[0] else {
            panic!("expected ExternBlock");
        };
        assert_eq!(eb.abi, "C");
        assert!(eb.header.is_none());
        assert!(eb.link.is_none());
        assert_eq!(eb.functions.len(), 1);
        assert_eq!(eb.functions[0].name, "my_free");
        assert!(matches!(
            &eb.functions[0].params[0].ty.kind,
            TypeKind::Nullable(inner) if inner.kind == TypeKind::Ptr
        ));

        let block = parse(
            r#"
extern "C" {
  header: "math.h"
  link: "m"
  function sqrt(x: float): float
  function hypot(x: float, y: float): float
}
"#,
        )
        .unwrap();
        let Item::ExternBlock(eb2) = &block.items[0] else {
            panic!("expected ExternBlock");
        };
        assert_eq!(eb2.header.as_deref(), Some("math.h"));
        assert_eq!(eb2.link.as_deref(), Some("m"));
        assert_eq!(eb2.functions.len(), 2);

        // Reject invalid ABI, body, and link injection
        assert!(parse("extern \"JS\" function foo(): void").is_err());
        assert!(parse("extern \"C\" function foo(): void {}").is_err());
        assert!(parse("extern \"C\" { link: \"-Wl,--evil\", function foo(): void }").is_err());
        assert!(parse("extern \"C\" { link: \"m; rm -rf\", function foo(): void }").is_err());
        assert!(parse("extern \"C\" { header: \"../secret.h\", function foo(): void }").is_err());
    }

    #[test]
    fn parses_async_await_and_promise_type() {
        let src = r#"
export async function fetchNum(): Promise<int> {
  return 42
}
async function main(): Promise<void> {
  const x = await fetchNum()
  println(x)
}
"#;
        let program = parse(src).expect("should parse async/await");
        let Item::Function(f0) = &program.items[0] else {
            panic!("expected Function");
        };
        assert!(f0.exported);
        assert!(f0.is_async);
        assert!(matches!(
            f0.return_type.as_ref().unwrap().kind,
            TypeKind::Promise(_)
        ));
        let Item::Function(f1) = &program.items[1] else {
            panic!("expected Function");
        };
        assert!(f1.is_async);
    }

    #[test]
    fn parses_array_type_and_for_loops() {
        let src = r#"
function main(): void {
  const nums: int[] = [1, 2, 3]
  for (const n of nums) {
    println(n)
  }
  for (let i = 0; i < nums.length; i = i + 1) {
    println(nums[i])
  }
}
"#;
        let program = parse(src).expect("should parse arrays and for loops");
        let Item::Function(f) = &program.items[0] else {
            panic!("expected Function");
        };
        assert!(matches!(
            &f.body.stmts[0],
            Stmt::VarDecl {
                ty: Some(TypeExpr {
                    kind: TypeKind::Array(_),
                    ..
                }),
                ..
            }
        ));
        assert!(matches!(&f.body.stmts[1], Stmt::ForOf { binding, .. } if binding == "n"));
        assert!(matches!(&f.body.stmts[2], Stmt::ForClassic { .. }));
    }

    #[test]
    fn parses_error_propagation_and_optional_chaining() {
        let src = r#"
function run(raw: string, user: User?): [int, Error?] {
  const age = parseAge(raw)?
  const email = user?.email ?? "none"
  println(email)
  return [age, null]
}
"#;
        let program = parse(src).expect("should parse ? and ?.");
        let Item::Function(f) = &program.items[0] else {
            panic!("expected Function");
        };
        assert!(matches!(
            &f.body.stmts[0],
            Stmt::VarDecl {
                value: Expr {
                    kind: ExprKind::Try { .. },
                    ..
                },
                ..
            }
        ));
    }

    #[test]
    fn parses_interface_declaration() {
        let src = r#"
interface Named {
  name: string
  greet(self, prefix: string): string
}
"#;
        let program = parse(src).expect("should parse interface");
        let Item::InterfaceDecl(id) = &program.items[0] else {
            panic!("expected InterfaceDecl");
        };
        assert_eq!(id.name, "Named");
        assert_eq!(id.fields.len(), 1);
        assert_eq!(id.methods.len(), 1);
        assert_eq!(id.methods[0].name, "greet");
        assert_eq!(id.methods[0].params.len(), 1);
    }

    #[test]
    fn parses_arrow_functions_in_array_methods() {
        let src = r#"
function main(): void {
  const nums: int[] = [1, 2, 3]
  const doubled = nums.map(x => x * 2)
  const evens = doubled.filter((n) => n % 2 == 0)
  evens.forEach(e => println(e))
}
"#;
        let program = parse(src).expect("should parse arrow functions");
        let Item::Function(f) = &program.items[0] else {
            panic!("expected Function");
        };
        assert_eq!(f.body.stmts.len(), 4);
    }

    #[test]
    fn parses_import_and_export_declarations() {
        let src = r#"
import { add, User } from "./math"
import { helper } from "./util.nm"

export type Point = { x: int, y: int }
export function double(n: int): int {
  return n * 2
}
"#;
        let program = parse(src).expect("should parse import/export");
        let Item::Import(imp1) = &program.items[0] else {
            panic!("expected Import");
        };
        assert_eq!(imp1.names, vec!["add".to_string(), "User".to_string()]);
        assert_eq!(imp1.path, "./math");

        let Item::TypeDecl(td) = &program.items[2] else {
            panic!("expected TypeDecl");
        };
        assert!(td.exported);

        let Item::Function(fd) = &program.items[3] else {
            panic!("expected Function");
        };
        assert!(fd.exported);
    }

    #[test]
    fn parses_map_type_and_nested_map() {
        let src = r#"
function main(): void {
  let counts: Map<string, int> = {}
  let nested: Map<string, Map<string, int>> = {}
  let tags: Map<int, string[]> = {}
}
"#;
        let program = parse(src).expect("should parse Map types");
        let Item::Function(fd) = &program.items[0] else {
            panic!("expected Function");
        };
        assert_eq!(fd.body.stmts.len(), 3);
    }

    #[test]
    fn parses_generics_and_interface_bounds() {
        let src = r#"
interface Named {
  name: string
}

type Box<T> = {
  value: T
}

function identity<T>(x: T): T {
  return x
}

function show<T: Named>(item: T): string {
  return item.name
}

function main(): void {
  const b: Box<int> = { value: 42 }
  println(b.value)
}
"#;
        let program = parse(src).expect("should parse generics");
        let Item::TypeDecl(td) = &program.items[1] else {
            panic!("expected TypeDecl");
        };
        assert_eq!(td.type_params.len(), 1);
        assert_eq!(td.type_params[0].name, "T");

        let Item::Function(show_fn) = &program.items[3] else {
            panic!("expected Function");
        };
        assert_eq!(show_fn.type_params[0].bound.as_deref(), Some("Named"));
    }
}
