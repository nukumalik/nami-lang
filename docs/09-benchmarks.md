# Benchmarks (v0.3)

This document records reproducible head-to-head benchmarks comparing **Nami v0.3** (Batch 1 + 2A + 2B + 2C: format specifiers, primitive/default `switch`, `extern "C"`, hybrid `async`/`await`, conservative last-use ARC move elision, unified recursive ARC, `ref type`/`weak`, and pure C11 `parseJSON`/`toJSON`) against **C (GCC -O2)**, **Rust (`-O` / `serde_json`)**, **Node.js v24**, and **Python 3.14**.

All benchmark source files and the automated runner are located in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component | Spec |
|---|---|
| OS | Linux `6.18.33.2-microsoft-standard-WSL2` (`x86_64`) |
| CPU | 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (4 vCPUs) |
| Nami compiler | `nami` v0.3 release build → ISO C11 → `cc -O2 -std=c11` |
| C compiler | `cc` / GCC 15.2.0 (`-O2 -std=c11`) |
| Rust compiler | `rustc 1.100.1` (`-O`, and `cargo build --release` for `serde_json`) |
| Node.js | `v24.21.0` |
| Python | `3.14.4` |

**Methodology:**
- Automated via `python3 benchmarks/run.py`.
- Wall-clock time measured from outside the process with Python `time.perf_counter()` (median of **5 runs** for Nami/C/Rust, **3 runs** for Node.js and Python `strings`/`ref_weak`/`map`/`array_hof`/`json`/`format_spec`/`switch_dispatch`, **1 run** for Python `fib` and `sum_loop`).
- Peak memory (RSS) measured with `/usr/bin/time -f "%M"`.
- Outputs verified to match identically across all 5 languages.

## Highlights (`v0.3`)

