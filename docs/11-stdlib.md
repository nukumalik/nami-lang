# Standard Library (`std/*`)

Nami ships a zero-dependency standard library organized as **virtual built-in modules** (`std/*`) compiled directly to pure ISO C11 (with `_POSIX_C_SOURCE 200809L` emitted automatically when POSIX APIs are used). No `.nm` files need to exist on disk.

All standard library functions and types must be explicitly imported from their `std/*` module (only `Error` and the `nami test` assertions `assert`/`assertEq` remain global). Calling an unimported stdlib symbol produces a `help:` hint pointing to the right module.

## Modules Overview

| Module | Exported Symbols |
|---|---|
| `std/io` | `println`, `print`, `eprintln`, `eprint`, `readLine`, `readAllStdin` |
| `std/fs` | `readFile`, `writeFile`, `appendFile`, `fileExists`, `removeFile`, `mkdir`, `readDir`, `rename`, `isDir`, `isFile`, `readFileAsync` |
| `std/path` | `join`, `dirname`, `basename`, `extname`, `normalize`, `isAbsolute` |
| `std/os` | `args`, `env`, `cwd`, `exit` |
| `std/strings` | `fromCodePoint` *(plus methods on `string`: `charCount`, `chars`, `codePointAt`, `slice`, `indexOf` alongside `trim`, `toUpper`, `toLower`, `includes`, `startsWith`, `endsWith`, `replace`, `split`)* |
| `std/math` | `abs`, `absInt`, `floor`, `ceil`, `round`, `sqrt`, `pow`, `min`, `max`, `minInt`, `maxInt`, `clamp`, `sin`, `cos`, `tan`, `log`, `exp`, `pi`, `e` |
| `std/time` | `nowMs`, `nowSec`, `monotonicMs`, `sleepMs`, `sleepAsync`, `formatISO`, `formatTime` |
| `std/json` | `parseJSON`, `toJSON`, `JsonValue` |
| `std/http` | `httpGet`, `httpPost`, `serve`, `serveOn`, `textResponse`, `jsonResponse`, `statusResponse`, `HttpRequest`, `HttpResponse` |

## `std/io`

- `println(value): void` / `print(value): void` — write to `stdout` (with or without newline; `print` flushes).
- `eprintln(value): void` / `eprint(value): void` — write to `stderr` (with or without newline; `eprint` flushes).
- `readLine(): string?` — reads a dynamically sized line from `stdin`, strips trailing `\n` and a `\r` immediately before `\n`/EOF (preserving mid-line `\r`), checks `ferror(stdin)`, and returns `null` on EOF.
- `readAllStdin(): string` — reads all bytes from `stdin` into an ARC-managed `string` using geometric (`cap *= 2`) growth.

## `std/fs` & `std/path`

- `readFile(path: string): [string, Error?]`
- `writeFile(path: string, content: string): [bool, Error?]`
- `appendFile(path: string, content: string): [bool, Error?]`
- `fileExists(path: string): bool`
- `removeFile(path: string): [bool, Error?]`
- `mkdir(path: string): [bool, Error?]` — single-level POSIX `mkdir(path, 0755)` (not `mkdir -p`); returns `[false, Error]` on `EEXIST` or missing parent.
- `readDir(path: string): [string[], Error?]` — excludes `.` and `..`.
- `rename(from: string, to: string): [bool, Error?]`
- `isDir(path: string): bool` / `isFile(path: string): bool`
- `readFileAsync(path: string): Promise<[string, Error?]>`
- `join(a, b)`, `dirname(p)`, `basename(p)`, `extname(p)` (`".gitignore"` → `""`, `"a.b/c"` → `""`), `normalize(p)` (`"/../a"` → `"/a"`, `"../../a"` → `"../../a"`, `""` → `"."`), `isAbsolute(p)`

## `std/os`

- `args(): string[]`, `env(name: string): string?`, `cwd(): [string, Error?]`, `exit(code: int): void` (diverging).

## `std/strings` & UTF-8 Methods

- On `string`:
  - `charCount(): int` — number of Unicode scalar values.
  - `chars(): string[]` — array of single-code-point UTF-8 strings.
  - `codePointAt(index: int): int?` — scalar value at code-point index, or `null` if out of bounds.
  - `slice(start: int, end: int): string` — code-point range `[start, end)`; negative indices clamp to `0`; `start >= end` returns `""`.
  - `indexOf(needle: string): int` — code-point index of first match (`""` returns `0`, missing returns `-1`).
- From `std/strings`:
  - `fromCodePoint(cp: int): string` — encodes `0..=0x10FFFF` excluding surrogates (`""` if invalid).

## `std/math`

- `abs`, `floor`, `ceil`, `round`, `sqrt`, `pow`, `min`, `max`, `sin`, `cos`, `tan`, `log`, `exp`, `pi()`, `e()`
- `absInt(x: int): int` — wrapping unsigned arithmetic `(int64_t)((uint64_t)0 - (uint64_t)x)` (UB-free; `INT64_MIN` wraps to `INT64_MIN`).
- `minInt(a: int, b: int): int`, `maxInt(a: int, b: int): int`
- `clamp(x: float, lo: float, hi: float): float` — returns `lo` if `lo > hi`, propagates `NaN`.

