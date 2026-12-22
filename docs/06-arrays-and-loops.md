# Arrays & Loops

## Arrays (`T[]`)

Declare homogeneous arrays using the `T[]` suffix:

```typescript
const names: string[] = ["Alice", "Bob", "Nami"]
let scores: int[] = [10, 20, 30, 40]
```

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
