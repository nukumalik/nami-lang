# Benchmarks

Reproducible head-to-head benchmarks comparing **Nami** against **C (GCC `-O2`)**, **Rust (`-O` / `serde_json`)**, **Go**, **Node.js**, and **Python 3**.

All benchmark sources and the automated runner live in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component | Spec |
|---|---|
| OS | Linux `7.0.0-1024-azure` (`x86_64`) |
| CPU | AMD EPYC 9V74 80-Core Processor (2 vCPUs) |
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
  - `regex_match`: Measures repeated matching rather than pattern compilation. Nami uses a thread-local (`NAMI_TLS`) 16-slot LRU cache with a growable ASCII Lazy DFA (16→256 states) and Pike VM confirmation for exact leftmost-first semantics (`atexit` cleanup); Python uses its internal `re` cache; Rust, Go, C, and Node.js hoist the compiled regex outside the loop.
  - `async_spawn_100k`: Nami lowers straight-line `async function`s containing `await sleepAsync(0)` into a stackless C11 coroutine state machine (`switch (_f->state)`) driven by a single-threaded cooperative FIFO microtask queue (zero mutex, zero OS thread wakeup, safe for non-atomic ARC). Blocking I/O (`readFileAsync`, `sleepAsync(ms > 0)`) still runs on the OS worker pool with job freelisting. Go spawns goroutines over a channel and Node.js/Python schedule tasks on their event loops.
  - `http_plaintext` / `http_json_echo`: Nami uses a single-threaded non-blocking HTTP/1.1 keep-alive event loop (`epoll` on Linux, `kqueue` on macOS/BSD up to 65,536 fds, `WSAPoll`/`poll` fallback on Windows; safe for non-atomic ARC, 1,000 req/conn, 5s idle timeout). The C plaintext server also uses non-blocking `poll()` keep-alive.
  - `crypto`: Node (`node:crypto` OpenSSL), Python (`hashlib` OpenSSL), and Go (`crypto/sha256`) use assembly / SHA-NI hardware acceleration, whereas Nami `std/crypto` is pure portable ISO C11 scalar.
  - `bitwise_u64`: FNV-1a 64-bit hash loop. Node.js uses `BigInt` (JS `number` only has 53-bit integer precision), and every language prints the final checksum to prevent dead-code elimination.
- Outputs are verified to match identically across all languages.

## Results Summary

### 0. Tooling & Footprint — Cold Startup (`hello_world`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 0.58 ms | 0.56–0.65 ms | 34.7 ms | 34.3 ms | 14.1 KB | 1,416 KB | 1.01× faster |
| **Nami** | **0.58 ms** | 0.57–0.65 ms | 932.8 ms | 19.5 ms | 14.1 KB | 1,544 KB | 1.00× |
| Rust (`-O`) | 0.75 ms | 0.73–0.83 ms | 51.3 ms | 54.2 ms | 329.4 KB | 2,256 KB | 1.29× slower |
| Go | 1.32 ms | 1.20–1.50 ms | 11124.8 ms | 45.7 ms | 1,555.4 KB | 1,872 KB | 2.26× slower |
| Python 3 | 10.97 ms | 10.68–11.20 ms | — | — | — | 9,300 KB | 18.76× slower |
| Node.js | 26.34 ms | 25.54–344.04 ms | — | — | — | 44,820 KB | 45.05× slower |

Expected output: `hello`

### 1. Recursive Fibonacci — `fib(40)`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **132.76 ms** | 132.16–133.96 ms | 520.9 ms | 18.2 ms | 14.1 KB | 1,520 KB | 1.00× |
| C (GCC -O2) | 133.32 ms | 133.14–135.02 ms | 57.7 ms | 57.3 ms | 14.1 KB | 1,544 KB | 1.00× slower |
| Rust (`-O`) | 272.03 ms | 271.06–281.20 ms | 55.7 ms | 55.2 ms | 329.9 KB | 2,284 KB | 2.05× slower |
| Go | 515.80 ms | 515.28–517.81 ms | 145.3 ms | 45.0 ms | 1,555.4 KB | 1,936 KB | 3.89× slower |
| Node.js | 1,026.80 ms | 1,025.11–1,030.54 ms | — | — | — | 50,596 KB | 7.73× slower |
| Python 3 | 8,453.81 ms | 8,453.81–8,453.81 ms | — | — | — | 9,308 KB | 63.68× slower |

