<div align="center">

# Nami (`nami-lang`)

**TypeScript skin, Rust bones.**

A statically typed, natively compiled programming language that feels immediately familiar to TypeScript/JS developers and compiles directly to **ISO C11** with **zero external Rust dependencies**, **deterministic ARC memory safety**, and **Go-style error handling**.

[![Release](https://img.shields.io/github/v/release/nukumalik/nami-lang?style=flat-square&color=00add8)](https://github.com/nukumalik/nami-lang/releases/tag/v0.1.0)
[![CI](https://img.shields.io/github/actions/workflow/status/nukumalik/nami-lang/ci.yml?branch=main&style=flat-square)](https://github.com/nukumalik/nami-lang/actions/workflows/ci.yml)
[![Backend](https://img.shields.io/badge/backend-ISO%20C11-blue?style=flat-square)](docs/internals/architecture.md)
[![Dependencies](https://img.shields.io/badge/rust%20deps-0-brightgreen?style=flat-square)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)](LICENSE-MIT)
[![Stability](https://img.shields.io/badge/policy-v0.x%20pre--1.0-informational?style=flat-square)](docs/internals/stability-policy.md)

[Get Started](docs/guide/getting-started.md) · [Documentation](docs/README.md) · [From TypeScript](docs/guide/from-typescript.md) · [Standard Library](docs/stdlib/overview.md) · [Benchmarks](docs/benchmarks.md)

</div>

---

## Nami in 60 Seconds

```typescript
import { println } from "std/io"
import { decode, encode } from "std/json"

type User = {
  id!: int         // required & always immutable
  name: string     // mutable only on `let` instances
  email?: string   // optional (string?), defaults to null
}

function parseUser(raw: string): [User, Error?] {
  const user = decode<User>(raw)?  // early-return error propagation
  return [user, null]
}

function main(): void {
  const [user, err] = parseUser("{\"id\":7,\"name\":\"Nami\"}")
  if (err != null) {
    println(`failed: ${err.message}`)  // flow-sensitive narrowing
    return
  }
  println(`Hello, ${user.name}! id=${user.id:04d} json=${encode(user)}`)
}
```

Output:

```text
Hello, Nami! id=0007 json={"id":7,"name":"Nami","email":null}
```

- **No hidden exceptions** — `[val, err]` tuples with compiler-enforced checking before use.
- **No garbage collector pauses** — stack value types + scope-based recursive ARC (`ARC_LIVE=0`) + `weak T?` cycle breaking.
- **No implicit coercions** — strict `bool`, explicit `toInt`/`toFloat`/`toString`/`toBool`, fixed-width `i32`/`u8`/`f32`.
- **Batteries included** — virtual `std/*` modules (hardened `epoll`/`kqueue` HTTP/1.1 server with chunked decoding, `SIGINT`/`SIGTERM` graceful shutdown, cookies & bounded multipart; zero-dep OS CSPRNG & Base64URL `std/crypto`; pure C11 Pike VM regex), Git package manager (`nami.toml` with `edition = "2027"`), `import c` header importer, contextual `arena { ... }`, `view T` borrowing, `nami test`, `nami fmt`, `nami replay`, `nami lsp`, and [VS Code extension](editors/vscode/README.md).

---

## Install

### Prebuilt Binary (`v0.1.0`)

Download the archive for your platform from [GitHub Releases](https://github.com/nukumalik/nami-lang/releases/tag/v0.1.0) (includes `SHA256SUMS.txt`):

```bash
# Linux (x86_64)
curl -fsSLO https://github.com/nukumalik/nami-lang/releases/download/v0.1.0/nami-v0.1.0-linux-x86_64.tar.gz
tar -xzf nami-v0.1.0-linux-x86_64.tar.gz
sudo mv nami /usr/local/bin/

# macOS (Apple Silicon / arm64)
curl -fsSLO https://github.com/nukumalik/nami-lang/releases/download/v0.1.0/nami-v0.1.0-macos-arm64.tar.gz
tar -xzf nami-v0.1.0-macos-arm64.tar.gz
sudo mv nami /usr/local/bin/
```

```powershell
# Windows (x86_64 — PowerShell)
Invoke-WebRequest -Uri https://github.com/nukumalik/nami-lang/releases/download/v0.1.0/nami-v0.1.0-windows-x86_64.zip -OutFile nami-windows.zip
Expand-Archive nami-windows.zip -DestinationPath "$HOME\nami"
# Add "$HOME\nami" to your User PATH
```

Requires a C11 compiler (`cc`, GCC, Clang, or MSVC `cl.exe` with `/std:c11`). On **Windows**, Nami supports **MinGW-w64 (`gcc`)**, **Clang**, and **MSVC (`cl.exe` / `clang-cl.exe`)**. See [Getting Started](docs/guide/getting-started.md#windows-toolchain-setup) for setup details.

### Build from Source

Requires Rust (edition `2024`, `rustc 1.100+`) and a C11 compiler (`gcc` or `clang`):

```bash
git clone https://github.com/nukumalik/nami-lang.git
cd nami-lang
cargo build --release -p nami_cli
./target/release/nami run examples/hello.nm
```

---

## Benchmark Highlights

Measured head-to-head across **22 suites** via `python3 benchmarks/run.py --runs 7`. See [latest Azure Xeon 8573C results & methodology](docs/benchmarks.md) for current numbers across all 22 suites.

| Benchmark | **Nami** | C (`-O2`) | Rust (`-O`) | Go | Node.js | Python 3 |
|---|---:|---:|---:|---:|---:|---:|
| **Cold startup** (`hello_world`) | **0.56 ms** | 0.59 ms | 1.04 ms | 1.07 ms | 25.34 ms | 11.52 ms |
| **Dense matmul** (`200×200`) | **3.02 ms** | 3.02 ms | 2.90 ms | 7.88 ms | 51.04 ms | 912.82 ms |
| **Array HOF** (`filter+map+sum`, 500K) | **2.56 ms** | 4.07 ms | 3.01 ms | 7.64 ms | 67.68 ms | 97.72 ms |
| **Typed JSON** (`decode`/`encode`, 50K) | **21.66 ms** | 15.13 ms | 19.81 ms | 136.19 ms | 91.84 ms | 281.61 ms |
| **50 MB line scan** (time / Peak RSS) | **47.78 ms** / 52 MB | 37.13 ms / 52 MB | 42.91 ms / 53 MB | 75.74 ms / 105 MB | 160.27 ms / 155 MB | 223.80 ms / 141 MB |
| **HTTP plaintext** (`wrk -t2 -c16 -d3s`) | **34,165 req/s** | 33,342 req/s | — | 27,171 req/s | 19,603 req/s | 1,550 req/s |
| **HTTP JSON echo** (`POST /echo`) | **29,060 req/s** | — | — | 20,300 req/s | 13,269 req/s | 1,491 req/s |

Typical stripped binary sizes: **14.1 KB – 42.1 KB**.

---

## Choose Your Learning Path

| Who you are | Start here |
|---|---|
| **TypeScript / JavaScript dev** | [Getting Started](docs/guide/getting-started.md) → [From TypeScript to Nami](docs/guide/from-typescript.md) → [Syntax & Types](docs/language/syntax-and-types.md) |
| **Building a CLI or REST API** | [Toolchain & Packages](docs/guide/toolchain.md) → [Standard Library](docs/stdlib/overview.md) → [CLI Tool Guide](docs/cookbooks/cli-tool.md) · [REST API Guide](docs/cookbooks/rest-api.md) |
| **Systems / Rust / Go dev** | [Memory & ARC](docs/language/memory-and-arc.md) → [Concurrency & C Interop](docs/language/concurrency-and-interop.md) → [Benchmarks](docs/benchmarks.md) |
| **Contributor / compiler hacker** | [Compiler Architecture](docs/internals/architecture.md) → [Contributing](docs/internals/contributing.md) → [Stability Policy](docs/internals/stability-policy.md) |

---

## Documentation Map

Browse the full documentation in [`docs/`](docs/README.md):

- **Guide:** [Getting Started](docs/guide/getting-started.md) · [From TypeScript](docs/guide/from-typescript.md) · [Toolchain & Packages](docs/guide/toolchain.md)
- **Language:** [Syntax & Types](docs/language/syntax-and-types.md) · [Functions & Closures](docs/language/functions-and-closures.md) · [Structs, Unions & `switch`](docs/language/structs-unions-switch.md) · [Errors & Nullables](docs/language/errors-and-nullables.md) · [Collections & Loops](docs/language/collections-and-loops.md) · [Generics & Interfaces](docs/language/generics-and-interfaces.md) · [Type Conversions](docs/language/type-conversions.md) · [Modules](docs/language/modules.md) · [Memory & ARC](docs/language/memory-and-arc.md) · [Concurrency & C Interop](docs/language/concurrency-and-interop.md)
- **Standard Library:** [`std/*` Overview](docs/stdlib/overview.md) · [`io`](docs/stdlib/io.md) · [`fs`](docs/stdlib/fs.md) · [`path`](docs/stdlib/path.md) · [`os`](docs/stdlib/os.md) · [`strings`](docs/stdlib/strings.md) · [`math`](docs/stdlib/math.md) · [`time`](docs/stdlib/time.md) · [`json`](docs/stdlib/json.md) · [`http`](docs/stdlib/http.md) · [`crypto`](docs/stdlib/crypto.md) · [`regex`](docs/stdlib/regex.md) · [`cli`](docs/stdlib/cli.md)
- **Cookbooks:** [Build a CLI Tool](docs/cookbooks/cli-tool.md) · [Build a REST API](docs/cookbooks/rest-api.md) · [C Interop & SQLite](docs/cookbooks/c-interop-sqlite.md)
- **Internals:** [Architecture & Roadmap](docs/internals/architecture.md) · [Contributing](docs/internals/contributing.md) · [Stability Policy](docs/internals/stability-policy.md) · [Benchmarks](docs/benchmarks.md)

## Quick Commands

```bash
nami init my-app          # scaffold a new project
nami run main.nm          # compile & run natively
nami build --release      # build optimized native binary (-O2 -DNDEBUG)
nami test                 # run built-in unit tests
nami fmt --check          # check formatting
nami add <git-url>        # add a Git dependency to nami.toml
```

Run `cargo test --workspace` to execute the compiler test suite (**121 tests**).