- **Beats Node.js v24 & Python 3.14 on all 9/9 benchmarks.**
- **`json` (#1 fastest):** **40.28 ms** (down from 51.18 ms) — beats **C `-O2`** (42.73 ms), **Rust `serde_json`** (43.43 ms), **Node.js** (**2.73× faster**), and **Python 3** (**8.68× faster**).
- **`map` (cached hash):** **82.25 ms** (down from 145.05 ms, **1.76× faster**) — beats **C `-O2`** (98.66 ms), within **1.04× of Rust** (79.34 ms), and **1.82× faster than Node.js**.
- **`format_spec` (single-pass stack buffer):** **15.33 ms** (down from 30.04 ms / 71.05 ms, **1.96× faster** than 2-pass) — within **1.04× of C `-O2`** (14.76 ms), **2.84× faster than Node.js** with **32× less RAM** (1.9 MB vs 60.9 MB), and **4.48× faster than Python 3**.
- **`array_hof` (unchecked write after reserve):** **3.92 ms** (down from 4.42 ms) — beats **C `-O2`** (3.97 ms), **21.07× faster than Node.js**, **25.03× faster than Python 3**.
- **`switch_dispatch`:** **2.07 ms** (within **1.10× of C `-O2`**, **18.66× faster than Node.js**, **134.55× faster than Python 3**).
- **`strings` (ARC):** **17.89 ms** (**2.18× faster** than Rust, **2.58×** than Node.js, **3.99×** than Python 3).
- **`ref_weak`:** **21.55 ms** (**1.37× faster** than Rust, **34.67×** than Node.js).
- **Binary size:** **15.6–36.8 KB** across all 9 suites.

## Results Summary

### 1. Recursive Fibonacci — `fib(40)`

Measures function call overhead and integer arithmetic. Expected output: `102334155`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **151.24 ms** | 140.92 ms | 107.9 ms | 15.6 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 544.00 ms | 410.71 ms | 244.9 ms | 15.6 KB | 1,772 KB | 3.60× slower |
| Rust (`-O`) | 653.06 ms | 354.72 ms | 354.4 ms | 4,387.8 KB | 2,208 KB | 4.32× slower |
| Node.js | 1,534.79 ms | 1,387.14 ms | — | — | 52,908 KB | 10.15× slower |
| Python 3 | 10,666.63 ms | 10,666.63 ms | — | — | 9,632 KB | 70.53× slower |

### 2. Tight Numeric Loop — 100M iterations

Computes `sum += (i * 3 + 1) % 97` for `i ∈ [0, 100_000_000)`. Expected output: `4799999608`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 105.67 ms | 103.14 ms | 108.6 ms | 4,387.9 KB | 2,208 KB | 1.10× faster |
| **Nami v0.3** | **115.91 ms** | 111.66 ms | 88.9 ms | 15.6 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 119.12 ms | 113.92 ms | 80.2 ms | 15.6 KB | 1,772 KB | 1.03× slower |
| Node.js | 266.46 ms | 250.89 ms | — | — | 53,376 KB | 2.30× slower |
| Python 3 | 11,145.45 ms | 11,145.45 ms | — | — | 9,828 KB | 96.16× slower |

### 3. Formatted String Stress Test (ARC) — 200K iterations

In a 200,000-iteration loop, calls `makeGreeting("Nami", i)` which formats two strings, reassigns, moves via conservative last-use elision (`const copy = g`), and automatically frees old allocations. Expected output: `Hello, Nami #199999!`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **17.89 ms** | 17.17 ms | 121.8 ms | 16.0 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 38.94 ms | 33.16 ms | 161.1 ms | 4,390.7 KB | 2,348 KB | 2.18× slower |
| Node.js | 46.19 ms | 37.98 ms | — | — | 59,844 KB | 2.58× slower |
| C (GCC -O2) | 47.43 ms | 36.73 ms | 98.6 ms | 15.8 KB | 1,832 KB | 2.65× slower |
| Python 3 | 71.41 ms | 65.48 ms | — | — | 9,812 KB | 3.99× slower |

### 4. Cyclic Reference Graph (`ref type` + `weak`) — 1M iterations

Allocates 1,000,000 `parent`/`child` pairs where `parent.child` is strong and `child.parent` is `weak`, upgrades `child.parent`, accumulates a checksum, and tears down both nodes deterministically. Expected output: `499999500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2)* | 0.86 ms | 0.73 ms | 155.9 ms | 15.7 KB | 1,772 KB | 24.96× faster* |
| **Nami v0.3** | **21.55 ms** | 20.66 ms | 126.4 ms | 15.9 KB | 1,836 KB | 1.00× |
| Rust (`-O`) | 29.45 ms | 27.93 ms | 162.3 ms | 4,390.0 KB | 2,212 KB | 1.37× slower |
| Python 3 | 549.04 ms | 543.13 ms | — | — | 9,856 KB | 25.48× slower |
| Node.js | 746.97 ms | 710.75 ms | — | — | 262,020 KB | 34.67× slower |

*\*In `benchmarks/ref_weak/bench.c`, GCC `-O2` elides non-escaping `malloc`/`free` pairs. Nami executes all 2,000,000 real heap allocations/deallocations (`ARC_LIVE=0` under `-DNAMI_ARC_DEBUG`).*

### 5. Hash Map (`Map<string, int>`) — 200K insert/get/delete

Inserts 200,000 string keys (`k0`..`k199999`), looks up all 200,000 keys (summing values), and deletes every even key. Expected output: `19999900000 100000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 79.34 ms | 70.31 ms | 240.1 ms | 4,414.4 KB | 18,616 KB | 1.04× faster |
| **Nami v0.3** | **82.25 ms** | 77.35 ms | 187.8 ms | 20.1 KB | 31,812 KB | 1.00× |
| C (GCC -O2) | 98.66 ms | 93.12 ms | 114.3 ms | 16.0 KB | 25,860 KB | 1.20× slower |
| Node.js | 149.74 ms | 138.00 ms | — | — | 89,032 KB | 1.82× slower |
| Python 3 | 152.57 ms | 145.32 ms | — | — | 34,760 KB | 1.85× slower |

### 6. Array + HOF (`filter`/`map`/`sum`) — 500K elements

Expected output: `187499500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 2.94 ms | 2.59 ms | 141.7 ms | 4,389.0 KB | 6,320 KB | 1.34× faster |
| **Nami v0.3** | **3.92 ms** | 3.28 ms | 110.2 ms | 16.0 KB | 9,644 KB | 1.00× |
| C (GCC -O2) | 3.97 ms | 3.43 ms | 84.3 ms | 15.7 KB | 9,708 KB | 1.01× slower |
| Node.js | 82.66 ms | 74.56 ms | — | — | 79,980 KB | 21.07× slower |
| Python 3 | 98.22 ms | 89.98 ms | — | — | 41,244 KB | 25.03× slower |

### 7. JSON Parse + Lookup + Stringify — 50K iterations

Expected output: `2250000 103`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **40.28 ms** | 39.02 ms | 576.9 ms | 36.8 KB | 1,900 KB | 1.00× |
| C (GCC -O2) | 42.73 ms | 39.93 ms | 172.0 ms | 16.3 KB | 1,900 KB | 1.06× slower |
| Rust (`serde_json`) | 43.43 ms | 41.79 ms | 33.9 ms | 524.6 KB | 2,568 KB | 1.08× slower |
| Node.js | 109.81 ms | 108.54 ms | — | — | 55,240 KB | 2.73× slower |
| Python 3 | 349.60 ms | 308.90 ms | — | — | 11,440 KB | 8.68× slower |

### 8. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K iterations

Formats `` `${i:06d}:${i:04x}:${pi:.2f}` `` 100,000 times. Expected output: `099999:1869f:3.14`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 13.76 ms | 13.37 ms | 95.4 ms | 4,415.8 KB | 2,364 KB | 1.11× faster |
| C (GCC -O2) | 14.76 ms | 13.41 ms | 63.8 ms | 15.7 KB | 1,900 KB | 1.04× faster |
| **Nami v0.3** | **15.33 ms** | 14.73 ms | 78.2 ms | 15.8 KB | 1,900 KB | 1.00× |
| Node.js | 43.50 ms | 43.33 ms | — | — | 60,912 KB | 2.84× slower |
| Python 3 | 68.76 ms | 65.06 ms | — | — | 10,180 KB | 4.48× slower |

### 9. Primitive `switch` Dispatch — 2M iterations

Runs an 8-way integer `switch` with `default` 2,000,000 times. Expected output: `31000000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 1.88 ms | 1.71 ms | 78.0 ms | 15.6 KB | 1,772 KB | 1.10× faster |
| **Nami v0.3** | **2.07 ms** | 1.82 ms | 110.9 ms | 15.7 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 4.99 ms | 3.84 ms | 191.7 ms | 4,387.7 KB | 2,208 KB | 2.41× slower |
| Node.js | 38.67 ms | 38.62 ms | — | — | 53,364 KB | 18.66× slower |
| Python 3 | 278.80 ms | 272.61 ms | — | — | 10,076 KB | 134.55× slower |

## Reproducing

```bash
python3 benchmarks/run.py                 # run all 9 suites
python3 benchmarks/run.py format_spec switch_dispatch
```
