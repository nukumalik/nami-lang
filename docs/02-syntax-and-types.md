# Syntax & Types

## Comments

Nami supports C/TypeScript-style comments:

```typescript
// Single-line comment

/* Multi-line
   block comment */
```

## Optional Semicolons (Go-style ASI)

Semicolons are optional in Nami. The lexer inserts semicolons deterministically at newlines (and `EOF`) when the previous token can end a statement:

- Identifiers and literals (`IntLit`, `FloatLit`, `StringLit`, `TemplateEnd`, `true`, `false`, `null`)
- Built-in type keywords (`int`, `float`, `bool`, `string`, `void`, `Error`) and postfix nullable `?`
- `return`, `break`, `continue`
- Closing delimiters `)`, `]`, `}`

### Multi-line Rules

- **Operators and `.` must end the previous line** to continue an expression:
  ```typescript
  const total = a +
    b
  ```
- **Opening `{` and `} else {` stay on the same line:**
  ```typescript
  if (ok) {
    println("yes")
  } else {
    println("no")
  }
  ```
- **Inside `(...)`, `[...]`, and `${...}`**, auto-semicolon insertion is suppressed so multi-line calls and array literals work cleanly without extra punctuation.
- **Explicit `;` is always allowed** with no warning (for example, `let y = 1; y = y + 1`).

## Built-in Primitive Types

| Nami Type | C11 Representation | Notes |
|---|---|---|
| `int` | `int64_t` | 64-bit signed integer |
| `float` | `double` | 64-bit IEEE 754 floating-point (no separate `double` type) |
| `bool` | `bool` | Strictly `true` or `false` |
| `string` | `nami_str_t` | UTF-8 string (`{ ptr, rc }` with compile-time ARC; `rc == NULL` for literals) |
| `void` | `void` | Functions returning no value |
| `Error` | `nami_error_t` | Built-in error struct with `.message: string` |

### No Implicit Coercion

Mixed-type arithmetic and string coercion are compile-time errors:

```typescript
const bad = 1 + 2.5   // Type error: implicit conversion is not allowed
const ok = toFloat(1) + 2.5 // Valid: explicit conversion
```

### Strict Booleans

Logical operators (`!`, `&&`, `||`) and conditions (`if`, `while`, `for`) strictly require `bool`. There is no implicit truthiness in Nami.

- `!flag` and `!!flag` are valid only when `flag: bool`.
- To convert another type to `bool` explicitly, use `toBool(x)`. See [Type Conversions](07-type-conversions.md).

## Variables: `const` vs `let`

- **`const`** is **deeply immutable** by default — you cannot reassign the binding, mutate fields on a `const` struct, modify elements of a `const` array, or call a mutating method on a `const` variable.
- **`let`** allows reassignment and mutation of non-`!` fields and array elements.
- Type annotations are optional when the initializer type can be inferred (except `null`, object literals, and array literals which require target type context).

```typescript
const x = 10      // inferred as int, deeply immutable
let count = 0     // inferred as int, mutable
count = count + 1
```

## Strings & Template Interpolation

Double-quoted strings (`"..."`) and plain backtick strings (`` `...` ``) produce plain string literals. Backtick strings containing `${expr}` perform type-checked interpolation:

```typescript
function describe(name: string, score: int): string {
  return `Player ${name} scored ${score} (passed=${score >= 60})`
}
```

Interpolated expressions must be `int`, `float`, `bool`, or `string` (nullable types like `int?` must be checked or coalesced first).

Supported escapes in strings and template literals: `\n`, `\t`, `\r`, `\"`, `` \` ``, `\$`, `\\`.

### Built-in String Methods

| Method | Return Type | Notes |
|---|---|---|
| `s.trim()` | `string` | Trims leading and trailing ASCII whitespace (`isspace`) |
| `s.toUpper()` | `string` | Converts ASCII letters to uppercase |
| `s.toLower()` | `string` | Converts ASCII letters to lowercase |
| `s.includes(sub)` | `bool` | Returns `true` if `sub` occurs in `s` |
| `s.startsWith(pre)` | `bool` | Returns `true` if `s` starts with `pre` |
| `s.endsWith(suf)` | `bool` | Returns `true` if `s` ends with `suf` |
| `s.replace(from, to)` | `string` | Replaces all occurrences of `from` with `to` (empty `from` returns retained copy) |
| `s.split(sep)` | `string[]` | Splits `s` by `sep` into a heap-allocated `string[]` |

```typescript
const clean = "  Hello, Nami!  ".trim()
const parts = "a,b,c".split(",")
```

> **ARC note:** Bind returned heap strings to a local variable (`const up = p.toUpper()`) before interpolating them inside `` `...${up}...` `` so scope-based ARC frees them automatically.

## Hash Maps (`Map<K, V>`)

Nami includes a built-in, open-addressing hash map `Map<K, V>` initialized with an empty `{}` literal when given a target type annotation:

- **Key types (`K`):** `string`, `int`, or `bool` (`float` keys are rejected at compile time).
- **Value types (`V`):** Any non-`void` type, including primitives, structs, `T?`, `T[]`, and nested `Map<K2, V2>`.
- **Memory safety:** Automatically freed at scope exit (including `break`, `continue`, and `return`), with deep-cloning for nested `Map` and `Array` values to prevent double-frees.

| Member / Method | Return Type | Mutates? | Description |
|---|---|---|---|
| `m.set(k, v)` | `void` | Yes | Inserts or overwrites entry `k` with `v` |
| `m.get(k)` | `V?` | No | Returns the stored value or `null` |
| `m.has(k)` | `bool` | No | Returns `true` if `k` exists in `m` |
| `m.delete(k)` | `bool` | Yes | Removes `k` and returns `true` if it existed |
| `m.keys()` | `K[]` | No | Returns a new array of all keys |
| `m.values()` | `V[]` | No | Returns a new array of all values |
| `m.clear()` | `void` | Yes | Removes all entries |
| `m.length` | `int` | No | Current number of entries |

```typescript
let scores: Map<string, int> = {}
scores.set("alice", 95)
const alice = scores.get("alice") ?? 0

let nested: Map<string, Map<string, int>> = {}
let inner: Map<string, int> = {}
inner.set("hp", 100)
nested.set("hero", inner)
```

## Operators & Precedence

From lowest to highest precedence:

1. `??` (null-coalescing, right-associative)
2. `||`
3. `&&`
4. `==`, `!=`
5. `<`, `<=`, `>`, `>=`
6. `+`, `-` (`+` also concatenates matching `string` operands)
7. `*`, `/`, `%`
8. Unary `-`, `!`
9. Postfix calls `(...)`, member access `.prop`, indexing `[expr]`
