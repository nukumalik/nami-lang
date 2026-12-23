[Docs Home](../README.md) / Internals / Stability Policy

# Nami `v1.x` Stability Policy

This document defines the stability guarantees for Nami across the `v1.x` release series (starting with `v1.0.0`).

## Core Commitment

Across all `v1.x` minor and patch releases (`1.0.x`, `1.1.0`, `1.2.0`, ...):

- **No breaking changes** to core language syntax, type system semantics, or memory safety guarantees.
- Existing valid `.nm` programs using documented `v1.0` features will continue to type-check, compile, and run without required source edits.
- Existing `nami.toml` and `nami.lock` schemas remain backward compatible.

## Covered by `v1.x` Stability

1. **Core language & types:** primitives (`int`, `float`, `bool`, `string`, `void`, `Error`, `i32`, `u8`, `f32`), nullable `T?`, arrays `T[]`, `Map<K, V>`, value structs, discriminated unions, `ref type` + `weak T?`, structural `interface`, generics `<T>` with interface bounds, closures, `async`/`await` (`Promise<T>`), Go-style `[val, err]`, `?`, `?.`, and `switch`.
2. **Ownership & interop:** scope-based recursive ARC (`ARC_LIVE=0`), `weak` cycle breaking, and `extern "C"` declarations with `header` / `link` metadata.
3. **Standard library (`std/*`):** `std/io`, `std/fs`, `std/path`, `std/os`, `std/strings`, `std/math`, `std/time`, `std/json`, `std/http`, `std/crypto`, `std/regex`, and `std/cli`.
4. **CLI & manifest:** `nami init`, `run`, `build [--release] [--strip]`, `test`, `fmt [--check]`, `check`, `emit-c`, `add`, `install`, `lsp`, and `nami.toml` / `nami.lock`.

## Allowed Changes in `v1.x`

- Bug fixes (including unsoundness, compiler panics, memory leaks, or UB fixes).
- New additive features, stdlib modules/functions, and CLI flags that do not break existing code.
- Performance and codegen optimizations that preserve observable program behavior.
- Compiler diagnostic improvements (clearer error messages, spans, and `help:` hints).

## Deprecation Process

When an API must be superseded before `v2.0`:

1. It is marked deprecated in documentation and (where practical) via compiler warnings.
2. It remains functional for the remainder of the `v1.x` series.
3. Removal is only permitted in a major version (`v2.0.0`).

## Out of Scope for `v1.0` Stability

- Internal C11 ABI/symbol names emitted by `nami_codegen_c` (unless explicitly exported).
- Experimental compiler flags or future targets (`--target=js`, `--target=wasm`, mobile cross-compilation) introduced after `v1.0`.

---

[← Contributing](contributing.md) | [Docs Home](../README.md) | [Next: Benchmarks (22 Suites) →](../09-benchmarks.md)
