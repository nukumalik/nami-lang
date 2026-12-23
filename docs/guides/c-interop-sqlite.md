[Docs Home](../README.md) / Guides / C Interop & SQLite

# Guide: C Interop & SQLite

Because Nami compiles directly to ISO C11, calling existing C libraries requires zero FFI runtime overhead — just an `extern "C"` declaration with `header` and `link` metadata.

## 1. Declaring External C Functions

Install the library first (`sudo apt-get install libsqlite3-dev` on Debian/Ubuntu, `brew install sqlite` on macOS), then:

```typescript
import { println } from "std/io"

extern "C" {
  header: "sqlite3.h"
  link: "sqlite3"

  function sqlite3_libversion(): string
}

function main(): void {
  println(`SQLite version: ${sqlite3_libversion()}`)
}
```

- `string` arguments automatically bridge to `const char*` (respecting ARC lifetimes).
- `ptr` / `ptr?` enforce explicit null checks before passing pointers into non-null C APIs.
- Custom include and library paths are passed to the CLI with `-I <dir>` and `-L <dir>`.

## 2. Runnable Examples in This Repo

- **Standard C math library:** [`examples/extern_c_math.nm`](../../examples/extern_c_math.nm) (`libm`)
- **Custom C library (`.h` + `.c`):** [`examples/extern_c_custom/`](../../examples/extern_c_custom/README.md)
- **SQLite3 integration:** [`examples/sqlite3/`](../../examples/sqlite3/README.md)

```bash
nami run examples/extern_c_math.nm
```

---

[← Guide: Build a REST API](rest-api.md) | [Docs Home](../README.md) | [Next: Architecture & Roadmap →](../internals/architecture.md)
