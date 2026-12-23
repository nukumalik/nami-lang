[Docs Home](../README.md) / Language / Modules

# Modules (`import` / `export`)

Nami supports TypeScript-style ES modules for organizing multi-file projects into a single native binary.

## Exporting Declarations

Mark functions, extension methods, structs, discriminated unions, or interfaces with `export`:

```typescript
// math.nm
function doubleHelper(x: int): int {
  return x * 2
}

export function addAndDouble(a: int, b: int): int {
  return doubleHelper(a + b)
}
```

Declarations without `export` stay **private** to their module.

## Importing Declarations

Relative imports work with or without the `.nm` extension:

```typescript
// main.nm
import { println } from "std/io"
import { addAndDouble } from "./math"
import { User } from "./user.nm"

function main(): void {
  const result = addAndDouble(10, 11)
  println(`addAndDouble(10, 11) = ${result}`)

  const alice: User = { id: 1, name: "Alice" }
  println(alice.greet())
}
```

## Resolution Rules

- **Optional `.nm` extension:** `"./math"` and `"./math.nm"` resolve identically.
- **Strict `export` visibility:** Importing a missing or private symbol is a compile error.
- **Cycle detection:** Circular imports are detected and rejected clearly.
- **Diamond deduplication:** Shared dependencies and duplicate `std/*` imports are emitted only once.
- **Single binary:** The compiler merges the resolved dependency graph into one ISO C11 program.

## Virtual `std/*` Modules

Built-in standard library modules are imported as `"std/<name>"` with no files needed on disk. See [`std/*` Overview](../stdlib/overview.md).

## Entry-Point Convention

When calling `nami run`, `nami build`, `nami check`, or `nami emit-c` without a filename, the CLI looks for `./main.nm` first, then `./src/main.nm`.

---

[← Type Conversions](type-conversions.md) | [Docs Home](../README.md) | [Next: Memory Model & ARC →](memory-and-arc.md)
