# Benchmarks

Reproducible head-to-head benchmarks comparing **Nami** against **C (GCC `-O2`)**, **Rust (`-O` / `serde_json`)**, **Go**, **Node.js**, and **Python 3**.

All benchmark sources and the automated runner live in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component | Spec |
|---|---|
| OS | Linux `6.18.33.2-microsoft-standard-WSL2` (`x86_64`) |
| CPU | 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (4 vCPUs) |
| Nami | `nami v1.0.0` → ISO C11 → `cc -O2 -std=c11` |
| C | `cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0` (`-O2 -std=c11 -lm`) |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)` (`-O` / `cargo build --release`) |
| Go | `go version go1.26.8 linux/amd64` |
| Node.js | `v24.21.0` |
| Python | `Python 3.14.4` |
| HTTP load gen | `wrk debian/4.1.0-4build3 [epoll] Copyright (C) 2012 Will Glozer` |

## Methodology & Fair Play

- Automated via `python3 benchmarks/run.py --runs 7`.
- Warm-ups: **2** for Node.js, **1** for native binaries & Python (>1 run). Timed runs: **7** for native, **3–5** for Node.js, **1–3** for slow Python loops.
- Reports **median** and **min–max** wall-clock times (`time.perf_counter()`), **cold/warm compile times**, **stripped binary size**, and **Peak RSS** (`/usr/bin/time -f "%M"`).
- **Anti-DCE:** `ref_weak` and `binary_trees` use inline-asm opaque pointer barriers in C (`-O2`) and `std::hint::black_box` in Rust so allocations cannot be elided.
- **Fair-Play Notes:**
  - `regex_match`: Nami caches compiled POSIX `regex_t` patterns in a 16-slot LRU cache (`atexit` cleanup). Node.js/Python/Rust/Go compile inside the loop unless cached by their runtimes.
  - `async_spawn_100k`: Nami `async function` resolves eagerly inline into a `Promise<T>`, whereas Go spawns OS-scheduled goroutines over a channel.
  - `http_plaintext` / `http_json_echo`: Nami uses a single-threaded non-blocking `poll()` HTTP/1.1 keep-alive event loop (safe for non-atomic ARC, max 1,024 fds, 1,000 req/conn, 5s idle timeout). The C plaintext server also uses non-blocking `poll()` keep-alive.
- Outputs are verified to match identically across all languages.

## Results Summary

### 0. Tooling & Footprint — Cold Startup (`hello_world`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **0.56 ms** | 0.53–0.70 ms | 94.5 ms | 78.2 ms | 14.1 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 0.59 ms | 0.51–0.77 ms | 66.0 ms | 83.1 ms | 14.1 KB | 1,644 KB | 1.05× slower |
| Rust (`-O`) | 1.04 ms | 0.70–2.34 ms | 100.0 ms | 110.2 ms | 329.3 KB | 2,356 KB | 1.85× slower |
| Go | 1.07 ms | 0.97–1.48 ms | 154.1 ms | 52.8 ms | 1,551.1 KB | 1,916 KB | 1.91× slower |
| Python 3 | 11.52 ms | 9.88–12.49 ms | — | — | — | 9,788 KB | 20.53× slower |
| Node.js | 25.34 ms | 24.36–27.62 ms | — | — | — | 47,128 KB | 45.18× slower |

Expected output: `hello`

### 1. Recursive Fibonacci — `fib(40)`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 202.88 ms | 197.60–228.48 ms | 150.3 ms | 146.7 ms | 14.1 KB | 1,772 KB | 1.00× faster |
| **Nami** | **202.91 ms** | 164.70–232.61 ms | 116.6 ms | 126.9 ms | 14.1 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 338.18 ms | 333.43–345.68 ms | 142.7 ms | 153.2 ms | 329.8 KB | 2,364 KB | 1.67× slower |
| Go | 645.48 ms | 631.89–737.54 ms | 198.0 ms | 74.9 ms | 1,551.1 KB | 1,916 KB | 3.18× slower |
| Node.js | 1,375.86 ms | 1,333.93–3,224.41 ms | — | — | — | 53,028 KB | 6.78× slower |
| Python 3 | 11,481.56 ms | 11,481.56–11,481.56 ms | — | — | — | 9,640 KB | 56.58× slower |

Expected output: `102334155`

### 2. Tight Numeric Loop — 100M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 106.36 ms | 98.03–109.35 ms | 108.7 ms | 121.3 ms | 329.9 KB | 2,364 KB | 1.17× faster |
| C (GCC -O2) | 121.67 ms | 115.61–134.10 ms | 96.0 ms | 99.5 ms | 14.1 KB | 1,772 KB | 1.02× faster |
| **Nami** | **124.59 ms** | 119.65–137.62 ms | 78.4 ms | 89.6 ms | 14.1 KB | 1,772 KB | 1.00× |
| Go | 141.49 ms | 136.09–145.88 ms | 140.4 ms | 71.9 ms | 1,551.1 KB | 1,916 KB | 1.14× slower |
| Node.js | 262.43 ms | 253.68–280.71 ms | — | — | — | 53,528 KB | 2.11× slower |
| Python 3 | 9,982.09 ms | 9,982.09–9,982.09 ms | — | — | — | 9,796 KB | 80.12× slower |

Expected output: `4799999608`

### 3. Primitive `switch` Dispatch — 2M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 1.24 ms | 1.11–1.36 ms | 112.8 ms | 115.3 ms | 329.8 KB | 2,232 KB | 1.26× faster |
| **Nami** | **1.57 ms** | 1.47–1.59 ms | 82.9 ms | 90.7 ms | 14.1 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 1.65 ms | 1.58–1.99 ms | 69.7 ms | 82.8 ms | 14.1 KB | 1,772 KB | 1.05× slower |
| Go | 3.93 ms | 3.63–4.37 ms | 147.1 ms | 54.4 ms | 1,551.1 KB | 1,916 KB | 2.50× slower |
| Node.js | 31.00 ms | 30.61–31.81 ms | — | — | — | 53,556 KB | 19.69× slower |
| Python 3 | 253.18 ms | 251.45–275.28 ms | — | — | — | 10,052 KB | 160.82× slower |

Expected output: `31000000`

### 4. Sieve of Eratosthenes — `n = 1,000,000`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 7.08 ms | 6.65–8.00 ms | 139.1 ms | 145.9 ms | 330.5 KB | 10,172 KB | 1.14× faster |
| **Nami** | **8.04 ms** | 7.52–8.92 ms | 132.9 ms | 126.5 ms | 14.1 KB | 9,580 KB | 1.00× |
| C (GCC -O2) | 9.34 ms | 8.07–12.89 ms | 99.5 ms | 93.1 ms | 14.1 KB | 9,256 KB | 1.16× slower |
| Go | 10.18 ms | 9.55–11.54 ms | 164.8 ms | 63.4 ms | 1,559.1 KB | 10,120 KB | 1.27× slower |
| Node.js | 39.03 ms | 37.03–43.43 ms | — | — | — | 61,308 KB | 4.85× slower |
| Python 3 | 163.16 ms | 158.97–193.44 ms | — | — | — | 17,440 KB | 20.28× slower |

Expected output: `78498 999983`

### 5. N-Body Floating-Point Simulation — 100K steps

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 6.02 ms | 5.66–7.30 ms | 180.6 ms | 151.1 ms | 354.8 KB | 2,320 KB | 1.02× faster |
| **Nami** | **6.12 ms** | 5.68–7.76 ms | 175.7 ms | 151.1 ms | 14.1 KB | 1,900 KB | 1.00× |
| C (GCC -O2) | 6.48 ms | 5.71–8.46 ms | 123.6 ms | 112.4 ms | 14.1 KB | 1,900 KB | 1.06× slower |
| Go | 7.46 ms | 7.13–10.02 ms | 152.5 ms | 61.3 ms | 1,559.1 KB | 2,184 KB | 1.22× slower |
| Node.js | 43.26 ms | 41.15–46.32 ms | — | — | — | 56,256 KB | 7.07× slower |
| Python 3 | 1,010.91 ms | 1,010.91–1,010.91 ms | — | — | — | 10,656 KB | 165.29× slower |

Expected output: `-0.169069`

### 6. Dense Matrix Multiply (`200×200`, `float64`, `ikj`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 2.90 ms | 2.78–3.87 ms | 124.4 ms | 139.3 ms | 353.2 KB | 3,216 KB | 1.04× faster |
| **Nami** | **3.02 ms** | 2.78–3.13 ms | 152.9 ms | 146.1 ms | 14.1 KB | 3,036 KB | 1.00× |
| C (GCC -O2) | 3.02 ms | 2.90–3.65 ms | 86.1 ms | 100.6 ms | 14.1 KB | 2,376 KB | 1.00× slower |
| Go | 7.88 ms | 7.34–8.94 ms | 148.1 ms | 53.6 ms | 1,559.1 KB | 3,080 KB | 2.61× slower |
| Node.js | 51.04 ms | 46.83–52.25 ms | — | — | — | 56,640 KB | 16.93× slower |
| Python 3 | 912.82 ms | 912.82–912.82 ms | — | — | — | 14,916 KB | 302.75× slower |

Expected output: `1960200.0000`

### 7. Binary Trees Allocation Stress (CLBG, depth 14)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 68.53 ms | 65.49–79.11 ms | 143.4 ms | 140.1 ms | 18.1 KB | 3,884 KB | 1.54× faster |
| Node.js | 75.07 ms | 71.02–81.56 ms | — | — | — | 70,592 KB | 1.41× faster |
| Go | 80.63 ms | 78.36–103.24 ms | 137.8 ms | 72.4 ms | 1,551.1 KB | 7,500 KB | 1.31× faster |
| Rust (`-O`) | 88.69 ms | 83.24–103.76 ms | 143.2 ms | 126.7 ms | 333.1 KB | 4,364 KB | 1.19× faster |
| **Nami** | **105.60 ms** | 96.92–118.07 ms | 135.2 ms | 94.7 ms | 14.1 KB | 7,600 KB | 1.00× |
| Python 3 | 503.07 ms | 503.07–503.07 ms | — | — | — | 12,768 KB | 4.76× slower |

Expected output: `3222190`

### 8. Cyclic Reference Graph (`ref type` + `weak`) — 1M pairs

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 12.79 ms | 11.84–15.77 ms | 140.1 ms | 133.6 ms | 14.1 KB | 1,772 KB | 1.76× faster |
| **Nami** | **22.55 ms** | 17.66–25.26 ms | 105.2 ms | 99.0 ms | 14.1 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 26.04 ms | 24.04–31.02 ms | 145.2 ms | 130.3 ms | 331.4 KB | 2,368 KB | 1.15× slower |
| Go | 48.10 ms | 43.13–49.92 ms | 141.4 ms | 52.9 ms | 1,551.1 KB | 7,932 KB | 2.13× slower |
| Python 3 | 481.83 ms | 472.53–608.44 ms | — | — | — | 10,008 KB | 21.37× slower |
| Node.js | 811.00 ms | 680.82–929.26 ms | — | — | — | 261,596 KB | 35.96× slower |

Expected output: `499999500000`

### 9. Dynamic Array Growth (`int[]` + `string[]` push/pop)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 5.32 ms | 4.88–8.43 ms | 132.3 ms | 144.1 ms | 333.2 KB | 5,328 KB | 1.06× faster |
| **Nami** | **5.63 ms** | 4.82–6.14 ms | 148.7 ms | 147.3 ms | 14.1 KB | 4,172 KB | 1.00× |
| C (GCC -O2) | 6.06 ms | 5.26–8.57 ms | 104.8 ms | 106.7 ms | 14.1 KB | 3,812 KB | 1.08× slower |
| Go | 14.96 ms | 13.97–16.99 ms | 171.7 ms | 56.2 ms | 1,551.1 KB | 9,436 KB | 2.66× slower |
| Node.js | 52.31 ms | 43.78–57.62 ms | — | — | — | 73,472 KB | 9.30× slower |
| Python 3 | 117.21 ms | 114.99–125.70 ms | — | — | — | 17,840 KB | 20.83× slower |

Expected output: `29287396`

### 10. Formatted String Stress Test (ARC) — 200K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **12.78 ms** | 11.50–16.58 ms | 109.8 ms | 150.9 ms | 14.1 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 31.91 ms | 29.79–43.11 ms | 147.1 ms | 170.4 ms | 331.9 KB | 2,360 KB | 2.50× slower |
| C (GCC -O2) | 36.72 ms | 33.45–40.10 ms | 105.7 ms | 87.5 ms | 14.1 KB | 1,836 KB | 2.87× slower |
| Node.js | 37.35 ms | 31.36–39.77 ms | — | — | — | 59,904 KB | 2.92× slower |
| Go | 39.61 ms | 27.68–48.93 ms | 154.3 ms | 71.1 ms | 1,559.1 KB | 7,432 KB | 3.10× slower |
| Python 3 | 58.64 ms | 55.40–59.67 ms | — | — | — | 9,760 KB | 4.59× slower |

Expected output: `Hello, Nami #199999!`

