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
- Formatted strings created by `nami_format` (used for template interpolation and `toString`) are currently heap-allocated via `malloc` with a `TODO` marker for automatic deallocation when the compile-time ARC lowering pass lands.

## Current Limitations (v0.1)

- Single-file compilation (no `import`/`export` module system yet).
- Dynamic/growable arrays (`push`/`pop`), maps, and generics `<T>` are not yet implemented.
- Extension methods support direct calls on variables/values (chained mutating calls on temporaries are rejected).
- `switch` currently targets discriminated unions with `bool` or `string` literal tags.
- `break` and `continue` inside loops are not yet implemented.
- Error propagation sugar (`?` postfix operator) is not yet implemented.

## Roadmap

- **v0.2:**
  - Compile-time ARC lowering pass (automatic `free`/move optimization for heap strings and dynamic arrays)
  - Dynamic arrays (`push`/`pop`), `break`/`continue`, `interface` contracts
  - Error propagation sugar (`?`)
  - Fixed-width numeric types (`i32`, `u8`, `f32`)
- **v0.3:**
  - Module system (`import`/`export`), minimal standard library (I/O, fs, net, JSON)
  - Generics `<T>`
  - Rich Rust-style diagnostic rendering with source snippets and fix hints
- **v1.0+:**
  - Cranelift backend for fast debug builds and LLVM backend for max-optimization release builds
