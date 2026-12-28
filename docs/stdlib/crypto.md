[Docs Home](../README.md) / [Standard Library](overview.md) / `std/crypto`

# `std/crypto`

Pure ISO C11 hashing, encoding, OS CSPRNG, and constant-time comparison utilities (zero OpenSSL dependency).

## Exported Symbols

- `sha256(s: string): string` — computes lowercase hex SHA-256 digest.
- `sha256Bytes(data: u8[]): string` — binary-safe SHA-256 digest (handles embedded `\0` bytes).
- `hmacSha256(key: string, msg: string): string` — computes lowercase hex HMAC-SHA256 digest.
- `hmacSha256Bytes(key: u8[], data: u8[]): string` — binary-safe HMAC-SHA256 digest.
- `toHex(s: string): string` — encodes bytes to lowercase hex.
- `fromHex(s: string): [string, Error?]` — decodes a hex string, returning an error on invalid input.
- `toBase64(s: string): string` — encodes bytes to standard Base64.
- `fromBase64(s: string): [string, Error?]` — decodes standard Base64, returning an error on invalid input.
- `toBase64Url(s: string): string` — encodes bytes to URL-safe Base64 without padding (RFC 4648 §5).
- `fromBase64Url(s: string): [string, Error?]` — decodes URL-safe Base64 (accepting optional padding).
- `randomBytes(len: int): [u8[], Error?]` — cryptographically secure OS entropy (`getentropy`/`/dev/urandom`, `arc4random_buf`, or Windows `BCryptGenRandom`); fail-closed, max 65,536 bytes.
- `randomHex(byteLen: int): [string, Error?]` — lowercase hex string from `randomBytes(byteLen)`.
- `timingSafeEqual(a: string, b: string): bool` — timing-safe string equality check.
- `timingSafeEqualBytes(a: u8[], b: u8[]): bool` — timing-safe byte slice equality check.

## Example

```typescript
import { println } from "std/io"
import { randomHex, timingSafeEqual, toBase64Url, fromBase64Url } from "std/crypto"

function main(): void {
  const [csrf, err] = randomHex(32)
  if (err == null) {
    println(`csrf valid: ${timingSafeEqual(csrf, csrf)}`)
  }
  const tok = toBase64Url("session:alice")
  const [dec, derr] = fromBase64Url(tok)
  if (derr == null) {
    println(`decoded: ${dec}`)
  }
}
```

---

[← `std/http`](http.md) | [Standard Library](overview.md) | [Next: `std/regex` →](regex.md)