### 11. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **10.84 ms** | 9.73–12.19 ms | 148.3 ms | 149.7 ms | 14.1 KB | 1,900 KB | 1.00× |
| C (GCC -O2) | 13.68 ms | 12.78–15.87 ms | 83.7 ms | 87.4 ms | 14.1 KB | 1,900 KB | 1.26× slower |
| Rust (`-O`) | 14.40 ms | 12.97–16.45 ms | 129.4 ms | 115.8 ms | 354.9 KB | 2,316 KB | 1.33× slower |
| Go | 24.12 ms | 22.19–35.01 ms | 167.0 ms | 55.4 ms | 1,559.1 KB | 5,512 KB | 2.22× slower |
| Node.js | 47.40 ms | 46.05–50.24 ms | — | — | — | 61,048 KB | 4.37× slower |
| Python 3 | 68.03 ms | 67.96–73.89 ms | — | — | — | 10,040 KB | 6.27× slower |

Expected output: `099999:1869f:3.14`

### 12. Hash Map (`Map<string, int>`) — 200K insert/get/delete

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Go | 60.31 ms | 57.56–67.40 ms | 135.7 ms | 57.0 ms | 1,567.1 KB | 15,756 KB | 1.21× faster |
| **Nami** | **72.72 ms** | 69.62–75.67 ms | 188.4 ms | 165.4 ms | 18.1 KB | 16,924 KB | 1.00× |
| Rust (`-O`) | 75.80 ms | 71.92–97.55 ms | 264.7 ms | 222.1 ms | 346.0 KB | 18,512 KB | 1.04× slower |
| C (GCC -O2) | 99.52 ms | 94.78–105.76 ms | 126.0 ms | 151.8 ms | 14.1 KB | 25,864 KB | 1.37× slower |
| Node.js | 139.51 ms | 134.85–148.40 ms | — | — | — | 89,288 KB | 1.92× slower |
| Python 3 | 155.08 ms | 150.40–165.07 ms | — | — | — | 34,736 KB | 2.13× slower |

