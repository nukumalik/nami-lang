# Benchmarks

Reproducible head-to-head benchmarks comparing **Nami (`-O2`)** against **C (GCC `-O2`)**, **Rust (`-O` / `serde_json`)**, **Go**, **Node.js**, and **Python 3**.

All benchmark sources and the automated runner live in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component | Spec |
|---|---|
| OS | Linux `6.18.33.2-microsoft-standard-WSL2` (`x86_64`) |
| CPU | 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (4 vCPUs) |
| Nami | `nami v0.2.0` → ISO C11 → `cc -O2 -std=c11` |
| C | `cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0` (`-O2 -std=c11 -lm`) |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)` (`-O` / `cargo build --release`) |
| Go | `go version go1.26.8 linux/amd64` |
| Node.js | `v24.21.0` |
| Python | `Python 3.14.4` |
| HTTP load gen | `wrk debian/4.1.0-4build3 [epoll] Copyright (C) 2012 Will Glozer` |

## Methodology & Fair Play

- Automated via `python3 benchmarks/run.py --runs 5`.
- Warm-ups: **2** for Node.js, **1** for native binaries & Python (>1 run). Timed runs: **5** for native, **3–5** for Node.js, **1–3** for slow Python loops.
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
| C (GCC -O2) | 0.50 ms | 0.45–0.55 ms | 55.4 ms | 56.1 ms | 14.1 KB | 1,644 KB | 1.02× faster |
| **Nami (`--release -O2`)** | **0.51 ms** | 0.46–0.60 ms | 67.3 ms | 66.3 ms | 14.1 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 0.61 ms | 0.53–0.80 ms | 82.9 ms | 80.2 ms | 329.3 KB | 2,208 KB | 1.20× slower |
| Go | 1.07 ms | 1.00–1.22 ms | 121.8 ms | 46.9 ms | 1,551.1 KB | 1,916 KB | 2.09× slower |
| Python 3 | 9.27 ms | 9.14–10.77 ms | — | — | — | 9,832 KB | 18.15× slower |
| Node.js | 21.85 ms | 20.45–23.82 ms | — | — | — | 47,016 KB | 42.78× slower |

Expected output: `hello`

### 1. Recursive Fibonacci — `fib(40)`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 130.88 ms | 128.59–136.78 ms | 80.5 ms | 77.6 ms | 14.1 KB | 1,772 KB | 1.05× faster |
| **Nami (`--release -O2`)** | **137.81 ms** | 132.76–140.21 ms | 86.1 ms | 89.1 ms | 14.1 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 222.24 ms | 220.63–232.18 ms | 88.0 ms | 85.8 ms | 329.8 KB | 2,236 KB | 1.61× slower |
| Go | 428.72 ms | 424.99–431.41 ms | 118.8 ms | 43.8 ms | 1,551.1 KB | 1,916 KB | 3.11× slower |
| Node.js | 1,007.62 ms | 942.64–1,089.86 ms | — | — | — | 53,036 KB | 7.31× slower |
| Python 3 | 9,223.52 ms | 9,223.52–9,223.52 ms | — | — | — | 9,788 KB | 66.93× slower |

Expected output: `102334155`

### 2. Tight Numeric Loop — 100M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 103.55 ms | 95.26–126.95 ms | 100.4 ms | 123.9 ms | 329.9 KB | 2,220 KB | 1.05× faster |
| **Nami (`--release -O2`)** | **109.13 ms** | 108.06–113.97 ms | 82.3 ms | 77.4 ms | 14.1 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 110.92 ms | 108.98–112.19 ms | 61.6 ms | 57.8 ms | 14.1 KB | 1,836 KB | 1.02× slower |
| Go | 130.65 ms | 128.31–136.23 ms | 126.5 ms | 45.9 ms | 1,551.1 KB | 1,916 KB | 1.20× slower |
| Node.js | 239.65 ms | 234.93–251.76 ms | — | — | — | 53,432 KB | 2.20× slower |
| Python 3 | 9,021.36 ms | 9,021.36–9,021.36 ms | — | — | — | 9,796 KB | 82.67× slower |

Expected output: `4799999608`

### 3. Primitive `switch` Dispatch — 2M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 1.19 ms | 1.08–1.37 ms | 91.0 ms | 91.6 ms | 329.8 KB | 2,236 KB | 1.35× faster |
| **Nami (`--release -O2`)** | **1.61 ms** | 1.56–1.71 ms | 76.4 ms | 72.5 ms | 14.1 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 1.63 ms | 1.60–1.90 ms | 69.7 ms | 63.4 ms | 14.1 KB | 1,772 KB | 1.01× slower |
| Go | 4.50 ms | 4.02–4.81 ms | 127.5 ms | 47.1 ms | 1,551.1 KB | 2,044 KB | 2.80× slower |
| Node.js | 31.06 ms | 29.77–31.69 ms | — | — | — | 53,596 KB | 19.35× slower |
| Python 3 | 233.38 ms | 229.07–245.15 ms | — | — | — | 9,972 KB | 145.34× slower |

Expected output: `31000000`

### 4. Sieve of Eratosthenes — `n = 1,000,000`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 6.80 ms | 6.24–8.20 ms | 107.4 ms | 103.8 ms | 330.5 KB | 10,124 KB | 1.43× faster |
| C (GCC -O2) | 7.27 ms | 6.87–9.51 ms | 74.0 ms | 68.0 ms | 14.1 KB | 9,160 KB | 1.34× faster |
| Go | 9.43 ms | 8.73–10.16 ms | 119.5 ms | 44.0 ms | 1,559.1 KB | 10,248 KB | 1.03× faster |
| **Nami (`--release -O2`)** | **9.71 ms** | 8.24–12.28 ms | 98.9 ms | 121.5 ms | 14.1 KB | 9,580 KB | 1.00× |
| Node.js | 43.07 ms | 39.69–51.86 ms | — | — | — | 61,908 KB | 4.44× slower |
| Python 3 | 169.32 ms | 156.96–200.26 ms | — | — | — | 17,432 KB | 17.45× slower |

Expected output: `78498 999983`

### 5. N-Body Floating-Point Simulation — 100K steps

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 5.65 ms | 5.55–6.36 ms | 94.6 ms | 104.9 ms | 14.1 KB | 1,900 KB | 1.06× faster |
| **Nami (`--release -O2`)** | **5.97 ms** | 5.58–6.08 ms | 126.8 ms | 122.4 ms | 14.1 KB | 1,900 KB | 1.00× |
| Rust (`-O`) | 5.98 ms | 5.66–6.36 ms | 107.8 ms | 108.6 ms | 354.8 KB | 2,352 KB | 1.00× slower |
| Go | 8.21 ms | 7.83–9.85 ms | 119.9 ms | 49.8 ms | 1,559.1 KB | 2,056 KB | 1.37× slower |
| Node.js | 39.44 ms | 37.34–42.36 ms | — | — | — | 55,768 KB | 6.61× slower |
| Python 3 | 1,100.06 ms | 1,100.06–1,100.06 ms | — | — | — | 10,412 KB | 184.29× slower |

Expected output: `-0.169069`

### 6. Dense Matrix Multiply (`200×200`, `float64`, `ikj`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 2.79 ms | 2.62–3.00 ms | 71.8 ms | 72.5 ms | 14.1 KB | 2,372 KB | 1.93× faster |
| Rust (`-O`) | 2.83 ms | 2.71–3.28 ms | 129.9 ms | 106.8 ms | 353.2 KB | 3,216 KB | 1.90× faster |
| **Nami (`--release -O2`)** | **5.38 ms** | 5.12–5.55 ms | 142.4 ms | 130.4 ms | 14.1 KB | 3,036 KB | 1.00× |
| Go | 6.88 ms | 6.07–7.03 ms | 123.6 ms | 47.1 ms | 1,559.1 KB | 3,080 KB | 1.28× slower |
| Node.js | 47.39 ms | 46.83–49.23 ms | — | — | — | 56,900 KB | 8.81× slower |
| Python 3 | 949.46 ms | 949.46–949.46 ms | — | — | — | 14,716 KB | 176.54× slower |

Expected output: `1960200.0000`

### 7. Binary Trees Allocation Stress (CLBG, depth 14)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 67.63 ms | 66.80–69.07 ms | 118.3 ms | 117.9 ms | 18.1 KB | 3,884 KB | 1.29× faster |
| Rust (`-O`) | 82.19 ms | 80.39–85.46 ms | 121.0 ms | 187.1 ms | 333.1 KB | 4,128 KB | 1.06× faster |
| Node.js | 85.51 ms | 82.36–90.40 ms | — | — | — | 70,824 KB | 1.02× faster |
| **Nami (`--release -O2`)** | **87.30 ms** | 86.76–87.66 ms | 561.3 ms | 524.5 ms | 50.1 KB | 7,596 KB | 1.00× |
| Go | 88.00 ms | 80.78–91.20 ms | 126.7 ms | 48.0 ms | 1,551.1 KB | 8,060 KB | 1.01× slower |
| Python 3 | 469.85 ms | 469.85–469.85 ms | — | — | — | 12,720 KB | 5.38× slower |

Expected output: `3222190`

### 8. Cyclic Reference Graph (`ref type` + `weak`) — 1M pairs

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami (`--release -O2`)** | **13.32 ms** | 12.72–17.49 ms | 114.9 ms | 112.3 ms | 14.1 KB | 1,772 KB | 1.00× |
| C (GCC -O2) | 14.09 ms | 13.57–14.57 ms | 120.9 ms | 113.5 ms | 14.1 KB | 1,768 KB | 1.06× slower |
| Rust (`-O`) | 27.27 ms | 25.84–31.49 ms | 112.0 ms | 129.2 ms | 331.4 KB | 2,368 KB | 2.05× slower |
| Go | 50.56 ms | 48.44–52.95 ms | 144.4 ms | 50.0 ms | 1,551.1 KB | 7,804 KB | 3.80× slower |
| Python 3 | 459.48 ms | 432.99–460.07 ms | — | — | — | 10,084 KB | 34.50× slower |
| Node.js | 620.22 ms | 535.54–836.90 ms | — | — | — | 262,452 KB | 46.56× slower |

Expected output: `499999500000`

### 9. Dynamic Array Growth (`int[]` + `string[]` push/pop)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 5.25 ms | 5.13–5.52 ms | 125.3 ms | 118.5 ms | 333.2 KB | 5,448 KB | 1.04× faster |
| **Nami (`--release -O2`)** | **5.48 ms** | 5.15–5.50 ms | 109.3 ms | 109.0 ms | 14.1 KB | 4,196 KB | 1.00× |
| C (GCC -O2) | 5.72 ms | 5.48–5.97 ms | 93.6 ms | 82.2 ms | 14.1 KB | 3,796 KB | 1.05× slower |
| Go | 15.15 ms | 15.00–16.42 ms | 134.7 ms | 47.1 ms | 1,551.1 KB | 8,900 KB | 2.77× slower |
| Node.js | 44.73 ms | 42.77–45.91 ms | — | — | — | 73,160 KB | 8.17× slower |
| Python 3 | 102.97 ms | 99.46–105.56 ms | — | — | — | 17,852 KB | 18.80× slower |

Expected output: `29287396`

### 10. Formatted String Stress Test (ARC) — 200K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami (`--release -O2`)** | **11.53 ms** | 10.85–11.73 ms | 103.0 ms | 101.7 ms | 14.1 KB | 1,772 KB | 1.00× |
| Rust (`-O`) | 26.36 ms | 25.80–27.60 ms | 105.8 ms | 112.9 ms | 331.9 KB | 2,348 KB | 2.29× slower |
| Go | 32.19 ms | 31.08–33.66 ms | 146.6 ms | 51.2 ms | 1,559.1 KB | 6,792 KB | 2.79× slower |
| Node.js | 34.97 ms | 33.68–35.62 ms | — | — | — | 59,976 KB | 3.03× slower |
| C (GCC -O2) | 35.23 ms | 33.88–38.51 ms | 68.1 ms | 68.2 ms | 14.1 KB | 1,772 KB | 3.05× slower |
| Python 3 | 55.82 ms | 53.28–57.26 ms | — | — | — | 9,852 KB | 4.84× slower |

Expected output: `Hello, Nami #199999!`

