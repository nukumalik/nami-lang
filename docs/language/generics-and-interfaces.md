[Docs Home](../README.md) / Language / Generics & Interfaces

# Generics & Structural Interfaces

## Structural Interfaces (`interface`)

Interfaces define contracts of **fields** and **methods** — with no `implements` keyword. Any `type` struct with matching fields and extension methods satisfies the interface automatically:

```typescript
import { println } from "std/io"

interface Named {
  name: string
  greet(self): string
}

type User = {
  id!: int
  name: string
}

function User.greet(self): string {
  return `Hello, I am ${self.name}`
}

function introduce(entity: Named): void {
  println(`[${entity.name}] ${entity.greet()}`)
}

function main(): void {
  const alice: User = { id: 1, name: "Alice" }
  introduce(alice)

  const cast: Named[] = [alice]
  for (const member of cast) {
    introduce(member)
  }
}
```

### Under the Hood in C11

Compiles to a stack **fat pointer** `{ const void* data; const Named_vtable_t* vtable; }` plus lazily emitted `static const` vtables and forwarding thunks per `(ConcreteType, Interface)` pair — zero heap allocation for passing values into functions.

## Generics (`<T>`) & Interface Bounds

Functions and structs can declare type parameters with optional structural interface bounds (`<T: Interface>`). Generics are **monomorphized at compile time** into concrete C11 types and functions with zero runtime overhead:

```typescript
import { println } from "std/io"

interface Named {
  name: string
}

type Box<T> = {
  value: T
}

function identity<T>(x: T): T {
  return x
}

function greet<T: Named>(item: T): string {
  return `Hello, ${item.name}!`
}

function main(): void {
  const n = identity(42)                    // inferred T = int
  const b: Box<string> = { value: "nami" }  // explicit type argument
  println(`${n} ${b.value}`)
}
```

- **Call-site inference** works on generic functions (`identity(42)`).
- **Explicit type arguments** are used on generic structs (`Box<int>`, `Pair<A, B>`).
- **Static dispatch:** `<T: Named>` checks bounds at compile time and emits direct calls (no vtable indirection).

See [`examples/generics.nm`](../../examples/generics.nm) and [`examples/interfaces.nm`](../../examples/interfaces.nm).

---

[← Collections & Loops](collections-and-loops.md) | [Docs Home](../README.md) | [Next: Type Conversions →](type-conversions.md)