Expected output: `102334155`

### 2. Tight Numeric Loop — 100M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 88.49 ms | 88.38–89.12 ms | 38.9 ms | 37.2 ms | 14.1 KB | 1,544 KB | 1.00× faster |
| **Nami** | **88.52 ms** | 88.06–89.11 ms | 67.4 ms | 19.9 ms | 14.1 KB | 1,544 KB | 1.00× |
| Go | 110.47 ms | 106.54–111.08 ms | 150.9 ms | 47.9 ms | 1,555.4 KB | 2,056 KB | 1.25× slower |
| Rust (`-O`) | 124.25 ms | 124.13–124.93 ms | 59.5 ms | 59.8 ms | 330.0 KB | 2,140 KB | 1.40× slower |
| Node.js | 166.71 ms | 166.51–168.33 ms | — | — | — | 51,516 KB | 1.88× slower |
| Python 3 | 8,818.47 ms | 8,818.47–8,818.47 ms | — | — | — | 9,312 KB | 99.62× slower |

Expected output: `4799999608`

### 3. Primitive `switch` Dispatch — 2M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 1.27 ms | 1.21–1.43 ms | 58.6 ms | 58.4 ms | 329.9 KB | 2,192 KB | 1.39× faster |
| C (GCC -O2) | 1.76 ms | 1.73–1.80 ms | 39.8 ms | 40.1 ms | 14.1 KB | 1,540 KB | 1.01× faster |
| **Nami** | **1.77 ms** | 1.73–1.81 ms | 118.2 ms | 20.2 ms | 14.1 KB | 1,540 KB | 1.00× |
| Go | 4.06 ms | 3.99–4.42 ms | 150.3 ms | 45.7 ms | 1,555.4 KB | 1,872 KB | 2.29× slower |
| Node.js | 32.30 ms | 31.72–34.60 ms | — | — | — | 51,264 KB | 18.21× slower |
| Python 3 | 222.43 ms | 218.60–239.62 ms | — | — | — | 9,716 KB | 125.41× slower |

Expected output: `31000000`

### 4. Sieve of Eratosthenes — `n = 1,000,000`

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 5.47 ms | 5.36–5.69 ms | 75.5 ms | 75.0 ms | 330.6 KB | 9,860 KB | 1.19× faster |
| C (GCC -O2) | 6.13 ms | 5.99–6.22 ms | 66.1 ms | 45.4 ms | 14.1 KB | 9,072 KB | 1.06× faster |
| **Nami** | **6.49 ms** | 6.39–6.65 ms | 174.9 ms | 19.0 ms | 14.1 KB | 9,480 KB | 1.00× |
| Go | 7.96 ms | 7.44–9.30 ms | 149.7 ms | 43.8 ms | 1,563.4 KB | 10,132 KB | 1.23× slower |
| Node.js | 41.06 ms | 40.89–42.05 ms | — | — | — | 59,496 KB | 6.33× slower |
| Python 3 | 136.42 ms | 135.55–137.39 ms | — | — | — | 16,956 KB | 21.02× slower |

Expected output: `78498 999983`

### 5. N-Body Floating-Point Simulation — 100K steps

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **7.73 ms** | 7.73–7.78 ms | 732.3 ms | 19.3 ms | 14.1 KB | 1,544 KB | 1.00× |
| C (GCC -O2) | 7.78 ms | 7.75–7.80 ms | 67.7 ms | 67.6 ms | 14.1 KB | 1,588 KB | 1.01× slower |
| Rust (`-O`) | 7.81 ms | 7.78–7.90 ms | 77.5 ms | 75.2 ms | 354.9 KB | 2,256 KB | 1.01× slower |
| Go | 8.21 ms | 7.96–8.67 ms | 152.5 ms | 45.9 ms | 1,563.4 KB | 2,068 KB | 1.06× slower |
| Node.js | 40.66 ms | 40.47–44.60 ms | — | — | — | 53,532 KB | 5.26× slower |
| Python 3 | 1,070.94 ms | 1,070.94–1,070.94 ms | — | — | — | 10,068 KB | 138.54× slower |

Expected output: `-0.169069`

