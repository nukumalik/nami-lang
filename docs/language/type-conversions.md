[Docs Home](../README.md) / Language / Type Conversions

# Type Conversions

Because Nami forbids implicit type coercion, all conversions between types are explicit:

| Function | Input Type | Return Type | Behavior |
|---|---|---|---|
| `toInt(x)` | `string` | `int?` | Base-10 parse (`strtoll` + `errno` check); `null` if invalid |
| `toInt(x)` | `float` / `f32` | `int` | Truncates toward zero |
| `toInt(x)` | `i32` / `u8` / `int` | `int` | Exact widening / identity |
| `toInt(x)` | `bool` | `int` | `true` → `1`, `false` → `0` |
| `toI32(x)` | numeric | `i32` | Explicit cast to signed 32-bit integer |
| `toU8(x)` | numeric | `u8` | Explicit cast to unsigned 8-bit integer |
| `toF32(x)` | numeric | `f32` | Explicit cast to 32-bit IEEE 754 float |
| `toFloat(x)` | `string` | `float?` | Decimal parse (`strtod` + `errno` check); `null` if invalid |
| `toFloat(x)` | `int` / `i32` / `u8` / `f32` / `bool` | `float` | Explicit cast to 64-bit `double` |
| `toString(x)` | `int`, `float`, `bool`, `string` | `string` | Formats value as an ARC-managed `string` |
| `toBool(x)` | `int`, `float`, `bool`, `string` | `bool` | Explicit truthiness (`0`, `0.0`, `NaN`, `""` → `false`) |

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
