[Docs Home](../README.md) / [Standard Library](overview.md) / `std/math`

# `std/math`

Numeric math functions and constants backed by C11 `<math.h>`.

## Exported Symbols

- **Absolute & rounding:** `abs(x)`, `abs(n)` *(UB-free wrapping on `INT64_MIN` via `uint64_t`)*, `floor(x)`, `ceil(x)`, `round(x)`
- **Powers & roots:** `sqrt(x)`, `pow(base, exp)`, `log(x)`, `exp(x)`
- **Bounds & clamping:** `min(a, b)`, `max(a, b)`, `min(a, b)`, `max(a, b)`, `clamp(x, lo, hi)`
- **Trigonometry:** `sin(x)`, `cos(x)`, `tan(x)`
- **Constants:** `PI()`, `E()`

## Example

```typescript
import { println } from "std/io"
import { sqrt, clamp, pi } from "std/math"

function main(): void {
  const r = 3.0
  const area = PI() * r * r
  println(`area=${area:.2f} clamped=${clamp(sqrt(25.0), 0.0, 4.0):.1f}`)
}
```

---

[← `std/strings`](strings.md) | [Standard Library](overview.md) | [Next: `std/time` →](time.md)
