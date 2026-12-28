# Changelog

All notable changes to **Nami** (`.nm`) will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-28

### Added
- **Compiler & toolchain:** Zero-dependency 5-crate Rust compiler (`nami_lexer`, `nami_parser`, `nami_types`, `nami_codegen_c`, `nami_cli`) lowering `.nm` source directly to pure ISO C11, with `init`, `run`, `build [--release] [--strip]`, `test`, `fmt [--check]`, `check`, `emit-c`, `add`, `install`, `lsp`, `replay`, and VS Code extension.
- **Language & memory:** TypeScript-family syntax, Go-style ASI & `[val, err]` error tuples with flow narrowing, fixed-width numerics (`i32`, `u8`, `f32`), value structs, discriminated unions, exhaustive `switch`, generics `<T>` & structural `interface`, closures, `ref type` + `weak T?`, contextual `arena { ... }`, `view T` borrowing, hybrid `async`/`await`, `extern "C"`, and zero-boilerplate `import c`.
- **Standard library (`std/*`):** Virtual built-in modules `std/io`, `std/fs`, `std/path`, `std/os`, `std/strings`, `std/math`, `std/time`, `std/json` (DOM + streaming typed serde), `std/http`, `std/crypto`, `std/regex` (pure C11 Pike VM), and `std/cli`.
- **Hardened `std/http` & web/Inertia primitives:**
  - Optional backward-compatible fields on `HttpRequest` (`bodyBytes?`, `remoteAddr?`), `HttpResponse` (`bodyBytes?`, `setCookies?`, `rawHeaders?`), `HttpClientRequest`/`HttpClientResponse` (`bodyBytes?`), and `ServeOptions` (`maxHeaderBytes = 65536`, `maxBodyBytes = 10 MiB`, `idleTimeoutMs`, `readTimeoutMs`, `shutdownTimeoutMs`, `captureBodyBytes = false`).
  - Helpers: `bytes`, `html`, `redirect`, `decodeURI`, `parseQuery`, `parseForm`, `safePath`, `parseCookies`, `formatCookie`, `signCookie`, `verifyCookie`, and bounded `parseMultipart` (max 64 parts).
  - HTTP/1.1 compliance & smuggling defense: exact-length case-insensitive header matching, leading/trailing OWS trimming, rejection of bare `\n`/obs-fold/embedded `\0`/invalid header names, mandatory HTTP/1.1 `Host`, repeated header joining, `Transfer-Encoding: chunked` decoding (`TE`+`CL` → `400`), RFC 9110 `Date`/`204`/`304`/`HEAD`, hardened POSIX `curl` fallback (CRLF header rejection, `--` before URL, binary body temp file, `100 Continue` skipping, `10 MiB` cap), and graceful `SIGINT`/`SIGTERM` shutdown.
- **Hardened `std/crypto`:** Cross-platform fail-closed OS CSPRNG (`randomBytes`, `randomHex` with Windows `bcrypt` linking), constant-time compare (`timingSafeEqual`, `timingSafeEqualBytes`), binary-safe hashing (`sha256Bytes`, `hmacSha256Bytes` with key zeroization), RFC 4648 §5 Base64URL (`toBase64Url`, `fromBase64Url`), and automatic `crypto_runtime.rs` emission for signed cookies.
- **ARC fix:** Inline template literals passed directly as function call arguments (`text(200, \`...\`)`) are hoisted and released cleanly (`ARC_LIVE=0`).
