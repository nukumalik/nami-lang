# Standard Library (CLI & File I/O)

Nami provides a small built-in standard library implemented directly in pure ISO C11 so you can build standalone native CLI tools with zero external dependencies.

## Available Builtins

| Function | Signature | Behavior |
|---|---|---|
| `println` | `println(value): void` | Prints `int`, `float`, `bool`, or `string` followed by a newline |
| `readFile` | `readFile(path: string): [string, Error?]` | Reads an entire file into an ARC-managed `string` |
| `writeFile` | `writeFile(path: string, content: string): [bool, Error?]` | Writes a `string` to a file (binary-safe) |
| `args` | `args(): string[]` | Returns command-line arguments (`argv`) as a `string[]` |
| `exit` | `exit(code: int): void` | Terminates the process with `code` (recognized as diverging by the type checker) |
| `env` | `env(name: string): string?` | Reads an environment variable (`null` if unset) |
| `cwd` | `cwd(): [string, Error?]` | Returns the current working directory |
| `fileExists` | `fileExists(path: string): bool` | Returns `true` if `path` can be opened for reading |
| `removeFile` | `removeFile(path: string): [bool, Error?]` | Deletes a file at `path` |
| `parseJSON` | `parseJSON(src: string): [JsonValue, Error?]` | Parses a JSON string into an ARC-managed recursive `JsonValue` |
| `toJSON` | `toJSON(val: JsonValue): string` | Serializes a `JsonValue` into compact escaped JSON |
| `httpGet` | `httpGet(url: string): [string, Error?]` | Performs an HTTP/HTTPS GET request |
| `httpPost` | `httpPost(url: string, body: string, contentType: string): [string, Error?]` | Performs an HTTP/HTTPS POST request |
| `sleepAsync` | `sleepAsync(ms: int): Promise<void>` | Sleeps asynchronously on the background worker pool |
| `readFileAsync` | `readFileAsync(path: string): Promise<[string, Error?]>` | Reads a file asynchronously on the background worker pool |

## `JsonValue` Methods & Properties

| Member | Signature | Behavior |
|---|---|---|
| `length` | `int` | Element count for arrays/objects, `0` otherwise |
| `isNull` | `isNull(): bool` | Returns `true` if the value is JSON `null` |
| `asBool` | `asBool(): bool?` | Returns the boolean value, or `null` if not a boolean |
| `asInt` | `asInt(): int?` | Returns the 64-bit integer value, or `null` if not an integer |
| `asFloat` | `asFloat(): float?` | Returns the floating-point value (widens integers), or `null` |
| `asString` | `asString(): string?` | Returns the string value, or `null` if not a string |
| `get` | `get(key: string): JsonValue?` | Looks up an object field by key |
| `at` | `at(index: int): JsonValue?` | Bounds-checked array element lookup |

## Diverging `exit()` & Narrowing

The type checker recognizes `exit(...)` as a never-returning statement (just like `return`, `break`, and `continue`), so error guards using `exit(1)` automatically unlock the value binding afterwards:

```typescript
function main(): void {
  const argv = args()
  println(`argc=${argv.length}`)

  const path = "/tmp/nami_cli_io_demo.txt"
  const [ok, werr] = writeFile(path, "Hello from Nami stdlib!\n")
  if (werr != null) {
    println(`write failed: ${werr.message}`)
    exit(1)
  }
  println(`wrote ok=${ok}`)

  const [content, rerr] = readFile(path)
  if (rerr != null) {
    println(`read failed: ${rerr.message}`)
    exit(1)
  }
  println(`content: ${content}`)
}
```