Expected output: `19999900000 100000`

### 13. Array + HOF (`filter`/`map`/`sum`) — 500K elements

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **2.56 ms** | 2.16–4.45 ms | 116.9 ms | 95.3 ms | 14.1 KB | 5,804 KB | 1.00× |
| Rust (`-O`) | 3.01 ms | 2.34–3.18 ms | 144.9 ms | 185.0 ms | 330.7 KB | 6,304 KB | 1.18× slower |
| C (GCC -O2) | 4.07 ms | 3.60–5.35 ms | 92.6 ms | 89.1 ms | 14.1 KB | 9,704 KB | 1.59× slower |
| Go | 7.64 ms | 7.11–9.31 ms | 179.2 ms | 110.6 ms | 1,551.1 KB | 10,108 KB | 2.99× slower |
| Node.js | 67.68 ms | 63.72–75.82 ms | — | — | — | 79,884 KB | 26.48× slower |
| Python 3 | 97.72 ms | 93.90–117.43 ms | — | — | — | 41,240 KB | 38.24× slower |

Expected output: `187499500000`

### 14. Regex Match & FindAll (POSIX ERE) — 5K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **6.99 ms** | 5.94–9.05 ms | 181.9 ms | 167.4 ms | 14.1 KB | 2,028 KB | 1.00× |
| Python 3 | 28.35 ms | 27.90–31.40 ms | — | — | — | 11,356 KB | 4.05× slower |
| Node.js | 32.18 ms | 29.22–36.77 ms | — | — | — | 55,836 KB | 4.60× slower |
| Go | 45.06 ms | 42.59–46.27 ms | 158.1 ms | 56.5 ms | 1,855.8 KB | 8,000 KB | 6.44× slower |
| C (GCC -O2) | 67.52 ms | 65.18–84.51 ms | 124.8 ms | 145.2 ms | 14.1 KB | 2,028 KB | 9.66× slower |
| Rust (`regex`) | 256.44 ms | 232.67–355.48 ms | 28.2 ms | 16.9 ms | 2,035.8 KB | 3,900 KB | 36.67× slower |

