[Docs Home](../README.md) / Guides / Build a CLI Tool

# Guide: Build a CLI Tool

Let's build a fast, zero-dependency log scanner CLI tool that parses flags, reads a file, counts matching lines (using Nami's zero-copy `memchr` line-scan fusion), and compiles to a tiny native binary.

## 1. Scaffold the Project

```bash
nami init logscan
cd logscan
```

## 2. Write `main.nm`

```typescript
import { println, eprintln } from "std/io"
import { readFile } from "std/fs"
import { exit } from "std/os"
import { getFlag, hasFlag, positionalArgs } from "std/cli"

function main(): void {
  if (hasFlag("help")) {
    println("Usage: logscan [--pattern ERROR] <file>")
    return
  }

  const pos = positionalArgs()
  if (pos.length == 0) {
    eprintln("error: missing input file")
    exit(1)
  }

  const pattern = getFlag("pattern") ?? "ERROR"
  const path = pos[0]
  const [content, err] = readFile(path)
  if (err != null) {
    eprintln(`error reading ${path}: ${err.message}`)
    exit(1)
  }

  let matched = 0
  let total = 0
  for (const line of content.split("\n")) {
    total = total + 1
    if (line.includes(pattern)) {
      matched = matched + 1
    }
  }

  println(`Matched ${matched} / ${total} lines containing "${pattern}"`)
}
```

> Because `line` is read-only and only uses `.includes(...)`, the compiler fuses `for (const line of content.split("\n"))` into a zero-copy `memchr` loop with zero per-line `malloc`.

## 3. Run & Build

```bash
nami run -- --pattern WARN app.log
nami build --release --strip -o ./logscan
./logscan --pattern ERROR app.log
```

---

[← Standard Library](../stdlib/overview.md) | [Docs Home](../README.md) | [Next: Guide: Build a REST API →](rest-api.md)
