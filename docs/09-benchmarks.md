# Benchmarks

Reproducible head-to-head benchmarks comparing **Nami** against **C (GCC `-O2`)**, **Rust (`-O` / `serde_json`)**, **Go**, **Node.js**, and **Python 3**.

All benchmark sources and the automated runner live in [`benchmarks/`](../benchmarks/).

## Test Environment

| Component     | Spec                                                                    |
| ------------- | ----------------------------------------------------------------------- |
| OS            | Linux `6.18.33.2-microsoft-standard-WSL2` (`x86_64`)                    |
| CPU           | 11th Gen Intel(R) Core(TM) i7-1185G7 @ 3.00GHz (4 vCPUs)                |
| Nami          | `nami v0.2.0` → ISO C11 → `cc -O2 -std=c11`                             |
| C             | `cc (Ubuntu 15.2.0-16ubuntu1) 15.2.0` (`-O2 -std=c11 -lm`)              |
| Rust          | `rustc 1.100.1 (20ddd0171 2026-11-25)` (`-O` / `cargo build --release`) |
| Go            | `go version go1.26.8 linux/amd64`                                       |
| Node.js       | `v24.21.0`                                                              |
| Python        | `Python 3.14.4`                                                         |
| HTTP load gen | `wrk debian/4.1.0-4build3 [epoll] Copyright (C) 2012 Will Glozer`       |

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

Generating 50 MB temp file for fs_line_scan...
Generating 2 MB temp file for async_io_pool...

### 0. Tooling & Footprint — Cold Startup (`hello_world`)

| Language    | Median Time |        Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| ----------- | ----------: | -------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| **Nami**    | **0.68 ms** |   0.55–1.03 ms |     155.4 ms |     121.1 ms |           14.1 KB |  1,772 KB |         1.00× |
| C (GCC -O2) |     0.78 ms |   0.55–2.25 ms |     109.0 ms |      85.2 ms |           14.1 KB |  1,644 KB |  1.15× slower |
| Rust (`-O`) |     0.97 ms |   0.82–1.22 ms |     147.5 ms |     148.1 ms |          329.3 KB |  2,232 KB |  1.42× slower |
| Go          |     1.28 ms |   1.08–1.50 ms |     151.7 ms |      66.4 ms |        1,551.1 KB |  1,916 KB |  1.89× slower |
| Python 3    |    11.33 ms |  9.37–13.31 ms |            — |            — |                 — |  9,788 KB | 16.67× slower |
| Node.js     |    30.66 ms | 25.13–31.44 ms |            — |            — |                 — | 46,832 KB | 45.08× slower |

Expected output: `hello`

### 1. Recursive Fibonacci — `fib(40)`

| Language    |   Median Time |                Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| ----------- | ------------: | ---------------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| **Nami**    | **151.85 ms** |       139.10–162.16 ms |     110.7 ms |      95.0 ms |           14.1 KB |  1,772 KB |         1.00× |
| C (GCC -O2) |     167.88 ms |       138.38–183.84 ms |      95.7 ms |     212.2 ms |           14.1 KB |  1,772 KB |  1.11× slower |
| Rust (`-O`) |     282.08 ms |       248.74–410.61 ms |     153.5 ms |     121.0 ms |          329.8 KB |  2,340 KB |  1.86× slower |
| Go          |     666.72 ms |       621.09–714.61 ms |     218.8 ms |     101.5 ms |        1,551.1 KB |  2,172 KB |  4.39× slower |
| Node.js     |   1,492.05 ms |   1,440.50–1,512.06 ms |            — |            — |                 — | 52,868 KB |  9.83× slower |
| Python 3    |  13,230.34 ms | 13,230.34–13,230.34 ms |            — |            — |                 — |  9,588 KB | 87.13× slower |

Expected output: `102334155`

### 2. Tight Numeric Loop — 100M iterations

| Language    |   Median Time |              Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| ----------- | ------------: | -------------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| Rust (`-O`) |     106.30 ms |     100.04–111.77 ms |     124.3 ms |     103.4 ms |          329.9 KB |  2,236 KB |  1.13× faster |
| C (GCC -O2) |     118.80 ms |     112.84–123.54 ms |      75.4 ms |      70.5 ms |           14.1 KB |  1,772 KB |  1.01× faster |
| **Nami**    | **119.76 ms** |     115.76–127.32 ms |     140.6 ms |      78.7 ms |           14.1 KB |  1,832 KB |         1.00× |
| Go          |     143.19 ms |     132.74–168.83 ms |     153.5 ms |      61.3 ms |        1,551.1 KB |  2,044 KB |  1.20× slower |
| Node.js     |     257.19 ms |     246.84–263.10 ms |            — |            — |                 — | 53,524 KB |  2.15× slower |
| Python 3    |   8,558.13 ms | 8,558.13–8,558.13 ms |            — |            — |                 — |  9,784 KB | 71.46× slower |

