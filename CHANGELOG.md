# Changelog

All notable changes to **Nami** (`.nm`) will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed
- Retained borrowed heap elements in tuple-literal returns to prevent use-after-free and double-free issues (`112a6ef7`).

### Changed
- Redesigned documentation structure into `guide/`, `language/`, `stdlib/`, `guides/`, and `internals/` with verified snippets (`1b7f26a6`).

## [1.0.0] - 2026-12-23

### Added
- **Virtual `std/*` modules:** `std/io`, `std/fs`, `std/path`, `std/strings`, `std/math`, `std/time`, `std/http`, `std/json`, `std/regex`, `std/crypto`, and `std/cli`.
- **Direct JSON serde:** Zero-DOM streaming `decodeJSON` and stack-buffered `encodeJSON`.
- **HTTP server & client:** Non-blocking `poll()` HTTP/1.1 keep-alive server and `httpRequest`.
- **Regex:** POSIX ERE backend (`<regex.h>`) with 16-slot `regex_t` LRU cache.
- **Language features:** Format specifiers, broadened `switch` (primitives and `default`), `extern "C"` FFI, hybrid async/await (`Promise<T>`), fixed-width numeric types (`u8`, `i32`, `f32`), and first-class closures.
- **Package manager:** Git-based dependency management with `nami.toml` and `nami.lock` (`add`/`install`).
- **Release & profiles:** `--release`/`--debug` strip profiles and GitHub Actions release workflow.
- **Benchmarks:** Expanded to 22 suites across 6 languages (`benchmarks/run.py`, `docs/09-benchmarks.md`).
- **Stability policy:** Added `docs/internals/stability-policy.md`.

### Performance
- Pre-compiled `json_rt.o` cache for faster JSON compilation.
- Niche pointer optionals for `ref type T?` and cold `_Noreturn` `nami_oom()`.
- Single-pass 256B stack buffer for `nami_format` and zero-`vsnprintf` format specifiers.
- 3-stage `filter` + `map` + `sum` HOF fusion, zero-copy `memchr` fusion for `for..of string.split`, hoisted bounds checks for AXPY loops, and non-inline recursive release.

### Fixed
- Statement-level ARC temporary release, `nami_str_eq` ARC leak, HOF temp leak, return UAF, and CI blockers.

## [0.2.0] - 2026-12-22

### Added
- Built-in test runner (`nami test` with `assert`/`assertEq`), `nami fmt`, `nami init`, and diagnostic hints/typo suggestions.
- Zero-dependency `nami lsp` server and VS Code extension (`editors/vscode`).
- `Map<K, V>`, generics `<T>` with interface bounds, structural interfaces, recursive ARC with `ref type`/`weak`, JSON & OS helpers, and `rustc`-style diagnostics.
- Initial 7-suite benchmark runner comparing C, Rust, Node.js, and Python.

## [0.1.0] - 2026-12-22

### Added
- Initial MVP compiler workspace (`nami_lexer`, `nami_parser`, `nami_types`, `nami_codegen_c`, `nami_cli`) with zero external crate dependencies.
- Core syntax, types, methods, Go-style `[T, Error?]` error handling, discriminated unions, exhaustive `switch`, arrays, loops, and compile-time ARC strings emitting ISO C11.
