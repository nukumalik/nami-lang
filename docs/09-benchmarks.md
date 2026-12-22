# Benchmarks (v0.1)

This document records reproducible head-to-head benchmarks comparing **Nami v0.1** against **C (GCC -O2)**, **Rust (`-O`)**, **Node.js v24**, and **Python 3.14**.

All benchmark source files are located in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component | Spec |
|---|---|
| OS | Linux `6.18.33.2-microsoft-standard-WSL2` (`x86_64`) |
| CPU | 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (4 vCPUs) |
| Nami compiler | `nami` v0.1 release build → ISO C11 → `cc -O2 -std=c11` |
| C compiler | `cc` / GCC 15.2.0 (`-O2 -std=c11`) |
| Rust compiler | `rustc 1.100.1` (`-O`) |
| Node.js | `v24.21.0` |
| Python | `3.14.4` |

**Methodology:**
- Wall-clock time measured from outside the process with Python `time.perf_counter()` (median of **5 runs** for Nami/C/Rust, **3 runs** for Node.js and Python `strings`, **1 run** for Python `fib` and `sum_loop`).
- Peak memory (RSS) measured with `/usr/bin/time -f "%M"`.
- Outputs verified to match identically across all 5 languages.

## Results Summary

### 1. Recursive Fibonacci — `fib(40)`

Measures function call overhead and integer arithmetic. Expected output: `102334155`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.1** | **140.74 ms** | 133.81 ms | 107.9 ms | 15.6 KB | 1,836 KB | 1.00× |
| C (GCC -O2) | 141.62 ms | 138.18 ms | 104.3 ms | 15.6 KB | 1,772 KB | 1.01× |
| Rust (`-O`) | 229.62 ms | 223.84 ms | 129.8 ms | 4,387.8 KB | 2,348 KB | 1.63× slower |
| Node.js v24 | 962.47 ms | 952.92 ms | — | — | 53,016 KB | 6.84× slower |
| Python 3.14 | 10,152.82 ms | 10,152.82 ms | — | — | 9,752 KB | 72.14× slower |

### 2. Tight Numeric Loop — 100,000,000 Iterations

Computes `sum += (i * 3 + 1) % 97` for `i ∈ [0, 100_000_000)`. Expected output: `4799999608`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 110.60 ms | 109.51 ms | 235.9 ms | 4,387.9 KB | 2,348 KB | 1.26× faster |
| C (GCC -O2) | 122.64 ms | 120.24 ms | 110.4 ms | 15.6 KB | 1,772 KB | 1.14× faster |
| **Nami v0.1** | **139.45 ms** | 128.64 ms | 115.0 ms | 15.6 KB | 1,836 KB | 1.00× |
| Node.js v24 | 276.51 ms | 272.02 ms | — | — | 53,440 KB | 1.98× slower |
| Python 3.14 | 9,515.91 ms | 9,515.91 ms | — | — | 9,812 KB | 68.24× slower |

### 3. Formatted String Stress Test (ARC) — 200,000 Iterations

In a 200,000-iteration loop, calls `makeGreeting("Nami", i)` which formats two strings, reassigns, copies, returns, and automatically frees old allocations. Expected output: `Hello, Nami #199999!`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.1 (single-alloc ARC)** | **35.12 ms** | 32.47 ms | 126.5 ms | 15.9 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 37.59 ms | 36.17 ms | 80.9 ms | 15.8 KB | 1,832 KB | 1.07× slower |
| Rust (`-O`) | 46.35 ms | 31.48 ms | 137.5 ms | 4,390.7 KB | 2,340 KB | 1.32× slower |
| Python 3.14 | 66.37 ms | 59.37 ms | — | — | 9,784 KB | 1.89× slower |
| Node.js v24 | 72.64 ms | 54.65 ms | — | — | 59,972 KB | 2.07× slower |

*(Before switching `nami_str_alloc` to a single `[int64_t rc][char bytes...]` allocation, Nami double-alloc ARC measured `40.60 ms` median / `38.20 ms` min.)*

## Key Takeaways

- **Near-C / faster-than-C native speed out of the box:** Because Nami lowers to clean ISO C11 with stack value types, `fib(40)` ties GCC `-O2` directly (~141 ms), `sum_loop` stays within ~14% of C, and the 200K **single-allocation ARC** string benchmark (`35.12 ms`) beats hand-written `malloc`/`free` C (`37.59 ms`) while maintaining **zero leaks** (`ARC_LIVE=0` under `-DNAMI_ARC_DEBUG`).
- **Tiny binaries & memory footprint:** Compiled Nami binaries are **15.6–15.9 KB** (dynamically linked to glibc) with **~1.8 MB** peak RSS — roughly **30× less memory** than Node.js v24 (53–60 MB RSS) and **5× less** than Python 3.14 (~9.8 MB RSS).
- **Fast compilation:** End-to-end `nami build` (lex + parse + type check + C emit + GCC `-O2`) finishes in **108–127 ms** on these programs.

## Notes & Caveats

- These are micro-benchmarks, not full-application benchmarks.
- Rust binaries include the statically linked Rust standard library (hence ~4.4 MB vs 15.6 KB for glibc-linked C/Nami); `rustc -C opt-level=3` or `strip` would reduce Rust time/size further.
- Nami's `nami_str_alloc` uses a single `malloc` layout (`[int64_t rc][char bytes...]`) so `nami_format`, `nami_str_concat`, and `join` allocate and free once per heap string.

## How to Reproduce

```bash
# Build release compiler
cargo build --release -p nami_cli

# Build benchmarks
./target/release/nami build benchmarks/fib.nm -o /tmp/fib_nami
cc -O2 -std=c11 benchmarks/fib.c -o /tmp/fib_c
rustc -O benchmarks/fib.rs -o /tmp/fib_rs

# Time execution and peak RSS
/usr/bin/time -f "time=%es mem=%MKB" /tmp/fib_nami
/usr/bin/time -f "time=%es mem=%MKB" /tmp/fib_c
/usr/bin/time -f "time=%es mem=%MKB" /tmp/fib_rs
/usr/bin/time -f "time=%es mem=%MKB" node benchmarks/fib.js
/usr/bin/time -f "time=%es mem=%MKB" python3 benchmarks/fib.py
```