Expected output: `5000 315000`

### 15. JSON Dynamic (`parseJSON` / `toJSON`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 36.92 ms | 33.50–40.86 ms | 166.0 ms | 165.4 ms | 14.1 KB | 1,900 KB | 1.00× faster |
| **Nami** | **37.00 ms** | 34.56–43.22 ms | 116.1 ms | 111.2 ms | 26.1 KB | 1,900 KB | 1.00× |
| Rust (`serde_json`) | 40.23 ms | 38.10–41.86 ms | 29.0 ms | 18.7 ms | 401.5 KB | 2,460 KB | 1.09× slower |
| Node.js | 91.03 ms | 83.20–120.14 ms | — | — | — | 55,464 KB | 2.46× slower |
| Go | 264.36 ms | 243.34–290.08 ms | 176.0 ms | 61.7 ms | 1,925.7 KB | 8,112 KB | 7.15× slower |
| Python 3 | 274.72 ms | 271.63–289.43 ms | — | — | — | 11,456 KB | 7.43× slower |

Expected output: `2250000 103`

### 16. JSON Typed (`decodeJSON<T>` / `encodeJSON`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 15.13 ms | 13.06–18.29 ms | 142.5 ms | 141.8 ms | 14.1 KB | 1,964 KB | 1.43× faster |
| Rust (`serde`) | 19.81 ms | 17.75–22.36 ms | 35.1 ms | 19.1 ms | 432.8 KB | 2,496 KB | 1.09× faster |
| **Nami** | **21.66 ms** | 19.07–24.87 ms | 436.3 ms | 434.2 ms | 42.1 KB | 1,768 KB | 1.00× |
| Node.js | 91.84 ms | 85.58–102.05 ms | — | — | — | 55,492 KB | 4.24× slower |
| Go | 136.19 ms | 133.18–162.91 ms | 202.1 ms | 72.9 ms | 1,925.7 KB | 7,976 KB | 6.29× slower |
| Python 3 | 281.61 ms | 269.36–300.21 ms | — | — | — | 11,448 KB | 13.00× slower |