## `std/time`

- `nowMs(): int`, `nowSec(): int`, `monotonicMs(): int`, `sleepMs(ms: int): void`, `sleepAsync(ms: int): Promise<void>`
- `formatISO(epochMs: int): string` — UTC ISO-8601 (`"YYYY-MM-DDTHH:MM:SS.mmmZ"`), supports negative `epochMs`.
- `formatTime(epochMs: int, fmt: string): string` — UTC `strftime` with buffer growth capped at 64 KiB (`""` returns `""` immediately).

## `std/json`

- `parseJSON(src: string): [JsonValue, Error?]`
- `toJSON(val: JsonValue): string`
- `JsonValue`: `length`, `isNull()`, `asBool()`, `asInt()`, `asFloat()`, `asString()`, `get(key)`, `at(index)`

## `std/http`

- Client: `httpGet(url: string): [string, Error?]`, `httpPost(url, body, contentType): [string, Error?]`
- Server (synchronous POSIX sockets):
  - `type HttpRequest = { method: string, path: string, query: string, headers: Map<string, string>, body: string }`
  - `type HttpResponse = { status: int, headers: Map<string, string>, body: string }`
  - `serve(port: int, handler: (HttpRequest) => HttpResponse): [bool, Error?]` (binds `"0.0.0.0"`)
  - `serveOn(host: string, port: int, handler: (HttpRequest) => HttpResponse): [bool, Error?]` (resolves `"localhost"` and IPv4 via `getaddrinfo`)
  - Helpers: `textResponse(status, body)`, `jsonResponse(status, body)`, `statusResponse(status)`
  - Safety defaults: 5s `SO_RCVTIMEO`/`SO_SNDTIMEO`, 64 KiB header cap (`431`), 10 MiB body cap (`413`), malformed request/CL rejection (`400`), `send_all` loop across `EINTR`, and response header entries containing `\r` or `\n` are dropped.

## Example: Minimal REST API (`examples/http_server.nm`)

```typescript
import { println } from "std/io"
import { serveOn, textResponse, jsonResponse, statusResponse, HttpRequest, HttpResponse } from "std/http"
import { parseJSON, toJSON } from "std/json"
import { exit } from "std/os"

function handleRequest(req: HttpRequest): HttpResponse {
  if (req.path == "/health") {
    return jsonResponse(200, `{"ok":true}`)
  }
  if (req.path == "/hello") {
    return textResponse(200, `Hello from Nami! query=${req.query}`)
  }
  if (req.path == "/echo" && req.method == "POST") {
    const [doc, err] = parseJSON(req.body)
    if (err != null) {
      return jsonResponse(400, `{"error":"invalid JSON"}`)
    }
    return jsonResponse(200, toJSON(doc))
  }
  return statusResponse(404)
}

function main(): void {
  const port = 8080
  println(`Listening on http://127.0.0.1:${port}`)
  const [ok, err] = serveOn("127.0.0.1", port, (req: HttpRequest) => handleRequest(req))
  if (err != null) {
    println(`server error: ${err.message}`)
    exit(1)
  }
}
```

## Direct JSON Serde (`std/json`)

In addition to dynamic `parseJSON` / `toJSON`, `std/json` provides typed struct/value decoding and encoding:

- `decodeJSON<T>(raw: string): [T, Error?]` — decodes JSON directly into primitives, `T?`, `T[]`, `Map<string, V>`, or value structs (missing optional fields become `null`; extra JSON fields are ignored).
- `encodeJSON(value: T): string` — encodes primitives, `T?`, `T[]`, `Map<string, V>`, or value structs directly into a compact JSON string with proper escaping.

## Enhanced HTTP Client (`std/http`)

- `httpRequest(req: HttpClientRequest): [HttpClientResponse, Error?]` — sends requests with custom HTTP method, `headers: Map<string, string>`, `body: string`, and `timeoutMs: int`. Returns parsed `status`, `headers`, and `body`.

## `std/crypto`

Pure ISO C11 (zero OpenSSL dependency):

- `sha256(s: string): string`
- `hmacSha256(key: string, msg: string): string`
- `hexEncode(s: string): string`
- `hexDecode(s: string): [string, Error?]`
- `base64Encode(s: string): string`
- `base64Decode(s: string): [string, Error?]`

## `std/regex`

POSIX Extended Regular Expressions (`<regex.h>`):

- `regexMatch(pattern: string, text: string): [bool, Error?]`
- `regexFind(pattern: string, text: string): [string?, Error?]`
- `regexFindAll(pattern: string, text: string): [string[], Error?]`
- `regexReplace(pattern: string, text: string, replacement: string): [string, Error?]`
- `regexReplaceAll(pattern: string, text: string, replacement: string): [string, Error?]`
- `regexSplit(pattern: string, text: string): [string[], Error?]`

## `std/cli`

Stateless command-line flag helpers over process `argv`:

- `parseFlags(): Map<string, string>`
- `getFlag(name: string): string?`
- `hasFlag(name: string): bool`
- `positionalArgs(): string[]`
