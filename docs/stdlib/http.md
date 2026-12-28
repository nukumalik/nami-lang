[Docs Home](../README.md) / [Standard Library](overview.md) / `std/http`

# `std/http`

Built-in HTTP/1.1 client and non-blocking keep-alive server.

## Exported Types

- `http.Header` *(internal C11 `HttpHeader`)* — `{ name: string, value: string }`
- `http.Request` *(internal C11 `HttpRequest`)* — `{ method: string, path: string, query: string, headers: Map<string, string>, body: string, bodyBytes?: u8[], remoteAddr?: string }`
- `http.Response` *(internal C11 `HttpResponse`)* — `{ status: int, headers: Map<string, string>, body: string, bodyBytes?: u8[], setCookies?: string[], rawHeaders?: http.Header[] }`
- `http.ServeOptions` — `{ host?: string, port: int, reusePort?: bool, backlog?: int, maxHeaderBytes?: int, maxBodyBytes?: int, idleTimeoutMs?: int, readTimeoutMs?: int, shutdownTimeoutMs?: int, captureBodyBytes?: bool }`
- `http.CookieOptions` — `{ path?: string, domain?: string, maxAge?: int, httpOnly?: bool, secure?: bool, sameSite?: string }`
- `http.FormPart` — `{ name: string, filename?: string, contentType?: string, data: u8[] }`
- `http.ClientRequest` *(internal C11 `HttpClientRequest`)* — `{ method: string, url: string, headers: Map<string, string>, body: string, timeoutMs: int, bodyBytes?: u8[] }`
- `http.ClientResponse` *(internal C11 `HttpClientResponse`)* — `{ status: int, headers: Map<string, string>, body: string, bodyBytes?: u8[] }`

All optional (`?`) fields may be omitted in struct literals for full backward compatibility.

## Exported Functions

### Server
- `serve(port: int, handler): [bool, Error?]` — listens on `0.0.0.0:port`.
- `serveOn(host: string, port: int, handler): [bool, Error?]` — listens on `host:port`.
- `serveWithOptions(opts: ServeOptions, handler): [bool, Error?]` — listens with configurable limits, timeouts, `SO_REUSEPORT`, and `captureBodyBytes`.
- **Response helpers:**
  - `text(status: int, body: string): HttpResponse`
  - `json(status: int, body: string): HttpResponse`
  - `html(status: int, body: string): HttpResponse`
  - `bytes(status: int, contentType: string, body: u8[]): HttpResponse`
  - `redirect(status: int, location: string): HttpResponse` (CRLF-sanitized)
  - `status(status: int): HttpResponse`

### Query, Form, Path, Cookie & Multipart Helpers
- `decodeURI(s: string): [string, Error?]`
- `parseQuery(query: string): Map<string, string>`
- `parseForm(body: string): Map<string, string>`
- `safePath(rawPath: string): [string, Error?]` — decodes percent escapes, rejects null bytes, backslashes, and `..` traversal.
- `parseCookies(headerValue: string): Map<string, string>`
- `formatCookie(name: string, value: string, opts: CookieOptions): string` — defaults to `Path=/; HttpOnly`; rejects CR/LF and `;`.
- `signCookie(value: string, secret: string): string` — HMAC-SHA256 signed Base64URL token (automatically links `std/crypto`).
- `verifyCookie(token: string, secret: string): [string, Error?]` — constant-time signature verification.
- `parseMultipart(contentType: string, body: u8[]): [FormPart[], Error?]` — bounded by `maxBodyBytes` (10 MiB) and max 64 parts before allocation.

**Built-in server safety defaults:**
- Non-blocking HTTP/1.1 keep-alive event loop (`epoll` on Linux, `kqueue` on macOS/BSD, `WSAPoll`/`poll` fallback on Windows)
- 5 s idle timeout (`idleTimeoutMs`), 10 s partial-read timeout (`readTimeoutMs`), dynamic connection table up to 65,536 fds on Linux/macOS (1,024 on `poll()` fallback), 1,000 requests/connection
- 64 KiB header cap (`431`, `maxHeaderBytes = 65536`), 10 MiB body cap (`413`, `maxBodyBytes`)
- Exact-length case-insensitive header parsing, leading & trailing OWS trimming, repeated header joining (`; ` for `cookie`, `, ` otherwise)
- Smuggling defense: rejects bare `\n`, obs-fold, invalid header names, missing `Host` in HTTP/1.1, and `Transfer-Encoding` + `Content-Length` together (`400`)
- `Transfer-Encoding: chunked` request body decoding (bounded by `maxBodyBytes`)
- RFC 9110 `Date` header, `Content-Length` omitted on `204`/`304`, kept without body on `HEAD`
- Graceful shutdown on `SIGINT`/`SIGTERM` with active connection draining (`shutdownTimeoutMs`, default 5 s)
- Hot-path zero double-allocation: `HttpRequest.bodyBytes` is populated only when `captureBodyBytes: true` or when the request body contains `\0` bytes

### Client
- `get(url: string): [string, Error?]`
- `post(url: string, body: string, contentType: string): [string, Error?]`
- `request(req: HttpClientRequest): [HttpClientResponse, Error?]`
  - On POSIX, `https://` requests use the hardened `curl` fallback (CRLF header rejection, binary temp-file upload for `bodyBytes`, `100 Continue` skipping, and 10 MiB response cap). Windows native TLS (`WinHTTP`/`libtls`) is left as future work so Nami remains zero-dependency.

## Example

```typescript
import { println } from "std/io"
import { serveOn, json, HttpRequest, HttpResponse } from "std/http"

function handle(req: HttpRequest): HttpResponse {
  if (req.path == "/health") {
    return json(200, "{\"ok\":true}")
  }
  return json(404, "{\"error\":\"not found\"}")
}

function main(): void {
  println("Listening on http://127.0.0.1:8080")
  const [_, err] = serveOn("127.0.0.1", 8080, (req: HttpRequest) => handle(req))
  if (err != null) {
    println(`server error: ${err.message}`)
  }
}
```

See also: [Guide: Build a JSON REST API](../cookbooks/rest-api.md).

---

[← `std/json`](json.md) | [Standard Library](overview.md) | [Next: `std/crypto` →](crypto.md)
