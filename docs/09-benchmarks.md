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
- **`switch_dispatch` (new):** **2.66 ms** (**13.42× faster** than Node.js, **129.48× faster** than Python 3, within 1.08× of raw C `-O2`).
- **`format_spec` (new):** **71.05 ms** (min **51.67 ms**) — beats Node.js with **32× less RAM** (1.9 MB vs 61.1 MB) and Python 3 by **3.92×**. *(Optimization note: each `:spec` currently allocates a temp `nami_str_t` before `nami_format`; writing into a single stack buffer is an easy future speedup toward C's 24.5 ms.)*
- **`strings` (ARC):** **17.89 ms** (**2.18× faster** than Rust, **2.58×** than Node.js, **3.99×** than Python 3).
- **`ref_weak`:** **21.55 ms** (**1.37× faster** than Rust, **34.67×** than Node.js).
- **Binary size:** **15.6–28.8 KB** across all 9 suites.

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
| Rust (`-O`) | 78.31 ms | 71.77 ms | 252.1 ms | 4,414.4 KB | 18,640 KB | 1.85× faster |
| C (GCC -O2) | 106.36 ms | 102.95 ms | 138.0 ms | 16.0 KB | 25,864 KB | 1.36× faster |
| **Nami v0.3** | **145.05 ms** | 118.99 ms | 201.2 ms | 16.1 KB | 31,708 KB | 1.00× |
| Node.js | 155.10 ms | 147.43 ms | — | — | 89,284 KB | 1.07× slower |
| Python 3 | 176.70 ms | 157.50 ms | — | — | 34,608 KB | 1.22× slower |

### 6. Array + HOF (`filter`/`map`/`sum`) — 500K elements

Expected output: `187499500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 2.91 ms | 2.39 ms | 155.3 ms | 4,389.0 KB | 6,304 KB | 1.52× faster |
| **Nami v0.3** | **4.42 ms** | 4.23 ms | 137.9 ms | 16.1 KB | 9,708 KB | 1.00× |
| C (GCC -O2) | 4.65 ms | 4.44 ms | 120.2 ms | 15.7 KB | 9,708 KB | 1.05× slower |
| Node.js | 63.44 ms | 58.60 ms | — | — | 80,036 KB | 14.37× slower |
| Python 3 | 91.32 ms | 87.32 ms | — | — | 41,316 KB | 20.68× slower |

### 7. JSON Parse + Lookup + Stringify — 50K iterations

Expected output: `2250000 103`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 37.82 ms | 36.77 ms | 152.4 ms | 16.3 KB | 1,896 KB | 1.35× faster |
| Rust (`serde_json`) | 43.15 ms | 41.92 ms | 52.5 ms | 524.6 KB | 2,452 KB | 1.19× faster |
| **Nami v0.3** | **51.18 ms** | 50.46 ms | 442.8 ms | 28.8 KB | 1,964 KB | 1.00× |
| Node.js | 103.04 ms | 96.83 ms | — | — | 55,416 KB | 2.01× slower |
| Python 3 | 353.66 ms | 346.13 ms | — | — | 11,336 KB | 6.91× slower |

### 8. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K iterations

Formats `` `${i:06d}:${i:04x}:${pi:.2f}` `` 100,000 times. Expected output: `099999:1869f:3.14`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 24.50 ms | 22.64 ms | 157.2 ms | 15.7 KB | 1,900 KB | 2.90× faster |
| Rust (`-O`) | 26.06 ms | 22.36 ms | 176.9 ms | 4,415.8 KB | 2,364 KB | 2.73× faster |
| **Nami v0.3** | **71.05 ms** | 51.67 ms | 295.3 ms | 15.9 KB | 1,900 KB | 1.00× |
| Node.js | 72.20 ms | 65.77 ms | — | — | 61,128 KB | 1.02× slower |
| Python 3 | 278.40 ms | 193.86 ms | — | — | 10,196 KB | 3.92× slower |

### 9. Primitive `switch` Dispatch — 2M iterations

Runs an 8-way integer `switch` with `default` 2,000,000 times. Expected output: `31000000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 1.63 ms | 1.47 ms | 144.7 ms | 4,387.7 KB | 2,340 KB | 1.64× faster |
| C (GCC -O2) | 2.46 ms | 2.46 ms | 173.1 ms | 15.6 KB | 1,772 KB | 1.08× faster |
| **Nami v0.3** | **2.66 ms** | 2.48 ms | 227.9 ms | 15.7 KB | 1,772 KB | 1.00× |
| Node.js | 35.68 ms | 34.58 ms | — | — | 53,624 KB | 13.42× slower |
| Python 3 | 344.17 ms | 292.02 ms | — | — | 10,088 KB | 129.48× slower |

## Reproducing

```bash
python3 benchmarks/run.py                 # run all 9 suites
python3 benchmarks/run.py format_spec switch_dispatch
```
