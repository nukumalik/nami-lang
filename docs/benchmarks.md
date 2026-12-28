# Benchmarks

Reproducible head-to-head benchmarks comparing **Nami** against **C (GCC `-O2`)**, **Rust (`-O` / `serde_json`)**, **Go**, **Node.js**, and **Python 3**.

All benchmark sources and the automated runner live in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component | Spec |
|---|---|
| OS | Linux `7.0.0-1024-azure` (`x86_64`) |
| CPU | INTEL(R) XEON(R) PLATINUM 8573C (2 vCPUs) |
| Nami | `nami v0.1.0` → ISO C11 → `cc -O2 -std=c11` |
| C | `cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0` (`-O2 -std=c11 -lm`) |
| Rust | `rustc 1.101.0 (4fe83d837 2026-12-22)` (`-O` / `cargo build --release`) |
| Go | `go version go1.26.12 linux/amd64` |
| Node.js | `v24.24.0` |
| Python | `Python 3.14.4` |
| HTTP load gen | `wrk debian/4.1.0-4build3 [epoll] Copyright (C) 2012 Will Glozer` |

## Methodology & Fair Play

- Automated via `python3 benchmarks/run.py --runs 7`.
- Warm-ups: **2** for Node.js, **1** for native binaries & Python (>1 run). Timed runs: **7** for native, **3–5** for Node.js, **1–3** for slow Python loops.
- Reports **median** and **min–max** wall-clock times (`time.perf_counter()`), **cold/warm compile times**, **stripped binary size**, and **Peak RSS** (`/usr/bin/time -f "%M"`).
- **Anti-DCE:** `ref_weak` and `binary_trees` use inline-asm opaque pointer barriers in C (`-O2`) and `std::hint::black_box` in Rust so allocations cannot be elided.
- **Fair-Play Notes:**
  - `regex_match`: Measures repeated matching rather than pattern compilation. Nami uses its built-in 16-slot LRU cache (`std/regex`, pure C11 Pike VM with `atexit` cleanup); Python uses its internal `re` cache; Rust, Go, C, and Node.js hoist the compiled regex outside the loop.
  - `async_spawn_100k`: Nami `async function` currently resolves eagerly inline into a `Promise<T>` struct literal (`gcc -O2` collapses the loop into direct arithmetic with zero event-loop scheduling), whereas Go spawns goroutines over a channel and Node.js/Python schedule tasks on their event loops. Treat this result as eager-resolution overhead, not scheduler throughput.
  - `http_plaintext` / `http_json_echo`: Nami uses a single-threaded non-blocking HTTP/1.1 keep-alive event loop (`epoll` on Linux, `kqueue` on macOS/BSD up to 65,536 fds; `WSAPoll`/`poll` fallback on Windows; safe for non-atomic ARC, 1,000 req/conn, 5s idle timeout). The C plaintext server uses non-blocking `poll()` keep-alive.
- Outputs are verified to match identically across all languages.

## Results Summary

### 0. Tooling & Footprint — Cold Startup (`hello_world`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 0.58 ms | 0.54–0.76 ms | 33.1 ms | 33.5 ms | 14.1 KB | 1,416 KB | 1.01× faster |
| **Nami** | **0.59 ms** | 0.57–0.69 ms | 1125.3 ms | 21.6 ms | 14.1 KB | 1,544 KB | 1.00× |
| Rust (`-O`) | 0.77 ms | 0.74–1.00 ms | 54.3 ms | 55.0 ms | 329.4 KB | 2,144 KB | 1.30× slower |
| Go | 1.33 ms | 1.21–1.41 ms | 14201.2 ms | 45.9 ms | 1,555.4 KB | 1,872 KB | 2.26× slower |
| Python 3 | 12.95 ms | 12.77–13.21 ms | — | — | — | 9,216 KB | 22.08× slower |
| Node.js | 29.25 ms | 28.41–45.09 ms | — | — | — | 44,692 KB | 49.87× slower |

Expected output: `hello`

