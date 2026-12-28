[Docs Home](../README.md) / [Standard Library](overview.md) / `std/json`

# `std/json`

Two complementary JSON APIs: **dynamic DOM** (`parse`/`stringify`) and **zero-DOM typed streaming serde** (`decode<T>`/`encode`).

## Exported Symbols

### Direct Typed Serde (Recommended)
- `decode<T>(raw: string): [T, Error?]` — zero-DOM streaming parser directly into `T`. Supports primitives, `T?`, `T[]`, `Map<string, V>`, and value structs (missing optional fields become `null`; extra JSON fields are skipped).
- `encode(value: T): string` — stack-buffered serializer directly from `T`.

### Dynamic DOM
- `parse(src: string): [JsonValue, Error?]` — parses arbitrary JSON into a `JsonValue` tree with `O(1)` FNV-1a object key lookup.
- `stringify(val: JsonValue): string` — serializes a `JsonValue` back to JSON.
- `JsonValue` methods/properties: `length`, `isNull()`, `asBool()`, `asInt()`, `asFloat()`, `asString()`, `get(key)`, `at(index)`.

## Example

```typescript
import { println } from "std/io"
import { decode, encode } from "std/json"

type Config = {
  host: string
  port: int
  debug?: bool
}

function main(): void {
  const [cfg, err] = decode<Config>("{\"host\":\"127.0.0.1\",\"port\":8080}")
  if (err != null) {
    println(`JSON error: ${err.message}`)
    return
  }
  println(encode(cfg))
}
```

---

[← `std/time`](time.md) | [Standard Library](overview.md) | [Next: `std/http` →](http.md)
