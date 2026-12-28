#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn merge(self, other: Span) -> Span {
        Span {
            line: self.line,
            col: self.col,
            start: self.start,
            end: other.end,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords
    Const,
    Let,
    Function,
    Async,
    Await,
    Test,
    Type,
    Ref,
    Weak,
    Interface,
    Extern,
    Import,
    Export,
    From,
    Return,
    If,
    Else,
    For,
    While,
    Break,
    Continue,
    Switch,
    Case,
    Default,
    True,
    False,
    Null,

    // Built-in types
    Int,
    I32,
    U8,
    U32,
    U64,
    Float,
    F32,
    Bool,
    StringType,
    Void,
    Ptr,
    ErrorType,

    // Literals & Identifiers
    Ident(String),
    IntLit(i64),
    IntLitLarge(String),
    FloatLit(f64),
    StringLit(String),
    TemplateStart(String),
    TemplateMiddle(String),
    TemplateEnd(String),

    // Operators & Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Colon,
    Semicolon,
    Comma,
    Dot,
    Question,
    QuestionDot,    // ?.
    DoubleQuestion, // ??
    Pipe,           // |
    Arrow,          // =>
    Eq,             // =
    EqEq,           // ==
    Bang,           // !
    BangEq,         // !=
    Lt,
    LtEq,
    Gt,
    GtEq,
    Shl, // <<
    Shr, // >>
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,    // &
    Caret,  // ^
    Tilde,  // ~
    AndAnd, // &&
    OrOr,   // ||

    Eof,
    Illegal(char),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    line: usize,
    col: usize,
    template_stack: Vec<usize>,
    insert_semi: bool,
    paren_depth: usize,
    bracket_depth: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            line: 1,
            col: 1,
            template_stack: Vec::new(),
            insert_semi: false,
            paren_depth: 0,
            bracket_depth: 0,
        }
    }

    pub fn tokenize(&mut self) -> Vec<Token> {
        let mut tokens = Vec::new();
        loop {
            let tok = self.next_token();
            let is_eof = tok.kind == TokenKind::Eof;
            tokens.push(tok);
            if is_eof {
                break;
            }
        }
        tokens
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn peek_next(&self) -> Option<char> {
        let mut chars = self.src[self.pos..].chars();
        chars.next()?;
        chars.next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn can_insert_semi_now(&self) -> bool {
        self.insert_semi
            && self.paren_depth == 0
            && self.bracket_depth == 0
            && self.template_stack.is_empty()
    }

    /// Skips whitespace and comments. Returns the span of the first newline seen, if any.
    fn skip_whitespace_and_comments(&mut self) -> Option<Span> {
        let mut newline_span = None;
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    let line = self.line;
                    let col = self.col;
                    let start = self.pos;
                    self.advance();
                    if c == '\n' && newline_span.is_none() {
                        newline_span = Some(Span {
                            line,
                            col,
                            start,
                            end: self.pos,
                        });
                    }
                }
                Some('/') if self.peek_next() == Some('/') => {
                    while let Some(c) = self.advance() {
                        if c == '\n' {
                            if newline_span.is_none() {
                                newline_span = Some(Span {
                                    line: self.line.saturating_sub(1),
                                    col: 1,
                                    start: self.pos.saturating_sub(1),
                                    end: self.pos,
                                });
                            }
                            break;
                        }
                    }
                }
                Some('/') if self.peek_next() == Some('*') => {
                    self.advance();
                    self.advance();
                    while let Some(c) = self.advance() {
                        if c == '\n' && newline_span.is_none() {
                            newline_span = Some(Span {
                                line: self.line.saturating_sub(1),
                                col: 1,
                                start: self.pos.saturating_sub(1),
                                end: self.pos,
                            });
                        }
                        if c == '*' && self.peek() == Some('/') {
                            self.advance();
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
        newline_span
    }

    fn next_token(&mut self) -> Token {
        let newline_span = self.skip_whitespace_and_comments();
        if let Some(span) = newline_span
            && self.can_insert_semi_now()
        {
            self.insert_semi = false;
            return Token {
                kind: TokenKind::Semicolon,
                span,
            };
        }

        let line = self.line;
        let col = self.col;
        let start = self.pos;

        let Some(ch) = self.advance() else {
            if self.can_insert_semi_now() {
                self.insert_semi = false;
                return Token {
                    kind: TokenKind::Semicolon,
                    span: Span {
                        line,
                        col,
                        start,
                        end: start,
                    },
                };
            }
            return Token {
                kind: TokenKind::Eof,
                span: Span {
                    line,
                    col,
                    start,
                    end: start,
                },
            };
        };

        let kind = match ch {
            '(' => {
                self.paren_depth += 1;
                TokenKind::LParen
            }
            ')' => {
                self.paren_depth = self.paren_depth.saturating_sub(1);
                TokenKind::RParen
            }
            '{' => {
                if let Some(depth) = self.template_stack.last_mut() {
                    *depth += 1;
                }
                TokenKind::LBrace
            }
            '}' => {
                if let Some(depth) = self.template_stack.last_mut() {
                    if *depth == 0 {
                        let (text, has_more) = self.read_template_chunk();
                        if has_more {
                            TokenKind::TemplateMiddle(text)
                        } else {
                            self.template_stack.pop();
                            TokenKind::TemplateEnd(text)
                        }
                    } else {
                        *depth -= 1;
                        TokenKind::RBrace
                    }
                } else {
                    TokenKind::RBrace
                }
            }
            '[' => {
                self.bracket_depth += 1;
                TokenKind::LBracket
            }
            ']' => {
                self.bracket_depth = self.bracket_depth.saturating_sub(1);
                TokenKind::RBracket
            }
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semicolon,
            ',' => TokenKind::Comma,
            '.' => TokenKind::Dot,
            '+' => TokenKind::Plus,
            '-' => TokenKind::Minus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,
            '?' => {
                if self.peek() == Some('?') {
                    self.advance();
                    TokenKind::DoubleQuestion
                } else if self.peek() == Some('.') {
                    self.advance();
                    TokenKind::QuestionDot
                } else {
                    TokenKind::Question
                }
            }
            '=' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::EqEq
                } else if self.peek() == Some('>') {
                    self.advance();
                    TokenKind::Arrow
                } else {
                    TokenKind::Eq
                }
            }
            '!' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::BangEq
                } else {
                    TokenKind::Bang
                }
            }
            '<' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::LtEq
                } else if self.peek() == Some('<') {
                    self.advance();
                    TokenKind::Shl
                } else {
                    TokenKind::Lt
                }
            }
            '>' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::GtEq
                } else if self.peek() == Some('>') {
                    self.advance();
                    TokenKind::Shr
                } else {
                    TokenKind::Gt
                }
            }
            '&' => {
                if self.peek() == Some('&') {
                    self.advance();
                    TokenKind::AndAnd
                } else {
                    TokenKind::Amp
                }
            }
            '^' => TokenKind::Caret,
            '~' => TokenKind::Tilde,
            '|' => {
                if self.peek() == Some('|') {
                    self.advance();
                    TokenKind::OrOr
                } else {
                    TokenKind::Pipe
                }
            }
            '"' => self.read_string(),
            '`' => self.read_template_start(),
            c if c.is_ascii_digit() => self.read_number(start),
            c if c.is_ascii_alphabetic() || c == '_' => self.read_ident(start),
            other => TokenKind::Illegal(other),
        };

        self.insert_semi = token_triggers_semi(&kind);

        Token {
            kind,
            span: Span {
                line,
                col,
                start,
                end: self.pos,
            },
        }
    }

    fn read_string(&mut self) -> TokenKind {
        let mut out = String::new();
        while let Some(c) = self.advance() {
            match c {
                '"' => break,
                '\\' => match self.advance() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => out.push(other),
                    None => break,
                },
                other => out.push(other),
            }
        }
        TokenKind::StringLit(out)
    }

    fn read_template_start(&mut self) -> TokenKind {
        let (text, has_more) = self.read_template_chunk();
        if has_more {
            self.template_stack.push(0);
            TokenKind::TemplateStart(text)
        } else {
            TokenKind::StringLit(text)
        }
    }

    /// Reads template text up to either closing `` ` `` (returns `has_more = false`)
    /// or interpolation start `${` (returns `has_more = true`).
    fn read_template_chunk(&mut self) -> (String, bool) {
        let mut out = String::new();
        while let Some(c) = self.advance() {
            match c {
                '`' => return (out, false),
                '$' if self.peek() == Some('{') => {
                    self.advance();
                    return (out, true);
                }
                '\\' => match self.advance() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('`') => out.push('`'),
                    Some('$') => out.push('$'),
                    Some('\\') => out.push('\\'),
                    Some(other) => out.push(other),
                    None => break,
                },
                other => out.push(other),
            }
        }
        (out, false)
    }

    fn read_number(&mut self, start: usize) -> TokenKind {
        // Hex integer literal: 0x... / 0X...
        if self.src[start..].starts_with('0') && matches!(self.peek(), Some('x' | 'X')) {
            self.advance(); // consume x/X
            let hex_start = self.pos;
            while let Some(c) = self.peek() {
                if c.is_ascii_hexdigit() || c == '_' {
                    self.advance();
                } else {
                    break;
                }
            }
            let cleaned: String = self.src[hex_start..self.pos]
                .chars()
                .filter(|c| *c != '_')
                .collect();
            if cleaned.is_empty() {
                return TokenKind::Illegal('x');
            }
            return match u64::from_str_radix(&cleaned, 16) {
                Ok(v) if v <= i64::MAX as u64 => TokenKind::IntLit(v as i64),
                Ok(v) => TokenKind::IntLitLarge(v.to_string()),
                Err(_) => TokenKind::IntLitLarge(cleaned),
            };
        }
        let mut is_float = false;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                self.advance();
            } else if c == '.' && !is_float && self.peek_next().is_some_and(|n| n.is_ascii_digit())
            {
                is_float = true;
                self.advance();
            } else {
                break;
            }
        }
        let slice = &self.src[start..self.pos];
        if is_float {
            TokenKind::FloatLit(slice.parse().unwrap_or(0.0))
        } else {
            match slice.parse::<i64>() {
                Ok(v) => TokenKind::IntLit(v),
                Err(_) => TokenKind::IntLitLarge(slice.to_string()),
            }
        }
    }

    fn read_ident(&mut self, start: usize) -> TokenKind {
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.advance();
            } else {
                break;
            }
        }
        match &self.src[start..self.pos] {
            "const" => TokenKind::Const,
            "let" => TokenKind::Let,
            "function" => TokenKind::Function,
            "async" => TokenKind::Async,
            "await" => TokenKind::Await,
            "test" => TokenKind::Test,
            "type" => TokenKind::Type,
            "ref" => TokenKind::Ref,
            "weak" => TokenKind::Weak,
            "interface" => TokenKind::Interface,
            "extern" => TokenKind::Extern,
            "import" => TokenKind::Import,
            "export" => TokenKind::Export,
            "from" => TokenKind::From,
            "return" => TokenKind::Return,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "for" => TokenKind::For,
            "while" => TokenKind::While,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "switch" => TokenKind::Switch,
            "case" => TokenKind::Case,
            "default" => TokenKind::Default,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "null" => TokenKind::Null,
            "int" => TokenKind::Int,
            "i32" => TokenKind::I32,
            "u8" => TokenKind::U8,
            "u32" => TokenKind::U32,
            "u64" => TokenKind::U64,
            "float" => TokenKind::Float,
            "f32" => TokenKind::F32,
            "bool" => TokenKind::Bool,
            "string" => TokenKind::StringType,
            "void" => TokenKind::Void,
            "ptr" => TokenKind::Ptr,
            "Error" => TokenKind::ErrorType,
            other => TokenKind::Ident(other.to_string()),
        }
    }
}

