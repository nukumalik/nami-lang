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
                    "readFile",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "writeFile",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "appendFile",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "fileExists",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "removeFile",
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
                    "readDir",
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
                    "readFileAsync",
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
                    "absInt",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: Type::Int,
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
                    "minInt",
                    FnSig {
                        params: vec![Type::Int, Type::Int],
                        return_type: Type::Int,
                    },
                ),
                (
                    "maxInt",
                    FnSig {
                        params: vec![Type::Int, Type::Int],
                        return_type: Type::Int,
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
                    "pi",
                    FnSig {
                        params: vec![],
                        return_type: Type::Float,
                    },
                ),
                (
                    "e",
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
                    "nowMs",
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
                    "monotonicMs",
                    FnSig {
                        params: vec![],
                        return_type: Type::Int,
                    },
                ),
                (
                    "sleepMs",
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
                    "formatISO",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: Type::String,
                    },
                ),
                (
                    "formatTime",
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
                    "parseJSON",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(jv.clone()),
                    },
                ),
                (
                    "toJSON",
                    FnSig {
                        params: vec![jv],
                        return_type: Type::String,
                    },
                ),
                (
                    "decodeJSON",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::Named("JsonValue".to_string())),
                    },
                ),
                (
                    "encodeJSON",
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
                    "httpGet",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "httpPost",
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
                            Type::Fn(vec![req], Box::new(resp.clone())),
                        ],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "textResponse",
                    FnSig {
                        params: vec![Type::Int, Type::String],
                        return_type: resp.clone(),
                    },
                ),
                (
                    "jsonResponse",
                    FnSig {
                        params: vec![Type::Int, Type::String],
                        return_type: resp.clone(),
                    },
                ),
                (
                    "httpRequest",
                    FnSig {
                        params: vec![Type::Named("HttpClientRequest".to_string())],
                        return_type: err_tuple(Type::Named("HttpClientResponse".to_string())),
                    },
                ),
                (
                    "statusResponse",
                    FnSig {
                        params: vec![Type::Int],
                        return_type: resp,
                    },
                ),
            ],
            types: vec![
                http_request_type_def(),
                http_response_type_def(),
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
                    "hexEncode",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "hexDecode",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "base64Encode",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::String,
                    },
                ),
                (
                    "base64Decode",
                    FnSig {
                        params: vec![Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
            ],
            types: vec![],
        }),
        "std/regex" => Some(StdModule {
            path: "std/regex",
            functions: vec![
                (
                    "regexMatch",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Bool),
                    },
                ),
                (
                    "regexFind",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(opt(Type::String)),
                    },
                ),
                (
                    "regexFindAll",
                    FnSig {
                        params: vec![Type::String, Type::String],
                        return_type: err_tuple(Type::Array(Box::new(Type::String))),
                    },
                ),
                (
                    "regexReplace",
                    FnSig {
                        params: vec![Type::String, Type::String, Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "regexReplaceAll",
                    FnSig {
                        params: vec![Type::String, Type::String, Type::String],
                        return_type: err_tuple(Type::String),
                    },
                ),
                (
                    "regexSplit",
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
                    "getFlag",
                    FnSig {
                        params: vec![Type::String],
                        return_type: opt(Type::String),
                    },
                ),
                (
                    "hasFlag",
                    FnSig {
                        params: vec![Type::String],
                        return_type: Type::Bool,
                    },
                ),
                (
                    "positionalArgs",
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

pub fn find_std_module_for_symbol(symbol: &str) -> Option<&'static str> {
    for &path in ALL_STD_MODULES {
        if let Some(m) = resolve_std_module(path)
            && (m.functions.iter().any(|(n, _)| *n == symbol)
                || m.types.iter().any(|t| t.name == symbol))
        {
            return Some(path);
        }
    }
    None
}
