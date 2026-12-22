# Functions & Extension Methods

## Top-Level Functions

Functions use TypeScript-style declarations with explicit parameter types and return types (omitting the return type defaults to `void`):

```typescript
function add(a: int, b: int): int {
  return a + b
}

function logMessage(msg: string): void {
  println(msg)
}
```

- **Forward calls** are supported: functions may call other functions declared later in the file.
- **Exhaustive returns:** Non-`void` functions must return a value along all control-flow paths.
- **Program entry point:** `function main(): void` compiles to `int main(void)` returning `0`.

## Built-in Functions

- `println(value)` — prints `int`, `float`, `bool`, or `string` followed by a newline.
- `Error(message: string): Error` — constructs an `Error` value with `.message`.
- `toInt`, `toFloat`, `toString`, `toBool` — explicit conversion helpers. See [Type Conversions](07-type-conversions.md).

## Extension Methods

Methods are declared outside `type` blocks using `function Type.method(self, ...): ReturnType`:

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

Extension methods work on both **user-defined `type` structs** and **primitive types** (`int`, `float`, `bool`, `string`):

```typescript
function int.double(self): int {
  return self * 2
}

function main(): void {
  const n = 21
  println(n.double()) // 42
}
```

The first parameter `self` automatically inherits the receiver type — you do not need to write `self: User`.

## Auto-Inferred `self` Mutability

Nami does **not** require a `let self` or `mut self` annotation. Instead, the compiler automatically analyzes every method body (using a fixed-point pass shared by `nami_types` and `nami_codegen_c`):

- **Read-only method:** Does not assign to `self.*` or call another mutating method on `self`.
  - Can be called on both `const` and `let` variables.
  - Compiles to pass-by-value in C (e.g., `nami_str_t User_greeting(User self)`).
- **Mutating method:** Assigns to `self.*` or calls another mutating method on `self`.
  - Can **only** be called on a `let` variable (calling it on a `const` variable or temporary value is a compile-time error).
  - Compiles to pass-by-pointer in C (e.g., `void User_rename(User* self, nami_str_t next)`).

> **Note:** Field-level immutability (`id!: int`) is always enforced even inside methods. Attempting `self.id = 0` is always a compile error.

## Generics (`<T>`) & Interface Bounds

Functions and structs can declare one or more type parameters with optional structural interface bounds (`<T: Interface>`). Generic declarations are **monomorphized at compile time** into concrete C11 types and functions with zero runtime overhead:

```typescript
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
  const n = identity(42)               // inferred as T = int
  const b: Box<string> = { value: "hi" }
  println(`${n} ${b.value}`)
}
```

- **Call-site inference:** Generic functions infer type arguments from their call arguments (`identity(42)`).
- **Explicit type annotations:** Generic structs specify type arguments in type position (`const b: Box<int> = { value: 42 }`).
- **Interface bounds:** `<T: Named>` verifies structurally that the concrete type has all fields and methods required by `Named`.
- Note: `Box<T>` and `Pair<A, B>` in `examples/generics.nm` are plain user-defined stack structs, not built-in heap pointers like Rust's `Box<T>`.
