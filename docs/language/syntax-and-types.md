[Docs Home](../README.md) / Language / Syntax & Types

# Syntax & Types

## Comments

```typescript
// Single-line comment

/* Multi-line
   block comment */
```

## Optional Semicolons (Go-style ASI)

Semicolons are optional in Nami. The lexer inserts semicolons deterministically at newlines (and `EOF`) when the previous token can end a statement:

- Identifiers and literals (`IntLit`, `FloatLit`, `StringLit`, `TemplateEnd`, `true`, `false`, `null`)
- Built-in type keywords (`int`, `i32`, `u8`, `u32`, `u64`, `float`, `f32`, `bool`, `string`, `void`, `Error`) and postfix nullable `?`
- `return`, `break`, `continue`
- Closing delimiters `)`, `]`, `}`

### Multi-line Rules

- **Operators and `.` must end the previous line** to continue an expression:
  ```typescript
  const total = a +
    b
  ```
- **Opening `{` and `} else {` stay on the same line:**
  ```typescript
  if (ok) {
    println("yes")
  } else {
    println("no")
  }
  ```
- **Inside `(...)`, `[...]`, and `${...}`**, auto-semicolon insertion is suppressed.
- **Explicit `;` is always allowed** (e.g., `let y = 1; y = y + 1`).

## Primitive & Fixed-Width Types

| Nami Type | C11 Representation | Tier & Notes |
|---|---|---|
| `int` | `int64_t` | **Tier 1 (default)** — 64-bit signed integer; defined wrapping `+`, `-`, `*` |
| `float` | `double` | **Tier 1 (default)** — 64-bit IEEE 754 floating-point |
| `u8` | `uint8_t` | Tier 2 — unsigned byte (`0..=255`) for binary buffers & crypto |
| `i32` | `int32_t` | Tier 2 — fixed-width 32-bit signed integer (C FFI) |
| `u32` | `uint32_t` | Tier 2 — fixed-width 32-bit unsigned integer (bitwise, hashing, protocols) |
| `u64` | `uint64_t` | Tier 2 — fixed-width 64-bit unsigned integer (bitwise, hashing, protocols) |
| `f32` | `float` | Tier 2 — fixed-width 32-bit IEEE 754 floating-point (memory-sensitive arrays) |
| `bool` | `bool` | Strictly `true` or `false` |
| `string` | `nami_str_t` | UTF-8 string (`{ ptr, rc }` with compile-time ARC; `rc == NULL` for literals) |
| `void` | `void` | Functions returning no value |
| `Error` | `nami_error_t` | Built-in error struct with `.message: string` |
| `ptr` / `ptr?` | `void*` | Opaque pointer for `extern "C"` interop |

> Default to `int` and `float`; use `u8` for bytes, and `i32`/`u32`/`u64`/`f32` only for C interop, bitwise/hashing work, or memory optimization.
>
> Hex integer literals (e.g. `0xff`, `0xffffffffffffffff`) are supported, and large literals above `INT64_MAX` are emitted with `UINT64_C(...)` in C11.

### No Implicit Coercion & Strict Booleans

Mixed-type arithmetic and implicit truthiness are compile-time errors:

```typescript
// const bad = 1 + 2.5         // Error: implicit conversion is not allowed
const ok = toFloat(1) + 2.5    // OK: explicit conversion
// if (count) { ... }          // Error: condition must be `bool`
if (count > 0) { ... }         // OK
```

See [Type Conversions](type-conversions.md) for all conversion helpers.

## Variables: `const` vs `let`

- **`const`** is **deeply immutable**: you cannot reassign the binding, mutate struct fields, modify array elements, or call mutating methods on it.
- **`let`** allows reassignment and mutation of non-`!` fields and collection elements.
- Type annotations are optional when inferred (except `null`, object literals, and empty arrays/maps which need target type context).

```typescript
const x = 10      // int, deeply immutable
let count = 0     // int, mutable
count = count + 1
```

## Strings & Template Format Specifiers

Backtick strings support type-checked interpolation and **compile-time validated format specifiers** (zero-`vsnprintf` fast path):

```typescript
import { println } from "std/io"

function main(): void {
  const id = 42
  const pi = 3.14159
  println(`id=${id:06d} hex=${id:04x} pi=${pi:.2f}`)
  // Output: id=000042 hex=002a pi=3.14
}
```

Supported specifiers: `.Nf`, `W.Nf`, `0W.Nf`, `d`, `x`, `X`, `o`, `b` (two's complement with `bit_width`).

Supported escapes: `\n`, `\t`, `\r`, `\"`, `` \` ``, `\$`, `\\`.

### Built-in String Methods

| Method | Return | Notes |
|---|---|---|
| `s.trim()` | `string` | Trims leading/trailing ASCII whitespace |
| `s.toUpper()` / `s.toLower()` | `string` | ASCII case conversion |
| `s.includes(sub)` | `bool` | Substring check |
| `s.startsWith(pre)` / `s.endsWith(suf)` | `bool` | Prefix/suffix check |
| `s.replace(from, to)` | `string` | Replaces all occurrences |
| `s.split(sep)` | `string[]` | Splits into array *(zero-copy `memchr` fused in safe `for..of` loops!)* |
| `s.charCount()` | `int` | Unicode scalar count (UTF-8) |
| `s.chars()` | `string[]` | Single-code-point UTF-8 strings |
| `s.codePointAt(idx)` | `int?` | Scalar value at code-point index |
| `s.slice(start, end)` | `string` | Code-point range `[start, end)` |
| `s.indexOf(needle)` | `int` | Code-point index (`-1` if missing) |

## Operators & Precedence

From lowest to highest (matching C/JS/TS):

1. `??` (null-coalescing, right-associative)
2. `||`
3. `&&`
4. `|` (bitwise OR)
5. `^` (bitwise XOR)
6. `&` (bitwise AND)
7. `==`, `!=`
8. `<`, `<=`, `>`, `>=`
9. `<<`, `>>` (left shift, right shift)
10. `+`, `-` (`+` also concatenates `string` operands)
11. `*`, `/`, `%`
12. Unary `-`, `!`, `~`
13. Postfix `(...)`, `.prop`, `?.prop`, `[expr]`, `?`

> **Tip:** Because `==`/`!=` bind tighter than `&`/`^`/`|`, always wrap bitwise comparisons in parentheses: `(flags & MASK) == 0`.

---

[← Toolchain & Packages](../guide/toolchain.md) | [Docs Home](../README.md) | [Next: Functions & Closures →](functions-and-closures.md)
