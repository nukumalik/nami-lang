[Docs Home](../README.md) / [Standard Library](overview.md) / `std/strings`

# `std/strings`

UTF-8 codepoint helpers and built-in methods on `string`.

## Exported Symbols

- `fromCodePoint(cp: int): string` — encodes a Unicode scalar value (`0..=0x10FFFF`, excluding UTF-16 surrogates) to a UTF-8 `string` (returns `""` if invalid).

## Built-in `string` Methods

Every `string` value is UTF-8 encoded and ARC-managed, with the following methods available directly:

- **UTF-8 inspection:** `charCount()`, `chars()`, `codePointAt(i)`
- **Slicing & searching:** `slice(start, end)`, `indexOf(needle)`, `includes(needle)`, `startsWith(prefix)`, `endsWith(suffix)`
- **Transformation:** `trim()`, `toUpper()`, `toLower()`, `replace(from, to)`, `split(sep)`

## Example

```typescript
import { println } from "std/io"
import { fromCodePoint } from "std/strings"

function main(): void {
  const wave = fromCodePoint(0x1F30A)
  const msg = `  Nami ${wave}  `.trim()
  println(`${msg} (chars=${msg.charCount()})`)
}
```

---

[← `std/os`](os.md) | [Standard Library](overview.md) | [Next: `std/math` →](math.md)
