[Docs Home](../README.md) / [Standard Library](overview.md) / `std/os`

# `std/os`

Process arguments, environment variables, working directory, and process exit.

## Exported Symbols

- `args(): string[]` — returns process command-line arguments (`argv`).
- `env(name: string): string?` — looks up an environment variable, returning `null` if unset.
- `cwd(): [string, Error?]` — returns the current working directory.
- `exit(code: int): void` — terminates the process immediately with `code` *(diverging)*.

## Example

```typescript
import { println, eprintln } from "std/io"
import { env, cwd, exit } from "std/os"

function main(): void {
  const [dir, err] = cwd()
  if (err != null) {
    eprintln(`cwd failed: ${err.message}`)
    exit(1)
  }
  const user = env("USER") ?? "guest"
  println(`User: ${user} | CWD: ${dir}`)
}
```

---

[← `std/path`](path.md) | [Standard Library](overview.md) | [Next: `std/strings` →](strings.md)