### 11. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami (`--release -O2`)** | **10.42 ms** | 10.15–11.09 ms | 94.7 ms | 91.7 ms | 14.1 KB | 1,900 KB | 1.00× |
| Rust (`-O`) | 17.13 ms | 16.85–20.77 ms | 148.7 ms | 137.7 ms | 354.9 KB | 2,356 KB | 1.64× slower |
| C (GCC -O2) | 17.20 ms | 15.20–22.84 ms | 58.5 ms | 64.2 ms | 14.1 KB | 1,964 KB | 1.65× slower |
| Go | 26.15 ms | 25.84–27.27 ms | 137.7 ms | 51.9 ms | 1,559.1 KB | 5,640 KB | 2.51× slower |
| Node.js | 48.63 ms | 43.34–49.65 ms | — | — | — | 61,096 KB | 4.67× slower |
| Python 3 | 67.31 ms | 66.84–67.40 ms | — | — | — | 10,172 KB | 6.46× slower |

Expected output: `099999:1869f:3.14`

### 12. Hash Map (`Map<string, int>`) — 200K insert/get/delete

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami (`--release -O2`)** | **62.10 ms** | 61.46–67.22 ms | 155.6 ms | 156.2 ms | 18.1 KB | 17,024 KB | 1.00× |
| Go | 62.90 ms | 57.87–67.12 ms | 145.0 ms | 51.8 ms | 1,567.1 KB | 15,568 KB | 1.01× slower |
| Rust (`-O`) | 85.69 ms | 80.52–106.62 ms | 213.3 ms | 222.3 ms | 346.0 KB | 18,636 KB | 1.38× slower |
| C (GCC -O2) | 87.65 ms | 83.99–90.31 ms | 104.2 ms | 97.7 ms | 14.1 KB | 25,864 KB | 1.41× slower |
| Node.js | 133.16 ms | 125.73–146.18 ms | — | — | — | 89,312 KB | 2.14× slower |
| Python 3 | 148.92 ms | 145.04–155.41 ms | — | — | — | 34,772 KB | 2.40× slower |

