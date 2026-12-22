# Compiler Architecture & Roadmap

## Workspace Pipeline

`nami-lang` is a 5-crate Rust workspace (zero external dependencies):

```text
crates/
├── nami_lexer      # Tokenizer, Span tracking, template strings, Go-style ASI
├── nami_parser     # Recursive-descent + Pratt parser, AST definitions
├── nami_types      # Type checker, narrowing, exhaustiveness, mutability inference
├── nami_codegen_c  # ISO C11 emitter + tiny stack-value runtime
└── nami_cli        # `nami` binary (lex, parse, check, emit-c, build, run)
```

```text
.nm source
   │
   ▼
nami_lexer      → Vec<Token> (with Span + Go-style auto-semicolons)
   │
   ▼
nami_parser     → Program AST
   │
   ▼
nami_types      → validated types, deep const, narrowing, exhaustiveness,
   │              and shared `infer_mutating_methods()`
   ▼
nami_codegen_c  → ISO C11 source
   │
   ▼
cc -O2 -std=c11 → native binary
```

## Current Memory Model (v0.1)

- Primitives, structs, discriminated unions, nullable `T?`, tuples, and array headers live as **value types on the stack**.
- Strings use **`nami_str_t` (`{ const char* ptr; int64_t* rc; }`)** with **compile-time scope-based ARC**:
  - Static string literals set `rc = NULL` (zero `malloc`, zero `free`).
  - Heap strings from `nami_format`, `toString`, `string + string`, and `arr.join(sep)` start at `rc = 1`, are retained on copy, moved on `return localStr`, safely released on reassignment, and automatically released at scope exit (including per-iteration inside loops and on `break`/`continue`).
  - Compile with `-DNAMI_ARC_DEBUG` to report `ARC_LIVE=<n>` on `stderr` at program exit (verified `ARC_LIVE=0` in tests).

## Current Limitations (v0.1)

- Single-file compilation (no `import`/`export` module system yet).
- Closures/lambdas (`x => expr`), maps, and generics `<T>` are not yet implemented.
- Extension methods support direct calls on variables/values (chained mutating calls on temporaries are rejected).
- `switch` currently targets discriminated unions with `bool` or `string` literal tags.
- Error propagation sugar (`?` postfix operator) is not yet implemented.

## Roadmap

- **v0.2:**
  - Extend compile-time ARC to structs containing heap fields and cycle handling; single-allocation `nami_format`
  - Error propagation sugar (`?`) and `interface` contracts
  - Arrow functions/closures for higher-order array methods (`map`, `filter`, `find`)
  - Fixed-width numeric types (`i32`, `u8`, `f32`)
- **v0.3:**
  - Module system (`import`/`export`), minimal standard library (I/O, fs, net, JSON)
  - Generics `<T>`
  - Rich Rust-style diagnostic rendering with source snippets and fix hints
- **v1.0+:**
  - Cranelift backend for fast debug builds and LLVM backend for max-optimization release builds
