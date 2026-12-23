[Docs Home](../README.md) / Internals / Architecture & Roadmap

# Compiler Architecture & Roadmap

`nami-lang` is a **5-crate Rust workspace** with **zero external Rust dependencies** that lowers `.nm` source directly to pure **ISO C11**.

## Pipeline

```mermaid
flowchart LR
    Src[".nm source"] --> Lex["nami_lexer<br/>(Tokens + Span + ASI)"]
    Lex --> Parse["nami_parser<br/>(Recursive-descent + Pratt AST)"]
    Parse --> Types["nami_types<br/>(Narrowing, exhaustiveness,<br/>mutability, monomorphization)"]
    Types --> Codegen["nami_codegen_c<br/>(ISO C11 + ARC + std/* runtimes)"]
    Codegen --> CC["cc -O2 -std=c11"]
    CC --> Bin["Native binary (14–42 KB)"]
```

## Workspace Crates

| Crate | Responsibility |
|---|---|
| `crates/nami_lexer` | Tokenizer, `Span` tracking, template format specs, Go-style ASI |
| `crates/nami_parser` | Recursive-descent + Pratt parser, AST definitions |
| `crates/nami_types` | Type checking, flow narrowing, exhaustiveness, mutability inference (`infer_mutating_methods()`), generics monomorphization, typo hints |
| `crates/nami_codegen_c` | ISO C11 emitter, unified `owned_scopes` ARC, `ref type`/`weak`, closures, JSON streaming serde, HTTP keep-alive server, loop fusions |
| `crates/nami_cli` | `nami` binary (`init`, `run`, `build`, `test`, `fmt`, `check`, `emit-c`, `lex`, `parse`, `add`, `install`, `lsp`) |

## Key Design Decisions & Optimizations (`v1.0.0`)

- **Value-first layout:** Primitives, value structs, discriminated unions, tuples, `T?`, and array headers live on the stack.
- **Unified recursive ARC (`owned_scopes`):** Single scope-tracking stack releases `string`, `Error`, `T[]`, `Map`, structs, unions, tuples, optionals, and `ref type` deterministically — verified `ARC_LIVE=0` + ASan/UBSan across all 25 examples.
- **Non-inline recursive `*_release`:** Keeps binary size tiny (e.g., `binary_trees`: 50.1 KB → **14.1 KB**, cold compile 690 ms → **135 ms**).
- **Direct zero-DOM `decodeJSON<T>` & stack-buffered `encodeJSON`:** Parses directly from `const char**` cursor without building an intermediate `JsonValue` DOM (**2.07× faster**).
- **Zero-copy `memchr` `for..of split` fusion:** Eliminates per-line heap allocation when the loop variable is read-only and non-escaping (**2.00× faster**, Peak RSS 121 MB → **52.8 MB**).
- **3-stage `filter+map+sum` fusion & hoisted AXPY loop:** Enables GCC `-O2` auto-vectorization (**#1 on `array_hof`**, tied with C on `matmul`).
- **Cached `json_rt.o` & 16-slot POSIX `regex_t` LRU cache.**
- **Hybrid concurrency:** Single-threaded user code (zero atomic ARC overhead) + lazy 4-thread POSIX worker pool for async I/O.

## Roadmap (Post-`v1.0.0`)

Items intentionally deferred to `v1.1+` / `v2.0`:
- Standalone LLVM / Cranelift backend
- Web targets (`--target=js`, `--target=wasm`)
- Mobile cross-compilation (`--target=android`, `--target=ios`)
- Central package registry (`pkg.nami-lang.org`)
- Macro systems / metaprogramming

See [Benchmarks (22 Suites)](../09-benchmarks.md) for measured performance numbers.

---

[← Guide: C Interop & SQLite](../guides/c-interop-sqlite.md) | [Docs Home](../README.md) | [Next: Contributing →](contributing.md)
