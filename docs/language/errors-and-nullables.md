[Docs Home](../README.md) / Language / Error Handling & Nullables

# Error Handling & Nullables

Nami uses **Go-style errors as values** (no `try`/`catch`, no hidden exceptions) paired with **TypeScript-style flow-sensitive narrowing** so the compiler guarantees you check errors and `null` before reading values.

```mermaid
flowchart TD
    Call["const [age, err] = parseAge(raw)"] --> Guard["`age` is guarded by `err`"]
    Guard --> Check{"if (err != null)"}
    Check -- "true" --> ErrBranch["`err` narrowed to `Error` (err.message safe)"]
    ErrBranch --> Exit["return / break / continue / exit()"]
    Check -- "false (after branch)" --> Safe["`age` unlocked & safe to use!"]
```

## Nullable Types (`T?`)

- `null` is only assignable to `T?`, never to `T`.
- Reading a member or interpolating a `T?` directly is a compile error until narrowed.

### Null-Coalescing (`??`)

```typescript
const n = toInt("42") ?? 0          // int: 42
const fallback = toInt("abc") ?? 99 // int: 99
```

### Optional Chaining (`?.`)

Safely navigate nullable structs, `Error?`, `string?`, `T[]?`, or `weak T?`. Results automatically flatten (`user?.email` has type `string?`, never `string??`):

```typescript
function getEmail(user: User?): string {
  return user?.email ?? "none"
}
```

## Error Propagation (`?`)

Use postfix `?` to unwrap and return early with zero runtime overhead (all live ARC locals are automatically released):

```typescript
function doubleAge(raw: string): [int, Error?] {
  const age = parseAge(raw)?
  return [age * 2, null]
}

function parsePlusOne(raw: string): int? {
  const n = toInt(raw)?
  return n + 1
}
```

## Go-Style `[val, err]` Tuples

```typescript
function parseAge(input: string): [int, Error?] {
  const n = toInt(input)
  if (n == null) {
    return [0, Error("invalid number")]
  }
  return [n, null]  // `n` narrowed from `int?` to `int`
}

function showAge(raw: string): void {
  const [age, err] = parseAge(raw)
  if (err != null) {
    println(`Failed (${raw}): ${err.message}`)
    return
  }
  println(`Valid age: ${age}`)  // `age` unlocked here
}
```

Diverging calls like `exit(1)` from `std/os` also satisfy the narrowing check.

## Under the Hood in C11

- `T?` compiles to `{ bool has_value; T value; }` (and **niche pointer** optimization for `ref type T?` — zero extra tag byte!).
- `[int, Error?]` compiles to a stack value struct `nami_tuple_int_opt_error_t`.

---

[← Structs, Unions & switch](structs-unions-switch.md) | [Docs Home](../README.md) | [Next: Collections & Loops →](collections-and-loops.md)