/// Go-style automatic semicolon insertion trigger table.
fn token_triggers_semi(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::IntLit(_)
            | TokenKind::IntLitLarge(_)
            | TokenKind::FloatLit(_)
            | TokenKind::StringLit(_)
            | TokenKind::TemplateEnd(_)
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Null
            | TokenKind::Int
            | TokenKind::Float
            | TokenKind::Bool
            | TokenKind::StringType
            | TokenKind::Void
            | TokenKind::ErrorType
            | TokenKind::Return
            | TokenKind::Break
            | TokenKind::Continue
            | TokenKind::Question
            | TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::RBrace
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexes_hello_program() {
        let src = r#"
function add(a: int, b: int): int {
  return a + b;
}
"#;
        let tokens: Vec<TokenKind> = Lexer::new(src)
            .tokenize()
            .into_iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(
            tokens,
            vec![
                TokenKind::Function,
                TokenKind::Ident("add".into()),
                TokenKind::LParen,
                TokenKind::Ident("a".into()),
                TokenKind::Colon,
                TokenKind::Int,
                TokenKind::Comma,
                TokenKind::Ident("b".into()),
                TokenKind::Colon,
                TokenKind::Int,
                TokenKind::RParen,
                TokenKind::Colon,
                TokenKind::Int,
                TokenKind::LBrace,
                TokenKind::Return,
                TokenKind::Ident("a".into()),
                TokenKind::Plus,
                TokenKind::Ident("b".into()),
                TokenKind::Semicolon,
                TokenKind::RBrace,
                TokenKind::Semicolon,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_operators_comments_and_literals() {
        let src = r#"
// line comment
/* block comment */
const x = 3.15;
const msg = "hi\nthere";
const y = a ?? b;
const ok = x >= 1.0 && y != null;
"#;
        let tokens: Vec<TokenKind> = Lexer::new(src)
            .tokenize()
            .into_iter()
            .map(|t| t.kind)
            .collect();
        assert!(tokens.contains(&TokenKind::FloatLit(3.15)));
        assert!(tokens.contains(&TokenKind::StringLit("hi\nthere".into())));
        assert!(tokens.contains(&TokenKind::DoubleQuestion));
        assert!(tokens.contains(&TokenKind::GtEq));
        assert!(tokens.contains(&TokenKind::AndAnd));
        assert!(tokens.contains(&TokenKind::BangEq));
        assert!(tokens.contains(&TokenKind::Null));
    }

    #[test]
    fn tracks_spans_accurately() {
        let tokens = Lexer::new("const a = 1;\nlet b = 2;").tokenize();
        assert_eq!(tokens[0].span.line, 1);
        assert_eq!(tokens[0].span.col, 1);
        let let_tok = tokens.iter().find(|t| t.kind == TokenKind::Let).unwrap();
        assert_eq!(let_tok.span.line, 2);
        assert_eq!(let_tok.span.col, 1);
    }

    #[test]
    fn lexes_template_interpolation() {
        let tokens: Vec<TokenKind> = Lexer::new("`Hello, ${name}! Sum=${1 + 2}`")
            .tokenize()
            .into_iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(
            tokens,
            vec![
                TokenKind::TemplateStart("Hello, ".into()),
                TokenKind::Ident("name".into()),
                TokenKind::TemplateMiddle("! Sum=".into()),
                TokenKind::IntLit(1),
                TokenKind::Plus,
                TokenKind::IntLit(2),
                TokenKind::TemplateEnd("".into()),
                TokenKind::Semicolon,
                TokenKind::Eof,
            ]
        );

        // Plain backtick string without `${}` becomes a normal StringLit
        let plain: Vec<TokenKind> = Lexer::new("`just text`")
            .tokenize()
            .into_iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(
            plain,
            vec![
                TokenKind::StringLit("just text".into()),
                TokenKind::Semicolon,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn inserts_semicolons_go_style() {
        let src = "const x = 1\nlet y = x +\n  2\nreturn\n";
        let tokens: Vec<TokenKind> = Lexer::new(src)
            .tokenize()
            .into_iter()
            .map(|t| t.kind)
            .collect();
        assert_eq!(
            tokens,
            vec![
                TokenKind::Const,
                TokenKind::Ident("x".into()),
                TokenKind::Eq,
                TokenKind::IntLit(1),
                TokenKind::Semicolon,
                TokenKind::Let,
                TokenKind::Ident("y".into()),
                TokenKind::Eq,
                TokenKind::Ident("x".into()),
                TokenKind::Plus,
                TokenKind::IntLit(2),
                TokenKind::Semicolon,
                TokenKind::Return,
                TokenKind::Semicolon,
                TokenKind::Eof,
            ]
        );
    }
}
