[Docs Home](../README.md) / Guide / Getting Started

# Getting Started

This guide gets you from zero to running a natively compiled Nami (`.nm`) program in under two minutes.

## Prerequisites

- **Linux / macOS:** A C compiler accessible as `cc` (GCC or Clang supporting `-std=c11`).
- **Windows:** **MinGW-w64 (`gcc`)**, **Clang** (LLVM for Windows), or **MSVC (`cl.exe` / `clang-cl.exe`)** on `PATH` (see [Windows Toolchain Setup](#windows-toolchain-setup) below).
- *(Only if building from source)* Rust toolchain (edition `2024`, `rustc 1.100+`).

## Install Nami

### Option A: Prebuilt Binary (`v0.1.0`)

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
# Add "$HOME\nami" to your User PATH, then open a new terminal:
nami --version
```

### Windows Toolchain Setup

Nami compiles `.nm` programs to ISO C11 and invokes a C compiler driver on your machine. On Windows, install one of the supported toolchains:

1. **MinGW-w64 (`gcc`)** *(recommended)*:
   - Via [MSYS2](https://www.msys2.org/): install MSYS2, run `pacman -S mingw-w64-ucrt-x86_64-gcc`, and add `C:\msys64\ucrt64\bin` to your `PATH`.
   - Or via [winget](https://learn.microsoft.com/en-us/windows/package-manager/winget/): `winget install BrechtSanders.WinLibs.POSIX.UCRT`.
2. **Clang (LLVM)**:
   - Install via `winget install LLVM.LLVM` (with a MinGW-w64 sysroot/runtime available) and ensure `clang` is on your `PATH`.
3. **MSVC (`cl.exe` / `clang-cl.exe`)**:
   - Run inside a **Visual Studio Developer Command Prompt** (or PowerShell with `cl.exe` on `PATH` and `CC=cl.exe`). Nami translates compiler/linker flags (`/std:c11`, `/O2`, `/Fo:`, `/Fe:`, `/link`) and uses `lib.exe` for static runtime archives automatically.

Verify your C compiler is available before running `nami`:

```powershell
gcc --version    # or: clang --version  /  cl.exe
```

### Option B: Build from Source

```bash
git clone https://github.com/nukumalik/nami-lang.git
cd nami-lang
cargo build --release -p nami_cli
# Binary output: target/release/nami (or target\release\nami.exe on Windows)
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

> **Numeric types tip:** In everyday Nami code, use only `int` (64-bit signed integer) and `float` (64-bit floating-point).
>
> **Low-level & FFI Types:** Default to `int` and `float`; use `u8` for bytes, and `i32`/`u32`/`u64`/`f32` only for C interop, bitwise/hashing work, or memory optimization.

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
