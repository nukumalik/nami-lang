# Structs, Unions & Exhaustive `switch`

## Struct Types (`type`)

Define structured value types with `type Name = { ... }`. Fields may be separated by newlines, commas, or semicolons:

```typescript
type User = {
  id!: int         // required and ALWAYS immutable (even on `let` instances)
  name: string     // required; mutable only if the instance is `let`
  email?: string   // optional (type `string?`), defaults to `null`; mutable if `let`
}
```

### Field Modifiers

| Syntax | Required at construction | Mutable on `let` | Mutable on `const` | Type |
|---|---|---|---|---|
| `id!: int` | Yes | **No** | No | `int` |
| `name: string` | Yes | Yes | No | `string` |
| `email?: string` | No (defaults to `null`) | Yes | No | `string?` |

### Object Literals

Object literals receive their target type from a variable annotation, function return type, or call parameter:

```typescript
function makeUser(id: int, name: string): User {
  return {
    id: id,
    name: name
  }
}

function main(): void {
  const alice: User = { id: 1, name: "Alice", email: "alice@nami.dev" }
  let bob: User = makeUser(2, "Bob")
  bob.name = "Robert" // OK: `bob` is `let` and `name` is not `!`
  // bob.id = 99      // Error: cannot mutate immutable field `User.id`
  // alice.name = "X" // Error: deeply immutable `const` variable `alice`
}
```

## Discriminated Unions

Discriminated unions combine multiple object variants that share a single literal discriminant field (`bool` or `string` tag). Leading `|` is optional:

```typescript
type ApiResult =
  | { ok: true, value: string }
  | { ok: false, error: string }

type State =
  | { kind: "loading" }
  | { kind: "ready", count: int }
  | { kind: "failed", message: string }
```

The compiler enforces that:
- Every variant shares the same discriminant field name.
- Tag values are unique across all variants.
- Object literals match a valid variant and supply all required fields for that variant.

## Exhaustive `switch` / `case`

`switch` is an expression that matches on a discriminated union and binds variant fields directly inside each case arm:

```typescript
function handleResult(res: ApiResult): string {
  return switch (res) {
    case { ok: true, value } => `OK: ${value}`,
    case { ok: false, error } => `Error: ${error}`,
  }
}

function describeState(s: State): string {
  return switch (s) {
    case { kind: "loading" } => "Loading...",
    case { kind: "ready", count } => `Ready with ${count} item(s)`,
    case { kind: "failed", message } => `Failed: ${message}`,
  }
}
```

### Compiler Guarantees

- **Exhaustive:** Missing any variant produces a compile-time error listing the missing case(s).
- **No duplicates:** Duplicate `case` arms are rejected.
- **Type consistent:** All arms must produce compatible result types.
- **Clean C11 lowering:** Compiles to a tagged C struct (`{ int tag; union { ... } data; }`) and a standard C `switch` statement with zero runtime overhead.

## Structural Interfaces (`interface`)

Interfaces declare contracts containing both **fields** and **methods** — without needing an explicit `implements` keyword. Any `type` struct that defines all required fields and matching extension methods automatically satisfies the interface:

```typescript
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

  // Heterogeneous arrays work seamlessly
  const cast: Named[] = [alice]
  for (const member of cast) {
    introduce(member)
  }
}
```

### Under the Hood in C11

- Compiles to a stack **fat pointer** `{ const void* data; const Named_vtable_t* vtable; }` plus lazily emitted `static const` vtables and forwarding thunks per `(ConcreteType, Interface)` pair — zero heap allocation for passing values into functions.
- Missing a required field or method produces a clear compile-time error naming the missing member.

## Reference Types & Weak References (`ref type` / `weak T?`)

Regular `type` structs are stack-allocated value types. When you need shared identity or cyclic graphs (trees, doubly-linked lists, parent/child nodes), declare a `ref type`:

```typescript
ref type Node = {
  name: string,
  child?: Node,       // strong optional reference
  parent?: weak Node  // weak optional reference — breaks reference cycles
}
```

- `ref type` allocates a single ARC control block (`strong_rc`, `weak_rc`, fields) in pure ISO C11.
- `weak T?` is only allowed on `ref type` targets and automatically reads as `null` once all strong references leave scope.
- Works seamlessly with `!= null` narrowing, optional chaining (`node.parent?.name`), and null coalescing (`node.parent?.name ?? "expired"`).
- See [examples/ref_weak.nm](../examples/ref_weak.nm) for a runnable example.
