# Arrays & Loops

## Arrays (`T[]`)

Declare homogeneous arrays using the `T[]` suffix:

```typescript
const names: string[] = ["Alice", "Bob", "Nami"]
let scores: int[] = [10, 20, 30, 40]
let dynamic: int[] = []
```

Array literals live on the stack with zero `malloc` overhead. Calling a mutating growth method (`push` or `unshift`) automatically promotes the backing buffer to the heap (growing by 2×) and frees it cleanly at scope exit or `return`.

### Properties & Indexing

- `arr.length` returns the element count as `int`.
- `arr[i]` reads element `i` (requires `i: int`).
- `arr[i] = val` writes element `i` (only allowed when `arr` is declared with `let`; mutating a `const` array is a compile error).

### Runtime Bounds Checking

Both reads and writes are bounds-checked at runtime in the generated C11 code. Accessing an invalid index (`i < 0` or `i >= arr.length`) prints:

```text
panic: index out of bounds
```

and exits with a non-zero status code rather than causing undefined behavior or a segfault.

### Built-in Array Methods

Mutating methods are only allowed on `let` arrays; calling them on a `const` array or temporary value is a compile-time error.

| Group | Method | Return | Mutating (`let` only) | Notes |
|---|---|---|---|---|
| **Inspection** | `arr.isEmpty()` | `bool` | No | `true` if `arr.length == 0` |
| **Inspection** | `arr.first()` | `T?` | No | Returns `null` when empty |
| **Inspection** | `arr.last()` | `T?` | No | Returns `null` when empty |
| **Search** | `arr.contains(val)` | `bool` | No | Supports `int`, `float`, `bool`, `string` (uses `strcmp`) |
| **Search** | `arr.indexOf(val)` | `int?` | No | Returns `null` if not found (no `-1` magic value) |
| **Mutation** | `arr.push(val)` | `void` | Yes | Appends to end, growing heap buffer as needed |
| **Mutation** | `arr.pop()` | `T?` | Yes | Removes and returns last element (`null` if empty) |
| **Mutation** | `arr.unshift(val)` | `void` | Yes | Inserts at index `0` |
| **Mutation** | `arr.shift()` | `T?` | Yes | Removes and returns first element (`null` if empty) |
| **Mutation** | `arr.reverse()` | `void` | Yes | Reverses elements in place |
| **Mutation** | `arr.clear()` | `void` | Yes | Sets length to `0` |
| **Formatting** | `arr.join(sep)` | `string` | No | `string[]` only; returns an ARC-managed string |

```typescript
let nums: int[] = []
nums.push(10)
nums.push(30)
nums.unshift(5)

const idx = nums.indexOf(30) ?? -1 // 2
const first = nums.shift() ?? -1   // 5
nums.reverse()

const tags: string[] = ["nami", "rust", "ts"]
println(tags.join(", ")) // nami, rust, ts
```

### Higher-Order Methods & Arrow Functions

Single-parameter expression-body arrow functions (`x => expr` or `(x) => expr`) are supported on `map`, `filter`, `find`, and `forEach`. They automatically infer the element type, capture outer local variables, and compile to **zero-overhead inline C11 loops** (no heap closure allocation or indirect function pointer calls):

| Method | Signature | Return | Notes |
|---|---|---|---|
| `arr.map(x => expr)` | `(T) => U` | `U[]` | Supports type transformation (e.g., `int[]` → `string[]`) |
| `arr.filter(x => cond)` | `(T) => bool` | `T[]` | Keeps elements matching predicate |
| `arr.find(x => cond)` | `(T) => bool` | `T?` | Returns first match or `null` |
| `arr.forEach(x => expr)` | `(T) => any` | `void` | Runs expression for each element |

```typescript
const nums: int[] = [1, 2, 3, 4, 5, 6]
const factor = 10

const scaled = nums.map(x => x * factor)       // captures `factor`
const big = scaled.filter((n) => n >= 30)
const found = big.find(n => n == 40)
println(`match=${found ?? -1}`)                // 40

const labels = big.map(n => `val:${n}`)        // int[] -> string[] (ARC)
labels.forEach(s => println(s))
```

## Loops

### `for..of` Loop

Iterate directly over array elements:

```typescript
function sumArray(nums: int[]): int {
  let total = 0
  for (const n of nums) {
    total = total + n
  }
  return total
}
```

### Classic C-style `for` Loop

For index-based iteration:

```typescript
for (let i = 0; i < names.length; i = i + 1) {
  println(`[${i}] ${names[i]}`)
}
```

### `while` Loop

```typescript
let i = 0
while (i < 3) {
  println(i)
  i = i + 1
}
```

All loop conditions must be strictly `bool`.

### `break` and `continue`

- `break` exits the innermost loop immediately; `continue` skips to the next iteration (and always executes the update statement in a classic `for` loop).
- Both are rejected outside of a loop at compile time.
- Both automatically release any ARC-managed locals allocated inside the current loop body before jumping.
- Flow-sensitive narrowing recognizes `break` and `continue` just like `return`:

```typescript
while (true) {
  const item = nums.pop()
  if (item == null) {
    break
  }
  // `item` is automatically narrowed from `int?` to `int` here!
  println(`drain: ${item}`)
}
```