Expected output: `4799999608`

### 3. Primitive `switch` Dispatch — 2M iterations

| Language    | Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |        vs Nami |
| ----------- | ----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | -------------: |
| Rust (`-O`) |     1.33 ms |     1.23–1.52 ms |     118.0 ms |     125.5 ms |          329.8 KB |  2,236 KB |   1.25× faster |
| C (GCC -O2) |     1.60 ms |     1.52–1.80 ms |      86.9 ms |      96.3 ms |           14.1 KB |  1,832 KB |   1.04× faster |
| **Nami**    | **1.66 ms** |     1.54–2.16 ms |     185.0 ms |     110.6 ms |           14.1 KB |  1,772 KB |          1.00× |
| Go          |     4.31 ms |     4.21–5.16 ms |     147.9 ms |      77.0 ms |        1,551.1 KB |  1,916 KB |   2.60× slower |
| Node.js     |    29.54 ms |   28.64–35.72 ms |            — |            — |                 — | 53,312 KB |  17.81× slower |
| Python 3    |   241.30 ms | 235.42–248.03 ms |            — |            — |                 — | 10,008 KB | 145.48× slower |

Expected output: `31000000`

### 4. Sieve of Eratosthenes — `n = 1,000,000`

| Language    | Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| ----------- | ----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| C (GCC -O2) |     8.69 ms |    7.48–13.60 ms |      82.0 ms |      81.7 ms |           14.1 KB |  9,160 KB |  1.06× faster |
| **Nami**    | **9.19 ms** |    8.27–16.55 ms |     116.8 ms |     124.8 ms |           14.1 KB |  9,580 KB |         1.00× |
| Go          |    10.35 ms |    9.63–12.43 ms |     213.6 ms |      67.7 ms |        1,559.1 KB | 10,120 KB |  1.13× slower |
| Rust (`-O`) |    11.45 ms |    9.26–14.76 ms |     187.3 ms |     197.0 ms |          330.5 KB | 10,148 KB |  1.25× slower |
| Node.js     |    41.27 ms |   38.56–45.96 ms |            — |            — |                 — | 61,464 KB |  4.49× slower |
| Python 3    |   172.71 ms | 158.16–180.24 ms |            — |            — |                 — | 17,388 KB | 18.80× slower |

Expected output: `78498 999983`

### 5. N-Body Floating-Point Simulation — 100K steps

| Language    | Median Time |              Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |        vs Nami |
| ----------- | ----------: | -------------------: | -----------: | -----------: | ----------------: | --------: | -------------: |
| **Nami**    | **5.82 ms** |         5.48–6.60 ms |     176.9 ms |     140.3 ms |           14.1 KB |  1,900 KB |          1.00× |
| Rust (`-O`) |     6.18 ms |         5.70–8.18 ms |     130.8 ms |     134.6 ms |          354.8 KB |  2,348 KB |   1.06× slower |
| C (GCC -O2) |     6.21 ms |         5.65–7.51 ms |     121.1 ms |     119.2 ms |           14.1 KB |  1,900 KB |   1.07× slower |
| Go          |    12.15 ms |        9.34–16.47 ms |     201.9 ms |      73.8 ms |        1,559.1 KB |  2,056 KB |   2.09× slower |
| Node.js     |    77.89 ms |       52.97–81.33 ms |            — |            — |                 — | 56,268 KB |  13.38× slower |
| Python 3    | 1,192.69 ms | 1,192.69–1,192.69 ms |            — |            — |                 — | 10,556 KB | 204.91× slower |

Expected output: `-0.169069`

### 6. Dense Matrix Multiply (`200×200`, `float64`, `ikj`)