Expected output: `19999900000 100000`

### 13. Array + HOF (`filter`/`map`/`sum`) — 500K elements

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami (`--release -O2`)** | **2.10 ms** | 2.00–2.50 ms | 83.2 ms | 89.7 ms | 14.1 KB | 5,804 KB | 1.00× |
| Rust (`-O`) | 2.88 ms | 2.70–3.52 ms | 131.2 ms | 133.4 ms | 330.7 KB | 6,284 KB | 1.37× slower |
| C (GCC -O2) | 4.73 ms | 4.11–5.44 ms | 79.7 ms | 104.0 ms | 14.1 KB | 9,640 KB | 2.25× slower |
| Go | 6.42 ms | 6.01–7.83 ms | 123.8 ms | 49.8 ms | 1,551.1 KB | 10,236 KB | 3.05× slower |
| Node.js | 56.20 ms | 54.61–56.74 ms | — | — | — | 80,060 KB | 26.74× slower |
| Python 3 | 86.15 ms | 83.54–93.71 ms | — | — | — | 41,204 KB | 41.00× slower |

Expected output: `187499500000`

### 14. Regex Match & FindAll (POSIX ERE) — 5K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami (`--release -O2`)** | **10.73 ms** | 9.95–11.31 ms | 292.4 ms | 293.2 ms | 14.1 KB | 2,028 KB | 1.00× |
| Python 3 | 42.04 ms | 30.30–58.13 ms | — | — | — | 11,420 KB | 3.92× slower |
| Node.js | 47.17 ms | 39.79–48.96 ms | — | — | — | 55,872 KB | 4.40× slower |
| Go | 64.56 ms | 55.51–91.63 ms | 233.4 ms | 73.1 ms | 1,855.8 KB | 7,844 KB | 6.02× slower |
| C (GCC -O2) | 95.46 ms | 92.50–101.94 ms | 168.5 ms | 143.1 ms | 14.1 KB | 2,092 KB | 8.90× slower |
| Rust (`regex`) | 257.75 ms | 242.81–305.54 ms | 17162.5 ms | 25.2 ms | 2,035.8 KB | 3,940 KB | 24.03× slower |

