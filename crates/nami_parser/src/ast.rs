use nami_lexer::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportDecl {
    pub names: Vec<String>,
    pub namespace: Option<String>,
    pub path: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportCDecl {
    pub header: String,
    pub alias: Option<String>,
    pub link: Option<String>,
    pub span: Span,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Import(ImportDecl),
    ImportC(ImportCDecl),
    Function(FunctionDecl),
    ExternBlock(ExternBlockDecl),
    TestDecl(TestDecl),
    TypeDecl(TypeDecl),
    UnionDecl(UnionDecl),
    InterfaceDecl(InterfaceDecl),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExternFnDecl {
    pub exported: bool,
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExternBlockDecl {
    pub abi: String,
    pub header: Option<String>,
    pub link: Option<String>,
    pub functions: Vec<ExternFnDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestDecl {
    pub name: String,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterfaceDecl {
    pub exported: bool,
    pub name: String,
    pub fields: Vec<(String, TypeExpr)>,
    pub methods: Vec<InterfaceMethod>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterfaceMethod {
    pub name: String,
    pub params: Vec<Param>, // excludes `self`
    pub return_type: Option<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TagValue {
    Bool(bool),
    String(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnionDecl {
    pub exported: bool,
    pub name: String,
    pub variants: Vec<UnionVariant>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnionVariant {
    pub tag_field: String,
    pub tag_value: TagValue,
    pub fields: Vec<(String, TypeExpr)>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SwitchPattern {
    Variant {
        tag_field: String,
        tag_value: TagValue,
        bindings: Vec<String>,
    },
    Int(i64),
    String(String),
    Bool(bool),
    Default,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwitchArm {
    pub pattern: SwitchPattern,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeParam {
    pub name: String,
    pub bound: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeDecl {
    pub exported: bool,
    pub is_ref: bool,
    pub name: String,
    pub type_params: Vec<TypeParam>,
    pub fields: Vec<StructField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructField {
    pub name: String,
    pub optional: bool,
    pub immutable: bool,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    pub exported: bool,
    pub is_async: bool,
    pub receiver: Option<TypeExpr>,
    pub name: String,
    pub type_params: Vec<TypeParam>,
    pub params: Vec<Param>,
    pub return_type: Option<TypeExpr>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    pub is_view: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeExpr {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    Int,
    I32,
    U8,
    U32,
    U64,
    Float,
    F32,
    Bool,
    String,
    Void,
    Ptr,
    Error,
    Named(String),
    Qualified { namespace: String, name: String },
    Generic(String, Vec<TypeExpr>),
    Nullable(Box<TypeExpr>),
    Weak(Box<TypeExpr>),
    Array(Box<TypeExpr>),
    Map(Box<TypeExpr>, Box<TypeExpr>),
    Promise(Box<TypeExpr>),
    Tuple(Vec<TypeExpr>),
    Fn(Vec<TypeExpr>, Box<TypeExpr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BindingPattern {
    Ident(String),
    Tuple(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElseBranch {
    Block(Block),
    If(Box<Stmt>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    VarDecl {
        mutable: bool,
        pattern: BindingPattern,
        ty: Option<TypeExpr>,
        value: Expr,
        span: Span,
    },
    Assign {
        target: Expr,
        value: Expr,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    If {
        condition: Expr,
        then_block: Block,
        else_branch: Option<ElseBranch>,
        span: Span,
    },
    While {
        condition: Expr,
        body: Block,
        span: Span,
    },
    ForOf {
        mutable: bool,
        binding: String,
        iterable: Expr,
        body: Block,
        span: Span,
    },
    ForClassic {
        init: Option<Box<Stmt>>,
        condition: Option<Expr>,
        update: Option<Box<Stmt>>,
        body: Block,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Arena {
        body: Block,
        span: Span,
    },
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TemplatePart {
    Literal(String),
    Expr { expr: Expr, format: Option<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int(i64),
    UInt(u64),
    Float(f64),
    Bool(bool),
    String(String),
    Template(Vec<TemplatePart>),
    Null,
    Ident(String),
    Tuple(Vec<Expr>),
    ObjectLit(Vec<(String, Expr)>),
    Switch {
        subject: Box<Expr>,
        arms: Vec<SwitchArm>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
    },
    JsonDecode {
        target_type: TypeExpr,
        arg: Box<Expr>,
    },
    Member {
        object: Box<Expr>,
        property: String,
    },
    OptionalMember {
        object: Box<Expr>,
        property: String,
    },
    Try {
        expr: Box<Expr>,
    },
    Await {
        expr: Box<Expr>,
    },
    Arrow {
        param: String,
        body: Box<Expr>,
    },
    Closure {
        params: Vec<Param>,
        return_type: Option<TypeExpr>,
        body: Block,
    },
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Coalesce, // ??
    Or,       // ||
    And,      // &&
    BitOr,    // |
    BitXor,   // ^
    BitAnd,   // &
    Eq,       // ==
    NotEq,    // !=
    Lt,       // <
    LtEq,     // <=
    Gt,       // >
    GtEq,     // >=
    Shl,      // <<
    Shr,      // >>
    Add,      // +
    Sub,      // -
    Mul,      // *
    Div,      // /
    Mod,      // %
}