| Language    | Median Time |              Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |        vs Nami |
| ----------- | ----------: | -------------------: | -----------: | -----------: | ----------------: | --------: | -------------: |
| Rust (`-O`) |     3.05 ms |         2.82–4.14 ms |     136.9 ms |     130.7 ms |          353.2 KB |  3,216 KB |   1.96× faster |
| C (GCC -O2) |     3.55 ms |         3.21–3.88 ms |      82.2 ms |      99.0 ms |           14.1 KB |  2,372 KB |   1.68× faster |
| **Nami**    | **5.97 ms** |         5.45–6.21 ms |     199.8 ms |     159.5 ms |           14.1 KB |  3,036 KB |          1.00× |
| Go          |     7.09 ms |         6.76–9.05 ms |     142.2 ms |      62.5 ms |        1,559.1 KB |  3,080 KB |   1.19× slower |
| Node.js     |    67.76 ms |       55.13–84.94 ms |            — |            — |                 — | 56,976 KB |  11.35× slower |
| Python 3    | 1,000.95 ms | 1,000.95–1,000.95 ms |            — |            — |                 — | 14,940 KB | 167.65× slower |

Expected output: `1960200.0000`

### 7. Binary Trees Allocation Stress (CLBG, depth 14)

| Language    |  Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |      vs Nami |
| ----------- | -----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | -----------: |
| C (GCC -O2) |     68.45 ms |   64.72–82.77 ms |     179.4 ms |     189.0 ms |           18.1 KB |  3,884 KB | 1.34× faster |
| Node.js     |     70.95 ms |   66.99–92.17 ms |            — |            — |                 — | 66,632 KB | 1.29× faster |
| Go          |     84.56 ms |   77.37–94.07 ms |     136.4 ms |      70.2 ms |        1,551.1 KB |  8,188 KB | 1.08× faster |
| Rust (`-O`) |     89.79 ms |   82.96–92.97 ms |     150.1 ms |     145.8 ms |          333.1 KB |  4,232 KB | 1.02× faster |
| **Nami**    | **91.46 ms** |  85.55–105.43 ms |     690.7 ms |     677.8 ms |           50.1 KB |  7,592 KB |        1.00× |
| Python 3    |    491.12 ms | 491.12–491.12 ms |            — |            — |                 — | 12,724 KB | 5.37× slower |

Expected output: `3222190`

### 8. Cyclic Reference Graph (`ref type` + `weak`) — 1M pairs

| Language    |  Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |   Peak RSS |       vs Nami |
| ----------- | -----------: | ---------------: | -----------: | -----------: | ----------------: | ---------: | ------------: |
| **Nami**    | **14.13 ms** |   11.34–16.71 ms |     128.3 ms |     116.7 ms |           14.1 KB |   1,836 KB |         1.00× |
| C (GCC -O2) |     14.40 ms |   12.90–16.27 ms |     154.2 ms |     148.3 ms |           14.1 KB |   1,768 KB |  1.02× slower |
| Rust (`-O`) |     27.36 ms |   23.80–30.07 ms |     119.6 ms |     116.9 ms |          331.4 KB |   2,212 KB |  1.94× slower |
| Go          |     55.95 ms |   42.45–69.41 ms |     162.7 ms |      65.3 ms |        1,551.1 KB |  10,572 KB |  3.96× slower |
| Python 3    |    467.62 ms | 460.48–510.07 ms |            — |            — |                 — |  10,040 KB | 33.08× slower |
| Node.js     |    642.60 ms | 560.21–795.79 ms |            — |            — |                 — | 260,820 KB | 45.47× slower |

Expected output: `499999500000`

### 9. Dynamic Array Growth (`int[]` + `string[]` push/pop)

| Language    | Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| ----------- | ----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| C (GCC -O2) |     5.23 ms |     4.98–7.00 ms |      95.1 ms |      96.8 ms |           14.1 KB |  3,856 KB |  1.15× faster |
| **Nami**    | **6.03 ms** |     5.22–7.24 ms |     173.3 ms |     122.8 ms |           14.1 KB |  4,192 KB |         1.00× |
| Rust (`-O`) |     6.31 ms |     5.13–7.94 ms |     189.5 ms |     148.3 ms |          333.2 KB |  5,312 KB |  1.05× slower |
| Go          |    15.64 ms |   15.30–85.73 ms |     316.4 ms |      74.9 ms |        1,551.1 KB |  8,948 KB |  2.59× slower |
| Node.js     |    53.78 ms |   46.86–62.00 ms |            — |            — |                 — | 73,376 KB |  8.92× slower |
| Python 3    |   122.31 ms | 108.51–126.91 ms |            — |            — |                 — | 17,824 KB | 20.29× slower |