### 6. Dense Matrix Multiply (`200×200`, `float64`, `ikj`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 2.15 ms | 2.14–2.23 ms | 100.4 ms | 50.3 ms | 14.1 KB | 2,288 KB | 1.06× faster |
| **Nami** | **2.29 ms** | 2.27–2.34 ms | 123.6 ms | 18.8 ms | 14.1 KB | 2,680 KB | 1.00× |
| Rust (`-O`) | 2.60 ms | 2.57–2.61 ms | 75.0 ms | 74.8 ms | 353.4 KB | 3,036 KB | 1.13× slower |
| Go | 7.10 ms | 6.93–7.19 ms | 142.5 ms | 44.1 ms | 1,563.4 KB | 2,904 KB | 3.10× slower |
| Node.js | 44.29 ms | 43.30–46.81 ms | — | — | — | 54,704 KB | 19.33× slower |
| Python 3 | 991.65 ms | 991.65–991.65 ms | — | — | — | 14,368 KB | 432.71× slower |

Expected output: `1960200.0000`

### 7. Binary Trees Allocation Stress (CLBG, depth 14)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **47.73 ms** | 47.01–48.79 ms | 90.2 ms | 18.4 ms | 14.2 KB | 7,684 KB | 1.00× |
| C (GCC -O2) | 67.08 ms | 66.31–67.95 ms | 98.8 ms | 93.3 ms | 18.1 KB | 3,596 KB | 1.41× slower |
| Go | 75.85 ms | 75.19–77.17 ms | 148.2 ms | 44.5 ms | 1,555.4 KB | 7,200 KB | 1.59× slower |
| Node.js | 81.14 ms | 77.52–105.08 ms | — | — | — | 69,076 KB | 1.70× slower |
| Rust (`-O`) | 84.89 ms | 84.58–85.93 ms | 79.0 ms | 79.5 ms | 333.1 KB | 4,216 KB | 1.78× slower |
| Python 3 | 430.80 ms | 430.80–430.80 ms | — | — | — | 12,460 KB | 9.03× slower |

Expected output: `3222190`

### 8. Cyclic Reference Graph (`ref type` + `weak`) — 1M pairs

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 14.03 ms | 14.00–15.19 ms | 83.6 ms | 83.7 ms | 14.1 KB | 1,544 KB | 1.32× faster |
| **Nami** | **18.54 ms** | 16.13–26.04 ms | 68.5 ms | 19.0 ms | 14.2 KB | 1,544 KB | 1.00× |
| Rust (`-O`) | 33.32 ms | 32.55–34.11 ms | 75.8 ms | 76.5 ms | 331.5 KB | 2,160 KB | 1.80× slower |
| Go | 42.73 ms | 41.67–43.37 ms | 145.9 ms | 46.2 ms | 1,555.4 KB | 6,672 KB | 2.31× slower |
| Python 3 | 398.16 ms | 390.36–416.94 ms | — | — | — | 9,472 KB | 21.48× slower |
| Node.js | 606.05 ms | 599.47–626.38 ms | — | — | — | 260,692 KB | 32.70× slower |

Expected output: `499999500000`

### 9. Dynamic Array Growth (`int[]` + `string[]` push/pop)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **5.50 ms** | 5.42–5.90 ms | 89.3 ms | 19.2 ms | 14.1 KB | 3,952 KB | 1.00× |
| C (GCC -O2) | 5.69 ms | 5.65–5.79 ms | 52.7 ms | 53.4 ms | 14.1 KB | 3,564 KB | 1.03× slower |
| Rust (`-O`) | 5.92 ms | 5.79–6.01 ms | 88.1 ms | 87.5 ms | 333.4 KB | 5,076 KB | 1.08× slower |
| Go | 16.63 ms | 15.35–18.35 ms | 160.2 ms | 45.5 ms | 1,555.4 KB | 9,132 KB | 3.02× slower |
| Node.js | 49.71 ms | 49.54–53.37 ms | — | — | — | 71,744 KB | 9.04× slower |
| Python 3 | 102.18 ms | 101.56–103.67 ms | — | — | — | 17,320 KB | 18.58× slower |

Expected output: `29287396`

