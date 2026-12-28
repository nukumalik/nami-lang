[Docs Home](../README.md) / Language / Functions, Closures & Methods

# Functions, Closures & Extension Methods

## Top-Level Functions

Functions use explicit parameter and return types (omitting return type defaults to `void`):

```typescript
function add(a: int, b: int): int {
  return a + b
}

function logMessage(msg: string): void {
  println(msg)
}
```

- **Forward calls** are supported: functions may call functions declared later in the file.
- **Exhaustive returns:** Non-`void` functions must return along all control-flow paths.
- **Entry point:** `function main(): void` compiles to `int main(void)` returning `0`.

## First-Class Closures

Functions can be stored in variables, passed as arguments, and returned from other functions using `(ParamTypes) => ReturnType`. Closures automatically capture outer local variables (ARC-managed when heap data is captured):

```typescript
import { println } from "std/io"

function makeAdder(base: int): (int) => int {
  const adder = (x: int): int => {   // block body requires an explicit return type
    return base + x
  }
  return adder
}

function apply(f: (int) => int, value: int): int {
  return f(value)
}

function main(): void {
  const addTen = makeAdder(10)
  println(apply(addTen, 32))  // 42

  const prefix = "hi-"
  const greeter = (name: string): string => `${prefix}${name}`
  println(greeter("nami"))    // hi-nami
}
```

See [`examples/closures.nm`](../../examples/closures.nm) for more patterns.

## Extension Methods

Attach methods outside `type` blocks with `function Type.method(self, ...)`:

```typescript
type User = {
  id!: int
  name: string
  email?: string
}

function User.greeting(self): string {
  return `Hello, ${self.name}`
}

function User.rename(self, next: string): void {
  self.name = next
}
```

Extension methods also work on primitive types (`int`, `float`, `bool`, `string`):

```typescript
function int.double(self): int {
  return self * 2
}
```

The `self` parameter automatically inherits the receiver type.

## Auto-Inferred `self` Mutability

You never write `mut self` or `let self`. A shared fixed-point analysis pass infers mutability automatically:

| Method body | Call allowed on | C11 lowering |
|---|---|---|
| Read-only (no `self.* =` or mutating call) | `const` and `let` | Pass-by-value (`User self`) |
| Mutating (`self.* =` or calls mutating method) | `let` **only** | Pass-by-pointer (`User* self`) |

> Field-level immutability (`id!: int`) is always enforced — even inside methods.

---

[← Syntax & Types](syntax-and-types.md) | [Docs Home](../README.md) | [Next: Structs, Unions & switch →](structs-unions-switch.md)
