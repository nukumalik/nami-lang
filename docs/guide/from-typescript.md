[Docs Home](../README.md) / Guide / From TypeScript to Nami

# From TypeScript to Nami

If you know TypeScript or JavaScript, you already know most of Nami's syntax. This page highlights the **exact differences** that give Nami native performance and Rust-like safety without lifetime annotations or a garbage collector.

## Mental Model Shift

| Concept | TypeScript / JS | Nami (`v0.1.0`) | Why |
|---|---|---|---|
| **Compilation** | Transpiled to JS → V8/Node GC | Compiled to ISO C11 → native binary | ~14–42 KB binaries, ~0.5 ms startup |
| **Memory** | Tracing Garbage Collector | Stack values + deterministic ARC + `weak T?` | Predictable latency, zero GC pauses |
| **Numbers** | Single `number` (float64) | `int` (`int64_t`), `float` (`double`) | Exact integer math; see [Low-level & FFI Types](#low-level--ffi-types) below |
| **Coercion** | Implicit (`"1" + 2`, truthy values) | **Forbidden** — explicit `toInt`/`toFloat`/`toString`/`toBool` | Eliminates silent runtime bugs |
| **Errors** | `throw` / `try` / `catch` | Go-style `[val, err]` tuples + `?` propagation | Errors are explicit values in types |
| **`const`** | Shallow (reference cannot change) | **Deeply immutable** (binding, fields, elements) | Safer shared state by default |
| **Objects / OOP** | `class`, `new`, `extends`, `this` | `type` structs + extension methods + `interface` | Composition over inheritance |
| **Null safety** | `T \| null \| undefined` | `T?` with flow narrowing, `?.`, `??`, `?` | Single unambiguous nullable concept |
| **Standard library** | Built-in globals + Node APIs | Explicit virtual `std/*` imports | Zero-bloat, tree-shaken C11 emission |
| **Async** | Event loop + libuv | Hybrid `async`/`await` (`Promise<T>`) + lazy worker pool | Single-threaded user code, thread-safe ARC |

## Low-level & FFI Types

> Default to `int` and `float`; use `u8` for bytes, and `i32`/`u32`/`u64`/`f32` only for C interop, bitwise/hashing work, or memory optimization.

- `u8` (`uint8_t`) — raw bytes (`u8[]` for files, binary HTTP bodies, crypto, buffers).
- `i32` (`int32_t`) — standard C FFI integer (SQLite, POSIX, C status codes).
- `u32` (`uint32_t`) / `u64` (`uint64_t`) — hashing, crypto, bitwise masks, binary protocols.
- `f32` (`float`) — compact floating-point for graphics, audio, and large matrices.

See [Type Conversions](../language/type-conversions.md) for wrapping, clamping, and shift rules.

## Side-by-Side Examples

### 1. Error Handling

**TypeScript:**
```typescript
function parsePort(raw: string): number {
  const n = Number(raw)
  if (Number.isNaN(n)) throw new Error("invalid port")
  return n
}
```

**Nami:**
```typescript
function parsePort(raw: string): [int, Error?] {
  const n = toInt(raw)
  if (n == null) {
    return [0, Error("invalid port")]
  }
  return [n, null]
}
```

When calling `const [port, err] = parsePort("8080")`, the compiler **refuses** to let you read `port` until you check `if (err != null)`.

### 2. Structs & Methods (No `class`, No `new`)

```typescript
type Counter = {
  id!: int       // immutable forever (even on `let`)
  value: int     // mutable only on `let`
}

function Counter.get(self): int {
  return self.value
}

function Counter.inc(self): void {
  self.value = self.value + 1  // auto-inferred as mutating (`Counter* self`)
}

function main(): void {
  let c: Counter = { id: 1, value: 0 }
  c.inc()
  const frozen: Counter = { id: 2, value: 10 }
  // frozen.inc()  // Compile error: cannot call mutating method on `const`
}
```

### 3. Deep `const`

```typescript
const nums: int[] = [1, 2, 3]
// nums.push(4)    // Compile error: `const` array is deeply immutable
// nums[0] = 99    // Compile error: cannot mutate `const` array element
```

### 4. Explicit `std/*` Imports

In TypeScript, `console.log` is a global. In Nami, import from virtual `std/*` modules (missing imports even include a `help:` hint telling you which module to import):

```typescript
import { println } from "std/io"
import { read } from "std/fs"
import { decode } from "std/json"
```

---

[← Getting Started](getting-started.md) | [Docs Home](../README.md) | [Next: Toolchain & Packages →](toolchain.md)
