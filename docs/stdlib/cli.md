[Docs Home](../README.md) / [Standard Library](overview.md) / `std/cli`

# `std/cli`

Stateless command-line flag and positional argument helpers over process `argv`.

## Exported Symbols

- `parseFlags(): Map<string, string>` — parses `--key=value`, `--key value`, and boolean flags into a `Map`.
- `flag(name: string): string?` — retrieves the value of `--<name>`, or `null` if absent.
- `has(name: string): bool` — returns `true` if `--<name>` is present.
- `positionals(): string[]` — returns non-flag positional arguments.

## Example

```typescript
import { println } from "std/io"
import { flag, has, positionals } from "std/cli"

function main(): void {
  const port = flag("port") ?? "8080"
  const verbose = has("verbose")
  const files = positionals()
  println(`port=${port} verbose=${verbose} files=${files.length}`)
}
```

See also: [Guide: Build a CLI Tool](../cookbooks/cli-tool.md).

---

[← `std/regex`](regex.md) | [Standard Library](overview.md) | [Next: Guide: Build a CLI Tool →](../cookbooks/cli-tool.md)
