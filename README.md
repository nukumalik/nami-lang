# Nami (`nami-lang`)

**TypeScript skin, Rust bones.**

Nami (`.nm`) is a statically typed, natively compiled programming language designed to feel immediately familiar to TypeScript, JavaScript, Java, C#, Kotlin, and C++ developers while enforcing strict safety guarantees without explicit lifetimes (`'a`) or a heavy garbage collector.

## Highlights (`v0.2.0`)

- **Familiar syntax:** `const`, `let`, `function`, `{ }`, optional semicolons (Go-style deterministic ASI), and zero-`vsnprintf` single-allocation template string interpolation (`` `Hello, ${name}!` ``).
- **Strict, explicit types:** 64-bit `int` (`int64_t`) and `float` (`double`), `bool`, `string`, `void`, `Error`, nullable `T?`, `T[]`, `Map<K, V>`, and generics `<T>` with interface bounds & monomorphization.
- **Deep immutability & safe memory:** `const` prevents both reassignment and nested mutation. Struct fields can be locked with `id!: int` or marked optional with `email?: string`. Unified compile-time ARC handles `string`, `Array`, `Map`, `Struct`, `Union`, `Tuple`, `Optional`, and **`ref type` + `weak T?`** cycle breaking — verified **`ARC_LIVE=0` + ASan/UBSan clean** across all examples.
- **Go-style errors as values + narrowing:** Functions return `[val, err]` tuples (`[int, Error?]`), and the compiler rejects accessing `val` until `err` is checked (plus `?` propagation and `?.` optional chaining).
- **Data + extension methods:** Value structs, discriminated unions (`bool`/`string` tags) with **exhaustive `switch`/`case`**, structural interfaces with fat pointers/vtables, and extension methods (`function Type.method(self)`) with **auto-inferred `self` mutability**.
- **Built-in stdlib (pure ISO C11):** `println`, `readFile`, `writeFile`, `args`, `exit`, `env`, `cwd`, `fileExists`, `removeFile`, and **`parseJSON`/`toJSON`** (`JsonValue` with `O(1)` hash index).
- **Integrated CLI & Editor DX:** `nami run`, `nami build`, `nami check`, `nami test` (`assert`/`assertEq`), `nami fmt [--check]`, `nami init`, `nami lsp` (live diagnostics, hover, formatting, completion, go-to-definition), `rustc`-style `help:` hints, and a zero-dependency [VS Code extension](editors/vscode/README.md).
- **Native speed:** Beats **Node.js v24 & Python 3.14 on all 7/7 benchmarks** (up to **32.9× faster** than Node on `ref_weak`, **12.8×** on `array_hof`, **1.62× faster than Rust** on template strings) in **15.6–28.9 KB** binaries. See [Benchmarks](docs/09-benchmarks.md).

## Quick Start

```bash
# Run an example natively (pass args with `--`)
cargo run -q -p nami_cli -- run examples/hello.nm
cargo run -q -p nami_cli -- run examples/json.nm
cargo run -q -p nami_cli -- run examples/ref_weak.nm
cargo run -q -p nami_cli -- run examples/os_helpers.nm

# Run built-in tests
cargo run -q -p nami_cli -- test examples/tests_demo.nm

# Format code & scaffold a new project
cargo run -q -p nami_cli -- fmt examples --check
cargo run -q -p nami_cli -- init my-app

# Run the compiler test suite (75 tests)
cargo test --workspace

# Run reproducible benchmarks (Nami vs C, Rust, Node.js, Python)
python3 benchmarks/run.py
```

## Examples

- Basics & types: `hello.nm`, `conversions.nm`, `strings.nm`, `arrays_and_loops.nm`, `dynamic_arrays.nm`, `arrows.nm`, `maps.nm`
- Data & safety: `structs.nm`, `unions.nm`, `interfaces.nm`, `generics.nm`, `error_handling.nm`, `propagation_and_chaining.nm`, `arc_strings.nm`, `ref_weak.nm`
- Modules, stdlib & testing: `modules/main.nm`, `cli_io.nm`, `json.nm`, `os_helpers.nm`, `tests_demo.nm`

## Documentation

Full documentation lives in [`docs/`](docs/README.md):

1. [Getting Started](docs/01-getting-started.md)
2. [Syntax & Types](docs/02-syntax-and-types.md)
3. [Functions & Extension Methods](docs/03-functions-and-methods.md)
4. [Structs, Unions, `ref type` & Exhaustive `switch`](docs/04-structs-and-unions.md)
5. [Error Handling & Nullables](docs/05-error-handling.md)
6. [Arrays & Loops](docs/06-arrays-and-loops.md)
7. [Type Conversions](docs/07-type-conversions.md)
8. [Compiler Architecture & Roadmap](docs/08-architecture-and-roadmap.md)
9. [Benchmarks (`v0.2`)](docs/09-benchmarks.md)
10. [Modules (`import` / `export`)](docs/10-modules.md)
11. [Standard Library (CLI, File I/O, JSON & OS)](docs/11-stdlib.md)
