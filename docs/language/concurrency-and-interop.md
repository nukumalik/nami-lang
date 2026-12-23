[Docs Home](../README.md) / Language / Concurrency & C Interop

# Concurrency & C Interop

## Hybrid `async` / `await` (`Promise<T>`)

Nami uses a **hybrid concurrency model** tailored for non-atomic ARC speed and safety:

```mermaid
flowchart LR
    User["User code (single-threaded, zero-cost non-atomic ARC)"] -->|"readFileAsync / sleepAsync"| Pool["Lazy 4-thread POSIX worker pool"]
    Pool -->|"await resolves result safely"| User
```

- User code runs on the main thread (no data races, zero atomic refcount overhead).
- Synchronous programs pay **zero thread-pool startup cost** — the 4-thread POSIX worker pool is initialized lazily only when async I/O (`readFileAsync`, `sleepAsync`) is called.
- `async function` returns `Promise<T>`; `await expr` unwraps `Promise<T>` into `T`.

```typescript
import { println } from "std/io"
import { sleepAsync } from "std/time"
import { readFileAsync } from "std/fs"

async function loadGreeting(): Promise<string> {
  const f = readFileAsync("README.md")
  await sleepAsync(10)
  const [content, err] = await f
  if (err != null) {
    return `error: ${err.message}`
  }
  return `read ${content.length} bytes`
}

async function main(): Promise<void> {
  const msg = await loadGreeting()
  println(msg)
}
```

See [`examples/async_demo.nm`](../../examples/async_demo.nm).

## C Interop (`extern "C"`)

Call any C library (`.h`, `.so`, `.a`, `.dylib`) directly with automatic `string` ↔ `const char*` ARC bridging and nullable `ptr`/`ptr?` safety:

```typescript
import { println } from "std/io"

extern "C" {
  header: "math.h"
  link: "m"
  function sqrt(x: float): float
  function hypot(x: float, y: float): float
}

function main(): void {
  println(`sqrt(16)=${sqrt(16.0):.2f}`)       // 4.00
  println(`hypot(3,4)=${hypot(3.0, 4.0):.2f}`) // 5.00
}
```

Pass custom header/library search paths to `nami` with `-I <include_dir>` and `-L <lib_dir>`.

See [`examples/extern_c_math.nm`](../../examples/extern_c_math.nm), [`examples/extern_c_custom/`](../../examples/extern_c_custom/), and the [C Interop & SQLite guide](../guides/c-interop-sqlite.md).

---

[← Memory Model & ARC](memory-and-arc.md) | [Docs Home](../README.md) | [Next: Standard Library →](../stdlib/overview.md)