### 10. Formatted String Stress Test (ARC) — 200K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **11.03 ms** | 11.00–12.21 ms | 72.7 ms | 19.1 ms | 14.1 KB | 1,544 KB | 1.00× |
| Rust (`-O`) | 23.74 ms | 23.51–24.15 ms | 67.6 ms | 68.5 ms | 332.0 KB | 2,160 KB | 2.15× slower |
| Go | 27.29 ms | 26.96–27.91 ms | 152.3 ms | 44.7 ms | 1,563.4 KB | 6,932 KB | 2.47× slower |
| C (GCC -O2) | 31.06 ms | 30.97–31.88 ms | 44.0 ms | 44.4 ms | 14.1 KB | 1,544 KB | 2.82× slower |
| Node.js | 39.08 ms | 37.97–41.87 ms | — | — | — | 58,168 KB | 3.54× slower |
| Python 3 | 51.20 ms | 50.67–52.94 ms | — | — | — | 9,308 KB | 4.64× slower |

Expected output: `Hello, Nami #199999!`

### 11. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **8.91 ms** | 8.87–9.23 ms | 86.9 ms | 19.0 ms | 14.1 KB | 1,544 KB | 1.00× |
| C (GCC -O2) | 11.32 ms | 11.30–11.49 ms | 40.6 ms | 39.3 ms | 14.1 KB | 1,544 KB | 1.27× slower |
| Rust (`-O`) | 13.34 ms | 13.31–13.45 ms | 64.0 ms | 65.8 ms | 355.0 KB | 2,276 KB | 1.50× slower |
| Go | 22.57 ms | 22.40–23.51 ms | 149.7 ms | 44.2 ms | 1,563.4 KB | 5,652 KB | 2.53× slower |
| Node.js | 48.30 ms | 47.18–48.52 ms | — | — | — | 59,192 KB | 5.42× slower |
| Python 3 | 60.52 ms | 60.33–60.55 ms | — | — | — | 9,684 KB | 6.79× slower |

Expected output: `099999:1869f:3.14`

### 12. Hash Map (`Map<string, int>`) — 200K insert/get/delete

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **69.14 ms** | 58.93–129.21 ms | 139.4 ms | 19.4 ms | 18.1 KB | 16,836 KB | 1.00× |
| Go | 76.25 ms | 65.74–89.53 ms | 155.1 ms | 45.9 ms | 1,571.4 KB | 16,156 KB | 1.10× slower |
| C (GCC -O2) | 102.89 ms | 98.57–116.20 ms | 78.9 ms | 78.8 ms | 14.1 KB | 25,764 KB | 1.49× slower |
| Rust (`-O`) | 108.50 ms | 95.15–117.62 ms | 174.4 ms | 177.8 ms | 346.2 KB | 18,340 KB | 1.57× slower |
| Python 3 | 157.03 ms | 147.78–169.10 ms | — | — | — | 34,460 KB | 2.27× slower |
| Node.js | 157.62 ms | 140.52–162.06 ms | — | — | — | 87,584 KB | 2.28× slower |

Expected output: `19999900000 100000`

### 13. Array + HOF (`filter`/`map`/`sum`) — 500K elements

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 2.86 ms | 2.82–2.98 ms | 88.5 ms | 90.7 ms | 330.8 KB | 6,076 KB | 1.00× faster |
| **Nami** | **2.86 ms** | 2.78–3.14 ms | 61.3 ms | 19.6 ms | 14.1 KB | 5,640 KB | 1.00× |
| C (GCC -O2) | 4.70 ms | 4.59–4.86 ms | 52.6 ms | 52.9 ms | 14.1 KB | 9,476 KB | 1.64× slower |
| Go | 6.52 ms | 6.06–6.81 ms | 152.2 ms | 45.6 ms | 1,555.4 KB | 10,056 KB | 2.28× slower |
| Node.js | 57.99 ms | 57.06–59.80 ms | — | — | — | 78,116 KB | 20.28× slower |
| Python 3 | 85.74 ms | 80.95–86.64 ms | — | — | — | 40,804 KB | 29.99× slower |

Expected output: `187499500000`

