[Docs Home](../README.md) / Internals / Stability Policy

# Nami `v0.x` Stability Policy

Nami is currently in **`v0.x` (pre-1.0)**. While we aim to keep changes additive and well-documented, breaking changes may occur in minor versions before `v1.0.0`.

## Guiding Principles

- **Memory & type safety first:** Soundness, ARC leak (`ARC_LIVE=0`), and security fixes take priority.
- **Clear migration notes:** Any breaking change introduced before `v1.0.0` is documented in [`CHANGELOG.md`](../../CHANGELOG.md).
- **Additive by default:** New `std/*` helpers and struct fields prefer optional (`?`) additions where practical.

## Areas Under Active Development

1. **Core language & types:** primitives, fixed-width numerics (`i32`, `u8`, `f32`), `T?`, arrays, `Map<K, V>`, structs, unions, `ref type` + `weak T?`, generics, interfaces, closures, `async`/`await`, `arena`/`view`, and `extern "C"` / `import c`.
2. **Standard library (`std/*`):** `std/io`, `std/fs`, `std/path`, `std/os`, `std/strings`, `std/math`, `std/time`, `std/json`, `std/http`, `std/crypto`, `std/regex`, and `std/cli`.
3. **CLI & manifest:** `nami init`, `run`, `build`, `test`, `fmt`, `check`, `emit-c`, `add`, `install`, `lsp`, `replay`, and `nami.toml` / `nami.lock`.
4. **Internals & experimental targets:** Generated C11 ABI symbols, replay format, and future backends/targets.

## Path to `v1.0.0`

A formal compatibility guarantee and deprecation policy will begin at `v1.0.0`.

---

[← Contributing](contributing.md) | [Docs Home](../README.md) | [Next: Benchmarks (22 Suites) →](../benchmarks.md)
