[Docs Home](../README.md) / Guide / Getting Started

# Getting Started

This guide gets you from zero to running a natively compiled Nami (`.nm`) program in under two minutes.

## Prerequisites

- A C compiler accessible as `cc` (GCC or Clang supporting `-std=c11`)
- *(Only if building from source)* Rust toolchain (edition `2024`, `rustc 1.100+`)

## Install Nami

### Option A: Prebuilt Binary (`v1.0.0`)

```bash
# Linux (x86_64)
curl -fsSLO https://github.com/nukumalik/nami-lang/releases/download/v1.0.0/nami-v1.0.0-linux-x86_64.tar.gz
tar -xzf nami-v1.0.0-linux-x86_64.tar.gz
sudo mv nami /usr/local/bin/

# macOS (Apple Silicon / arm64)
curl -fsSLO https://github.com/nukumalik/nami-lang/releases/download/v1.0.0/nami-v1.0.0-macos-arm64.tar.gz
tar -xzf nami-v1.0.0-macos-arm64.tar.gz
sudo mv nami /usr/local/bin/
```

### Option B: Build from Source

```bash
git clone https://github.com/nukumalik/nami-lang.git
cd nami-lang
cargo build --release -p nami_cli
# Binary output: target/release/nami
```

## Create Your First Project

Scaffold a project with `nami init` (creates `nami.toml`, `main.nm` with a sample `test`, `.gitignore`, and `README.md`):

```bash
nami init hello-nami
cd hello-nami
nami run
nami test
```

Or run a single file directly (`main.nm`):

```typescript
import { println } from "std/io"

function add(a: int, b: int): int {
  return a + b
}

function greeting(name: string): string {
  return `Hello, ${name}!`
}

function main(): void {
  const sum = add(10, 1)
  println(sum)
  println(greeting("Nami"))
}
```

```bash
nami run main.nm
```

Output:

```text
11
Hello, Nami!
```

## Build a Production Binary

`nami build` defaults to debug (`-O0 -g`). For optimized, small native binaries:

```bash
nami build main.nm --release --strip -o ./hello
./hello
```

## Included Examples

Run any example in [`examples/`](../../examples/) with `nami run examples/<name>.nm`:

| Category | Examples |
|---|---|
| **Basics & types** | `hello.nm`, `numeric_types.nm`, `conversions.nm`, `strings.nm`, `format_and_switch.nm` |
| **Collections & functions** | `arrays_and_loops.nm`, `dynamic_arrays.nm`, `maps.nm`, `arrows.nm`, `closures.nm` |
| **Data, errors & memory** | `structs.nm`, `unions.nm`, `interfaces.nm`, `generics.nm`, `error_handling.nm`, `propagation_and_chaining.nm`, `arc_strings.nm`, `ref_weak.nm` |
| **Modules, stdlib & testing** | `modules/main.nm`, `cli_io.nm`, `os_helpers.nm`, `json.nm`, `http_server.nm`, `tests_demo.nm` |
| **Concurrency & C interop** | `async_demo.nm`, `extern_c_math.nm`, `extern_c_custom/`, `sqlite3/` |

---

[← Docs Home](../README.md) | [Docs Home](../README.md) | [Next: From TypeScript →](from-typescript.md)