### 14. Regex Match & FindAll (Pike VM) — 5K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`regex`) | 3.22 ms | 3.16–3.38 ms | 12152.0 ms | 17.0 ms | 2,030.9 KB | 3,612 KB | 5.28× faster |
| C (GCC -O2) | 5.86 ms | 5.79–6.38 ms | 49.8 ms | 42.4 ms | 14.1 KB | 1,844 KB | 2.90× faster |
| Go | 15.64 ms | 15.46–15.73 ms | 818.7 ms | 45.3 ms | 1,860.1 KB | 3,448 KB | 1.09× faster |
| **Nami** | **17.00 ms** | 16.84–17.10 ms | 3889.6 ms | 20.3 ms | 38.2 KB | 1,568 KB | 1.00× |
| Python 3 | 25.73 ms | 25.57–25.83 ms | — | — | — | 10,976 KB | 1.51× slower |
| Node.js | 31.95 ms | 30.34–32.54 ms | — | — | — | 54,076 KB | 1.88× slower |

Expected output: `5000 315000`

### 15. JSON Dynamic (`parseJSON` / `toJSON`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **34.46 ms** | 34.26–35.38 ms | 362.3 ms | 19.2 ms | 26.1 KB | 1,728 KB | 1.00× |
| C (GCC -O2) | 37.03 ms | 36.93–40.01 ms | 121.2 ms | 99.7 ms | 14.1 KB | 1,716 KB | 1.07× slower |
| Rust (`serde_json`) | 43.13 ms | 42.41–53.71 ms | 3447.1 ms | 18.3 ms | 398.3 KB | 2,324 KB | 1.25× slower |
| Node.js | 85.36 ms | 83.96–87.77 ms | — | — | — | 53,604 KB | 2.48× slower |
| Go | 212.69 ms | 208.74–223.34 ms | 672.1 ms | 47.8 ms | 1,929.9 KB | 7,548 KB | 6.17× slower |
| Python 3 | 238.33 ms | 236.15–241.85 ms | — | — | — | 11,032 KB | 6.92× slower |

Expected output: `2250000 103`

### 16. JSON Typed (`decodeJSON<T>` / `encodeJSON`) — 50K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| C (GCC -O2) | 12.75 ms | 12.69–12.83 ms | 74.2 ms | 72.9 ms | 14.1 KB | 1,716 KB | 1.74× faster |
| Rust (`serde`) | 20.89 ms | 20.79–21.50 ms | 5985.1 ms | 20.3 ms | 433.1 KB | 2,280 KB | 1.06× faster |
| **Nami** | **22.14 ms** | 21.88–22.19 ms | 679.0 ms | 19.9 ms | 26.1 KB | 1,556 KB | 1.00× |
| Node.js | 85.27 ms | 83.48–85.84 ms | — | — | — | 53,456 KB | 3.85× slower |
| Go | 119.19 ms | 114.40–121.65 ms | 162.8 ms | 44.8 ms | 1,929.9 KB | 7,420 KB | 5.38× slower |
| Python 3 | 237.13 ms | 235.74–240.20 ms | — | — | — | 10,996 KB | 10.71× slower |

Expected output: `2250000 103`

### 17. File I/O Line Scan (`50 MB` file)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **33.87 ms** | 33.55–35.38 ms | 77.0 ms | 18.2 ms | 14.1 KB | 52,744 KB | 1.00× |
| C (GCC -O2) | 38.59 ms | 38.28–39.33 ms | 46.3 ms | 45.4 ms | 14.1 KB | 52,616 KB | 1.14× slower |
| Rust (`-O`) | 39.04 ms | 38.61–39.49 ms | 122.0 ms | 123.4 ms | 334.9 KB | 53,248 KB | 1.15× slower |
| Go | 111.05 ms | 87.28–124.71 ms | 150.2 ms | 43.3 ms | 1,660.1 KB | 105,076 KB | 3.28× slower |
| Node.js | 155.27 ms | 154.90–158.28 ms | — | — | — | 153,196 KB | 4.58× slower |
| Python 3 | 189.22 ms | 188.72–198.06 ms | — | — | — | 140,652 KB | 5.59× slower |

Expected output: `48553 51943250`

### 18. Async Task Fan-Out (`Promise<T>` / goroutine) — 100K

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Nami** | **1.52 ms** | 1.49–1.72 ms | 699.9 ms | 19.2 ms | 14.1 KB | 1,544 KB | 1.00× |
| Go | 30.42 ms | 30.16–32.00 ms | 148.2 ms | 44.0 ms | 1,555.4 KB | 4,616 KB | 19.97× slower |
| Node.js | 34.64 ms | 33.85–36.27 ms | — | — | — | 53,840 KB | 22.74× slower |
| Python 3 | 63.19 ms | 61.54–64.86 ms | — | — | — | 20,008 KB | 41.48× slower |