Expected output: `29287396`

### 10. Formatted String Stress Test (ARC) — 200K iterations

| Language    |  Median Time |        Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |      vs Nami |
| ----------- | -----------: | -------------: | -----------: | -----------: | ----------------: | --------: | -----------: |
| **Nami**    | **11.01 ms** | 10.05–14.65 ms |     145.5 ms |     114.0 ms |           14.1 KB |  1,772 KB |        1.00× |
| Rust (`-O`) |     26.27 ms | 24.44–30.60 ms |     138.6 ms |     130.3 ms |          331.9 KB |  2,368 KB | 2.39× slower |
| Go          |     28.99 ms | 28.53–40.28 ms |     136.9 ms |      54.3 ms |        1,559.1 KB |  7,048 KB | 2.63× slower |
| C (GCC -O2) |     34.23 ms | 31.33–42.06 ms |      77.8 ms |      70.2 ms |           14.1 KB |  1,772 KB | 3.11× slower |
| Node.js     |     34.28 ms | 32.35–42.14 ms |            — |            — |                 — | 59,900 KB | 3.11× slower |
| Python 3    |     56.14 ms | 54.22–57.56 ms |            — |            — |                 — |  9,768 KB | 5.10× slower |

Expected output: `Hello, Nami #199999!`

### 11. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K

| Language    |  Median Time |        Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |      vs Nami |
| ----------- | -----------: | -------------: | -----------: | -----------: | ----------------: | --------: | -----------: |
| **Nami**    | **10.97 ms** |  9.72–15.20 ms |     127.5 ms |     118.8 ms |           14.1 KB |  1,900 KB |        1.00× |
| Rust (`-O`) |     13.67 ms | 13.50–17.38 ms |     113.7 ms |     109.3 ms |          354.9 KB |  2,188 KB | 1.25× slower |
| C (GCC -O2) |     15.58 ms | 13.07–24.48 ms |      70.0 ms |      72.0 ms |           14.1 KB |  1,900 KB | 1.42× slower |
| Go          |     26.23 ms | 24.02–30.23 ms |     154.6 ms |      58.3 ms |        1,559.1 KB |  5,640 KB | 2.39× slower |
| Node.js     |     49.14 ms | 45.75–49.67 ms |            — |            — |                 — | 60,968 KB | 4.48× slower |
| Python 3    |     71.10 ms | 69.09–71.68 ms |            — |            — |                 — | 10,148 KB | 6.48× slower |

Expected output: `099999:1869f:3.14`

### 12. Hash Map (`Map<string, int>`) — 200K insert/get/delete

| Language    |  Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |      vs Nami |
| ----------- | -----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | -----------: |
| Go          |     62.17 ms |   57.70–99.67 ms |     138.3 ms |      51.1 ms |        1,567.1 KB | 15,628 KB | 1.08× faster |
| **Nami**    | **67.29 ms** |   63.34–82.14 ms |     210.4 ms |     206.1 ms |           18.1 KB | 16,920 KB |        1.00× |
| Rust (`-O`) |     78.42 ms |   71.89–91.46 ms |     252.8 ms |     258.1 ms |          346.0 KB | 18,560 KB | 1.17× slower |
| C (GCC -O2) |     96.37 ms |  93.80–101.73 ms |     116.6 ms |     128.9 ms |           14.1 KB | 25,796 KB | 1.43× slower |
| Node.js     |    132.78 ms | 130.27–154.71 ms |            — |            — |                 — | 89,160 KB | 1.97× slower |
| Python 3    |    144.19 ms | 144.05–157.42 ms |            — |            — |                 — | 34,744 KB | 2.14× slower |

Expected output: `19999900000 100000`

### 13. Array + HOF (`filter`/`map`/`sum`) — 500K elements

| Language    | Median Time |        Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| ----------- | ----------: | -------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| Rust (`-O`) |     2.13 ms |   2.00–2.91 ms |     144.5 ms |     137.0 ms |          330.7 KB |  6,156 KB |  1.73× faster |
| **Nami**    | **3.67 ms** |   2.29–4.44 ms |     116.9 ms |     102.0 ms |           14.1 KB |  5,868 KB |         1.00× |
| C (GCC -O2) |     4.44 ms |   4.16–4.69 ms |     100.9 ms |     113.6 ms |           14.1 KB |  9,708 KB |  1.21× slower |
| Go          |     5.38 ms |   4.68–5.85 ms |     138.4 ms |      61.1 ms |        1,551.1 KB | 10,236 KB |  1.47× slower |
| Node.js     |    57.71 ms | 53.32–74.23 ms |            — |            — |                 — | 79,856 KB | 15.72× slower |
| Python 3    |    89.31 ms | 86.23–98.31 ms |            — |            — |                 — | 41,300 KB | 24.33× slower |