Expected output: `5000 315000`

### 15. JSON Dynamic (`parseJSON` / `toJSON`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 35.60 ms | 35.36–36.86 ms | 124.8 ms | 124.5 ms | 14.1 KB | 1,900 KB | 1.02× faster |
| **Nami (`--release -O2`)** | **36.39 ms** | 35.93–38.30 ms | 92.7 ms | 91.1 ms | 26.1 KB | 1,900 KB | 1.00× |
| Rust (`serde_json`) | 38.83 ms | 38.24–43.33 ms | 30.5 ms | 16.6 ms | 401.5 KB | 2,512 KB | 1.07× slower |
| Node.js | 82.37 ms | 81.44–86.25 ms | — | — | — | 55,628 KB | 2.26× slower |
| Go | 252.46 ms | 236.08–290.27 ms | 136.5 ms | 48.2 ms | 1,925.7 KB | 8,240 KB | 6.94× slower |
| Python 3 | 259.68 ms | 257.19–270.17 ms | — | — | — | 11,424 KB | 7.14× slower |

Expected output: `2250000 103`

### 16. JSON Typed (`decodeJSON<T>` / `encodeJSON`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 14.44 ms | 13.72–18.28 ms | 116.6 ms | 153.8 ms | 14.1 KB | 1,960 KB | 3.64× faster |
| Rust (`serde`) | 20.81 ms | 18.86–24.98 ms | 5921.6 ms | 29.4 ms | 432.8 KB | 2,532 KB | 2.52× faster |
| **Nami (`--release -O2`)** | **52.51 ms** | 51.49–56.25 ms | 232.7 ms | 218.6 ms | 30.1 KB | 1,900 KB | 1.00× |
| Node.js | 92.50 ms | 86.47–109.53 ms | — | — | — | 55,236 KB | 1.76× slower |
| Go | 167.79 ms | 134.20–182.44 ms | 237.6 ms | 56.0 ms | 1,925.7 KB | 8,112 KB | 3.20× slower |
| Python 3 | 287.49 ms | 282.66–290.80 ms | — | — | — | 11,448 KB | 5.48× slower |

