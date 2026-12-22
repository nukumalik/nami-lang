# Standard Library (CLI & File I/O)

Nami provides a small built-in standard library implemented directly in pure ISO C11 so you can build standalone native CLI tools with zero external dependencies.

## Available Builtins

| Function | Signature | Behavior |
|---|---|---|
| `println` | `println(value): void` | Prints `int`, `float`, `bool`, or `string` followed by a newline |
| `readFile` | `readFile(path: string): [string, Error?]` | Reads an entire file into an ARC-managed `string` |
| `writeFile` | `writeFile(path: string, content: string): [bool, Error?]` | Writes a `string` to a file (binary-safe) |
| `args` | `args(): string[]` | Returns command-line arguments (`argv`) as a `string[]` |
| `exit` | `exit(code: int): void` | Terminates the process with `code` (recognized as diverging by the type checker) |

## Diverging `exit()` & Narrowing

The type checker recognizes `exit(...)` as a never-returning statement (just like `return`, `break`, and `continue`), so error guards using `exit(1)` automatically unlock the value binding afterwards:

```typescript
function main(): void {
  const argv = args()
  println(`argc=${argv.length}`)

  const path = "/tmp/nami_cli_io_demo.txt"
  const [ok, werr] = writeFile(path, "Hello from Nami stdlib!\n")
  if (werr != null) {
    println(`write failed: ${werr.message}`)
    exit(1)
  }
  println(`wrote ok=${ok}`)

  const [content, rerr] = readFile(path)
  if (rerr != null) {
    println(`read failed: ${rerr.message}`)
    exit(1)
  }
  println(`content: ${content}`)
}
```
