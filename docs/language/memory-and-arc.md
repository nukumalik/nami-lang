[Docs Home](../README.md) / Language / Memory Model & ARC

# Memory Model & ARC

Nami provides **deterministic, leak-free memory safety** with zero garbage collector pauses and zero lifetime annotations (`'a`).

## Stack vs Heap

| Type | Allocation | Cleanup |
|---|---|---|
| Primitives (`int`, `float`, `i32`, `u8`, `f32`, `bool`) | Stack | Zero cost |
| Value `type` structs, unions, tuples, `T?` | Stack | Recursive release only if fields own heap data |
| String literals (`"hello"`) | Static `.rodata` (`rc = NULL`) | Zero `malloc`, zero `free` |
| Dynamic strings (`nami_format`, `+`, `join`, `readFile`) | Heap (`nami_str_t` with `rc`) | Scope-based ARC |
| `T[]`, `Map<K, V>`, `JsonValue` | Heap buffer (stack header) | Scope-based recursive ARC |
| `ref type` | Single control block (`strong_rc`, `weak_rc`) | Swift-style ARC + `weak T?` |

## Unified Recursive ARC (`owned_scopes`)

Every owning local variable is registered in the compiler's `owned_scopes` stack and released automatically:
- At block exit
- On early `return`, error propagation `?`, `break`, and `continue`
- Per-iteration inside loops
- On reassignment (release old value *after* evaluating the new RHS)

Conservative **last-use / move elision** eliminates redundant `retain`/`release` pairs on `return local` and `const b = a` moves.

Recursive `*_release` helpers are emitted as non-inline `static void` functions so deep recursive types (like trees) stay tiny (**14.1 KB** stripped binary, fast compile time).

## Breaking Reference Cycles (`ref type` + `weak T?`)

Value `type` structs cannot form reference cycles. When you need shared identity or cyclic graphs (trees, caches, doubly-linked lists), use **`ref type`** with **`weak T?`**:

```mermaid
flowchart LR
    Parent["Parent (strong_rc=1, weak_rc=2)"] -- "child (strong)" --> Child["Child (strong_rc=1, weak_rc=1)"]
    Child -. "parent (weak)" .-> Parent
```

```typescript
import { println } from "std/io"

ref type Node = {
  name: string
  child?: Node        // strong owning reference
  parent?: weak Node  // weak non-owning reference (breaks cycle)
}

function main(): void {
  let root: Node = { name: "root" }
  let leaf: Node = { name: "leaf", parent: root }
  root.child = leaf
  println(leaf.parent?.name ?? "expired")  // "root"
}
```

- `weak T?` holds a non-owning pointer to the control block.
- Once all strong references drop (`strong_rc == 0`), reading the `weak` reference automatically evaluates to `null` (works with `!= null`, `?.`, and `??`).
- The control block itself is freed only when both `strong_rc == 0` **and** `weak_rc == 0`.

## Verifying Zero Leaks (`ARC_LIVE=0`)

Compile any Nami program with `-DNAMI_ARC_DEBUG` to print the exact number of live heap allocations at exit:

```bash
nami emit-c examples/ref_weak.nm > /tmp/rw.c
cc -O1 -g -std=c11 -DNAMI_ARC_DEBUG -fsanitize=address,undefined /tmp/rw.c -o /tmp/rw -lm
/tmp/rw
# stderr: ARC_LIVE=0
```

CI runs this check automatically across all **25/25** files in `examples/*.nm`.

---

[← Modules](modules.md) | [Docs Home](../README.md) | [Next: Concurrency & C Interop →](concurrency-and-interop.md)