### 1. Recursive Fibonacci — `fib(40)`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 160.73 ms | 159.14–164.03 ms | 62.8 ms | 63.5 ms | 14.1 KB | 1,544 KB | 1.02× faster |
| **Nami** | **164.71 ms** | 164.27–165.73 ms | 693.3 ms | 20.3 ms | 14.1 KB | 1,520 KB | 1.00× |
| Rust (`-O`) | 323.11 ms | 322.83–324.30 ms | 60.8 ms | 61.3 ms | 329.9 KB | 2,040 KB | 1.96× slower |
| Go | 555.41 ms | 555.08–563.76 ms | 161.8 ms | 42.8 ms | 1,555.4 KB | 2,056 KB | 3.37× slower |
| Node.js | 1,073.96 ms | 1,059.93–1,943.92 ms | — | — | — | 53,252 KB | 6.52× slower |
| Python 3 | 9,789.91 ms | 9,789.91–9,789.91 ms | — | — | — | 9,252 KB | 59.44× slower |

Expected output: `102334155`

### 2. Tight Numeric Loop — 100M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 85.69 ms | 85.54–86.16 ms | 63.8 ms | 63.9 ms | 330.0 KB | 2,140 KB | 1.04× faster |
| Go | 87.11 ms | 86.74–88.58 ms | 163.4 ms | 45.3 ms | 1,555.4 KB | 2,064 KB | 1.02× faster |
| C (GCC -O2) | 88.79 ms | 88.40–89.31 ms | 38.8 ms | 38.5 ms | 14.1 KB | 1,520 KB | 1.00× faster |
| **Nami** | **89.23 ms** | 88.53–91.61 ms | 64.5 ms | 18.6 ms | 14.1 KB | 1,544 KB | 1.00× |
| Node.js | 210.53 ms | 210.22–218.27 ms | — | — | — | 54,004 KB | 2.36× slower |
| Python 3 | 8,461.33 ms | 8,461.33–8,461.33 ms | — | — | — | 9,292 KB | 94.82× slower |

Expected output: `4799999608`

### 3. Primitive `switch` Dispatch — 2M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 1.38 ms | 1.27–1.52 ms | 62.5 ms | 62.6 ms | 329.9 KB | 1,992 KB | 1.44× faster |
| **Nami** | **1.98 ms** | 1.95–2.18 ms | 66.6 ms | 19.0 ms | 14.1 KB | 1,544 KB | 1.00× |
| C (GCC -O2) | 2.04 ms | 1.99–2.17 ms | 39.7 ms | 39.8 ms | 14.1 KB | 1,540 KB | 1.03× slower |
| Go | 6.03 ms | 5.89–6.30 ms | 162.7 ms | 43.9 ms | 1,555.4 KB | 1,936 KB | 3.04× slower |
| Node.js | 37.13 ms | 36.07–40.87 ms | — | — | — | 53,640 KB | 18.71× slower |
| Python 3 | 242.15 ms | 239.62–243.52 ms | — | — | — | 9,508 KB | 122.02× slower |

Expected output: `31000000`

### 4. Sieve of Eratosthenes — `n = 1,000,000`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 9.26 ms | 9.11–9.71 ms | 83.4 ms | 84.2 ms | 330.6 KB | 9,968 KB | 1.20× faster |
| C (GCC -O2) | 10.68 ms | 10.42–10.77 ms | 67.1 ms | 48.4 ms | 14.1 KB | 9,072 KB | 1.04× faster |
| **Nami** | **11.16 ms** | 10.97–11.37 ms | 166.6 ms | 21.3 ms | 14.1 KB | 9,480 KB | 1.00× |
| Go | 11.48 ms | 11.18–12.64 ms | 159.8 ms | 43.0 ms | 1,563.4 KB | 10,072 KB | 1.03× slower |
| Node.js | 53.37 ms | 50.45–54.99 ms | — | — | — | 61,852 KB | 4.78× slower |
| Python 3 | 160.66 ms | 159.51–163.53 ms | — | — | — | 17,108 KB | 14.40× slower |

Expected output: `78498 999983`

