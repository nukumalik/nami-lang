[Docs Home](../README.md) / [Standard Library](overview.md) / `std/fs`

# `std/fs`

Filesystem read, write, directory, and metadata operations. All fallible operations return Go-style `[T, Error?]` tuples.

## Exported Symbols

- `read(path: string): [string, Error?]` — reads an entire file into a UTF-8 `string`.
- `write(path: string, content: string): [bool, Error?]` — creates or truncates a file and writes `content`.
- `append(path: string, content: string): [bool, Error?]` — appends `content` to a file (creating it if needed).
- `exists(path: string): bool` — returns `true` if a file or directory exists at `path`.
- `remove(path: string): [bool, Error?]` — deletes a file.
- `rename(from: string, to: string): [bool, Error?]` — renames or moves a file/directory.
- `mkdir(path: string): [bool, Error?]` — creates a single-level directory (`0755` on POSIX); strictly returns `[false, Error]` if it already exists (`EEXIST`).
- `list(path: string): [string[], Error?]` — lists directory entries (excluding `.` and `..`).
- `isDir(path: string): bool` — returns `true` if `path` is a directory.
- `isFile(path: string): bool` — returns `true` if `path` is a regular file.
- `readAsync(path: string): Promise<[string, Error?]>` — reads a file asynchronously on the background worker pool.

## Example

```typescript
import { println } from "std/io"
import { write, read, remove } from "std/fs"

function main(): void {
  const [_, wErr] = write("hello.txt", "Hello from Nami!\n")
  if (wErr != null) {
    println(`write failed: ${wErr.message}`)
    return
  }

  const [content, rErr] = read("hello.txt")
  if (rErr != null) {
    println(`read failed: ${rErr.message}`)
    return
  }
  println(content)
  const [_, _] = remove("hello.txt")
}
```

---

[← `std/io`](io.md) | [Standard Library](overview.md) | [Next: `std/path` →](path.md)
