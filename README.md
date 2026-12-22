# Nami (`nami-lang`)

**TypeScript skin, Rust bones.**

Nami (`.nm`) is a statically typed, natively compiled programming language designed to feel immediately familiar to TypeScript, JavaScript, Java, C#, Kotlin, and C++ developers while enforcing strict safety guarantees without explicit lifetimes (`'a`) or a heavy garbage collector.

## Highlights (v0.1)

- **Familiar syntax:** `const`, `let`, `function`, `{ }`, optional semicolons (Go-style deterministic ASI), and template string interpolation (`` `Hello, ${name}!` ``).
- **Strict, explicit types:** 64-bit `int` (`int64_t`) and `float` (`double`), `bool`, `string`, `void`, `Error`, nullable `T?`, and `T[]` arrays — with **no implicit coercion** and **no JS truthiness traps**.
- **Deep immutability by default:** `const` prevents both reassignment and nested mutation. Struct fields can also be individually locked with `id!: int` or marked optional with `email?: string`.
- **Go-style errors as values + narrowing:** Functions return `[val, err]` tuples (`[int, Error?]`), and the compiler rejects accessing `val` until `err` is checked.
- **Data + extension methods:** Structs, discriminated unions (`bool`/`string` tags) with **exhaustive `switch`/`case`**, and extension methods (`function Type.method(self)`) with **auto-inferred `self` mutability**.
- **Native ISO C11 backend:** Compiles `.nm` source directly to C11 and builds native binaries via `cc`.

## Quick Start

```bash
# Run an example natively
cargo run -q -p nami_cli -- run examples/hello.nm

# Run other examples
cargo run -q -p nami_cli -- run examples/error_handling.nm
cargo run -q -p nami_cli -- run examples/conversions.nm
cargo run -q -p nami_cli -- run examples/structs.nm
cargo run -q -p nami_cli -- run examples/unions.nm
cargo run -q -p nami_cli -- run examples/arrays_and_loops.nm
cargo run -q -p nami_cli -- run examples/dynamic_arrays.nm
cargo run -q -p nami_cli -- run examples/arc_strings.nm
cargo run -q -p nami_cli -- run examples/propagation_and_chaining.nm
cargo run -q -p nami_cli -- run examples/interfaces.nm
cargo run -q -p nami_cli -- run examples/modules/main.nm
cargo run -q -p nami_cli -- run examples/arrows.nm
cargo run -q -p nami_cli -- run examples/cli_io.nm
cargo run -q -p nami_cli -- run examples/strings.nm
cargo run -q -p nami_cli -- run examples/maps.nm
cargo run -q -p nami_cli -- run examples/generics.nm
cargo run -q -p nami_cli -- run examples/ref_weak.nm
cargo run -q -p nami_cli -- run examples/json.nm
cargo run -q -p nami_cli -- run examples/os_helpers.nm

# Run the compiler test suite
cargo test --workspace
```

## Documentation

Full documentation lives in [`docs/`](docs/README.md):

1. [Getting Started](docs/01-getting-started.md)
2. [Syntax & Types](docs/02-syntax-and-types.md)
3. [Functions & Extension Methods](docs/03-functions-and-methods.md)
4. [Structs, Unions & Exhaustive `switch`](docs/04-structs-and-unions.md)
5. [Error Handling & Nullables](docs/05-error-handling.md)
6. [Arrays & Loops](docs/06-arrays-and-loops.md)
7. [Type Conversions](docs/07-type-conversions.md)
8. [Compiler Architecture & Roadmap](docs/08-architecture-and-roadmap.md)
9. [Benchmarks](docs/09-benchmarks.md)
10. [Modules (`import` / `export`)](docs/10-modules.md)
11. [Standard Library (CLI & File I/O)](docs/11-stdlib.md)