Expected output: `2250000 103`

### 17. File I/O Line Scan (`50 MB` file)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 38.67 ms | 36.60–40.53 ms | 76.0 ms | 76.4 ms | 14.1 KB | 52,716 KB | 1.84× faster |
| Rust (`-O`) | 39.79 ms | 39.03–39.91 ms | 164.2 ms | 162.5 ms | 334.8 KB | 53,444 KB | 1.78× faster |
| Go | 67.85 ms | 66.99–76.40 ms | 124.2 ms | 46.8 ms | 1,655.8 KB | 105,064 KB | 1.05× faster |
| **Nami (`--release -O2`)** | **71.00 ms** | 69.32–73.81 ms | 122.1 ms | 116.1 ms | 14.1 KB | 121,192 KB | 1.00× |
| Node.js | 164.69 ms | 151.12–176.26 ms | — | — | — | 154,844 KB | 2.32× slower |
| Python 3 | 183.68 ms | 179.61–187.91 ms | — | — | — | 141,016 KB | 2.59× slower |

Expected output: `48553 51943250`

### 18. Async Task Fan-Out (`Promise<T>` / goroutine) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami (`--release -O2`)** | **0.65 ms** | 0.64–0.85 ms | 77.0 ms | 77.0 ms | 14.1 KB | 1,772 KB | 1.00× |
| Node.js | 34.01 ms | 32.31–35.86 ms | — | — | — | 55,432 KB | 52.48× slower |
| Go | 42.25 ms | 41.95–44.04 ms | 122.0 ms | 55.9 ms | 1,551.1 KB | 4,604 KB | 65.19× slower |
| Python 3 | 61.79 ms | 59.64–62.57 ms | — | — | — | 20,280 KB | 95.33× slower |

Expected output: `4799734`

### 19. Mixed Async I/O + CPU (`readFileAsync` + `sleepAsync`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Go | 17.67 ms | 17.32–21.04 ms | 123.9 ms | 45.2 ms | 1,655.8 KB | 10,728 KB | 1.29× faster |
| **Nami (`--release -O2`)** | **22.87 ms** | 22.19–23.55 ms | 138.6 ms | 139.8 ms | 18.1 KB | 12,020 KB | 1.00× |
| Node.js | 40.60 ms | 39.18–42.89 ms | — | — | — | 65,300 KB | 1.78× slower |
| Python 3 | 155.63 ms | 152.41–159.08 ms | — | — | — | 33,236 KB | 6.81× slower |

Expected output: `8388444 95999621`

### 20. HTTP Plaintext Server (`wrk -t2 -c16 -d3s`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| C (POSIX) | 37,887.2 | 6.48ms | 1,760 KB | 14.1 KB | ok |
| **Nami (`--release -O2`)** | **36,520.5** | 6.41ms | 2,244 KB | 22.1 KB | ok |
| Go | 32,176.5 | 3.86ms | 14,836 KB | 5,694.2 KB | sock_err=16 |
| Node.js | 24,414.8 | 9.42ms | 79,628 KB | — | ok |
| Python 3 | 1,664.2 | 208.79ms | 20,192 KB | — | ok |

### 21. HTTP JSON Echo Server (`wrk -t2 -c16 -d3s`, POST `/echo`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| **Nami (`--release -O2`)** | **33,005.8** | 4.02ms | 16,792 KB | 38.1 KB | ok |
| Go | 20,349.0 | 5.81ms | 15,228 KB | 5,971.8 KB | ok |
| Node.js | 15,711.9 | 2.67ms | 77,028 KB | — | ok |
| Python 3 | 1,437.2 | 1.36s | 23,144 KB | — | ok |

## Reproducing

```bash
python3 benchmarks/run.py                      # run all suites
python3 benchmarks/run.py --runs 7 --write-docs
python3 benchmarks/run.py sieve matmul nbody   # run specific suites
```