Expected output: `187499500000`

### 14. Regex Match & FindAll (POSIX ERE) — 5K iterations

| Language       | Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| -------------- | ----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| **Nami**       | **5.86 ms** |     5.61–6.55 ms |     163.8 ms |     150.1 ms |           14.1 KB |  2,028 KB |         1.00× |
| Python 3       |    30.55 ms |   27.99–34.74 ms |            — |            — |                 — | 11,320 KB |  5.21× slower |
| Node.js        |    32.69 ms |   29.44–33.94 ms |            — |            — |                 — | 55,620 KB |  5.58× slower |
| Go             |    44.18 ms |   41.28–51.80 ms |     170.3 ms |      52.9 ms |        1,855.8 KB |  8,160 KB |  7.54× slower |
| C (GCC -O2)    |    67.97 ms |   61.72–86.91 ms |      69.1 ms |      66.5 ms |           14.1 KB |  2,028 KB | 11.60× slower |
| Rust (`regex`) |   241.60 ms | 231.69–255.58 ms |      28.2 ms |      15.8 ms |        2,035.8 KB |  4,016 KB | 41.23× slower |

Expected output: `5000 315000`

### 15. JSON Dynamic (`parseJSON` / `toJSON`) — 50K iterations

| Language            |  Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |      vs Nami |
| ------------------- | -----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | -----------: |
| C (GCC -O2)         |     37.47 ms |   35.02–43.18 ms |     162.1 ms |     153.4 ms |           14.1 KB |  1,900 KB | 1.01× faster |
| **Nami**            | **37.84 ms** |   33.32–41.90 ms |     133.5 ms |     114.0 ms |           26.1 KB |  1,836 KB |        1.00× |
| Rust (`serde_json`) |     42.04 ms |   36.84–49.28 ms |      24.8 ms |      19.6 ms |          401.5 KB |  2,428 KB | 1.11× slower |
| Node.js             |     94.73 ms |  82.31–139.98 ms |            — |            — |                 — | 55,372 KB | 2.50× slower |
| Go                  |    263.54 ms | 225.70–277.57 ms |     151.1 ms |      61.2 ms |        1,925.7 KB |  8,144 KB | 6.96× slower |
| Python 3            |    301.27 ms | 297.31–306.75 ms |            — |            — |                 — | 11,380 KB | 7.96× slower |

Expected output: `2250000 103`

### 16. JSON Typed (`decodeJSON<T>` / `encodeJSON`) — 50K iterations

| Language       |  Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |      vs Nami |
| -------------- | -----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | -----------: |
| C (GCC -O2)    |     15.19 ms |   14.80–16.42 ms |     123.1 ms |     132.7 ms |           14.1 KB |  1,900 KB | 2.96× faster |
| Rust (`serde`) |     21.46 ms |   18.21–27.87 ms |      26.2 ms |      24.2 ms |          432.8 KB |  2,464 KB | 2.09× faster |
| **Nami**       | **44.94 ms** |   42.24–54.66 ms |     202.9 ms |     192.9 ms |           30.1 KB |  1,900 KB |        1.00× |
| Node.js        |     91.76 ms |   88.80–97.54 ms |            — |            — |                 — | 55,488 KB | 2.04× slower |
| Go             |    136.26 ms | 128.59–177.46 ms |     148.7 ms |      56.1 ms |        1,925.7 KB |  7,804 KB | 3.03× slower |
| Python 3       |    275.63 ms | 272.16–281.90 ms |            — |            — |                 — | 11,440 KB | 6.13× slower |

Expected output: `2250000 103`

### 17. File I/O Line Scan (`50 MB` file)

