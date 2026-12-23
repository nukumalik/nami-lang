[Docs Home](../README.md) / Standard Library / Overview

# Standard Library (`std/*`)

Nami ships a zero-dependency standard library organized as **virtual built-in modules** (`std/*`) compiled directly to pure ISO C11 (with `_POSIX_C_SOURCE 200809L` emitted automatically when POSIX APIs are used). No `.nm` files need to exist on disk.

All stdlib symbols must be explicitly imported from their module (only `Error` and `nami test`'s `assert`/`assertEq` are global). Calling an unimported stdlib symbol emits a helpful `help:` hint telling you which module to import.

## Module Index

| Module | Exported Symbols |
|---|---|
| [`std/io`](#stdio) | `println`, `print`, `eprintln`, `eprint`, `readLine`, `readAllStdin` |
| [`std/fs`](#stdfs--stdpath) | `readFile`, `writeFile`, `appendFile`, `fileExists`, `removeFile`, `mkdir`, `readDir`, `rename`, `isDir`, `isFile`, `readFileAsync` |
| [`std/path`](#stdfs--stdpath) | `join`, `dirname`, `basename`, `extname`, `normalize`, `isAbsolute` |
| [`std/os`](#stdos) | `args`, `env`, `cwd`, `exit` |
| [`std/strings`](#stdstrings) | `fromCodePoint` *(plus UTF-8 methods on `string`)* |
| [`std/math`](#stdmath) | `abs`, `absInt`, `floor`, `ceil`, `round`, `sqrt`, `pow`, `min`, `max`, `minInt`, `maxInt`, `clamp`, `sin`, `cos`, `tan`, `log`, `exp`, `pi`, `e` |
| [`std/time`](#stdtime) | `nowMs`, `nowSec`, `monotonicMs`, `sleepMs`, `sleepAsync`, `formatISO`, `formatTime` |
| [`std/json`](#stdjson) | `parseJSON`, `toJSON`, `JsonValue`, `decodeJSON<T>`, `encodeJSON` |
| [`std/http`](#stdhttp) | `httpGet`, `httpPost`, `httpRequest`, `serve`, `serveOn`, `textResponse`, `jsonResponse`, `statusResponse`, `HttpRequest`, `HttpResponse`, `HttpClientRequest`, `HttpClientResponse` |
| [`std/crypto`](#stdcrypto) | `sha256`, `hmacSha256`, `hexEncode`, `hexDecode`, `base64Encode`, `base64Decode` |
| [`std/regex`](#stdregex) | `regexMatch`, `regexFind`, `regexFindAll`, `regexReplace`, `regexReplaceAll`, `regexSplit` |
| [`std/cli`](#stdcli) | `parseFlags`, `getFlag`, `hasFlag`, `positionalArgs` |

## `std/io`

- `println(value): void` / `print(value): void` — write to `stdout` (`print` flushes).
- `eprintln(value): void` / `eprint(value): void` — write to `stderr` (`eprint` flushes).
- `readLine(): string?` — reads a dynamically sized line from `stdin`, strips trailing `\n` (and `\r` before `\n`/EOF), returns `null` on EOF.
- `readAllStdin(): string` — reads all bytes from `stdin` into an ARC-managed `string`.

## `std/fs` & `std/path`

- `readFile(path): [string, Error?]` · `writeFile(path, content): [bool, Error?]` · `appendFile(path, content): [bool, Error?]`
- `fileExists(path): bool` · `removeFile(path): [bool, Error?]` · `rename(from, to): [bool, Error?]`
- `mkdir(path): [bool, Error?]` (single-level POSIX `0755`) · `readDir(path): [string[], Error?]` (excludes `.` / `..`)
- `isDir(path): bool` · `isFile(path): bool` · `readFileAsync(path): Promise<[string, Error?]>`
- Path helpers: `join(a, b)`, `dirname(p)`, `basename(p)`, `extname(p)`, `normalize(p)`, `isAbsolute(p)`

## `std/os`

- `args(): string[]`, `env(name: string): string?`, `cwd(): [string, Error?]`, `exit(code: int): void` *(diverging)*

## `std/strings`

- `fromCodePoint(cp: int): string` — encodes `0..=0x10FFFF` excluding surrogates (`""` if invalid).
- Methods on `string`: `charCount()`, `chars()`, `codePointAt(i)`, `slice(start, end)`, `indexOf(needle)`, plus `trim()`, `toUpper()`, `toLower()`, `includes()`, `startsWith()`, `endsWith()`, `replace()`, `split()`.

## `std/math`

- `abs`, `absInt` (UB-free wrapping), `floor`, `ceil`, `round`, `sqrt`, `pow`, `min`, `max`, `minInt`, `maxInt`, `clamp`, `sin`, `cos`, `tan`, `log`, `exp`, `pi()`, `e()`.

## `std/time`

- `nowMs(): int`, `nowSec(): int`, `monotonicMs(): int`, `sleepMs(ms: int): void`, `sleepAsync(ms: int): Promise<void>`
- `formatISO(epochMs: int): string` — UTC ISO-8601 (`"YYYY-MM-DDTHH:MM:SS.mmmZ"`)
- `formatTime(epochMs: int, fmt: string): string` — UTC `strftime` (capped at 64 KiB)

## `std/json`

- **Dynamic DOM:** `parseJSON(src): [JsonValue, Error?]`, `toJSON(val): string` (`JsonValue` has `O(1)` FNV-1a object lookup: `length`, `isNull()`, `asBool()`, `asInt()`, `asFloat()`, `asString()`, `get(key)`, `at(index)`).
- **Direct typed serde (zero-DOM streaming parser):** `decodeJSON<T>(raw): [T, Error?]`, `encodeJSON(value: T): string` — supports primitives, `T?`, `T[]`, `Map<string, V>`, and value structs (missing optional fields become `null`; extra JSON fields are skipped).

## `std/http`

- **Client:** `httpGet(url): [string, Error?]`, `httpPost(url, body, contentType): [string, Error?]`, `httpRequest(req: HttpClientRequest): [HttpClientResponse, Error?]` (custom method, headers, body, timeoutMs).
- **Server (non-blocking `poll()` HTTP/1.1 keep-alive):**
  - `type HttpRequest = { method: string, path: string, query: string, headers: Map<string, string>, body: string }`
  - `type HttpResponse = { status: int, headers: Map<string, string>, body: string }`
  - `serve(port, handler)` / `serveOn(host, port, handler)`
  - Helpers: `textResponse(status, body)`, `jsonResponse(status, body)`, `statusResponse(status)`
  - Safety defaults: 5s idle timeout, max 1,024 fds, 1,000 req/conn, 64 KiB header cap (`431`), 10 MiB body cap (`413`), malformed request rejection (`400`), CRLF header sanitization.

## `std/crypto`

Pure ISO C11 (zero OpenSSL dependency):
- `sha256(s: string): string`
- `hmacSha256(key: string, msg: string): string`
- `hexEncode(s: string): string` · `hexDecode(s: string): [string, Error?]`
- `base64Encode(s: string): string` · `base64Decode(s: string): [string, Error?]`

## `std/regex`

POSIX Extended Regular Expressions (`<regex.h>`) with a 16-slot LRU cache:
- `regexMatch(pattern, text): [bool, Error?]`
- `regexFind(pattern, text): [string?, Error?]`
- `regexFindAll(pattern, text): [string[], Error?]`
- `regexReplace(pattern, text, replacement): [string, Error?]`
- `regexReplaceAll(pattern, text, replacement): [string, Error?]`
- `regexSplit(pattern, text): [string[], Error?]`

## `std/cli`

Stateless helpers over process `argv`:
- `parseFlags(): Map<string, string>`
- `getFlag(name: string): string?`
- `hasFlag(name: string): bool`
- `positionalArgs(): string[]`

---

[← Concurrency & C Interop](../language/concurrency-and-interop.md) | [Docs Home](../README.md) | [Next: Guide: Build a CLI Tool →](../guides/cli-tool.md)
