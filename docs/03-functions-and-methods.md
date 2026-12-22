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
  - Compiles to pass-by-value in C (e.g., `const char* User_greeting(User self)`).
- **Mutating method:** Assigns to `self.*` or calls another mutating method on `self`.
  - Can **only** be called on a `let` variable (calling it on a `const` variable or temporary value is a compile-time error).
  - Compiles to pass-by-pointer in C (e.g., `void User_rename(User* self, const char* next)`).

> **Note:** Field-level immutability (`id!: int`) is always enforced even inside methods. Attempting `self.id = 0` is always a compile error.
