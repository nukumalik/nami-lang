[Docs Home](../README.md) / [Standard Library](overview.md) / `std/path`

# `std/path`

Pure string path manipulation utilities.

## Exported Symbols

- `join(a: string, b: string): string` — joins two path segments cleanly.
- `dirname(p: string): string` — returns the parent directory of `p`.
- `basename(p: string): string` — returns the final path component.
- `extname(p: string): string` — returns the file extension (including leading `.`, or `""` if none).
- `normalize(p: string): string` — resolves redundant separators, `.` and `..` segments.
- `isAbsolute(p: string): bool` — returns `true` if `p` is an absolute path.

## Example

```typescript
import { println } from "std/io"
import { join, dirname, basename, extname, normalize } from "std/path"

function main(): void {
  const p = normalize(join("/var/log", "../tmp/app.log"))
  println(`path: ${p}`)
  println(`dir:  ${dirname(p)}`)
  println(`base: ${basename(p)}`)
  println(`ext:  ${extname(p)}`)
}
```

---

[← `std/fs`](fs.md) | [Standard Library](overview.md) | [Next: `std/os` →](os.md)
