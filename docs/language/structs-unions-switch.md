[Docs Home](../README.md) / Language / Structs, Unions & Exhaustive switch

# Structs, Unions & Exhaustive `switch`

## Value Structs (`type`)

Define stack-allocated value structs with `type Name = { ... }`. Fields may be separated by newlines, commas, or semicolons:

```typescript
type User = {
  id!: int         // required and ALWAYS immutable (even on `let`)
  name: string     // required; mutable only on `let`
  email?: string   // optional (type `string?`), defaults to `null`
}
```

### Field Modifiers

| Syntax | Required at construction | Mutable on `let` | Mutable on `const` | Type |
|---|---|---|---|---|
| `id!: int` | Yes | **No** | No | `int` |
| `name: string` | Yes | Yes | No | `string` |
| `email?: string` | No (defaults to `null`) | Yes | No | `string?` |

```typescript
function makeUser(id: int, name: string): User {
  return { id: id, name: name }
}

function main(): void {
  const alice: User = { id: 1, name: "Alice", email: "alice@nami.dev" }
  let bob: User = makeUser(2, "Bob")
  bob.name = "Robert"  // OK
  // bob.id = 99       // Error: immutable field `User.id`
  // alice.name = "X"  // Error: deeply immutable `const`
}
```

> Need shared identity or cyclic graphs (trees, doubly-linked lists)? Use **`ref type`** + **`weak T?`**. See [Memory Model & ARC](memory-and-arc.md).

## Discriminated Unions

Combine variants sharing a literal discriminant tag (`bool` or `string`). Leading `|` is optional:

```typescript
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

type State =
  | { kind: "loading" }
  | { kind: "ready", count: int }
  | { kind: "failed", message: string }
```

The compiler ensures every variant shares the same tag field, tag values are unique, and literals match a valid variant.

## Exhaustive `switch` / `case`

`switch` is an expression supporting **discriminated unions**, **`int`/`i32`/`u8`**, **`string`**, **`bool`**, and **`default`**:

```typescript
function describeState(s: State): string {
  return switch (s) {
    case { kind: "loading" } => "Loading...",
    case { kind: "ready", count } => `Ready with ${count} item(s)`,
    case { kind: "failed", message } => `Failed: ${message}`,
  }
}

function httpLabel(code: int): string {
  return switch (code) {
    case 200 => "OK",
    case 404 => "Not Found",
    default => "Other",
  }
}
```

### Compiler Guarantees

- **Exhaustive:** Missing any union variant is a compile-time error listing the missing case(s).
- **No duplicates:** Duplicate `case` arms are rejected.
- **Type consistent:** All arms must produce compatible result types.
- **Native C11 lowering:** Tagged union compiles to `{ int tag; union { ... } data; }` + native C `switch`.

---

[← Functions & Closures](functions-and-closures.md) | [Docs Home](../README.md) | [Next: Errors & Nullables →](errors-and-nullables.md)
