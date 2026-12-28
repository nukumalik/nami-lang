[Docs Home](../README.md) / [Standard Library](overview.md) / `std/regex`

# `std/regex`

Regular expression matching, extraction, replacement, and splitting powered by a pure **C11 Pike VM** with a 16-slot compiled pattern LRU cache (identical behavior on Linux, macOS, and Windows; no POSIX `<regex.h>` dependency).

## Matching Semantics & Supported Syntax

- **Leftmost-first matching** (like Go RE2 / Perl / JavaScript): alternation evaluates branches left-to-right (`a|ab` on `"ab"` matches `"a"`), not POSIX leftmost-longest.
- **Full UTF-8 codepoint matching:** `.` and `[^...]` match full UTF-8 codepoints (including multi-byte characters and emoji). Invalid UTF-8 bytes are treated as `U+FFFD` without out-of-bounds reads.
- **Single-line anchors:** `^` and `$` match the start and end of the entire string; `.` matches any codepoint including `\n`.
- **Supported syntax:** POSIX ERE constructs, POSIX bracket classes (`[:digit:]`, `[:alpha:]`, `[:space:]`, etc. ASCII-only), ASCII-only shorthands (`\d`, `\D`, `\w`, `\W`, `\s`, `\S`), non-capturing groups `(?:...)`, and lazy quantifiers (`*?`, `+?`, `??`, `{n,m}?`, `{n,}?`, `{n}?`).
- **Explicitly rejected:** Backreferences (`\1`–`\9`), lookaround assertions (`(?=...)`, `(?!...)`, `(?<=...)`, `(?<!...)`), named groups (`(?<name>...)`), and inline flags (`(?i)`).
- **Anti-DoS limits:** Pattern length max `4096` bytes, VM instructions max `16,384`, nesting depth max `64`, capturing groups max `32`.

## Exported Symbols

- `match(pattern: string, text: string): [bool, Error?]` — returns `true` if `pattern` matches anywhere in `text`.
- `find(pattern: string, text: string): [string?, Error?]` — returns the first match or `null`.
- `findAll(pattern: string, text: string): [string[], Error?]` — returns all non-overlapping matches.
- `replace(pattern: string, text: string, replacement: string): [string, Error?]` — replaces the first match.
- `replaceAll(pattern: string, text: string, replacement: string): [string, Error?]` — replaces all matches.
- `split(pattern: string, text: string): [string[], Error?]` — splits `text` by matches of `pattern`.

## Example

```typescript
import { println } from "std/io"
import { findAll, replaceAll } from "std/regex"

function main(): void {
  const [nums, err] = findAll("[0-9]+", "order 42 has 7 items")
  if (err == null) {
    for (const n of nums) {
      println(n)
    }
  }
  const [redacted, rErr] = replaceAll("[0-9]+", "id=991", "XXX")
  if (rErr == null) {
    println(redacted)
  }
}
```

---

[← `std/crypto`](crypto.md) | [Standard Library](overview.md) | [Next: `std/cli` →](cli.md)
