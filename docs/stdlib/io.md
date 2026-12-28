[Docs Home](../README.md) / [Standard Library](overview.md) / `std/io`

# `std/io`

Standard input, output, and error streams.

## Exported Symbols

- `println(value): void` — writes `value` followed by a newline to `stdout`.
- `print(value): void` — writes `value` to `stdout` and flushes immediately.
- `eprintln(value): void` — writes `value` followed by a newline to `stderr`.
- `eprint(value): void` — writes `value` to `stderr` and flushes immediately.
- `readLine(): string?` — reads a dynamically sized line from `stdin`, strips trailing `\n` (and `\r` before `\n`/EOF), and returns `null` on EOF.
- `readAllStdin(): string` — reads all remaining bytes from `stdin` into an ARC-managed `string`.

## Example

```typescript
import { print, println, readLine } from "std/io"

function main(): void {
  print("Your name: ")
  const line = readLine()
  if (line == null) {
    println("No input received.")
    return
  }
  println(`Hello, ${line}!`)
}
```

---

[← Overview](overview.md) | [Standard Library](overview.md) | [Next: `std/fs` →](fs.md)
