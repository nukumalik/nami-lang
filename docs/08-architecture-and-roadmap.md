# Compiler Architecture & Roadmap

## Workspace Pipeline

`nami-lang` is a 5-crate Rust workspace (zero external dependencies):

```text
crates/
├── nami_lexer      # Tokenizer, Span tracking, template strings, Go-style ASI
├── nami_parser     # Recursive-descent + Pratt parser, AST definitions
├── nami_types      # Type checker, narrowing, exhaustiveness, mutability inference, monomorphization
├── nami_codegen_c  # ISO C11 emitter + ARC, JSON & HTTP runtimes
└── nami_cli        # `nami` binary (lex, parse, check, emit-c, build, run, test, fmt, init, lsp)
```

```text
.nm source
   │
   ▼
nami_lexer      → Vec<Token> (with Span + Go-style auto-semicolons)
   │
   ▼
nami_parser     → Program AST
   │
   ▼
nami_types      → validated types, deep const, narrowing, exhaustiveness,
   │              and shared `infer_mutating_methods()`
   ▼
nami_codegen_c  → ISO C11 source
   │
   ▼
cc -O2 -std=c11 → native binary
```

## Current Memory Model (`v0.2` / `v0.3`)

- Primitives, value structs, discriminated unions, nullable `T?`, tuples, and array headers live as **value types on the stack**.
- Strings use **`nami_str_t` (`{ const char* ptr; int64_t* rc; }`)** with **compile-time scope-based ARC**:
  - Static string literals set `rc = NULL` (zero `malloc`, zero `free`).
  - Heap strings from `nami_format`, `toString`, `string + string`, and `arr.join(sep)` start at `rc = 1`, are retained on copy, moved on `return localStr`, safely released on reassignment, and automatically released at scope exit (including per-iteration inside loops and on `break`/`continue`).
- **Unified recursive ownership (`owned_scopes`):** `String`, `Error`, `Array`, `Map`, `Struct`, `Union`, `Tuple`, `Optional`, and `ref type`/`weak` values all share one scope-tracking stack with generated recursive `*_retain` / `*_release` / `*_clone` / `*_free` helpers (forward-declared before bodies so arbitrarily nested types compile in ISO C11).
- **Reference types & cycle breaking (`ref type` + `weak T?`):**
  - `ref type T` allocates a single Swift-style control block (`{ int64_t strong_rc; int64_t weak_rc; <fields...> }`).
  - `weak T?` holds a non-owning pointer that automatically reads as `null` (`ptr == NULL || strong_rc == 0`) once all strong references drop, breaking reference cycles deterministically without a stop-the-world GC.
  - Upgrading `weak T?` → `T?` calls `*_weak_load`, retaining `strong_rc` safely; assigning `T`/`T?` → `weak T?` calls `*_weak_from_strong`.
- Compile with `-DNAMI_ARC_DEBUG` to report `ARC_LIVE=<n>` on `stderr` at program exit across **all** heap types: `String`, `Array`, `Map`, and `ref type` control blocks (verified `ARC_LIVE=0` in tests).

## Current Limitations (`v0.3` in progress)

- Extension methods support direct calls on variables/values (chained mutating calls on temporaries are rejected).
- `nami build` defaults to debug (`-O0 -g`); pass `--release` (`-O2 -DNDEBUG`) and optionally `--strip` for production binaries.

## Roadmap

- **`v0.2.0` (released):**
  - Unified recursive `owned_scopes` ARC + `ref type` / `weak T?` cycle breaking
  - Generics `<T>` with interface bounds & monomorphization
  - Built-in JSON (`parseJSON`/`toJSON` with `O(1)` hash index) and OS helpers (`env`, `cwd`, `fileExists`, `removeFile`)
  - Built-in `nami test`, `nami fmt [--check]`, `nami init`, `nami lsp`, `rustc`-style `help:` hints, and VS Code extension
  - Zero-`vsnprintf` template string interpolation & 7-suite benchmark harness