### 5. N-Body Floating-Point Simulation — 100K steps

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 7.23 ms | 7.16–7.37 ms | 83.9 ms | 85.4 ms | 354.9 KB | 2,148 KB | 1.05× faster |
| **Nami** | **7.60 ms** | 7.53–7.65 ms | 273.6 ms | 20.1 ms | 14.1 KB | 1,540 KB | 1.00× |
| C (GCC -O2) | 7.87 ms | 7.84–7.99 ms | 74.9 ms | 74.3 ms | 14.1 KB | 1,588 KB | 1.04× slower |
| Go | 10.85 ms | 10.61–10.98 ms | 169.7 ms | 44.4 ms | 1,563.4 KB | 2,068 KB | 1.43× slower |
| Node.js | 47.27 ms | 46.59–48.32 ms | — | — | — | 55,860 KB | 6.22× slower |
| Python 3 | 1,066.99 ms | 1,066.99–1,066.99 ms | — | — | — | 10,076 KB | 140.47× slower |

Expected output: `-0.169069`

### 6. Dense Matrix Multiply (`200×200`, `float64`, `ikj`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 3.12 ms | 3.00–3.33 ms | 71.6 ms | 55.6 ms | 14.1 KB | 2,288 KB | 1.01× faster |
| **Nami** | **3.16 ms** | 3.12–3.32 ms | 136.8 ms | 19.6 ms | 14.1 KB | 2,680 KB | 1.00× |
| Rust (`-O`) | 3.33 ms | 3.27–3.52 ms | 87.4 ms | 87.4 ms | 353.4 KB | 3,016 KB | 1.05× slower |
| Go | 8.78 ms | 8.34–8.90 ms | 164.6 ms | 44.7 ms | 1,563.4 KB | 2,964 KB | 2.78× slower |
| Node.js | 54.06 ms | 52.78–55.14 ms | — | — | — | 57,496 KB | 17.10× slower |
| Python 3 | 1,061.29 ms | 1,061.29–1,061.29 ms | — | — | — | 14,128 KB | 335.75× slower |

Expected output: `1960200.0000`

### 7. Binary Trees Allocation Stress (CLBG, depth 14)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **62.69 ms** | 61.65–64.43 ms | 105.7 ms | 19.7 ms | 14.2 KB | 7,688 KB | 1.00× |
| C (GCC -O2) | 79.21 ms | 78.65–79.54 ms | 110.7 ms | 111.4 ms | 18.1 KB | 3,596 KB | 1.26× slower |
| Go | 90.44 ms | 89.62–91.83 ms | 162.8 ms | 43.6 ms | 1,555.4 KB | 7,104 KB | 1.44× slower |
| Node.js | 90.81 ms | 88.77–90.90 ms | — | — | — | 71,632 KB | 1.45× slower |
| Rust (`-O`) | 92.03 ms | 91.43–92.33 ms | 90.4 ms | 90.5 ms | 333.1 KB | 4,212 KB | 1.47× slower |
| Python 3 | 459.93 ms | 459.93–459.93 ms | — | — | — | 12,436 KB | 7.34× slower |

Expected output: `3222190`

### 8. Cyclic Reference Graph (`ref type` + `weak`) — 1M pairs

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 15.80 ms | 15.68–16.12 ms | 94.1 ms | 95.0 ms | 14.1 KB | 1,544 KB | 1.15× faster |
| **Nami** | **18.24 ms** | 17.48–19.76 ms | 72.3 ms | 19.2 ms | 14.2 KB | 1,544 KB | 1.00× |
| Rust (`-O`) | 33.04 ms | 32.31–36.08 ms | 88.5 ms | 91.0 ms | 331.5 KB | 2,260 KB | 1.81× slower |
| Go | 49.11 ms | 48.32–68.22 ms | 161.6 ms | 43.3 ms | 1,555.4 KB | 6,672 KB | 2.69× slower |
| Python 3 | 404.34 ms | 403.41–409.68 ms | — | — | — | 9,548 KB | 22.17× slower |
| Node.js | 664.54 ms | 658.51–670.30 ms | — | — | — | 262,672 KB | 36.43× slower |

