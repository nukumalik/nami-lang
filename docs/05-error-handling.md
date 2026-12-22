# Error Handling & Nullables

Nami uses **Go-style errors as values** (no `try`/`catch`, no hidden exceptions) combined with **TypeScript-style flow-sensitive narrowing** so you cannot forget to check an error or accidentally use a `null` value.

## Nullable Types (`T?`)

Append `?` to make a type nullable:

- `null` is only assignable to `T?`, never to `T`.
- Accessing a member (like `err.message`) or interpolating a `T?` directly into a template string is a compile error until narrowed.

### Null-Coalescing (`??`)

Provide a fallback value for any nullable expression:

```typescript
const n = toInt("42") ?? 0         // type: int
const fallback = toInt("abc") ?? 99 // value: 99
```

### Optional Chaining (`?.`)

Safely read fields on nullable structs (`User?`), `Error?`, `string?`, or `T[]?`. Results are automatically flattened (so `user?.email` where `email?: string` has type `string?`, never `string??`):

```typescript
function getEmail(user: User?): string {
  return user?.email ?? "none"
}

function getName(user: User?): string {
  return user?.name ?? "guest"
}
```

## Error Propagation (`?`)

Use postfix `?` inside `const x = expr?` / `let x = expr?` to unwrap and propagate errors or `null` with zero runtime overhead:

- On `[T, Error?]` inside a function returning `[U, Error?]`: returns `[zero(U), err]` early if `err != null`.
- On `T?` inside a function returning `U?`: returns `null` early if the value is `null`.
- All live ARC-managed locals in scope are released automatically before returning early.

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

Functions that can fail return a tuple `[T, Error?]`. When destructured with `const [age, err] = parseAge(raw)`:

1. `age` is marked as **guarded by `err`**.
2. Using `age` before checking `err` is a **compile-time error**.
3. Checking `if (err != null) { ... return }` narrows `err` to `Error` inside the branch (making `err.message` valid) and unlocks `age` after the early return.

```typescript
function parseAge(input: string): [int, Error?] {
  const n = toInt(input)
  if (n == null) {
    return [0, Error("angka tidak valid")]
  }
  // `n` is automatically narrowed from `int?` to `int` here!
  return [n, null]
}

function showAge(raw: string): void {
  const [age, err] = parseAge(raw)
  if (err != null) {
    println(`Gagal (${raw}): ${err.message}`)
    return
  }
  // `age` is unlocked and safe to use here!
  println(`Umur valid: ${age}`)
}
```

## Under the Hood in C11

- `T?` compiles to a stack value struct: `typedef struct { bool has_value; T value; } nami_opt_<T>_t;`
- `x == null` compiles to `(!x.has_value)`; `x != null` compiles to `(x.has_value)`.
- Narrowed reads compile directly to `x.value` (and `err.value.message`).
- Tuple return types `[int, Error?]` compile to generated value structs (`nami_tuple_int_opt_error_t`).