Expected output: `2250000 103`

### 17. File I/O Line Scan (`50 MB` file)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 37.13 ms | 34.45–43.00 ms | 117.3 ms | 115.4 ms | 14.1 KB | 52,716 KB | 1.29× faster |
| Rust (`-O`) | 42.91 ms | 39.77–46.59 ms | 203.2 ms | 193.8 ms | 334.8 KB | 53,548 KB | 1.11× faster |
| **Nami** | **47.78 ms** | 37.97–51.23 ms | 124.0 ms | 113.2 ms | 14.1 KB | 52,844 KB | 1.00× |
| Go | 75.74 ms | 72.74–87.29 ms | 188.8 ms | 71.7 ms | 1,655.8 KB | 105,576 KB | 1.59× slower |
| Node.js | 160.27 ms | 153.19–169.75 ms | — | — | — | 155,236 KB | 3.35× slower |
| Python 3 | 223.80 ms | 203.62–238.86 ms | — | — | — | 141,028 KB | 4.68× slower |

Expected output: `48553 51943250`

### 18. Async Task Fan-Out (`Promise<T>` / goroutine) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **0.71 ms** | 0.67–0.95 ms | 96.0 ms | 98.3 ms | 14.1 KB | 1,772 KB | 1.00× |
| Go | 36.61 ms | 36.08–66.15 ms | 154.3 ms | 66.0 ms | 1,551.1 KB | 4,348 KB | 51.54× slower |
| Node.js | 37.12 ms | 35.18–41.38 ms | — | — | — | 55,620 KB | 52.26× slower |
| Python 3 | 64.42 ms | 63.90–66.61 ms | — | — | — | 20,260 KB | 90.70× slower |