- **`v0.3` (in progress):**
  - [x] Fixed-width numeric types (`i32`, `u8`, `f32`) with explicit conversions (`toInt`, `toI32`, `toU8`, `toF32`)
  - [x] HTTP client builtins (`httpGet`, `httpPost`, `httpRequest`)
  - [x] First-class closures (`(int) => int`, capturing outer values)
  - [x] Direct JSON struct serde (`decodeJSON<T>`, `encodeJSON`)
  - [x] `std/crypto` (pure ISO C11: SHA-256, HMAC-SHA256, Base64, Hex), `std/regex` (POSIX ERE), and `std/cli` flag helpers
  - [x] Sync documentation (`docs/11-stdlib.md`, `docs/08-architecture-and-roadmap.md`) with `v0.3` features
- **`v1.0`:** See the full checklist below.
- **`v1.1+` / `v2.0`:** See *Out of Scope for v1.0* below.

## v1.0 Release Checklist

**Target:** Developers can build CLI tools, REST APIs, and native libraries with Nami (`.nm`) reliably with no breaking changes across `v1.x`.

> Adapted to Nami's actual design: `T[]` (instead of `Array<T>`), `id!: int` immutable fields (instead of `readonly`), auto-inferred `self` mutability (instead of `mut self`), `for..of` loops, `ref type` + `weak T?`, and flat ISO C11 builtins (transitioning to `std/*` modules as stdlib grows).

### 1. Core Language & Type System

