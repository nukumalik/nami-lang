# Nami Documentation (`v1.0.0`)

Welcome to the official documentation for **Nami** (`.nm`) — a natively compiled language with TypeScript-family syntax, Rust-inspired safety, Go-style error handling, and pure **ISO C11** output.

> Every code example and API documented here targets **Nami `v1.0.0`** (covered by our [v1.x Stability Policy](internals/stability-policy.md)).

## Learning Map

```mermaid
flowchart LR
    Start["Getting Started"] --> TS["From TypeScript"]
    Start --> Tool["Toolchain & Packages"]
    TS --> Lang["Language Reference"]
    Tool --> Std["Standard Library (std/*)"]
    Lang --> Mem["Memory & ARC"]
    Lang --> Async["Concurrency & C Interop"]
    Std --> CLI["Guide: CLI Tool"]
    Std --> API["Guide: REST API"]
    Async --> SQL["Guide: C Interop / SQLite"]
    Mem --> Arch["Internals: Architecture"]
```

## Choose Your Reading Path

| Audience | Recommended sequence |
|---|---|
| **TypeScript / JavaScript Developer** | [Getting Started](guide/getting-started.md) → [From TypeScript](guide/from-typescript.md) → [Syntax & Types](language/syntax-and-types.md) → [Errors & Nullables](language/errors-and-nullables.md) |
| **CLI / REST API Builder** | [Toolchain & Packages](guide/toolchain.md) → [Standard Library](stdlib/overview.md) → [Build a CLI Tool](guides/cli-tool.md) · [Build a REST API](guides/rest-api.md) |
| **Systems / Rust / Go Developer** | [Memory & ARC](language/memory-and-arc.md) → [Concurrency & C Interop](language/concurrency-and-interop.md) → [Benchmarks](09-benchmarks.md) |
| **Compiler Contributor** | [Architecture & Roadmap](internals/architecture.md) → [Contributing](internals/contributing.md) → [Stability Policy](internals/stability-policy.md) |

## Complete Contents

### 1. Guide
- [Getting Started](guide/getting-started.md) — install prebuilt binary or build from source, run your first program
- [From TypeScript to Nami](guide/from-typescript.md) — side-by-side mental model & cheat sheet for TS/JS developers
- [Toolchain & Packages](guide/toolchain.md) — `init`, `run`, `build`, `test`, `fmt`, `add`, `install`, `lsp`, and VS Code extension

### 2. Language Reference
- [Syntax & Types](language/syntax-and-types.md) — comments, Go-style ASI, primitives, fixed-width numerics, `const`/`let`, template format specifiers
- [Functions, Closures & Methods](language/functions-and-closures.md) — functions, first-class closures, extension methods, auto-inferred `self`
- [Structs, Unions & Exhaustive `switch`](language/structs-unions-switch.md) — value structs, `!`/`?` modifiers, discriminated unions, exhaustive matching
- [Error Handling & Nullables](language/errors-and-nullables.md) — `[val, err]` tuples, `T?`, flow narrowing, `?`, `?.`, `??`
- [Collections & Loops](language/collections-and-loops.md) — `T[]`, `Map<K, V>`, HOF (`map`/`filter`/`find`/`forEach`), `for..of`, `for`, `while`
- [Generics & Interfaces](language/generics-and-interfaces.md) — `<T>`, interface bounds, monomorphization, structural interfaces
- [Type Conversions](language/type-conversions.md) — explicit `toInt`, `toI32`, `toU8`, `toF32`, `toFloat`, `toString`, `toBool`
- [Modules (`import` / `export`)](language/modules.md) — multi-file imports, strict exports, cycle detection, virtual `std/*`
- [Memory Model & ARC](language/memory-and-arc.md) — stack vs heap, unified recursive ARC, `ref type` + `weak T?` cycle breaking
- [Concurrency & C Interop](language/concurrency-and-interop.md) — hybrid `async`/`await` (`Promise<T>`) and `extern "C"`

### 3. Standard Library
- [`std/*` Overview](stdlib/overview.md) — `io`, `fs`, `path`, `os`, `strings`, `math`, `time`, `json`, `http`, `crypto`, `regex`, `cli`

### 4. Practical Guides (Cookbooks)
- [Build a CLI Tool](guides/cli-tool.md) — flags, file I/O, errors, and `--release` binary
- [Build a JSON REST API](guides/rest-api.md) — `std/http` server, `decodeJSON<T>`/`encodeJSON`, testing
- [C Interop & SQLite](guides/c-interop-sqlite.md) — wrapping C headers/libraries with `extern "C"`

### 5. Internals & Performance
- [Compiler Architecture & Roadmap](internals/architecture.md) — 5-crate Rust → ISO C11 pipeline and optimizations
- [Contributing](internals/contributing.md) — running tests, ASan/UBSan + `ARC_LIVE=0`, adding features
- [Stability Policy (`v1.x`)](internals/stability-policy.md) — compatibility guarantees and deprecation process
- [Benchmarks (22 Suites)](09-benchmarks.md) — reproducible comparison vs C, Rust, Go, Node.js, and Python 3

---

[← Back to Repository Home](../README.md)