Expected output: `499999500000`

### 9. Dynamic Array Growth (`int[]` + `string[]` push/pop)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 6.18 ms | 6.07–6.43 ms | 100.3 ms | 100.7 ms | 333.4 KB | 5,072 KB | 1.11× faster |
| **Nami** | **6.87 ms** | 6.81–6.91 ms | 96.1 ms | 19.3 ms | 14.1 KB | 3,964 KB | 1.00× |
| C (GCC -O2) | 7.16 ms | 7.07–7.30 ms | 58.1 ms | 59.3 ms | 14.1 KB | 3,560 KB | 1.04× slower |
| Go | 16.05 ms | 13.99–17.04 ms | 164.9 ms | 45.0 ms | 1,555.4 KB | 8,720 KB | 2.34× slower |
| Node.js | 58.56 ms | 56.07–59.40 ms | — | — | — | 74,184 KB | 8.53× slower |
| Python 3 | 107.54 ms | 105.17–108.59 ms | — | — | — | 17,268 KB | 15.66× slower |

Expected output: `29287396`

### 10. Formatted String Stress Test (ARC) — 200K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **13.90 ms** | 13.71–14.09 ms | 79.2 ms | 19.1 ms | 14.1 KB | 1,544 KB | 1.00× |
| Rust (`-O`) | 30.30 ms | 30.17–30.46 ms | 74.2 ms | 75.7 ms | 332.0 KB | 2,260 KB | 2.18× slower |
| Go | 37.24 ms | 36.85–39.76 ms | 163.0 ms | 44.8 ms | 1,563.4 KB | 6,872 KB | 2.68× slower |
| C (GCC -O2) | 41.91 ms | 41.18–42.18 ms | 45.0 ms | 46.3 ms | 14.1 KB | 1,544 KB | 3.02× slower |
| Node.js | 43.59 ms | 41.32–47.05 ms | — | — | — | 60,556 KB | 3.14× slower |
| Python 3 | 55.11 ms | 54.71–55.89 ms | — | — | — | 9,236 KB | 3.97× slower |

Expected output: `Hello, Nami #199999!`

### 11. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **11.41 ms** | 11.15–11.45 ms | 94.3 ms | 19.3 ms | 14.1 KB | 1,544 KB | 1.00× |
| Rust (`-O`) | 14.91 ms | 14.84–14.96 ms | 71.9 ms | 71.8 ms | 355.0 KB | 2,252 KB | 1.31× slower |
| C (GCC -O2) | 15.56 ms | 15.35–16.01 ms | 38.8 ms | 39.0 ms | 14.1 KB | 1,544 KB | 1.36× slower |
| Go | 30.23 ms | 30.11–31.12 ms | 161.2 ms | 44.1 ms | 1,563.4 KB | 5,592 KB | 2.65× slower |
| Node.js | 55.41 ms | 54.87–58.82 ms | — | — | — | 61,396 KB | 4.86× slower |
| Python 3 | 74.88 ms | 74.20–75.90 ms | — | — | — | 9,740 KB | 6.56× slower |

Expected output: `099999:1869f:3.14`

### 12. Hash Map (`Map<string, int>`) — 200K insert/get/delete

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **75.90 ms** | 72.28–78.90 ms | 156.6 ms | 19.7 ms | 18.1 KB | 16,836 KB | 1.00× |
| Go | 97.78 ms | 93.04–104.93 ms | 164.3 ms | 44.7 ms | 1,571.4 KB | 16,284 KB | 1.29× slower |
| Rust (`-O`) | 112.77 ms | 109.01–114.73 ms | 218.8 ms | 219.4 ms | 346.2 KB | 18,412 KB | 1.49× slower |
| C (GCC -O2) | 119.84 ms | 118.64–153.03 ms | 88.6 ms | 89.6 ms | 14.1 KB | 25,760 KB | 1.58× slower |
| Python 3 | 174.87 ms | 163.94–180.95 ms | — | — | — | 34,372 KB | 2.30× slower |
| Node.js | 182.70 ms | 173.35–191.02 ms | — | — | — | 90,016 KB | 2.41× slower |

