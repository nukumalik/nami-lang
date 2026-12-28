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
| `crates/nami_parser` | Recursive-descent + Pratt parser, AST definitions (incl. `import c`, `arena { ... }`, `view` params) |
| `crates/nami_types` | Type checking, flow narrowing, exhaustiveness, mutability inference, generics monomorphization, non-escaping `view` checks, sandboxed `comptime` evaluator & `Refinement` validators (`comptime.rs`) |
| `crates/nami_codegen_c` | ISO C11 emitter, unified `owned_scopes` ARC, `_Thread_local` `ref type` freelists, internal ANF/IR pass (`ir.rs`), portable `nami_channel_t` runtime (`channel_runtime.rs`), JSON streaming serde, `epoll`/`kqueue` HTTP server, zero-alloc Pike VM regex |
| `crates/nami_cli` | `nami` binary (`init`, `run`, `build`, `test`, `fmt`, `check`, `emit-c`, `lex`, `parse`, `add`, `install`, `lsp`, `replay`, `--version`), MSVC driver, `c_import.rs`, `replay.rs`, `libnami_rt.a` & `.o` build caches, `edition = "2026"/"2027"` |

## Key Design Decisions & Optimizations (`v0.1.0`)

- **Value-first layout:** Primitives, value structs, discriminated unions, tuples, `T?`, and array headers live on the stack.
- **Unified recursive ARC (`owned_scopes`):** Single scope-tracking stack releases `string`, `Error`, `T[]`, `Map`, structs, unions, tuples, optionals, and `ref type` deterministically — verified `ARC_LIVE=0` + ASan/UBSan.
- **Thread-isolated `ref type` freelist pool:** Strict-aliasing-safe O(1) per-type freelist (`memcpy(..., sizeof(void*))`) marked `NAMI_TLS` (`_Thread_local` / `__declspec(thread)`), disabled under `NAMI_ARC_DEBUG` / `NAMI_NO_POOL`.
- **Internal ANF/IR ownership pass (`ir.rs`):** LIFO temporary-release planner (`Owned`/`Borrowed`/`Temp`) and adjacent `Retain`/`Release` peephole elision.
- **Non-inline recursive `*_release`:** Keeps binary size tiny (14–42 KB typical stripped binaries).
- **Direct zero-DOM `decode<T>` & stack-buffered `encode`:** Parses directly from `const char**` cursor without building an intermediate `JsonValue` DOM.
- **Zero-copy `memchr` `for..of split` fusion & 3-stage `filter+map+sum` fusion.**
- **Extended `libnami_rt.a` & `.o` build cache:** Precompiled `json_rt.c`, `regex_rt.c`, and `json_serde_rt.c` archives + content-addressed `~/.cache/nami/obj/` caching.
- **`epoll`/`kqueue` HTTP server (hardened):** O(ready events) event loop on Linux (`epoll`) and macOS/BSD (`kqueue`) scaling dynamically up to 65,536 fds, with `WSAPoll`/`poll` fallback on Windows. Includes `ServeOptions` limits (`maxHeaderBytes = 65536`, `maxBodyBytes = 10 MiB`, `idleTimeoutMs`, `readTimeoutMs`, `shutdownTimeoutMs`, `captureBodyBytes = false`), exact-length header matching, leading/trailing OWS trimming, smuggling defense (`TE`+`CL`, bare `\n`, obs-fold, embedded `\0`, mandatory HTTP/1.1 `Host`), chunked decoding, RFC 9110 `Date`/`204`/`304`/`HEAD`, repeated `Set-Cookie`/`rawHeaders`, signed cookies (auto-emitting `crypto_runtime.rs`), bounded `parseMultipart` (max 64 parts), and `SIGINT`/`SIGTERM` graceful draining.
- **Zero-dependency `std/crypto`:** Pure ISO C11 SHA-256 / HMAC-SHA256 (with key zeroization), RFC 4648 §5 Base64URL, constant-time compare (`string` & `u8[]`), and fail-closed OS CSPRNG (`getentropy`/`/dev/urandom`, `arc4random_buf`, Windows `BCryptGenRandom` with automatic `bcrypt` linking).
- **Hoisted inline call-arg temps:** Both `ExprKind::Call` and `ExprKind::Template` temporaries passed directly as call arguments are hoisted and released deterministically (`ARC_LIVE=0`).
- **Zero-alloc Pike VM `std/regex`:** Stack buffers for patterns ≤ 64 VM instructions, single combined arena allocation for larger patterns, 16-slot LRU cache.
- **Windows MSVC support:** Native `cl.exe` / `clang-cl.exe` + `lib.exe` flag translation verified by the `windows-msvc` CI job.

## Feature Status

| Area | Status in `v0.1.0` |
|---|---|
| `std/http` & `std/crypto` Hardening | Shipped (RFC 9110, smuggling/CRLF defenses, chunked, graceful shutdown, CSPRNG, constant-time, Base64URL, bounded multipart, hardened POSIX `curl` fallback) |
| `import c "header.h"` | Shipped (`cc -E -P` / `cl.exe /EP`, cache, `string?`/`ptr?` mapping) |
| `arena { ... }` & `view T` params | Shipped (contextual keyword, lexical scope, non-escaping `view` check) |
| Multi-core concurrency | Foundation shipped (`_Thread_local` freelists, `nami_channel_t`, `nami_frozen_hdr_t`; language `spawn`/`TaskGroup` syntax pending) |
| `comptime` & Refinements | Foundation shipped (`ComptimeEvaluator`, `FieldMeta`, `Refinement`; surface syntax pending) |
| `nami replay` / QBE / WASM | Replay CLI & `.nmreplay` format shipped; `--backend=qbe` & `--target=wasm` planned |
| Editions (`edition = "2026"` / `"2027"`) | Manifest support shipped |

See [Benchmarks (22 Suites)](../benchmarks.md).

---

[← Guide: C Interop & SQLite](../cookbooks/c-interop-sqlite.md) | [Docs Home](../README.md) | [Next: Contributing →](contributing.md)
