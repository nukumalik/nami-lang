use crate::{FnSig, MethodSig, StructFieldInfo, Type};

#[derive(Debug, Clone)]
pub struct StdTypeDef {
    pub name: &'static str,
    pub is_ref: bool,
    pub fields: Vec<StructFieldInfo>,
    pub methods: Vec<(&'static str, MethodSig)>,
}

#[derive(Debug, Clone)]
pub struct StdModule {
    pub path: &'static str,
    pub functions: Vec<(&'static str, FnSig)>,
    pub types: Vec<StdTypeDef>,
}

pub const ALL_STD_MODULES: &[&str] = &[
    "std/io",
    "std/fs",
    "std/path",
    "std/os",
    "std/strings",
    "std/math",
    "std/time",
    "std/json",
    "std/http",
    "std/crypto",
    "std/regex",
    "std/cli",
];

pub fn is_std_module(path: &str) -> bool {
    ALL_STD_MODULES.contains(&path) || path.starts_with("std/")
}

fn opt(ty: Type) -> Type {
    Type::Nullable(Box::new(ty))
}

fn err_tuple(val: Type) -> Type {
    Type::Tuple(vec![val, opt(Type::Error)])
}

pub fn json_value_type_def() -> StdTypeDef {
    let jv = Type::Named("JsonValue".to_string());
    StdTypeDef {
        name: "JsonValue",
        is_ref: true,
        fields: vec![StructFieldInfo {
            name: "length".to_string(),
            ty: Type::Int,
            immutable: true,
        }],
        methods: vec![
            (
                "isNull",
                MethodSig {
                    params: vec![],
                    return_type: Type::Bool,
                    is_mutating: false,
                },
            ),
            (
                "asBool",
                MethodSig {
                    params: vec![],
                    return_type: opt(Type::Bool),
                    is_mutating: false,
                },
            ),
            (
                "asInt",
                MethodSig {
                    params: vec![],
                    return_type: opt(Type::Int),
                    is_mutating: false,
                },
            ),
            (
                "asFloat",
                MethodSig {
                    params: vec![],
                    return_type: opt(Type::Float),
                    is_mutating: false,
                },
            ),
            (
                "asString",
                MethodSig {
                    params: vec![],
                    return_type: opt(Type::String),
                    is_mutating: false,
                },
            ),
            (
                "get",
                MethodSig {
                    params: vec![Type::String],
                    return_type: opt(jv.clone()),
                    is_mutating: false,
                },
            ),
            (
                "at",
                MethodSig {
                    params: vec![Type::Int],
                    return_type: opt(jv),
                    is_mutating: false,
                },
            ),
        ],
    }
}

pub fn http_header_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "HttpHeader",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "name".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "value".to_string(),
                ty: Type::String,
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn http_request_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "HttpRequest",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "method".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "path".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "query".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "headers".to_string(),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                immutable: false,
            },
            StructFieldInfo {
                name: "body".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "bodyBytes".to_string(),
                ty: opt(Type::Array(Box::new(Type::U8))),
                immutable: false,
            },
            StructFieldInfo {
                name: "remoteAddr".to_string(),
                ty: opt(Type::String),
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn http_client_request_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "HttpClientRequest",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "method".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "url".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "headers".to_string(),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                immutable: false,
            },
            StructFieldInfo {
                name: "body".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "timeoutMs".to_string(),
                ty: Type::Int,
                immutable: false,
            },
            StructFieldInfo {
                name: "bodyBytes".to_string(),
                ty: opt(Type::Array(Box::new(Type::U8))),
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn http_client_response_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "HttpClientResponse",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "status".to_string(),
                ty: Type::Int,
                immutable: false,
            },
            StructFieldInfo {
                name: "headers".to_string(),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                immutable: false,
            },
            StructFieldInfo {
                name: "body".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "bodyBytes".to_string(),
                ty: opt(Type::Array(Box::new(Type::U8))),
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn http_response_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "HttpResponse",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "status".to_string(),
                ty: Type::Int,
                immutable: false,
            },
            StructFieldInfo {
                name: "headers".to_string(),
                ty: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                immutable: false,
            },
            StructFieldInfo {
                name: "body".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "bodyBytes".to_string(),
                ty: opt(Type::Array(Box::new(Type::U8))),
                immutable: false,
            },
            StructFieldInfo {
                name: "setCookies".to_string(),
                ty: opt(Type::Array(Box::new(Type::String))),
                immutable: false,
            },
            StructFieldInfo {
                name: "rawHeaders".to_string(),
                ty: opt(Type::Array(Box::new(Type::Named("HttpHeader".to_string())))),
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn http_cookie_options_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "CookieOptions",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "path".to_string(),
                ty: opt(Type::String),
                immutable: false,
            },
            StructFieldInfo {
                name: "domain".to_string(),
                ty: opt(Type::String),
                immutable: false,
            },
            StructFieldInfo {
                name: "maxAge".to_string(),
                ty: opt(Type::Int),
                immutable: false,
            },
            StructFieldInfo {
                name: "httpOnly".to_string(),
                ty: opt(Type::Bool),
                immutable: false,
            },
            StructFieldInfo {
                name: "secure".to_string(),
                ty: opt(Type::Bool),
                immutable: false,
            },
            StructFieldInfo {
                name: "sameSite".to_string(),
                ty: opt(Type::String),
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn http_form_part_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "FormPart",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "name".to_string(),
                ty: Type::String,
                immutable: false,
            },
            StructFieldInfo {
                name: "filename".to_string(),
                ty: opt(Type::String),
                immutable: false,
            },
            StructFieldInfo {
                name: "contentType".to_string(),
                ty: opt(Type::String),
                immutable: false,
            },
            StructFieldInfo {
                name: "data".to_string(),
                ty: Type::Array(Box::new(Type::U8)),
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn http_serve_options_type_def() -> StdTypeDef {
    StdTypeDef {
        name: "ServeOptions",
        is_ref: false,
        fields: vec![
            StructFieldInfo {
                name: "host".to_string(),
                ty: Type::Nullable(Box::new(Type::String)),
                immutable: false,
            },
            StructFieldInfo {
                name: "port".to_string(),
                ty: Type::Int,
                immutable: false,
            },
            StructFieldInfo {
                name: "reusePort".to_string(),
                ty: Type::Nullable(Box::new(Type::Bool)),
                immutable: false,
            },
            StructFieldInfo {
                name: "backlog".to_string(),
                ty: Type::Nullable(Box::new(Type::Int)),
                immutable: false,
            },
            StructFieldInfo {
                name: "maxHeaderBytes".to_string(),
                ty: opt(Type::Int),
                immutable: false,
            },
            StructFieldInfo {
                name: "maxBodyBytes".to_string(),
                ty: opt(Type::Int),
                immutable: false,
            },
            StructFieldInfo {
                name: "idleTimeoutMs".to_string(),
                ty: opt(Type::Int),
                immutable: false,
            },
            StructFieldInfo {
                name: "readTimeoutMs".to_string(),
                ty: opt(Type::Int),
                immutable: false,
            },
            StructFieldInfo {
                name: "shutdownTimeoutMs".to_string(),
                ty: opt(Type::Int),
                immutable: false,
            },
            StructFieldInfo {
                name: "captureBodyBytes".to_string(),
                ty: opt(Type::Bool),
                immutable: false,
            },
        ],
        methods: vec![],
    }
}

pub fn resolve_std_module(path: &str) -> Option<StdModule> {
    let str_arr = Type::Array(Box::new(Type::String));
    let jv = Type::Named("JsonValue".to_string());
    let req = Type::Named("HttpRequest".to_string());
    let resp = Type::Named("HttpResponse".to_string());

    match path {
        "std/io" => Some(StdModule {
            path: "std/io",
            functions: vec![
                (
                    "println",
                    FnSig {
                        params: vec![Type::AnyBuiltin],
                        return_type: Type::Void,
                    },
                ),
                (
                    "print",
                    FnSig {
                        params: vec![Type::AnyBuiltin],
                        return_type: Type::Void,
                    },
                ),
                (
                    "eprintln",
                    FnSig {
                        params: vec![Type::AnyBuiltin],
                        return_type: Type::Void,
                    },
                ),
                (
                    "eprint",
                    FnSig {
                        params: vec![Type::AnyBuiltin],
                        return_type: Type::Void,
                    },
                ),
                (
                    "readLine",
                    FnSig {
                        params: vec![],
                        return_type: opt(Type::String),
                    },
                ),
                (
                    "readAllStdin",
                    FnSig {
                        params: vec![],
                        return_type: Type::String,
                    },
                ),
            ],
            types: vec![],
        }),
        "std/fs" => Some(StdModule {
            path: "std/fs",
            functions: vec![
                (
                    "read",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "write",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "append",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "exists",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "remove",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "mkdir",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "list",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(str_arr),
                    },
                ),
                (
                    "rename",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "isDir",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "isFile",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "readAsync",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Promise(Box::new(err_tuple(Type::String))),
                    },
                ),
            ],
            types: vec![],
        }),
        "std/path" => Some(StdModule {
            path: "std/path",
            functions: vec![
                (
                    "join",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "dirname",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "basename",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "extname",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "normalize",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "isAbsolute",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Bool,
                    },
                ),
            ],
            types: vec![],
        }),
        "std/os" => Some(StdModule {
            path: "std/os",
            functions: vec![
                (
                    "args",
                    FnSig {
                        params: vec![],
                        return_type: str_arr,
                    },
                ),
                (
                    "env",
                    FnSig {
                        params: vec![Type::String],
                        return_type: opt(Type::String),
                    },
                ),
                (
                    "cwd",
                    FnSig {
                        params: vec![],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "exit",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: Type::Void,
                    },
                ),
            ],
            types: vec![],
        }),
        "std/strings" => Some(StdModule {
            path: "std/strings",
            functions: vec![(
                "fromCodePoint",
                FnSig {
                    params: vec![Type::Int],
                    return_type: Type::String,
                },
            )],
            types: vec![],
        }),
        "std/math" => Some(StdModule {
            path: "std/math",
            functions: vec![
                (
                    "abs",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "floor",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "ceil",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "round",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "sqrt",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "pow",
                    FnSig {
                        params: vec![Type::Float, Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "min",
                    FnSig {
                        params: vec![Type::Float, Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "max",
                    FnSig {
                        params: vec![Type::Float, Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "clamp",
                    FnSig {
                        params: vec![Type::Float, Type::Float, Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "sin",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "cos",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "tan",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "log",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "exp",
                    FnSig {
                        params: vec![Type::Float],
                        return_type: Type::Float,
                    },
                ),
                (
                    "PI",
                    FnSig {
                        params: vec![],
                        return_type: Type::Float,
                    },
                ),
                (
                    "E",
                    FnSig {
                        params: vec![],
                        return_type: Type::Float,
                    },
                ),
            ],
            types: vec![],
        }),
        "std/time" => Some(StdModule {
            path: "std/time",
            functions: vec![
                (
                    "now",
                    FnSig {
                        params: vec![],
                        return_type: Type::Int,
                    },
                ),
                (
                    "nowSec",
                    FnSig {
                        params: vec![],
                        return_type: Type::Int,
                    },
                ),
                (
                    "monotonic",
                    FnSig {
                        params: vec![],
                        return_type: Type::Int,
                    },
                ),
                (
                    "sleep",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: Type::Void,
                    },
                ),
                (
                    "sleepAsync",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: Type::Promise(Box::new(Type::Void)),
                    },
                ),
                (
                    "iso",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: Type::String,
                    },
                ),
                (
                    "format",
                    FnSig {
                        params: vec![Type::Int, Type::String],
                        return_type: Type::String,
                    },
                ),
            ],
            types: vec![],
        }),
        "std/json" => Some(StdModule {
            path: "std/json",
            functions: vec![
                (
                    "parse",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(jv.clone()),
                    },
                ),
                (
                    "stringify",
                    FnSig {
                        params: vec![jv],
                        return_type: Type::String,
                    },
                ),
                (
                    "decode",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::Named("JsonValue".to_string())),
                    },
                ),
                (
                    "encode",
                    FnSig {
                        params: vec![Type::Named("JsonValue".to_string())],
                        return_type: Type::String,
                    },
                ),
            ],
            types: vec![json_value_type_def()],
        }),
        "std/http" => Some(StdModule {
            path: "std/http",
            functions: vec![
                (
                    "get",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "post",
                    FnSig {
                        params: vec![Type::String, Type::String, Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "serve",
                    FnSig {
                        params: vec![
                            Type::Int,
                            Type::Fn(vec![req.clone()], Box::new(resp.clone())),
                        ],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "serveOn",
                    FnSig {
                        params: vec![
                            Type::String,
                            Type::Int,
                            Type::Fn(vec![req.clone()], Box::new(resp.clone())),
                        ],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "serveWithOptions",
                    FnSig {
                        params: vec![
                            Type::Named("ServeOptions".to_string()),
                            Type::Fn(vec![req], Box::new(resp.clone())),
                        ],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "text",
                    FnSig {
                        params: vec![Type::Int, Type::String],
                        return_type: resp.clone(),
                    },
                ),
                (
                    "json",
                    FnSig {
                        params: vec![Type::Int, Type::String],
                        return_type: resp.clone(),
                    },
                ),
                (
                    "request",
                    FnSig {
                        params: vec![Type::Named("HttpClientRequest".to_string())],
                        return_type: err_tuple(Type::Named("HttpClientResponse".to_string())),
                    },
                ),
                (
                    "status",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: resp.clone(),
                    },
                ),
                (
                    "bytes",
                    FnSig {
                        params: vec![Type::Int, Type::String, Type::Array(Box::new(Type::U8))],
                        return_type: resp.clone(),
                    },
                ),
                (
                    "html",
                    FnSig {
                        params: vec![Type::Int, Type::String],
                        return_type: resp.clone(),
                    },
                ),
                (
                    "redirect",
                    FnSig {
                        params: vec![Type::Int, Type::String],
                        return_type: resp,
                    },
                ),
                (
                    "decodeURI",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "parseQuery",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                    },
                ),
                (
                    "parseForm",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                    },
                ),
                (
                    "safePath",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "parseCookies",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                    },
                ),
                (
                    "formatCookie",
                    FnSig {
                        params: vec![
                            Type::String,
                            Type::String,
                            Type::Named("CookieOptions".to_string()),
                        ],
                        return_type: Type::String,
                    },
                ),
                (
                    "signCookie",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "verifyCookie",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "parseMultipart",
                    FnSig {
                        params: vec![Type::String, Type::Array(Box::new(Type::U8))],
                        return_type: err_tuple(Type::Array(Box::new(Type::Named(
                            "FormPart".to_string(),
                        )))),
                    },
                ),
            ],
            types: vec![
                http_header_type_def(),
                http_request_type_def(),
                http_response_type_def(),
                http_cookie_options_type_def(),
                http_form_part_type_def(),
                http_serve_options_type_def(),
                http_client_request_type_def(),
                http_client_response_type_def(),
            ],
        }),
        "std/crypto" => Some(StdModule {
            path: "std/crypto",
            functions: vec![
                (
                    "sha256",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "hmacSha256",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "toHex",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "fromHex",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "toBase64",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "fromBase64",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "toBase64Url",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "fromBase64Url",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "randomBytes",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: err_tuple(Type::Array(Box::new(Type::U8))),
                    },
                ),
                (
                    "randomHex",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "timingSafeEqual",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "timingSafeEqualBytes",
                    FnSig {
                        params: vec![
                            Type::Array(Box::new(Type::U8)),
                            Type::Array(Box::new(Type::U8)),
                        ],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "sha256Bytes",
                    FnSig {
                        params: vec![Type::Array(Box::new(Type::U8))],
                        return_type: Type::String,
                    },
                ),
                (
                    "hmacSha256Bytes",
                    FnSig {
                        params: vec![
                            Type::Array(Box::new(Type::U8)),
                            Type::Array(Box::new(Type::U8)),
                        ],
                        return_type: Type::String,
                    },
                ),
            ],
            types: vec![],
        }),
        "std/regex" => Some(StdModule {
            path: "std/regex",
            functions: vec![
                (
                    "match",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "find",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(opt(Type::String)),
                    },
                ),
                (
                    "findAll",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Array(Box::new(Type::String))),
                    },
                ),
                (
                    "replace",
                    FnSig {
                        params: vec![Type::String, Type::String, Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "replaceAll",
                    FnSig {
                        params: vec![Type::String, Type::String, Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "split",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Array(Box::new(Type::String))),
                    },
                ),
            ],
            types: vec![],
        }),
        "std/cli" => Some(StdModule {
            path: "std/cli",
            functions: vec![
                (
                    "parseFlags",
                    FnSig {
                        params: vec![],
                        return_type: Type::Map(Box::new(Type::String), Box::new(Type::String)),
                    },
                ),
                (
                    "flag",
                    FnSig {
                        params: vec![Type::String],
                        return_type: opt(Type::String),
                    },
                ),
                (
                    "has",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "positionals",
                    FnSig {
                        params: vec![],
                        return_type: Type::Array(Box::new(Type::String)),
                    },
                ),
            ],
            types: vec![],
        }),
        _ => None,
    }
}

pub fn canonical_std_type_name(module: &str, name: &str) -> &'static str {
    match (module, name) {
        ("std/http", "Header") => "HttpHeader",
        ("std/http", "Request") => "HttpRequest",
        ("std/http", "Response") => "HttpResponse",
        ("std/http", "ClientRequest") => "HttpClientRequest",
        ("std/http", "ClientResponse") => "HttpClientResponse",
        ("std/json", "Value") => "JsonValue",
        _ => "",
    }
}

pub fn canonical_std_type_for_qualified(namespace: &str, name: &str) -> Option<&'static str> {
    match (namespace, name) {
        ("http", "Header") => Some("HttpHeader"),
        ("http", "Request") => Some("HttpRequest"),
        ("http", "Response") => Some("HttpResponse"),
        ("http", "ClientRequest") => Some("HttpClientRequest"),
        ("http", "ClientResponse") => Some("HttpClientResponse"),
        ("json", "Value") => Some("JsonValue"),
        _ => None,
    }
}

pub fn find_std_modules_for_symbol(symbol: &str) -> Vec<&'static str> {
    let mut matches = Vec::new();
    for &path in ALL_STD_MODULES {
        if let Some(m) = resolve_std_module(path)
            && (m.functions.iter().any(|(n, _)| *n == symbol)
                || m.types.iter().any(|t| t.name == symbol))
        {
            matches.push(path);
        }
    }
    matches
}

pub fn find_std_module_for_symbol(symbol: &str) -> Option<&'static str> {
    find_std_modules_for_symbol(symbol).into_iter().next()
}