Expected output: `19999900000 100000`

### 13. Array + HOF (`filter`/`map`/`sum`) — 500K elements

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **2.82 ms** | 2.78–3.28 ms | 65.8 ms | 18.9 ms | 14.1 KB | 5,640 KB | 1.00× |
| Rust (`-O`) | 2.90 ms | 2.83–3.23 ms | 102.5 ms | 102.2 ms | 330.8 KB | 5,976 KB | 1.03× slower |
| C (GCC -O2) | 4.38 ms | 4.33–4.76 ms | 57.7 ms | 56.8 ms | 14.1 KB | 9,480 KB | 1.55× slower |
| Go | 7.11 ms | 6.41–7.71 ms | 166.0 ms | 45.8 ms | 1,555.4 KB | 10,064 KB | 2.52× slower |
| Node.js | 66.17 ms | 64.84–71.21 ms | — | — | — | 80,740 KB | 23.46× slower |
| Python 3 | 93.14 ms | 92.70–95.80 ms | — | — | — | 40,808 KB | 33.03× slower |

Expected output: `187499500000`

### 14. Regex Match & FindAll (Pike VM) — 5K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`regex`) | 3.21 ms | 3.09–3.40 ms | 16661.1 ms | 17.9 ms | 2,030.9 KB | 3,728 KB | 9.13× faster |
| C (GCC -O2) | 6.55 ms | 6.41–6.90 ms | 52.9 ms | 45.0 ms | 14.1 KB | 1,844 KB | 4.48× faster |
| Go | 18.79 ms | 18.63–19.45 ms | 978.6 ms | 51.3 ms | 1,860.1 KB | 3,508 KB | 1.56× faster |
| **Nami** | **29.32 ms** | 28.97–30.20 ms | 5946.0 ms | 22.0 ms | 38.1 KB | 1,564 KB | 1.00× |
| Python 3 | 30.60 ms | 30.47–30.89 ms | — | — | — | 10,868 KB | 1.04× slower |
| Node.js | 36.74 ms | 35.59–38.56 ms | — | — | — | 56,200 KB | 1.25× slower |

Expected output: `5000 315000`

### 15. JSON Dynamic (`parse` / `stringify`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`serde_json`) | 43.20 ms | 42.90–45.62 ms | 4341.9 ms | 19.3 ms | 398.3 KB | 2,252 KB | 1.08× faster |
| C (GCC -O2) | 45.92 ms | 45.72–46.36 ms | 114.7 ms | 115.8 ms | 14.1 KB | 1,716 KB | 1.01× faster |
| **Nami** | **46.47 ms** | 46.13–47.19 ms | 428.8 ms | 21.0 ms | 26.1 KB | 1,728 KB | 1.00× |
| Node.js | 94.70 ms | 94.10–99.03 ms | — | — | — | 55,488 KB | 2.04× slower |
| Go | 258.19 ms | 257.02–260.95 ms | 767.8 ms | 44.4 ms | 1,929.9 KB | 7,484 KB | 5.56× slower |
| Python 3 | 276.63 ms | 272.98–281.51 ms | — | — | — | 10,980 KB | 5.95× slower |

Expected output: `2250000 103`

### 16. JSON Typed (`decode<T>` / `encode`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 18.18 ms | 18.07–18.34 ms | 99.8 ms | 84.2 ms | 14.1 KB | 1,716 KB | 1.47× faster |
| Rust (`serde`) | 22.48 ms | 22.36–22.55 ms | 7501.2 ms | 21.9 ms | 433.1 KB | 2,320 KB | 1.19× faster |
| **Nami** | **26.69 ms** | 26.22–26.92 ms | 791.2 ms | 21.8 ms | 26.1 KB | 1,516 KB | 1.00× |
| Node.js | 94.25 ms | 92.94–94.84 ms | — | — | — | 55,752 KB | 3.53× slower |
| Go | 154.46 ms | 153.75–155.14 ms | 176.4 ms | 45.5 ms | 1,929.9 KB | 7,548 KB | 5.79× slower |
| Python 3 | 278.35 ms | 275.37–280.73 ms | — | — | — | 11,012 KB | 10.43× slower |

