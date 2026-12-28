# Nami Documentation (`v0.1.0`)

Welcome to the official documentation for **Nami** (`.nm`) — a natively compiled language with TypeScript-family syntax, Rust-inspired safety, Go-style error handling, and pure **ISO C11** output.

> Covers **Nami `v0.1.0`** (`edition = "2027"`, with backward-compatible `edition = "2026"` per our [Stability Policy](internals/stability-policy.md)).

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
| **CLI / REST API Builder** | [Toolchain & Packages](guide/toolchain.md) → [Standard Library](stdlib/overview.md) → [Build a CLI Tool](cookbooks/cli-tool.md) · [Build a REST API](cookbooks/rest-api.md) |
| **Systems / Rust / Go Developer** | [Memory & ARC](language/memory-and-arc.md) → [Concurrency & C Interop](language/concurrency-and-interop.md) → [Benchmarks](benchmarks.md) |
| **Compiler Contributor** | [Architecture & Roadmap](internals/architecture.md) → [Contributing](internals/contributing.md) → [Stability Policy](internals/stability-policy.md) |

## Complete Contents

### 1. Guide
- [Getting Started](guide/getting-started.md) — install prebuilt binary (Linux, macOS, Windows) or build from source, run your first program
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
- [`std/*` Overview](stdlib/overview.md) — module index and import rules
- [`std/io`](stdlib/io.md) · [`std/fs`](stdlib/fs.md) · [`std/path`](stdlib/path.md) · [`std/os`](stdlib/os.md) · [`std/strings`](stdlib/strings.md) · [`std/math`](stdlib/math.md) · [`std/time`](stdlib/time.md) · [`std/json`](stdlib/json.md) · [`std/http`](stdlib/http.md) · [`std/crypto`](stdlib/crypto.md) · [`std/regex`](stdlib/regex.md) · [`std/cli`](stdlib/cli.md)

### 4. Practical Guides (Cookbooks)
- [Build a CLI Tool](cookbooks/cli-tool.md) — flags, file I/O, errors, and `--release` binary
- [Build a JSON REST API](cookbooks/rest-api.md) — `std/http` server, `decode<T>`/`encode`, testing
- [C Interop & SQLite](cookbooks/c-interop-sqlite.md) — wrapping C headers/libraries with `extern "C"`

### 5. Internals & Performance
- [Compiler Architecture & Roadmap](internals/architecture.md) — 5-crate Rust → ISO C11 pipeline and optimizations
- [Contributing](internals/contributing.md) — running tests, ASan/UBSan + `ARC_LIVE=0`, adding features
- [Stability Policy (`v0.x`)](internals/stability-policy.md) — pre-1.0 development guidelines
- [Benchmarks (22 Suites)](benchmarks.md) — reproducible comparison vs C, Rust, Go, Node.js, and Python 3

---

[← Back to Repository Home](../README.md)
