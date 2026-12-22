# Nami Language Documentation

Welcome to the documentation for **Nami** (`.nm`), a compiled language with TypeScript-family syntax, Rust-inspired safety, and Go-style explicit error handling.

This documentation accurately reflects the current **v0.2 compiler** in this repository.

## Contents

1. [Getting Started](01-getting-started.md) — prerequisites, CLI commands, and running examples
2. [Syntax & Types](02-syntax-and-types.md) — optional semicolons, primitives, `const`/`let`, template strings, and strict booleans
3. [Functions & Extension Methods](03-functions-and-methods.md) — functions, forward calls, `Type.method(self)`, and auto-inferred mutability
4. [Structs, Unions & Exhaustive `switch`](04-structs-and-unions.md) — field modifiers (`!`, `?`), `ref type` + `weak T?`, object literals, discriminated unions, and exhaustive matching
5. [Error Handling & Nullables](05-error-handling.md) — `[val, err]` tuples, `T?`, flow-sensitive narrowing, `??`, and `Error`
6. [Arrays & Loops](06-arrays-and-loops.md) — `T[]`, bounds-checked indexing, `for..of`, C-style `for`, and `while`
7. [Type Conversions](07-type-conversions.md) — explicit `toInt`, `toFloat`, `toString`, and `toBool`
8. [Compiler Architecture & Roadmap](08-architecture-and-roadmap.md) — crate pipeline, C11 lowering, current limitations, and planned milestones
9. [Benchmarks](09-benchmarks.md) — head-to-head results vs C (GCC `-O2`), Rust, Node.js v24, and Python 3.14
10. [Modules (`import` / `export`)](10-modules.md) — multi-file modules, strict exports, cycle detection, and optional `main.nm` convention
11. [Standard Library (CLI, File I/O, JSON & OS)](11-stdlib.md) — `readFile`, `writeFile`, `args`, `exit`, `env`, `cwd`, `fileExists`, `removeFile`, `parseJSON`, `toJSON`, and `JsonValue`

## Identity Summary

| Property | Value |
|---|---|
| Language name | **Nami** |
| File extension | `.nm` |
| CLI binary | `nami` |
| Repository / brand | `nami-lang` |
| Current backend | Rust compiler → ISO C11 → `cc -O2 -std=c11` |
