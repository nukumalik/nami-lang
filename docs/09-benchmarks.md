# Benchmarks (v0.1)

This document records reproducible head-to-head benchmarks comparing **Nami v0.1** (commit `eaa401a`, single-allocation ARC) against **C (GCC -O2)**, **Rust (`-O`)**, **Node.js v24**, and **Python 3.14**.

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
| **Nami v0.1** | **143.02 ms** | 138.12 ms | 113.1 ms | 15.6 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 143.28 ms | 135.12 ms | 99.2 ms | 15.6 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 231.58 ms | 226.65 ms | 109.2 ms | 4,387.8 KB | 2,236 KB | 1.62× slower |
| Node.js v24 | 1,024.68 ms | 993.69 ms | — | — | 52,976 KB | 7.16× slower |
| Python 3.14 | 9,336.54 ms | 9,336.54 ms | — | — | 9,564 KB | 65.28× slower |

### 2. Tight Numeric Loop — 100,000,000 Iterations

Computes `sum += (i * 3 + 1) % 97` for `i ∈ [0, 100_000_000)`. Expected output: `4799999608`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 108.00 ms | 105.35 ms | 115.7 ms | 4,387.9 KB | 2,364 KB | 1.11× faster |
| **Nami v0.1** | **119.43 ms** | 113.39 ms | 84.6 ms | 15.6 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 121.23 ms | 115.96 ms | 79.9 ms | 15.6 KB | 1,768 KB | 1.02× slower |
| Node.js v24 | 267.47 ms | 254.86 ms | — | — | 53,492 KB | 2.24× slower |
| Python 3.14 | 9,542.42 ms | 9,542.42 ms | — | — | 9,828 KB | 79.90× slower |

### 3. Formatted String Stress Test (ARC) — 200,000 Iterations

In a 200,000-iteration loop, calls `makeGreeting("Nami", i)` which formats two strings, reassigns, copies, returns, and automatically frees old allocations. Expected output: `Hello, Nami #199999!`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 28.18 ms | 27.28 ms | 122.8 ms | 4,390.7 KB | 2,368 KB | 1.27× faster |
| **Nami v0.1 (single-alloc ARC)** | **35.67 ms** | 34.58 ms | 105.9 ms | 15.9 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 37.41 ms | 36.35 ms | 80.8 ms | 15.8 KB | 1,772 KB | 1.05× slower |
| Node.js v24 | 40.51 ms | 37.43 ms | — | — | 59,780 KB | 1.14× slower |
| Python 3.14 | 65.86 ms | 59.85 ms | — | — | 9,828 KB | 1.85× slower |

*(Before switching `nami_str_alloc` to a single `[int64_t rc][char bytes...]` allocation, Nami double-alloc ARC measured `40.60 ms` median / `38.20 ms` min.)*

### 4. Cyclic Reference Graph (`ref type` + `weak`) — 1,000,000 Iterations

In a 1,000,000-iteration loop, allocates a `parent`/`child` pair where `parent.child` holds a strong reference and `child.parent` holds a `weak` reference, upgrades `child.parent` to read `id`, accumulates a checksum, and tears down both nodes deterministically. Expected output: `499999500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2)* | 0.57 ms | 0.49 ms | 88.4 ms | 15.7 KB | 1,772 KB | 31.4× faster* |
| **Nami (`ref type` + `weak`)** | **17.90 ms** | 17.23 ms | 114.5 ms | 15.9 KB | 1,772 KB | 1.00× |
| Rust (`Rc<RefCell>` + `Weak`) | 29.72 ms | 27.68 ms | 141.8 ms | 4,390.0 KB | 2,364 KB | 1.66× slower |
| Python 3.14 (`weakref.ref`) | 508.94 ms | 491.98 ms | — | — | 10,032 KB | 28.43× slower |
| Node.js v24 (`WeakRef`) | 1,260.77 ms | 1,031.34 ms | — | — | 259,440 KB | 70.43× slower |

*\*Note: In `benchmarks/ref_weak.c`, GCC `-O2` proves the hand-written `malloc`/`free` nodes do not escape and elides the heap allocations entirely (folding the loop). Nami executes all 2,000,000 real heap allocations/deallocations (verified `ARC_LIVE=0` under `-DNAMI_ARC_DEBUG`) and still beats Rust `Rc<RefCell<Node>>` + `Weak` by **1.66×** and Node.js `WeakRef` by **70×** while using **146× less RAM** than Node.js (1.77 MB vs 259 MB RSS).*

## Key Takeaways

- **True C-class native speed:** Because Nami lowers to clean ISO C11 with stack value types, `fib(40)` (`143.02 ms`) and `sum_loop` (`119.43 ms`) tie GCC `-O2` directly, and the 200K **single-allocation ARC** string benchmark (`35.67 ms`) slightly beats hand-written `malloc`/`free` C (`37.41 ms`) while maintaining **zero leaks** (`ARC_LIVE=0` under `-DNAMI_ARC_DEBUG`).
- **Tiny binaries & memory footprint:** Compiled Nami binaries are **15.6–15.9 KB** (dynamically linked to glibc) with **1.77 MB** peak RSS — roughly **30–34× less memory** than Node.js v24 (53–60 MB RSS) and **5.5× less** than Python 3.14 (~9.8 MB RSS).
- **Fast compilation:** End-to-end `nami build` (lex + parse + type check + C emit + GCC `-O2`) finishes in **85–113 ms** on these programs.

## Notes & Caveats

- These are micro-benchmarks, not full-application benchmarks.
- Rust binaries include the statically linked Rust standard library (hence ~4.4 MB vs 15.6 KB for glibc-linked C/Nami); `rustc -C opt-level=3` or `strip` would reduce Rust size further.
- Nami's `nami_str_alloc` uses a single `malloc` layout (`[int64_t rc][char bytes...]`) so `nami_format`, `nami_str_concat`, and `join` allocate and free once per heap string.
- Rust's `format!` avoids `vsnprintf` format-string parsing overhead, which accounts for its edge on `strings` (`28.18 ms` vs `35.67 ms`).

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
