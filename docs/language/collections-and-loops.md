[Docs Home](../README.md) / Language / Collections & Loops

# Collections & Loops

## Dynamic Arrays (`T[]`)

```typescript
const names: string[] = ["Alice", "Bob", "Nami"]
let scores: int[] = [10, 20, 30]
let dynamic: int[] = []
```

Array literals start on the stack (zero `malloc`). Mutating growth methods (`push`/`unshift`) promote the buffer to the heap (2× growth) and release it deterministically at scope exit or `return`.

- `arr.length` returns the element count as `int`.
- Reads `arr[i]` and writes `arr[i] = v` are **bounds-checked** at runtime (panics cleanly with `panic: index out of bounds`).

### Array Methods

| Group | Method | Return | Mutates (`let` only) |
|---|---|---|---|
| **Inspection** | `isEmpty()` | `bool` | No |
| **Inspection** | `first()` / `last()` | `T?` | No |
| **Search** | `contains(val)` | `bool` | No |
| **Search** | `indexOf(val)` | `int?` | No |
| **Mutation** | `push(val)` / `unshift(val)` | `void` | Yes |
| **Mutation** | `pop()` / `shift()` | `T?` | Yes |
| **Mutation** | `reverse()` / `clear()` | `void` | Yes |
| **Formatting** | `join(sep)` *(on `string[]`)* | `string` | No |

### Higher-Order Methods & Fusion

Arrow functions (`x => expr`) on `map`, `filter`, `find`, and `forEach` compile to **zero-allocation inline C11 loops**. Chained `filter` + `map` + sum loops are automatically fused into a single pass (making Nami **#1 on `array_hof`** — faster than both Rust and C!):

```typescript
const nums: int[] = [1, 2, 3, 4, 5, 6]
const factor = 10

const scaled = nums.map(x => x * factor)       // captures `factor`
const big = scaled.filter((n) => n >= 30)
const found = big.find(n => n == 40)
println(`match=${found ?? -1}`)                // 40
```

## Hash Maps (`Map<K, V>`)

Open-addressing hash map with `O(1)` lookup and automatic ARC cleanup (load factor 0.80):

- **Keys (`K`):** `string`, `int`, or `bool`
- **Values (`V`):** any non-`void` type, including structs, `T?`, `T[]`, and nested `Map<K2, V2>`

| Member / Method | Return | Mutates |
|---|---|---|
| `m.set(k, v)` | `void` | Yes |
| `m.get(k)` | `V?` | No |
| `m.has(k)` | `bool` | No |
| `m.delete(k)` | `bool` | Yes |
| `m.keys()` / `m.values()` | `K[]` / `V[]` | No |
| `m.clear()` | `void` | Yes |
| `m.length` | `int` | No |

```typescript
let scores: Map<string, int> = {}
scores.set("alice", 95)
const alice = scores.get("alice") ?? 0
```

## Loops

### `for..of`

```typescript
let total = 0
for (const n of nums) {
  total = total + n
}
```

> **Zero-copy optimization:** `for (const line of content.split("\n"))` is automatically fused into a zero-allocation `memchr` scanner when `line` is read-only and uses `.length`, `.includes`, `.startsWith`, or `.endsWith`.

### Classic `for` & `while`

```typescript
for (let i = 0; i < names.length; i = i + 1) {
  println(`[${i}] ${names[i]}`)
}

while (true) {
  const item = dynamic.pop()
  if (item == null) {
    break
  }
  println(item)  // narrowed to non-null!
}
```

`break` and `continue` automatically release all ARC locals allocated inside the current loop body before jumping.

---

[← Errors & Nullables](errors-and-nullables.md) | [Docs Home](../README.md) | [Next: Generics & Interfaces →](generics-and-interfaces.md)