Expected output: `4799734`

### 19. Mixed Async I/O + CPU (`readFileAsync` + `sleepAsync`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Go | 19.59 ms | 18.49–20.03 ms | 153.3 ms | 63.4 ms | 1,655.8 KB | 6,888 KB | 1.24× faster |
| **Nami** | **24.26 ms** | 23.66–25.06 ms | 238.8 ms | 169.7 ms | 18.1 KB | 12,148 KB | 1.00× |
| Node.js | 42.91 ms | 41.74–45.82 ms | — | — | — | 65,220 KB | 1.77× slower |
| Python 3 | 168.67 ms | 151.31–170.59 ms | — | — | — | 31,180 KB | 6.95× slower |

Expected output: `8388444 95999621`

### 20. HTTP Plaintext Server (`wrk -t2 -c16 -d3s`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| **Nami** | **34,165.8** | 7.34ms | 2,244 KB | 22.1 KB | sock_err=16 |
| C (POSIX) | 33,342.7 | 0.99ms | 1,760 KB | 14.1 KB | ok |
| Go | 27,171.3 | 1.49ms | 14,676 KB | 5,694.2 KB | ok |
| Node.js | 19,603.9 | 4.16ms | 76,240 KB | — | ok |
| Python 3 | 1,550.3 | 622.36ms | 22,824 KB | — | ok |

### 21. HTTP JSON Echo Server (`wrk -t2 -c16 -d3s`, POST `/echo`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| **Nami** | **29,060.6** | 1.30ms | 15,156 KB | 38.1 KB | ok |
| Go | 20,300.7 | 3.31ms | 15,296 KB | 5,971.8 KB | ok |
| Node.js | 13,269.0 | 8.54ms | 77,896 KB | — | ok |
| Python 3 | 1,491.7 | 707.43ms | 22,956 KB | — | ok |

## Reproducing

```bash
python3 benchmarks/run.py                      # run all suites
python3 benchmarks/run.py --runs 7 --write-docs
python3 benchmarks/run.py sieve matmul nbody   # run specific suites
```
