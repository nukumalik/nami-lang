# Benchmarks (v0.3)

This document records reproducible head-to-head benchmarks comparing **Nami v0.3** (Batch 1 + 2A + 2B + 2C + `std/*` + single-pass `nami_format` + zero-`vsnprintf` formatted templates + niche `ref type` `T?` + 3-stage `filter`/`map`/`sum` fusion + cached `json_rt.o` + native C `switch` + 0.80 map load factor) against **C (GCC -O2)**, **Rust (`-O` / `serde_json`)**, **Node.js v24**, and **Python 3.14**.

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
- Automated via `python3 benchmarks/run.py` (single clean run across all 9 suites).
- Wall-clock time measured from outside the process with Python `time.perf_counter()` (median of **5 runs** for Nami/C/Rust, **3 runs** for Node.js and Python `strings`/`ref_weak`/`map`/`array_hof`/`json`/`format_spec`/`switch_dispatch`, **1 run** for Python `fib` and `sum_loop`).
- Peak memory (RSS) measured with `/usr/bin/time -f "%M"`.
- Outputs verified to match identically across all 5 languages.

## Highlights (`v0.3`)

- **Beats Node.js v24 & Python 3.14 on all 9/9 benchmarks.**
- **`#1` fastest overall on 6/9 benchmarks** (`fib`, `strings`, `map`, `array_hof`, `json`, `format_spec`) and **beats C (GCC `-O2`) on 7/9** (excluding `ref_weak`, where GCC elides non-escaping `malloc`/`free`, and `sum_loop` at 1.02×).
- **`format_spec` (#1 fastest, zero-`vsnprintf` stack buffer):** **10.29 ms** (down from 30.04 ms / 71.05 ms) — **1.35× faster than C `-O2`** (13.88 ms), **1.41× faster than Rust** (14.54 ms), **4.82× faster than Node.js** with **32× less RAM**, and **6.79× faster than Python 3**.
- **`array_hof` (#1 fastest, 3-stage zero-alloc fusion):** **2.07 ms / 5.9 MB RSS** (down from 4.48 ms / 9.7 MB) — **1.41× faster than Rust** (2.92 ms / 6.2 MB), **1.96× faster than C `-O2`** (4.05 ms / 9.7 MB), **26.23× faster than Node.js**, and **42.85× faster than Python 3**.
- **`map` (#1 fastest & least RAM, 0.80 load factor):** **59.58 ms / 17.0 MB RSS** (down from 83.81 ms / 31.7 MB) — **1.20× faster than Rust** (71.61 ms / 18.4 MB), **1.48× faster than C `-O2`** (87.97 ms / 25.9 MB), **2.15× faster than Node.js**, and **2.44× faster than Python 3**.
- **`json` (#1 fastest & faster compile than C, cached `json_rt.o`):** **35.00 ms / 99.2 ms compile** (down from 432.2 ms compile, **4.36× faster compile**; **29.3 KB** binary) — beats **C `-O2`** (35.55 ms / 121.8 ms compile), **Rust `serde_json`** (38.90 ms), **Node.js** (**2.44× faster**), and **Python 3** (**7.65× faster**).
- **`strings` (#1 fastest, ARC):** **10.81 ms** — **2.34× faster than Rust**, **3.13× faster than C `-O2`**, **3.51× faster than Node.js**, and **5.02× faster than Python 3**.
- **`ref_weak` (niche `ref type` `T?`):** **12.79 ms** — **1.93× faster than Rust**, **35.66× faster than Python 3**, and **41.15× faster than Node.js** (with **148× less RAM**).
- **`switch_dispatch` (native C `switch`):** **1.57 ms** — beats **C `-O2`** (1.67 ms), **18.94× faster than Node.js**, **146.19× faster than Python 3**.
- **Binary size:** **15.6–29.3 KB** across all 9 suites.

## Results Summary

### 1. Recursive Fibonacci — `fib(40)`

Measures function call overhead and integer arithmetic. Expected output: `102334155`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **130.58 ms** | 128.65 ms | 88.5 ms | 15.6 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 137.98 ms | 134.52 ms | 79.7 ms | 15.6 KB | 1,772 KB | 1.06× slower |
| Rust (`-O`) | 224.29 ms | 216.92 ms | 90.3 ms | 4,387.8 KB | 2,348 KB | 1.72× slower |
| Node.js | 929.79 ms | 903.94 ms | — | — | 52,988 KB | 7.12× slower |
| Python 3 | 9,461.43 ms | 9,461.43 ms | — | — | 9,632 KB | 72.46× slower |

### 2. Tight Numeric Loop — 100M iterations

Computes `sum += (i * 3 + 1) % 97` for `i ∈ [0, 100_000_000)`. Expected output: `4799999608`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 101.61 ms | 93.99 ms | 88.1 ms | 4,387.9 KB | 2,340 KB | 1.10× faster |
| C (GCC -O2) | 109.70 ms | 108.14 ms | 58.8 ms | 15.6 KB | 1,832 KB | 1.02× faster |
| **Nami v0.3** | **111.79 ms** | 107.47 ms | 75.0 ms | 15.6 KB | 1,772 KB | 1.00× |
| Node.js | 246.84 ms | 243.81 ms | — | — | 53,520 KB | 2.21× slower |
| Python 3 | 9,363.64 ms | 9,363.64 ms | — | — | 9,828 KB | 83.76× slower |

### 3. Formatted String Stress Test (ARC) — 200K iterations

In a 200,000-iteration loop, calls `makeGreeting("Nami", i)` which formats two strings, reassigns, moves via conservative last-use elision (`const copy = g`), and automatically frees old allocations. Expected output: `Hello, Nami #199999!`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **10.81 ms** | 10.53 ms | 95.3 ms | 16.0 KB | 1,768 KB | 1.00× |
| Rust (`-O`) | 25.27 ms | 24.98 ms | 100.1 ms | 4,390.7 KB | 2,368 KB | 2.34× slower |
| C (GCC -O2) | 33.89 ms | 32.23 ms | 67.4 ms | 15.8 KB | 1,772 KB | 3.13× slower |
| Node.js | 37.92 ms | 36.22 ms | — | — | 59,848 KB | 3.51× slower |
| Python 3 | 54.25 ms | 53.85 ms | — | — | 9,840 KB | 5.02× slower |

### 4. Cyclic Reference Graph (`ref type` + `weak`) — 1M iterations

Allocates 1,000,000 `parent`/`child` pairs where `parent.child` is strong and `child.parent` is `weak`, upgrades `child.parent`, accumulates a checksum, and tears down both nodes deterministically. Expected output: `499999500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| C (GCC -O2)* | 0.60 ms | 0.53 ms | 69.2 ms | 15.7 KB | 1,768 KB | 21.17× faster* |
| **Nami v0.3** | **12.79 ms** | 12.56 ms | 107.6 ms | 15.9 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 24.67 ms | 23.50 ms | 111.0 ms | 4,390.0 KB | 2,496 KB | 1.93× slower |
| Python 3 | 456.22 ms | 423.48 ms | — | — | 10,008 KB | 35.66× slower |
| Node.js | 526.44 ms | 492.35 ms | — | — | 262,028 KB | 41.15× slower |

*\*In `benchmarks/ref_weak/bench.c`, GCC `-O2` elides non-escaping `malloc`/`free` pairs. Nami executes all 2,000,000 real heap allocations/deallocations (`ARC_LIVE=0` under `-DNAMI_ARC_DEBUG`).*

### 5. Hash Map (`Map<string, int>`) — 200K insert/get/delete

Inserts 200,000 string keys (`k0`..`k199999`), looks up all 200,000 keys (summing values), and deletes every even key. Expected output: `19999900000 100000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **59.58 ms** | 57.94 ms | 158.0 ms | 20.1 KB | 17,020 KB | 1.00× |
| Rust (`-O`) | 71.61 ms | 70.54 ms | 227.7 ms | 4,414.4 KB | 18,380 KB | 1.20× slower |
| C (GCC -O2) | 87.97 ms | 85.37 ms | 99.8 ms | 16.0 KB | 25,860 KB | 1.48× slower |
| Node.js | 128.25 ms | 126.65 ms | — | — | 89,284 KB | 2.15× slower |
| Python 3 | 145.40 ms | 143.28 ms | — | — | 34,712 KB | 2.44× slower |

### 6. Array + HOF (`filter`/`map`/`sum`) — 500K elements

Expected output: `187499500000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **2.07 ms** | 2.01 ms | 81.5 ms | 15.9 KB | 5,868 KB | 1.00× |
| Rust (`-O`) | 2.92 ms | 2.77 ms | 122.1 ms | 4,389.0 KB | 6,156 KB | 1.41× slower |
| C (GCC -O2) | 4.05 ms | 3.66 ms | 73.3 ms | 15.7 KB | 9,708 KB | 1.96× slower |
| Node.js | 54.28 ms | 49.51 ms | — | — | 80,268 KB | 26.23× slower |
| Python 3 | 88.67 ms | 83.74 ms | — | — | 41,264 KB | 42.85× slower |

### 7. JSON Parse + Lookup + Stringify — 50K iterations

Expected output: `2250000 103`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **35.00 ms** | 34.95 ms | 99.2 ms | 29.3 KB | 1,900 KB | 1.00× |
| C (GCC -O2) | 35.55 ms | 34.89 ms | 121.8 ms | 16.3 KB | 1,964 KB | 1.02× slower |
| Rust (`serde_json`) | 38.90 ms | 38.80 ms | 28.6 ms | 524.6 KB | 2,448 KB | 1.11× slower |
| Node.js | 85.23 ms | 83.09 ms | — | — | 55,496 KB | 2.44× slower |
| Python 3 | 267.78 ms | 261.98 ms | — | — | 11,416 KB | 7.65× slower |

### 8. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K iterations

Formats `` `${i:06d}:${i:04x}:${pi:.2f}` `` 100,000 times. Expected output: `099999:1869f:3.14`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| **Nami v0.3** | **10.29 ms** | 10.08 ms | 96.2 ms | 15.8 KB | 1,900 KB | 1.00× |
| C (GCC -O2) | 13.88 ms | 13.59 ms | 58.7 ms | 15.7 KB | 1,900 KB | 1.35× slower |
| Rust (`-O`) | 14.54 ms | 14.03 ms | 95.4 ms | 4,415.8 KB | 2,316 KB | 1.41× slower |
| Node.js | 49.56 ms | 48.25 ms | — | — | 60,876 KB | 4.82× slower |
| Python 3 | 69.83 ms | 68.49 ms | — | — | 10,020 KB | 6.79× slower |

### 9. Primitive `switch` Dispatch — 2M iterations

Runs an 8-way integer `switch` with `default` 2,000,000 times. Expected output: `31000000`.

| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 1.25 ms | 1.15 ms | 95.0 ms | 4,387.7 KB | 2,188 KB | 1.26× faster |
| **Nami v0.3** | **1.57 ms** | 1.51 ms | 71.8 ms | 15.7 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 1.67 ms | 1.63 ms | 61.4 ms | 15.6 KB | 1,772 KB | 1.06× slower |
| Node.js | 29.83 ms | 29.62 ms | — | — | 53,320 KB | 18.94× slower |
| Python 3 | 230.20 ms | 229.26 ms | — | — | 10,052 KB | 146.19× slower |

## Reproducing

```bash
python3 benchmarks/run.py                 # run all 9 suites
python3 benchmarks/run.py format_spec switch_dispatch
```
