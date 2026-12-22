# Type Conversions

Because Nami forbids implicit type coercion, all conversions between types are explicit function calls:

| Function | Input Type | Return Type | Behavior |
|---|---|---|---|
| `toInt(x)` | `string` | `int?` | Base-10 parse via `strtoll` + `errno` check; returns `null` if invalid |
| `toInt(x)` | `float` | `int` | Truncates toward zero (`(int64_t)x`) |
| `toInt(x)` | `int` | `int` | Identity |
| `toInt(x)` | `bool` | `int` | `true` → `1`, `false` → `0` |
| `toFloat(x)` | `string` | `float?` | Decimal parse via `strtod` + `errno` check; returns `null` if invalid |
| `toFloat(x)` | `int` | `float` | Casts to 64-bit `double` |
| `toFloat(x)` | `float` | `float` | Identity |
| `toFloat(x)` | `bool` | `float` | `true` → `1.0`, `false` → `0.0` |
| `toString(x)` | `int`, `float`, `bool`, `string` | `string` | Formats the value as a `string` |
| `toBool(x)` | `int`, `float`, `bool`, `string` | `bool` | Explicit truthiness: `0`, `0.0`, `NaN`, `""` → `false`, otherwise `true` |

## Why There Is No `toDouble`

In Nami v0.1, `float` is already 64-bit IEEE 754 (`double`). Fixed-width numeric types (`i32`, `f32`, `u8`, etc.) are planned for v0.2+.

## Strict `!` / `!!` vs `toBool`

- `!x` and `!!x` work **only** on `bool`. Writing `!1` or `if (name)` is a compile-time error.
- Use `toBool(x)` when you explicitly want truthiness conversion:

```typescript
const isEmpty = !toBool("")    // true
const hasItems = toBool(3)     // true
const zero = toBool(0.0)       // false
```
