[Docs Home](../README.md) / [Standard Library](overview.md) / `std/time`

# `std/time`

Wall-clock timestamps, monotonic clocks, sleeping, and UTC formatting.

## Exported Symbols

- `now(): int` — current Unix epoch timestamp in milliseconds.
- `nowSec(): int` — current Unix epoch timestamp in seconds.
- `monotonic(): int` — monotonic clock in milliseconds (safe for elapsed-time measurement).
- `sleep(ms: int): void` — blocks the current thread for `ms` milliseconds.
- `sleepAsync(ms: int): Promise<void>` — non-blocking async sleep returning a `Promise<void>`.
- `iso(epochMs: int): string` — formats `epochMs` as UTC ISO-8601 (`"YYYY-MM-DDTHH:MM:SS.mmmZ"`).
- `format(epochMs: int, fmt: string): string` — formats `epochMs` with UTC `strftime` (output capped at 64 KiB).

## Example

```typescript
import { println } from "std/io"
import { now, monotonic, sleep, iso } from "std/time"

function main(): void {
  const start = monotonic()
  sleep(25)
  const elapsed = monotonic() - start
  println(`Now: ${iso(now())} (elapsed=${elapsed}ms)`)
}
```

---

[← `std/math`](math.md) | [Standard Library](overview.md) | [Next: `std/json` →](json.md)
