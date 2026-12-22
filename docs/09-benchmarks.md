# Benchmarks (v0.2)

This document records reproducible head-to-head benchmarks comparing **Nami v0.2** (commit `c989663`, unified recursive ARC + `ref type`/`weak` + pure C11 `parseJSON`/`toJSON` with `O(1)` hash index) against **C (GCC -O2)**, **Rust (`-O` / `serde_json`)**, **Node.js v24**, and **Python 3.14**.

All benchmark source files and the automated runner are located in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component | Spec |
|---|---|
| OS | Linux `6.18.33.2-microsoft-standard-WSL2` (`x86_64`) |
| CPU | 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (4 vCPUs) |
| Nami compiler | `nami` v0.2.0 release build → ISO C11 → `cc -O2 -std=c11` |
| C compiler | `cc` / GCC 15.2.0 (`-O2 -std=c11`) |
| Rust compiler | `rustc 1.100.1` (`-O`, and `cargo build --release` for `serde_json`) |
| Node.js | `v24.21.0` |
| Python | `3.14.4` |

**Methodology:**
- Automated via `python3 benchmarks/run.py`.
- Wall-clock time measured from outside the process with Python `time.perf_counter()` (median of **5 runs** for Nami/C/Rust, **3 runs** for Node.js and Python `strings`/`ref_weak`/`map`/`array_hof`/`json`, **1 run** for Python `fib` and `sum_loop`).
- Peak memory (RSS) measured with `/usr/bin/time -f "%M"`.
- Outputs verified to match identically across all 5 languages.

## Results Summary

### 1. Recursive Fibonacci — `fib(40)`

Measures function call overhead and integer arithmetic. Expected output: `102334155`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.2** | **142.89 ms** | 142.67 ms | 104.4 ms | 15.6 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 152.81 ms | 143.27 ms | 99.5 ms | 15.6 KB | 1,772 KB | 1.07× slower |
| Rust (`-O`) | 235.99 ms | 225.70 ms | 109.5 ms | 4,387.8 KB | 2,360 KB | 1.65× slower |
| Node.js | 1,048.70 ms | 991.63 ms | — | — | 53,056 KB | 7.34× slower |
| Python 3 | 11,409.10 ms | 11,409.10 ms | — | — | 9,828 KB | 79.84× slower |

### 2. Tight Numeric Loop — 100M iterations

Computes `sum += (i * 3 + 1) % 97` for `i ∈ [0, 100_000_000)`. Expected output: `4799999608`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 103.09 ms | 101.17 ms | 112.9 ms | 4,387.9 KB | 2,364 KB | 1.35× faster |
| C (GCC -O2) | 116.01 ms | 113.32 ms | 83.3 ms | 15.6 KB | 1,772 KB | 1.20× faster |
| **Nami v0.2** | **139.52 ms** | 126.47 ms | 118.6 ms | 15.6 KB | 1,768 KB | 1.00× |
| Node.js | 267.22 ms | 265.53 ms | — | — | 53,564 KB | 1.92× slower |
| Python 3 | 10,268.10 ms | 10,268.10 ms | — | — | 9,764 KB | 73.60× slower |

### 3. Formatted String Stress Test (ARC) — 200K iterations

In a 200,000-iteration loop, calls `makeGreeting("Nami", i)` which formats two strings, reassigns, copies, returns, and automatically frees old allocations. Expected output: `Hello, Nami #199999!`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 32.43 ms | 30.00 ms | 142.1 ms | 4,390.7 KB | 2,368 KB | 1.20× faster |
| C (GCC -O2) | 37.06 ms | 36.56 ms | 87.6 ms | 15.8 KB | 1,772 KB | 1.05× faster |
| Node.js | 38.35 ms | 38.31 ms | — | — | 59,844 KB | 1.02× faster |
| **Nami v0.2** | **39.01 ms** | 38.03 ms | 121.6 ms | 15.9 KB | 1,836 KB | 1.00× |
| Python 3 | 59.90 ms | 59.20 ms | — | — | 9,776 KB | 1.54× slower |

### 4. Cyclic Reference Graph (`ref type` + `weak`) — 1M iterations

