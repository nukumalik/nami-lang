# Getting Started

## Prerequisites

- **Rust toolchain** (edition `2024`; built and tested with `rustc 1.100+`)
- **C compiler** accessible as `cc` (e.g., GCC or Clang supporting `-std=c11`)

## Building & Testing the Compiler

```bash
cargo test --workspace
```

To build the `nami` CLI binary:

```bash
cargo build --release -p nami_cli
# Binary output: target/release/nami
```

## CLI Commands

```bash
nami <command> [file.nm] [-o <output>]
```

| Command | Description |
|---|---|
| `nami lex <file.nm>` | Print the token stream with line/column/byte spans (including Go-style auto-inserted semicolons) |
| `nami parse <file.nm>` | Parse the file and print the AST |
| `nami check <file.nm>` | Parse and run the full type checker without generating C |
| `nami emit-c <file.nm>` | Type-check and print the generated ISO C11 code to stdout |
| `nami build <file.nm> [-o <out>]` | Compile to a native executable (defaults to `./<file_stem>`) |
| `nami run [file.nm]` | Compile to a temporary native binary, run it, and remove the temp binary (defaults to `main.nm` or `src/main.nm`) |

## Your First Program

Save the following as `examples/hello.nm`:

```typescript
function add(a: int, b: int): int {
  return a + b
}

function greeting(name: string): string {
  return `Hello, ${name}!`
}

function main(): void {
  const sum = add(10, 1)
  println(sum)

  const name = greeting("John Doe")
  println(name)
}
```

Run it natively:

```bash
cargo run -q -p nami_cli -- run examples/hello.nm
```

Output:

```text
11
Hello, John Doe!
```

## Included Examples

| File | Demonstrates |
|---|---|
| `examples/hello.nm` | Functions, optional semicolons, template string interpolation |
| `examples/error_handling.nm` | Go-style `[val, err]`, flow-sensitive narrowing, `toInt`, `??` |
| `examples/conversions.nm` | `toInt`, `toFloat`, `toString`, `toBool`, strict `!` / `!!` |
| `examples/structs.nm` | `type` structs, `id!`, `email?`, extension methods, auto-inferred `self` |
| `examples/unions.nm` | Discriminated unions (`bool` & `string` tags), exhaustive `switch`/`case` |
| `examples/arrays_and_loops.nm` | `T[]` arrays, bounds checks, `for..of`, classic `for` |
| `examples/dynamic_arrays.nm` | Dynamic array methods (`push`, `pop`, `unshift`, `shift`, `contains`, `indexOf`, `reverse`, `clear`, `join`), `break`/`continue` |
| `examples/arc_strings.nm` | Compile-time ARC for heap strings (reassignment, copy, move, loop release) |
| `examples/propagation_and_chaining.nm` | Error propagation (`?`) for `[T, Error?]` and `T?`, optional chaining (`?.`) |
| `examples/interfaces.nm` | Structural `interface` (fields + methods), polymorphism, heterogeneous `Named[]` |
| `examples/modules/main.nm` | Multi-file `import`/`export` (optional `.nm` extension), strict exports |
| `examples/arrows.nm` | Arrow functions (`x => expr`), outer capture, `map`, `filter`, `find`, `forEach` |
| `examples/cli_io.nm` | Minimal stdlib: `args`, `writeFile`, `readFile`, diverging `exit(1)` narrowing |
| `examples/strings.nm` | Built-in string methods (`trim`, `toUpper`, `toLower`, `includes`, `startsWith`, `endsWith`, `replace`, `split`) |
| `examples/maps.nm` | Generic hash maps (`Map<K, V>`) with `string`/`int`/`bool` keys, arrays, and nested maps |
| `examples/generics.nm` | Generic functions & structs (`<T>`, `<A, B>`), call-site inference, and `<T: Interface>` bounds |