| Language    |  Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |   Peak RSS |      vs Nami |
| ----------- | -----------: | ---------------: | -----------: | -----------: | ----------------: | ---------: | -----------: |
| Rust (`-O`) |     41.38 ms |   38.69–47.35 ms |     201.4 ms |     241.1 ms |          334.8 KB |  53,568 KB | 2.31× faster |
| C (GCC -O2) |     42.60 ms |   38.66–53.99 ms |     123.5 ms |     122.5 ms |           14.1 KB |  52,716 KB | 2.24× faster |
| Go          |     71.02 ms |   66.28–73.82 ms |     154.5 ms |      52.3 ms |        1,655.8 KB | 105,320 KB | 1.35× faster |
| **Nami**    | **95.53 ms** |  77.59–108.41 ms |     192.6 ms |     132.1 ms |           14.1 KB | 121,192 KB |        1.00× |
| Node.js     |    155.29 ms | 142.09–178.63 ms |            — |            — |                 — | 155,100 KB | 1.63× slower |
| Python 3    |    206.00 ms | 201.16–218.32 ms |            — |            — |                 — | 141,004 KB | 2.16× slower |

Expected output: `48553 51943250`

### 18. Async Task Fan-Out (`Promise<T>` / goroutine) — 100K

| Language | Median Time |        Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |       vs Nami |
| -------- | ----------: | -------------: | -----------: | -----------: | ----------------: | --------: | ------------: |
| **Nami** | **0.77 ms** |   0.68–1.14 ms |     164.0 ms |     131.1 ms |           14.1 KB |  1,832 KB |         1.00× |
| Node.js  |    36.85 ms | 33.92–70.23 ms |            — |            — |                 — | 55,424 KB | 47.60× slower |
| Go       |    41.32 ms | 40.46–50.20 ms |     170.0 ms |      87.9 ms |        1,551.1 KB |  4,604 KB | 53.37× slower |
| Python 3 |    67.21 ms | 59.24–76.03 ms |            — |            — |                 — | 20,276 KB | 86.81× slower |

Expected output: `4799734`

### 19. Mixed Async I/O + CPU (`readFileAsync` + `sleepAsync`)

| Language |  Median Time |          Min–Max | Cold Compile | Warm Compile | Binary (stripped) |  Peak RSS |      vs Nami |
| -------- | -----------: | ---------------: | -----------: | -----------: | ----------------: | --------: | -----------: |
| Go       |     19.66 ms |   18.69–20.59 ms |     143.8 ms |      68.3 ms |        1,655.8 KB | 10,728 KB | 1.20× faster |
| **Nami** | **23.62 ms** |   22.35–27.49 ms |     207.4 ms |     156.4 ms |           18.1 KB | 11,964 KB |        1.00× |
| Node.js  |     48.45 ms |   45.66–55.41 ms |            — |            — |                 — | 65,088 KB | 2.05× slower |
| Python 3 |    171.05 ms | 156.67–173.42 ms |            — |            — |                 — | 33,172 KB | 7.24× slower |

Expected output: `8388444 95999621`

### 20. HTTP Plaintext Server (`wrk -t2 -c16 -d3s`)

| Language  |        Req/s | p99 Latency |  Peak RSS | Binary (stripped) | Notes |
| --------- | -----------: | ----------: | --------: | ----------------: | ----- |
| C (POSIX) |     38,973.8 |      5.89ms |  1,764 KB |           14.1 KB | ok    |
| **Nami**  | **34,866.4** |      7.25ms |  2,244 KB |           22.1 KB | ok    |
| Go        |     27,768.4 |      9.20ms | 14,552 KB |        5,694.2 KB | ok    |
| Node.js   |     21,456.3 |      1.75ms | 76,216 KB |                 — | ok    |
| Python 3  |      1,655.5 |    231.98ms | 20,184 KB |                 — | ok    |

### 21. HTTP JSON Echo Server (`wrk -t2 -c16 -d3s`, POST `/echo`)

| Language |        Req/s | p99 Latency |  Peak RSS | Binary (stripped) | Notes       |
| -------- | -----------: | ----------: | --------: | ----------------: | ----------- |
| **Nami** | **31,078.5** |      4.78ms | 16,152 KB |           38.1 KB | ok          |
| Go       |     24,521.2 |      2.65ms | 15,056 KB |        5,971.8 KB | ok          |
| Node.js  |     15,371.4 |      2.67ms | 76,772 KB |                 — | sock_err=16 |
| Python 3 |      1,517.8 |       1.04s | 20,156 KB |                 — | ok          |

## Reproducing

```bash
python3 benchmarks/run.py                      # run all suites
python3 benchmarks/run.py --runs 7 --write-docs
python3 benchmarks/run.py sieve matmul nbody   # run specific suites
```