- [x] Core primitive types: `int` (`int64_t`), `float` (`double`), `bool`, `string`, `void`, `Error`, and nullable `T?`
- [x] Fixed-width numeric types for binary/FFI basics: `i32`, `u8`, `f32` with explicit conversions
- [x] Built-in collections: `T[]` (dynamic arrays) and `Map<K, V>`
- [x] `type` system (value structs, discriminated unions, and `ref type`) without `class`, `new`, or `extends` inheritance
- [x] Structural `interface` (fat pointers / vtables) and generics `<T>` with interface bounds & monomorphization
- [x] 3-layer mutability model: `const` (deep immutable) vs `let`, per-field `id!: int`, and auto-inferred `self` mutability on extension methods
- [x] Distinction between optional `key?: Type` (auto `null`) and required nullable `key: Type?`
- [x] First-class closures (`(T) => U` and block bodies)
- [x] Complete control flow: `if/else`, `for`, `for..of`, `while`, `break`, `continue`, and exhaustive `switch` *(discriminated unions, `int`/`i32`/`u8`, `string`, `bool`, and `default`)*
- [x] Optional semicolons `;` with Go-style deterministic ASI
- [x] Template string interpolation `` `...${expr:spec}...` `` *(single-allocation plain interpolation + compile-time validated `.Nf`/`W.Nf`/`0W.Nf`/`d`/`x`/`X`/`o`/`b` with two's complement `bit_width`)*
- [x] Go-style error handling `[val, err]` with flow-sensitive narrowing (plus diverging `exit()` support)
- [x] Error propagation operator `?` and optional chaining `?.`
- [x] Local module system: `import` / `export` across files

### 2. Memory, Concurrency & Interop

- [x] Stack value types for primitives, value structs, unions, optionals, tuples, and array headers
- [x] Compile-time recursive ARC for dynamic/heap data (`string`, `Error`, `T[]`, `Map`, nested structs/unions/tuples, `ref type`) — `ARC_LIVE=0` + ASan/UBSan verified
- [x] Conservative last-use / move analysis to minimize `retain`/`release` overhead *(elides redundant pairs on `return local` and last-use `const b = a` moves)*
- [x] `weak T?` references on `ref type` to break reference cycles deterministically
- [x] Basic thread-safe concurrency: hybrid `async`/`await` (`Promise<T>`) with single-threaded user code + lazy 4-thread POSIX worker pool (`sleepAsync`, `readFileAsync`, zero overhead for sync programs)
- [x] `extern "C"` declarations for calling C libraries (`.h`, `.so`, `.a`, `.dylib`) with `ptr`/`ptr?` and auto `string` ↔ `const char*` ARC bridging (`header` & `link` metadata)

### 3. Minimal Standard Library

- [x] **I/O (`std/io`):** `println`, `print`, `eprintln`, `eprint`, `readLine`, `readAllStdin`
- [x] **FS & Path (`std/fs`, `std/path`):** `readFile`, `writeFile`, `appendFile`, `fileExists`, `removeFile`, `mkdir`, `readDir`, `rename`, `isDir`, `isFile`, `readFileAsync`, `join`, `dirname`, `basename`, `extname`, `normalize`, `isAbsolute`
- [x] **OS (`std/os`):** `args`, `env`, `cwd`, `exit`
- [x] **Strings (`std/strings` & methods):** core string methods + UTF-8 helpers (`charCount`, `chars`, `codePointAt`, `slice`, `indexOf`, `fromCodePoint`)
- [x] **Math (`std/math`):** `abs`, `absInt` (UB-free), `floor`, `ceil`, `round`, `sqrt`, `pow`, `min`, `max`, `minInt`, `maxInt`, `clamp`, `sin`, `cos`, `tan`, `log`, `exp`, `pi`, `e`
- [x] **Time (`std/time`):** `nowMs`, `nowSec`, `monotonicMs`, `sleepMs`, `sleepAsync`, `formatISO`, `formatTime`
- [x] **JSON (`std/json`):** `parseJSON` / `toJSON` with `JsonValue` (`O(1)` hash index) + direct struct/value serde (`decodeJSON<T>`, `encodeJSON`)
- [x] **HTTP (`std/http`):** client (`httpGet`, `httpPost`, `httpRequest` with custom methods/headers/timeouts/status) + hardened synchronous POSIX **HTTP server** (`serve`, `serveOn`, `HttpRequest`, `HttpResponse`, response helpers)
- [x] **Crypto (`std/crypto`):** pure ISO C11 `sha256`, `hmacSha256`, `hexEncode`/`hexDecode`, `base64Encode`/`base64Decode`
- [x] **Regex (`std/regex`):** POSIX ERE `regexMatch`, `regexFind`, `regexFindAll`, `regexReplace`, `regexReplaceAll`, `regexSplit`
- [x] **CLI (`std/cli`):** stateless `parseFlags`, `getFlag`, `hasFlag`, `positionalArgs`
- [x] Organized cleanly into virtual `std/*` modules

### 4. Toolchain, Testing & Developer Experience

- [x] CLI `nami`: `init`, `run`, `build`, `test`, `fmt [--check]`, `check`, `emit-c`, `lsp` with default debug (`-O0 -g`), `--release` (`-O2 -DNDEBUG`), and `--strip` build profiles
- [x] Integrated Git-based package manager (`nami add`, `nami install`, `nami.toml`, `nami.lock`)
- [x] `rustc`-style compiler diagnostics (source line/column, ANSI color, multi-file tracking, `help:` & typo hints)
- [x] Internal compiler test suite (`cargo test --workspace`) + ASan/UBSan/ARC CI checks
- [x] Minimal LSP & VS Code extension (`.nm` syntax highlighting, inline diagnostics, hover, formatting, completion, go-to-definition)
- [x] Complete docs & end-to-end sample apps (`docs/11-stdlib.md`, `examples/sqlite3/`, `examples/extern_c_custom/`)
- [x] Stability policy: commit to no breaking changes for core features across `v1.x` ([docs/12-stability-policy.md](12-stability-policy.md))

### 5. Out of Scope for v1.0 (Deferred to v1.1+ / v2.0)

- Standalone LLVM/Cranelift backend (ISO C11 emission → `cc`/`clang`/`gcc` is sufficient for `v1.0`)
- Web targets `--target=js` (React/Tailwind/`extern "js"`) and `--target=wasm`
- Mobile cross-compilation `--target=android` (`.so`) and `--target=ios` (`.xcframework`)
- Central package registry (`pkg.nami-lang.org`)
- Macro systems or complex metaprogramming
- Custom UI/rendering engine

### 6. Definition of Done (`v1.0` Release Gate)

A developer can complete this end-to-end flow from scratch without workarounds:

1. Run `nami init api-app` to scaffold a new project. `[x]`
2. Add a Git dependency or C library (e.g., `sqlite3`) via `nami.toml` and `extern "C"`. `[x]`
3. Build a simple REST API using the HTTP server and JSON stdlib. `[x]`
4. Run unit tests with `nami test` and format code with `nami fmt`. `[x]`
5. Run `nami build --release` to produce a single native binary with zero memory leaks (`ARC_LIVE=0` / ASan clean). `[x]`