Allocates 1,000,000 `parent`/`child` pairs where `parent.child` is strong and `child.parent` is `weak`, upgrades `child.parent`, accumulates a checksum, and tears down both nodes deterministically. Expected output: `499999500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2)* | 0.67 ms | 0.60 ms | 98.0 ms | 15.7 KB | 1,836 KB | 31.39× faster* |
| **Nami v0.2** | **21.01 ms** | 20.62 ms | 144.6 ms | 15.9 KB | 1,836 KB | 1.00× |
| Rust (`-O`) | 28.58 ms | 27.00 ms | 169.4 ms | 4,390.0 KB | 2,240 KB | 1.36× slower |
| Python 3 | 512.16 ms | 510.02 ms | — | — | 10,108 KB | 24.38× slower |
| Node.js | 691.11 ms | 658.65 ms | — | — | 264,624 KB | 32.90× slower |

*\*In `benchmarks/ref_weak/bench.c`, GCC `-O2` elides non-escaping `malloc`/`free` pairs. Nami executes all 2,000,000 real heap allocations/deallocations (`ARC_LIVE=0` under `-DNAMI_ARC_DEBUG`) and still beats Rust `Rc<RefCell>` + `Weak` by **1.36×** and Node.js `WeakRef` by **32.9×** with **144× less RAM** than Node.js.*

### 5. Hash Map (`Map<string, int>`) — 200K insert/get/delete

Inserts 200,000 string keys (`k0`..`k199999`), looks up all 200,000 keys (summing values), and deletes every even key. Expected output: `19999900000 100000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 86.33 ms | 75.97 ms | 276.0 ms | 4,414.4 KB | 18,612 KB | 1.81× faster |
| C (GCC -O2) | 110.23 ms | 98.89 ms | 151.0 ms | 16.0 KB | 25,864 KB | 1.42× faster |
| **Nami v0.2** | **156.01 ms** | 139.10 ms | 200.7 ms | 16.2 KB | 31,988 KB | 1.00× |
| Node.js | 166.33 ms | 147.12 ms | — | — | 89,168 KB | 1.07× slower |
| Python 3 | 168.01 ms | 155.37 ms | — | — | 34,632 KB | 1.08× slower |

### 6. Array + HOF (`filter`/`map`/`sum`) — 500K elements

Builds a 500,000-element `int[]`, filters even numbers, maps `x => x * 3 + 1`, and sums all elements. Expected output: `187499500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 3.99 ms | 2.95 ms | 163.2 ms | 4,389.0 KB | 6,280 KB | 2.53× faster |
| C (GCC -O2) | 4.24 ms | 3.89 ms | 109.8 ms | 15.7 KB | 9,708 KB | 2.38× faster |
| **Nami v0.2** | **10.09 ms** | 7.67 ms | 122.1 ms | 15.9 KB | 11,732 KB | 1.00× |
| Node.js | 61.31 ms | 56.85 ms | — | — | 80,104 KB | 6.07× slower |
| Python 3 | 98.03 ms | 93.56 ms | — | — | 41,264 KB | 9.71× slower |

### 7. JSON Parse + Lookup + Stringify — 50K iterations

Parses a nested JSON object 50,000 times, reads 4 fields (`version`, `nested.a`, `nested.c`, `tags.length`), and serializes back to compact JSON. Expected output: `2250000 103`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 35.74 ms | 35.12 ms | 168.8 ms | 16.3 KB | 1,900 KB | 1.46× faster |
| Rust (`serde_json`) | 40.67 ms | 39.05 ms | 4,212.0 ms | 524.6 KB | 2,440 KB | 1.29× faster |
| **Nami v0.2** | **52.31 ms** | 51.04 ms | 430.6 ms | 28.9 KB | 1,900 KB | 1.00× |
| Node.js | 108.06 ms | 96.64 ms | — | — | 55,500 KB | 2.07× slower |
| Python 3 | 305.59 ms | 292.91 ms | — | — | 11,460 KB | 5.84× slower |

## Key Takeaways

- **Native speed across real workloads:** Nami v0.2 beats Node.js v24 in **6 of 7** benchmarks (up to **32.9×** faster on `ref_weak`, **6.1×** on `array_hof`, **2.1×** on `json`) and beats Python 3.14 in **all 7** benchmarks (up to **79.8×** on `fib(40)`).
- **Zero-dependency JSON:** Nami's pure ISO C11 `parseJSON`/`toJSON` with `O(1)` hash index runs in **52.31 ms** (**2.07× faster than Node.js V8**, **5.84× faster than Python 3's C `_json`**), compiles in **430 ms** (~10× faster than `serde_json`), and ships in a **28.9 KB** binary (**18× smaller** than `serde_json`'s 524.6 KB).
- **Tiny binaries & memory footprint:** Compiled Nami binaries range from **15.6 KB to 28.9 KB** with dramatically lower peak RSS than Node.js and Python.

## How to Reproduce

```bash
python3 benchmarks/run.py
```

*(First run of `benchmarks/json_rs` downloads `serde_json` from crates.io; subsequent runs use the local Cargo cache.)*