Expected output: `4799734`

### 19. Mixed Async I/O + CPU (`readFileAsync` + `sleepAsync`)

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Go | 19.52 ms | 18.88–20.03 ms | 154.4 ms | 43.8 ms | 1,660.1 KB | 8,820 KB | 1.19× faster |
| **Nami** | **23.25 ms** | 23.11–23.92 ms | 237.8 ms | 20.1 ms | 18.1 KB | 11,924 KB | 1.00× |
| Node.js | 44.29 ms | 42.04–46.21 ms | — | — | — | 63,680 KB | 1.90× slower |
| Python 3 | 171.71 ms | 165.70–172.92 ms | — | — | — | 30,740 KB | 7.38× slower |

Expected output: `8388444 95999621`

### 20. Crypto (`sha256` + `hmacSha256`) — 20K iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Go | 18.88 ms | 18.21–19.76 ms | 897.9 ms | 56.1 ms | 1,738.1 KB | 6,912 KB | 1.61× faster |
| **Nami** | **30.34 ms** | 30.21–31.33 ms | 238.6 ms | 18.4 ms | 18.1 KB | 1,548 KB | 1.00× |
| Python 3 | 52.49 ms | 51.92–52.66 ms | — | — | — | 14,680 KB | 1.73× slower |
| Node.js | 103.27 ms | 101.93–104.06 ms | — | — | — | 59,664 KB | 3.40× slower |

Expected output: `20000 0db3f30bfccd97cd`

### 21. Bitwise `u64` (FNV-1a 64-bit) — 5M iterations

| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |
|---|---:|---:|---:|---:|---:|---:|---:|
| Rust (`-O`) | 8.44 ms | 8.41–8.50 ms | 57.6 ms | 58.7 ms | 329.5 KB | 2,028 KB | 1.06× faster |
| **Nami** | **8.94 ms** | 8.91–8.99 ms | 126.5 ms | 18.6 ms | 14.1 KB | 1,540 KB | 1.00× |
| Go | 9.90 ms | 9.79–10.05 ms | 142.3 ms | 44.4 ms | 1,563.4 KB | 2,068 KB | 1.11× slower |
| C (GCC -O2) | 10.00 ms | 9.14–10.28 ms | 36.5 ms | 36.4 ms | 14.1 KB | 1,544 KB | 1.12× slower |
| Node.js | 498.65 ms | 498.06–502.57 ms | — | — | — | 53,808 KB | 55.79× slower |
| Python 3 | 1,253.21 ms | 1,253.21–1,253.21 ms | — | — | — | 9,548 KB | 140.21× slower |

Expected output: `2f52ce71ab6d30a0`

### 22. HTTP Plaintext Server (`wrk -t2 -c16 -d3s`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| C (POSIX) | 101,788.3 | 2.06ms | 1,628 KB | 14.1 KB | ok |
| **Nami** | **101,323.7** | 2.08ms | 2,188 KB | 34.1 KB | ok |
| Go | 53,363.0 | 10.81ms | 13,972 KB | 5,734.4 KB | ok |
| Node.js | 48,207.7 | 1.14ms | 76,636 KB | — | ok |
| Python 3 | 3,504.4 | 390.36ms | 22,364 KB | — | ok |

### 23. HTTP JSON Echo Server (`wrk -t2 -c16 -d3s`, POST `/echo`)

| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |
|---|---:|---:|---:|---:|---|
| **Nami** | **84,867.8** | 2.06ms | 2,212 KB | 50.1 KB | ok |
| Go | 38,155.1 | 19.92ms | 14,424 KB | 6,008.1 KB | ok |
| Node.js | 26,082.6 | 1.86ms | 75,988 KB | — | ok |
| Python 3 | 3,243.0 | 1.48s | 22,324 KB | — | ok |

## Reproducing

```bash
python3 benchmarks/run.py                      # run all suites
python3 benchmarks/run.py --runs 7 --write-docs
python3 benchmarks/run.py sieve matmul nbody   # run specific suites
```
