[Docs Home](../README.md) / Language / Type Conversions

# Type Conversions

Because Nami forbids implicit type coercion, all conversions between types are explicit.

## Conversion Helpers

| Function | Input Type | Return Type | Behavior |
|---|---|---|---|
| `toInt(x)` | `string` | `int?` | Base-10 parse (`strtoll` + `errno` check); `null` if invalid |
| `toInt(x)` | `float` / `f32` | `int` | Truncates toward zero; `NaN → 0`, clamped at `>= 2⁶³` (`INT64_MAX`) / `<= -2⁶³` (`INT64_MIN`) |
| `toInt(x)` | `i32` / `u8` / `u32` / `u64` / `int` | `int` | Exact widening / identity (`u64` wraps mod 2⁶⁴) |
| `toInt(x)` | `bool` | `int` | `true` → `1`, `false` → `0` |
| `toI32(x)` | integer / `bool` | `i32` | Defined 2's-complement wrap (`(int32_t)(uint32_t)(x)`) |
| `toI32(x)` | `float` / `f32` | `i32` | `NaN → 0`, clamped to `[INT32_MIN, INT32_MAX]` |
| `toU8(x)` | integer / `bool` | `u8` | Defined modulo-256 wrap (`toU8(300) == 44`, `toU8(-1) == 255`) |
| `toU8(x)` | `float` / `f32` | `u8` | `NaN → 0`, clamped to `[0, 255]` |
| `toU32(x)` | integer / `bool` | `u32` | Defined modulo-2³² wrap (`toU32(-1) == 4294967295`) |
| `toU32(x)` | `float` / `f32` | `u32` | `NaN → 0`, clamped to `[0, UINT32_MAX]` |
| `toU64(x)` | integer / `bool` | `u64` | Defined modulo-2⁶⁴ wrap |
| `toU64(x)` | `float` / `f32` | `u64` | `NaN → 0`, `<= 0.0 → 0`, `>= 2⁶⁴ → UINT64_MAX` |
| `toFloat(x)` | `string` | `float?` | Decimal parse (`strtod` + `errno` check); `null` if invalid |
| `toFloat(x)` | numeric / `bool` | `float` | Explicit cast to 64-bit IEEE 754 `double` |
| `toF32(x)` | numeric / `bool` | `f32` | Explicit cast to 32-bit IEEE 754 `float` |
| `toString(x)` | numeric, `bool`, `string` | `string` | Formats value as an ARC-managed `string` (`PRIu32`/`PRIu64` for unsigned) |
| `toBool(x)` | numeric, `bool`, `string` | `bool` | Explicit truthiness (`0`, `0.0`, `NaN`, `""` → `false`) |

## Arithmetic & Shift Semantics (UB-Free ISO C11)

- **Addition, subtraction, multiplication (`+`, `-`, `*`):** Defined wrapping 2's-complement arithmetic for `int` and `i32`, and modulo 2ᴺ arithmetic for `u8`, `u32`, `u64`.
- **Division & modulo (`/`, `%`):** Division or modulo by `0` panics cleanly. `INT64_MIN / -1` wraps to `INT64_MIN` (`INT32_MIN` for `i32`), and `% -1` returns `0`.
- **Bitwise & shift (`&`, `|`, `^`, `~`, `<<`, `>>`):**
  - Precedence: `~` (unary) → `<<`/`>>` → `==`/`!=` → `&` → `^` → `|` → `&&` → `||` → `??`.
  - Always parenthesize `(flags & MASK) == 0` because `==` binds tighter than `&`.
  - `<<` (all integers) and `>>` on unsigned types (`u8`, `u32`, `u64`) are **logical shifts** (return `0` when shift count `< 0` or `>= bit_width`).
  - `>>` on signed types (`int`, `i32`) is an **arithmetic right shift** (return `0` when `< 0`, or `a < 0 ? -1 : 0` when `>= bit_width`).

## Strict `!` / `!!` vs `toBool`

- `!x` and `!!x` work **only** on `bool`. Writing `!1` or `if (name)` is a compile error.
- Use `toBool(x)` when you explicitly want truthiness conversion:

```typescript
const isEmpty = !toBool("")    // true
const hasItems = toBool(3)     // true
const zero = toBool(0.0)       // false
```

See [`examples/conversions.nm`](../../examples/conversions.nm) and [`examples/numeric_types.nm`](../../examples/numeric_types.nm).

---

[← Generics & Interfaces](generics-and-interfaces.md) | [Docs Home](../README.md) | [Next: Modules →](modules.md)
