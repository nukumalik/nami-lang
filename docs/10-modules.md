# Modules (`import` / `export`)

Nami supports TypeScript-style ES modules for organizing multi-file projects.

## Exporting Declarations

Mark functions, extension methods, structs, discriminated unions, or interfaces with `export` to make them importable from other files:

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

Import exported symbols with relative paths. The `.nm` file extension is **optional**:

```typescript
// main.nm
import { addAndDouble } from "./math"
import { User } from "./user.nm"

function main(): void {
  const result = addAndDouble(10, 11)
  println(`addAndDouble(10, 11) = ${result}`)

  const alice: User = { id: 1, name: "Alice" }
  println(alice.greet())
}
```

## Module Resolution Rules

- **Optional `.nm` extension:** `"./math"` and `"./math.nm"` both resolve to `<current_dir>/math.nm`.
- **Strict `export` visibility:** Importing a symbol that is missing or not marked `export` produces a compile-time error.
- **Circular import detection:** Import cycles are detected and rejected with an explicit error message.
- **Diamond deduplication:** If multiple modules import the same dependency, it is loaded and included only once.
- **Single native binary:** The compiler merges the resolved module graph in dependency-first order and emits one native executable via `cc -O2 -std=c11`.

## Optional `main.nm` Entry-Point Convention

- You can always pass any file explicitly: `nami run hello.nm`, `nami build examples/unions.nm -o ./unions`.
- When running `nami run`, `nami build`, `nami check`, or `nami emit-c` **without** a filename, the CLI automatically looks for `./main.nm` first and then `./src/main.nm`.