Expected output: `2250000 103`

### 17. File I/O Line Scan (`50 MB` file)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 40.22 ms | 39.46–40.65 ms | 49.6 ms | 55.8 ms | 14.1 KB | 52,616 KB | 1.04× faster |
| **Nami** | **41.85 ms** | 40.97–42.37 ms | 84.9 ms | 19.2 ms | 14.1 KB | 52,744 KB | 1.00× |
| Rust (`-O`) | 45.34 ms | 44.52–46.13 ms | 151.2 ms | 152.0 ms | 334.9 KB | 53,216 KB | 1.08× slower |
| Go | 82.82 ms | 81.37–93.76 ms | 170.8 ms | 44.1 ms | 1,660.1 KB | 104,948 KB | 1.98× slower |
| Node.js | 177.25 ms | 175.56–179.01 ms | — | — | — | 155,548 KB | 4.24× slower |
| Python 3 | 215.40 ms | 215.00–218.92 ms | — | — | — | 140,628 KB | 5.15× slower |

Expected output: `48553 51943250`

### 18. Async Task Fan-Out (`Promise<T>` / goroutine) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **0.68 ms** | 0.65–0.77 ms | 85.4 ms | 19.3 ms | 14.1 KB | 1,540 KB | 1.00× |
| Node.js | 41.43 ms | 40.62–41.67 ms | — | — | — | 56,200 KB | 60.51× slower |
| Go | 44.95 ms | 43.84–45.59 ms | 161.9 ms | 45.1 ms | 1,555.4 KB | 4,488 KB | 65.65× slower |
| Python 3 | 74.96 ms | 74.21–75.50 ms | — | — | — | 20,304 KB | 109.50× slower |

Expected output: `4799734`

### 19. Mixed Async I/O + CPU (`readAsync` + `sleepAsync`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Go | 18.91 ms | 17.31–19.92 ms | 166.8 ms | 43.4 ms | 1,660.1 KB | 8,820 KB | 1.28× faster |
| **Nami** | **24.21 ms** | 23.96–25.43 ms | 139.0 ms | 19.6 ms | 18.1 KB | 11,924 KB | 1.00× |
| Node.js | 49.45 ms | 47.97–52.58 ms | — | — | — | 66,040 KB | 2.04× slower |
| Python 3 | 175.90 ms | 175.51–177.80 ms | — | — | — | 33,076 KB | 7.27× slower |

Expected output: `8388444 95999621`

### 20. HTTP Plaintext Server (`wrk -t2 -c16 -d3s`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| **Nami** | **145,826.9** | 2.04ms | 2,124 KB | 26.1 KB | ok |
| C (POSIX) | 140,919.5 | 2.04ms | 1,628 KB | 14.1 KB | ok |
| Go | 76,950.4 | 15.47ms | 14,308 KB | 5,734.4 KB | ok |
| Node.js | 50,605.3 | 0.98ms | 80,752 KB | — | ok |
| Python 3 | 3,461.3 | 1.48s | 22,544 KB | — | ok |

### 21. HTTP JSON Echo Server (`wrk -t2 -c16 -d3s`, POST `/echo`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| **Nami** | **118,780.2** | 262.00us | 2,148 KB | 46.1 KB | ok |
| Go | 54,871.1 | 24.71ms | 14,732 KB | 6,008.1 KB | ok |
| Node.js | 35,294.2 | 1.38ms | 78,824 KB | — | ok |
| Python 3 | 2,944.0 | 1.13s | 22,860 KB | — | ok |

## Reproducing

```bash
python3 benchmarks/run.py                      # run all suites
python3 benchmarks/run.py --runs 7 --write-docs
python3 benchmarks/run.py sieve matmul nbody   # run specific suites
```
