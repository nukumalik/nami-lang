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
| Rust (`-O`) | 100.68 ms | 97.31 ms | 103.4 ms | 4,387.9 KB | 2,364 KB | 1.14× faster |
| C (GCC -O2) | 112.32 ms | 110.97 ms | 66.1 ms | 15.6 KB | 1,772 KB | 1.02× faster |
| **Nami v0.2** | **114.45 ms** | 113.52 ms | 82.9 ms | 15.6 KB | 1,772 KB | 1.00× |
| Node.js | 256.47 ms | 254.52 ms | — | — | 53,440 KB | 2.24× slower |
| Python 3 | 10,329.01 ms | 10,329.01 ms | — | — | 9,716 KB | 90.25× slower |

### 3. Formatted String Stress Test (ARC) — 200K iterations

In a 200,000-iteration loop, calls `makeGreeting("Nami", i)` which formats two strings, reassigns, copies, returns, and automatically frees old allocations. Expected output: `Hello, Nami #199999!`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.2** | **16.33 ms** | 14.94 ms | 102.2 ms | 16.0 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 26.50 ms | 25.57 ms | 109.9 ms | 4,390.7 KB | 2,240 KB | 1.62× slower |
| C (GCC -O2) | 34.99 ms | 32.86 ms | 79.3 ms | 15.8 KB | 1,772 KB | 2.14× slower |
| Node.js | 42.64 ms | 41.19 ms | — | — | 59,848 KB | 2.61× slower |
| Python 3 | 59.26 ms | 57.16 ms | — | — | 9,776 KB | 3.63× slower |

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
| Rust (`-O`) | 81.15 ms | 71.24 ms | 273.0 ms | 4,414.4 KB | 18,632 KB | 1.29× faster |
| C (GCC -O2) | 102.18 ms | 97.64 ms | 128.5 ms | 16.0 KB | 25,860 KB | 1.03× faster |
| **Nami v0.2** | **104.75 ms** | 102.72 ms | 175.7 ms | 20.2 KB | 31,692 KB | 1.00× |
| Node.js | 146.39 ms | 143.35 ms | — | — | 88,976 KB | 1.40× slower |
| Python 3 | 161.13 ms | 149.64 ms | — | — | 34,652 KB | 1.54× slower |

### 6. Array + HOF (`filter`/`map`/`sum`) — 500K elements

Builds a 500,000-element `int[]`, filters even numbers, maps `x => x * 3 + 1`, and sums all elements. Expected output: `187499500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 3.31 ms | 2.83 ms | 140.0 ms | 4,389.0 KB | 6,316 KB | 1.24× faster |
| **Nami v0.2** | **4.11 ms** | 3.93 ms | 141.2 ms | 16.1 KB | 9,708 KB | 1.00× |
| C (GCC -O2) | 4.15 ms | 4.04 ms | 95.9 ms | 15.7 KB | 9,708 KB | 1.01× slower |
| Node.js | 52.52 ms | 50.20 ms | — | — | 79,800 KB | 12.78× slower |
| Python 3 | 120.90 ms | 112.38 ms | — | — | 41,308 KB | 29.42× slower |

### 7. JSON Parse + Lookup + Stringify — 50K iterations

Parses a nested JSON object 50,000 times, reads 4 fields (`version`, `nested.a`, `nested.c`, `tags.length`), and serializes back to compact JSON. Expected output: `2250000 103`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 43.54 ms | 38.40 ms | 153.4 ms | 16.3 KB | 1,900 KB | 1.23× faster |
| Rust (`serde_json`) | 45.64 ms | 44.29 ms | 31.0 ms | 524.6 KB | 2,428 KB | 1.17× faster |
| **Nami v0.2** | **53.41 ms** | 52.39 ms | 424.1 ms | 28.9 KB | 1,900 KB | 1.00× |
| Node.js | 92.98 ms | 89.88 ms | — | — | 55,320 KB | 1.74× slower |
| Python 3 | 289.56 ms | 288.26 ms | — | — | 11,460 KB | 5.42× slower |

## Key Takeaways

- **Beats Node.js & Python in 7 of 7 benchmarks:** Nami v0.2 now outperforms **both Node.js v24 and Python 3.14 across every single benchmark** (up to **32.9×** faster on `ref_weak`, **12.8×** on `array_hof`, **2.6×** on `strings`, **2.2×** on `sum_loop`, **1.74×** on `json`, and **1.40×** on `map`).
- **Faster than Rust & C on template strings:** Zero-`vsnprintf` single-allocation template interpolation drops `strings` (200K) to **16.33 ms** (**1.62× faster than Rust `format!`**, **2.14× faster than C `snprintf`**) with `ARC_LIVE=0`.
- **Ties C on `array_hof` and `sum_loop`:** Constant-divisor `/` & `%`, `realloc`, and HOF pre-allocation bring `array_hof` down to **4.11 ms** (matching C `4.15 ms`) and `sum_loop` to **114.45 ms** (matching C `112.32 ms`).
- **Tiny binaries & memory footprint:** Compiled Nami binaries range from **15.6 KB to 28.9 KB** with dramatically lower peak RSS than Node.js and Python.

## How to Reproduce

```bash
python3 benchmarks/run.py
```

*(First run of `benchmarks/json_rs` downloads `serde_json` from crates.io; subsequent runs use the local Cargo cache.)*
