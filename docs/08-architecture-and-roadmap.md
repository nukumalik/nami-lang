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

## Current Memory Model (v0.2)

- Primitives, value structs, discriminated unions, nullable `T?`, tuples, and array headers live as **value types on the stack**.
- Strings use **`nami_str_t` (`{ const char* ptr; int64_t* rc; }`)** with **compile-time scope-based ARC**:
  - Static string literals set `rc = NULL` (zero `malloc`, zero `free`).
  - Heap strings from `nami_format`, `toString`, `string + string`, and `arr.join(sep)` start at `rc = 1`, are retained on copy, moved on `return localStr`, safely released on reassignment, and automatically released at scope exit (including per-iteration inside loops and on `break`/`continue`).
- **Unified recursive ownership (`owned_scopes`):** `String`, `Error`, `Array`, `Map`, `Struct`, `Union`, `Tuple`, `Optional`, and `ref type`/`weak` values all share one scope-tracking stack with generated recursive `*_retain` / `*_release` / `*_clone` / `*_free` helpers (forward-declared before bodies so arbitrarily nested types compile in ISO C11).
- **Reference types & cycle breaking (`ref type` + `weak T?`):**
  - `ref type T` allocates a single Swift-style control block (`{ int64_t strong_rc; int64_t weak_rc; <fields...> }`).
  - `weak T?` holds a non-owning pointer that automatically reads as `null` (`ptr == NULL || strong_rc == 0`) once all strong references drop, breaking reference cycles deterministically without a stop-the-world GC.
  - Upgrading `weak T?` → `T?` calls `*_weak_load`, retaining `strong_rc` safely; assigning `T`/`T?` → `weak T?` calls `*_weak_from_strong`.
- Compile with `-DNAMI_ARC_DEBUG` to report `ARC_LIVE=<n>` on `stderr` at program exit across **all** heap types: `String`, `Array`, `Map`, and `ref type` control blocks (verified `ARC_LIVE=0` in tests).

## Current Limitations (v0.2)

- Arrow functions currently support expression bodies (`x => expr`) inside `map`, `filter`, `find`, and `forEach` (block-body closures stored in variables are not yet implemented).
- Extension methods support direct calls on variables/values (chained mutating calls on temporaries are rejected).
- `switch` currently targets discriminated unions with `bool` or `string` literal tags.

## Roadmap

- **v0.2:**
  - ~~Extend compile-time ARC to structs containing heap fields and cycle handling~~ *(done: recursive `owned_scopes` ARC + `ref type` / `weak T?`)*
  - Fixed-width numeric types (`i32`, `u8`, `f32`)
- **v0.3:**
  - Broader standard library (net, JSON)
  - Richer fix hints on diagnostics
- **v1.0+:**
  - Cranelift backend for fast debug builds and LLVM backend for max-optimization release builds
