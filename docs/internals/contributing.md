[Docs Home](../README.md) / Internals / Contributing

# Contributing

Contributions are welcome! Because `nami-lang` has **zero external Rust dependencies**, setup and iteration are fast.

## Prerequisites

- Rust toolchain (edition `2024`, `rustc 1.100+`) with `clippy` and `rustfmt`
- `cc` (GCC or Clang with `-std=c11`)
- *(Optional)* Python 3 + `wrk` for running [`benchmarks/run.py`](../../benchmarks/run.py)

## Verification Checks (Same as CI)

Before opening a pull request, run:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### ARC Leak & ASan/UBSan Check

Every memory/codegen change must keep `ARC_LIVE=0` and pass AddressSanitizer + UndefinedBehaviorSanitizer:

```bash
for f in examples/*.nm; do
  tmp_c=$(mktemp /tmp/nami_ci_XXXXXX.c)
  tmp_bin=$(mktemp /tmp/nami_ci_XXXXXX)
  cargo run -q -p nami_cli -- emit-c "$f" > "$tmp_c"
  cc -O1 -g -std=c11 -DNAMI_ARC_DEBUG -fsanitize=address,undefined -fno-omit-frame-pointer "$tmp_c" -o "$tmp_bin" -lm -lpthread
  if [ "$(basename "$f")" != "http_server.nm" ]; then
    "$tmp_bin" > /dev/null
  fi
  rm -f "$tmp_c" "$tmp_bin"
done
```

### Benchmarks

```bash
python3 benchmarks/run.py --runs 7             # all 22 suites
python3 benchmarks/run.py --runs 7 matmul json # specific suites
```

## Where to Start

- **Lexer / ASI:** `crates/nami_lexer/src/`
- **Parser / AST:** `crates/nami_parser/src/`
- **Type checking / narrowing / generics:** `crates/nami_types/src/`
- **C11 emission / ARC / stdlib runtimes:** `crates/nami_codegen_c/src/`
- **CLI / formatter / LSP / package manager:** `crates/nami_cli/src/`

---

[← Architecture & Roadmap](architecture.md) | [Docs Home](../README.md) | [Next: Stability Policy →](stability-policy.md)
