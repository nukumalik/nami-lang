[Docs Home](../README.md) / Standard Library / Overview

# Standard Library (`std/*`)

Nami ships a zero-dependency standard library organized as **virtual built-in modules** (`std/*`) compiled directly to pure ISO C11. No `.nm` files need to exist on disk, and only the runtime code for imported modules is emitted.

All stdlib symbols must be explicitly imported from their module (only `Error` and `nami test`'s `assert`/`assertEq` are global). Calling an unimported stdlib symbol emits a helpful `help:` hint telling you which module to import.

## Module Index

| Module | Page | Exported Symbols |
|---|---|---|
| `std/io` | [I/O](io.md) | `println`, `print`, `eprintln`, `eprint`, `readLine`, `readAllStdin` |
| `std/fs` | [Filesystem](fs.md) | `read`, `write`, `append`, `exists`, `remove`, `mkdir`, `list`, `rename`, `isDir`, `isFile`, `readAsync` |
| `std/path` | [Path](path.md) | `join`, `dirname`, `basename`, `extname`, `normalize`, `isAbsolute` |
| `std/os` | [OS](os.md) | `args`, `env`, `cwd`, `exit` |
| `std/strings` | [Strings](strings.md) | `fromCodePoint` *(plus UTF-8 methods on `string`)* |
| `std/math` | [Math](math.md) | `abs`, `abs`, `floor`, `ceil`, `round`, `sqrt`, `pow`, `min`, `max`, `min`, `max`, `clamp`, `sin`, `cos`, `tan`, `log`, `exp`, `PI`, `E` |
| `std/time` | [Time](time.md) | `now`, `nowSec`, `monotonic`, `sleep`, `sleepAsync`, `iso`, `format` |
| `std/json` | [JSON](json.md) | `parse`, `stringify`, `decode<T>`, `encode`, `Value` *(alias `JsonValue`)* |
| `std/http` | [HTTP](http.md) | `get`, `post`, `request`, `serve`, `serveOn`, `serveWithOptions`, `text`, `json`, `html`, `bytes`, `redirect`, `status`, `decodeURI`, `parseQuery`, `parseForm`, `safePath`, `parseCookies`, `formatCookie`, `signCookie`, `verifyCookie`, `parseMultipart`, `Header`, `Request`, `Response`, `ServeOptions`, `CookieOptions`, `FormPart`, `ClientRequest`, `ClientResponse` |
| `std/crypto` | [Crypto](crypto.md) | `sha256`, `sha256Bytes`, `hmacSha256`, `hmacSha256Bytes`, `toHex`, `fromHex`, `toBase64`, `fromBase64`, `toBase64Url`, `fromBase64Url`, `randomBytes`, `randomHex`, `timingSafeEqual`, `timingSafeEqualBytes` |
| `std/regex` | [Regex](regex.md) | `match`, `find`, `findAll`, `replace`, `replaceAll`, `split` |
| `std/cli` | [CLI](cli.md) | `parseFlags`, `flag`, `has`, `positionals` |

---

[← Concurrency & C Interop](../language/concurrency-and-interop.md) | [Docs Home](../README.md) | [Next: `std/io` →](io.md)
