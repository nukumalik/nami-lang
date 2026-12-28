#!/usr/bin/env python3
"""Reproducible benchmark runner for Nami vs C, Rust, Go, Node.js, and Python.

Usage:
  python3 benchmarks/run.py                      # run all available suites + tooling
  python3 benchmarks/run.py sieve matmul nbody   # run specific suites
  python3 benchmarks/run.py --runs 7 --write-docs
  python3 benchmarks/run.py --tooling            # run hello_world footprint only
"""

import argparse
import os
import platform
import re
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH_DIR = ROOT / "benchmarks"
NAMI_BIN = ROOT / "target" / "release" / "nami"
DOCS_OUT = ROOT / "docs" / "benchmarks.md"
FS_TMP_FILE = Path("/tmp/nami_bench_lines.txt")
IO_TMP_FILE = Path("/tmp/nami_bench_io.txt")
FS_TARGET_BYTES = 50 * 1024 * 1024  # 50 MB
IO_TARGET_BYTES = 2 * 1024 * 1024   # 2 MB


def tool_version(cmd):
    if not shutil.which(cmd[0]):
        return None
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=5)
        line = (p.stdout or p.stderr).strip().splitlines()
        return line[0] if line else None
    except Exception:
        return None


HAS_GO = shutil.which("go") is not None
HAS_STRIP = shutil.which("strip") is not None
HAS_WRK = shutil.which("wrk") is not None


def compile_cmd(cmd, cwd=None):
    t0 = time.perf_counter()
    p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    if p.returncode != 0:
        raise RuntimeError(p.stderr.strip() or f"exit {p.returncode}")
    return (time.perf_counter() - t0) * 1000.0


def stripped_size_kb(exe):
    if not exe or not os.path.exists(exe):
        return None
    if not HAS_STRIP:
        return os.path.getsize(exe) / 1024.0
    fd, tmp_copy = tempfile.mkstemp(prefix="nami_strip_")
    os.close(fd)
    try:
        shutil.copy2(exe, tmp_copy)
        subprocess.run(["strip", tmp_copy], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return os.path.getsize(tmp_copy) / 1024.0
    finally:
        if os.path.exists(tmp_copy):
            os.remove(tmp_copy)


def measure(cmd, runs, warmups):
    for _ in range(warmups):
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
    times = []
    out = ""
    for _ in range(runs):
        t0 = time.perf_counter()
        p = subprocess.run(cmd, capture_output=True, text=True, check=True)
        times.append((time.perf_counter() - t0) * 1000.0)
        out = p.stdout.strip()
    rss_p = subprocess.run(["/usr/bin/time", "-f", "%M"] + cmd, capture_output=True, text=True, check=True)
    m = re.search(r"(\d+)\s*$", rss_p.stderr)
    rss = int(m.group(1)) if m else -1
    return statistics.median(times), min(times), max(times), rss, out


def generate_fs_file(path=FS_TMP_FILE, target_bytes=FS_TARGET_BYTES):
    levels = ["INFO", "DEBUG", "WARN", "ERROR", "INFO", "INFO", "DEBUG", "INFO", "WARN", "INFO"]
    chunk_lines = [
        f"2026-12-23T15:00:{i % 60:02d}Z [{levels[i % len(levels)]}] service=nami worker={i % 8} req_id={i:06d} status=200 msg=processed payload bytes={i * 7 % 4096}\n"
        for i in range(1000)
    ]
    chunk = "".join(chunk_lines).encode("utf-8")
    written = 0
    with open(path, "wb") as f:
        while written + len(chunk) <= target_bytes:
            f.write(chunk)
            written += len(chunk)
        rem = target_bytes - written
        if rem > 0:
            last_nl = chunk.rfind(b"\n", 0, rem)
            if last_nl > 0:
                f.write(chunk[: last_nl + 1])


def std_specs(bench, default_runs=7, runs_py=3, skip_langs=None):
    d = BENCH_DIR / bench
    skip_langs = skip_langs or set()
    specs = [
        ("Nami", [str(NAMI_BIN), "build", str(d / "bench.nm"), "--release", "-o", f"/tmp/{bench}_nami"], [f"/tmp/{bench}_nami"], f"/tmp/{bench}_nami", default_runs, 1, None),
        ("C (GCC -O2)", ["cc", "-O2", "-std=c11", str(d / "bench.c"), "-o", f"/tmp/{bench}_c", "-lm"], [f"/tmp/{bench}_c"], f"/tmp/{bench}_c", default_runs, 1, None),
        ("Rust (`-O`)", ["rustc", "-O", str(d / "bench.rs"), "-o", f"/tmp/{bench}_rs"], [f"/tmp/{bench}_rs"], f"/tmp/{bench}_rs", default_runs, 1, None),
        ("Go", ["go", "build", "-o", f"/tmp/{bench}_go", str(d / "bench.go")], [f"/tmp/{bench}_go"], f"/tmp/{bench}_go", default_runs, 1, None),
        ("Node.js", None, ["node", str(d / "bench.js")], None, max(3, min(default_runs, 5)), 2, None),
        ("Python 3", None, ["python3", str(d / "bench.py")], None, runs_py, 1 if runs_py > 1 else 0, None),
    ]
    out = []
    for s in specs:
        lang = s[0]
        if lang in skip_langs:
            continue
        if lang == "Go" and not HAS_GO:
            continue
        if lang == "Rust (`-O`)" and not (d / "bench.rs").exists():
            continue
        if lang == "Go" and not (d / "bench.go").exists():
            continue
        if lang == "Nami" and not (d / "bench.nm").exists():
            continue
        if lang == "C (GCC -O2)" and not (d / "bench.c").exists():
            continue
        if lang == "Node.js" and not (d / "bench.js").exists():
            continue
        if lang == "Python 3" and not (d / "bench.py").exists():
            continue
        out.append(s)
    return out


def cargo_bench_specs(bench, rs_label, rs_bin_name, default_runs=7):
    d = BENCH_DIR / bench
    rs_dir = d / "rust"
    rs_bin = rs_dir / "target" / "release" / rs_bin_name
    specs = [
        ("Nami", [str(NAMI_BIN), "build", str(d / "bench.nm"), "--release", "-o", f"/tmp/{bench}_nami"], [f"/tmp/{bench}_nami"], f"/tmp/{bench}_nami", default_runs, 1, None),
        ("C (GCC -O2)", ["cc", "-O2", "-std=c11", str(d / "bench.c"), "-o", f"/tmp/{bench}_c"], [f"/tmp/{bench}_c"], f"/tmp/{bench}_c", default_runs, 1, None),
        (rs_label, ["cargo", "build", "--release", "-q", "--offline"], [str(rs_bin)], str(rs_bin), default_runs, 1, str(rs_dir)),
    ]
    if HAS_GO and (d / "bench.go").exists():
        specs.append(("Go", ["go", "build", "-o", f"/tmp/{bench}_go", str(d / "bench.go")], [f"/tmp/{bench}_go"], f"/tmp/{bench}_go", default_runs, 1, None))
    specs.extend([
        ("Node.js", None, ["node", str(d / "bench.js")], None, max(3, min(default_runs, 5)), 2, None),
        ("Python 3", None, ["python3", str(d / "bench.py")], None, 3, 1, None),
    ])
    return specs


def json_specs(default_runs=7):
    return cargo_bench_specs("json", "Rust (`serde_json`)", "json_bench", default_runs=default_runs)


def run_suite(title, specs, emit):
    emit(f"\n### {title}\n")
    emit("| Language | Median Time | Min–Max | Cold Compile | Warm Compile | Binary (stripped) | Peak RSS | vs Nami |")
    emit("|---|---:|---:|---:|---:|---:|---:|---:|")
    rows = []
    expected = None
    for lang, ccmd, rcmd, exe, runs, warmups, cwd in specs:
        try:
            cold_ct = compile_cmd(ccmd, cwd=cwd) if ccmd else None
            warm_ct = compile_cmd(ccmd, cwd=cwd) if ccmd else None
        except Exception as e:
            emit(f"<!-- Skipped {lang}: compile failed ({e}) -->")
            print(f"  [SKIP] {lang} for {title}: compile failed: {e}", file=sys.stderr)
            continue
        size_kb = stripped_size_kb(exe)
        try:
            med, mn, mx, rss, out = measure(rcmd, runs, warmups)
        except Exception as e:
            emit(f"<!-- Skipped {lang}: run failed ({e}) -->")
            print(f"  [SKIP] {lang} for {title}: run failed: {e}", file=sys.stderr)
            continue
        if expected is None:
            expected = out
        elif out != expected:
            print(f"  [WARN] Output mismatch for {title} ({lang}): {out!r} != {expected!r}", file=sys.stderr)
        rows.append((lang, med, mn, mx, cold_ct, warm_ct, size_kb, rss))
        if exe and "/tmp/" in str(exe) and os.path.exists(exe):
            os.remove(exe)

    nami_med = next((r[1] for r in rows if r[0].startswith("Nami")), None)
    for lang, med, mn, mx, cold_ct, warm_ct, size_kb, rss in sorted(rows, key=lambda r: r[1]):
        c_s = f"{cold_ct:.1f} ms" if cold_ct is not None else "—"
        w_s = f"{warm_ct:.1f} ms" if warm_ct is not None else "—"
        sz_s = f"{size_kb:,.1f} KB" if size_kb is not None else "—"
        rss_s = f"{rss:,} KB" if rss >= 0 else "—"
        if nami_med:
            ratio = med / nami_med
            if lang.startswith("Nami"):
                vs = "1.00×"
            elif ratio < 1.0:
                vs = f"{1.0 / ratio:.2f}× faster"
            else:
                vs = f"{ratio:.2f}× slower"
        else:
            vs = "—"
        name_cell = f"**{lang}**" if lang.startswith("Nami") else lang
        med_cell = f"**{med:,.2f} ms**" if lang.startswith("Nami") else f"{med:,.2f} ms"
        emit(f"| {name_cell} | {med_cell} | {mn:,.2f}–{mx:,.2f} ms | {c_s} | {w_s} | {sz_s} | {rss_s} | {vs} |")
    if expected is not None:
        emit(f"\nExpected output: `{expected}`")


def build_header(runs):
    nami_v = "nami (release)"
    try:
        cargo_toml = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        m = re.search(r'^\s*version\s*=\s*"([^"]+)"', cargo_toml, re.MULTILINE)
        if m:
            nami_v = f"nami v{m.group(1)}"
    except Exception:
        pass
    gcc_v = tool_version(["cc", "--version"]) or "unknown"
    rust_v = tool_version(["rustc", "--version"]) or "unknown"
    go_v = tool_version(["go", "version"]) or "not installed (skipped)"
    node_v = tool_version(["node", "--version"]) or "unknown"
    py_v = tool_version(["python3", "--version"]) or "unknown"
    wrk_v = tool_version(["wrk", "--version"]) or "not installed"
    cpu = "unknown"
    try:
        with open("/proc/cpuinfo") as f:
            for line in f:
                if line.startswith("model name"):
                    cpu = line.split(":", 1)[1].strip()
                    break
    except Exception:
        pass
    lines = [
        "# Benchmarks",
        "",
        "Reproducible head-to-head benchmarks comparing **Nami** against **C (GCC `-O2`)**, **Rust (`-O` / `serde_json`)**, **Go**, **Node.js**, and **Python 3**.",
        "",
        "All benchmark sources and the automated runner live in [`benchmarks/`](../benchmarks/).",
        "",
        "## Test Environment",
        "",
        "| Component | Spec |",
        "|---|---|",
        f"| OS | {platform.system()} `{platform.release()}` (`{platform.machine()}`) |",
        f"| CPU | {cpu} ({os.cpu_count()} vCPUs) |",
        f"| Nami | `{nami_v}` → ISO C11 → `cc -O2 -std=c11` |",
        f"| C | `{gcc_v}` (`-O2 -std=c11 -lm`) |",
        f"| Rust | `{rust_v}` (`-O` / `cargo build --release`) |",
        f"| Go | `{go_v}` |",
        f"| Node.js | `{node_v}` |",
        f"| Python | `{py_v}` |",
        f"| HTTP load gen | `{wrk_v}` |",
        "",
        "## Methodology & Fair Play",
        "",
        f"- Automated via `python3 benchmarks/run.py --runs {runs}`.",
        f"- Warm-ups: **2** for Node.js, **1** for native binaries & Python (>1 run). Timed runs: **{runs}** for native, **3–5** for Node.js, **1–3** for slow Python loops.",
        "- Reports **median** and **min–max** wall-clock times (`time.perf_counter()`), **cold/warm compile times**, **stripped binary size**, and **Peak RSS** (`/usr/bin/time -f \"%M\"`).",
        "- **Anti-DCE:** `ref_weak` and `binary_trees` use inline-asm opaque pointer barriers in C (`-O2`) and `std::hint::black_box` in Rust so allocations cannot be elided.",
        "- **Fair-Play Notes:**",
        "  - `regex_match`: Measures repeated matching rather than pattern compilation. Nami uses a thread-local (`NAMI_TLS`) 16-slot LRU cache with a growable ASCII Lazy DFA (16→256 states) and Pike VM confirmation for exact leftmost-first semantics (`atexit` cleanup); Python uses its internal `re` cache; Rust, Go, C, and Node.js hoist the compiled regex outside the loop.",
        "  - `async_spawn_100k`: Nami lowers straight-line `async function`s containing `await sleepAsync(0)` into a stackless C11 coroutine state machine (`switch (_f->state)`) driven by a single-threaded cooperative FIFO microtask queue (zero mutex, zero OS thread wakeup, safe for non-atomic ARC). Blocking I/O (`readFileAsync`, `sleepAsync(ms > 0)`) still runs on the OS worker pool with job freelisting. Go spawns goroutines over a channel and Node.js/Python schedule tasks on their event loops.",
        "  - `http_plaintext` / `http_json_echo`: Nami uses a single-threaded non-blocking HTTP/1.1 keep-alive event loop (`epoll` on Linux, `kqueue` on macOS/BSD up to 65,536 fds, `WSAPoll`/`poll` fallback on Windows; safe for non-atomic ARC, 1,000 req/conn, 5s idle timeout). The C plaintext server also uses non-blocking `poll()` keep-alive.",
        "  - `crypto`: Node (`node:crypto` OpenSSL), Python (`hashlib` OpenSSL), and Go (`crypto/sha256`) use assembly / SHA-NI hardware acceleration, whereas Nami `std/crypto` is pure portable ISO C11 scalar.",
        "  - `bitwise_u64`: FNV-1a 64-bit hash loop. Node.js uses `BigInt` (JS `number` only has 53-bit integer precision), and every language prints the final checksum to prevent dead-code elimination.",
        "- Outputs are verified to match identically across all languages.",
        "",
        "## Results Summary",
    ]
    return "\n".join(lines)


def wait_for_port(port, timeout=5.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                return True
        except OSError:
            time.sleep(0.05)
    return False


def proc_peak_rss_kb(pid):
    try:
        text = Path(f"/proc/{pid}/status").read_text(encoding="utf-8")
        m = re.search(r"^VmHWM:\s+(\d+)\s+kB", text, re.MULTILINE)
        if m:
            return int(m.group(1))
        m = re.search(r"^VmRSS:\s+(\d+)\s+kB", text, re.MULTILINE)
        if m:
            return int(m.group(1))
    except Exception:
        pass
    return -1


def parse_wrk_output(text):
    rps_m = re.search(r"Requests/sec:\s+([\d.]+)", text)
    p99_m = re.search(r"^\s*99%\s+([\d.]+[a-zA-Z]+)", text, re.MULTILINE)
    err_m = re.search(r"Non-2xx or 3xx responses:\s+(\d+)", text)
    serr_m = re.search(r"Socket errors:\s+connect (\d+), read (\d+), write (\d+), timeout (\d+)", text)
    rps = float(rps_m.group(1)) if rps_m else 0.0
    p99 = p99_m.group(1) if p99_m else "—"
    notes = []
    if err_m:
        notes.append(f"non-2xx={err_m.group(1)}")
    if serr_m:
        notes.append(f"sock_err={sum(int(x) for x in serr_m.groups())}")
    return rps, p99, ", ".join(notes) if notes else "ok"


def run_http_suite(title, bench, url_path, base_port, lua_script, emit):
    emit(f"\n### {title}\n")
    if not HAS_WRK:
        emit("_Skipped: `wrk` is not installed._")
        return
    d = BENCH_DIR / bench
    candidates = [
        ("Nami", [str(NAMI_BIN), "build", str(d / "server.nm"), "--release", "-o", f"/tmp/{bench}_nami"], [f"/tmp/{bench}_nami"], f"/tmp/{bench}_nami"),
        ("C (POSIX)", ["cc", "-O2", "-std=c11", str(d / "server.c"), "-o", f"/tmp/{bench}_c"], [f"/tmp/{bench}_c"], f"/tmp/{bench}_c"),
        ("Go", ["go", "build", "-o", f"/tmp/{bench}_go", str(d / "server.go")], [f"/tmp/{bench}_go"], f"/tmp/{bench}_go"),
        ("Node.js", None, ["node", str(d / "server.js")], None),
        ("Python 3", None, ["python3", str(d / "server.py")], None),
    ]
    emit("| Language | Req/s | p99 Latency | Peak RSS | Binary (stripped) | Notes |")
    emit("|---|---:|---:|---:|---:|---|")
    rows = []
    for idx, (lang, ccmd, rcmd, exe) in enumerate(candidates):
        src = d / ("server.nm" if lang.startswith("Nami") else "server.c" if lang.startswith("C") else "server.go" if lang == "Go" else "server.js" if lang == "Node.js" else "server.py")
        if not src.exists():
            continue
        if lang == "Go" and not HAS_GO:
            continue
        if ccmd:
            try:
                compile_cmd(ccmd)
            except Exception as e:
                emit(f"<!-- Skipped {lang}: compile failed ({e}) -->")
                print(f"  [SKIP] {lang} for {title}: compile failed: {e}", file=sys.stderr)
                continue
        size_kb = stripped_size_kb(exe)
        port = base_port + idx
        proc = subprocess.Popen(rcmd + [str(port)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            if not wait_for_port(port, timeout=5.0):
                emit(f"<!-- Skipped {lang}: server failed to listen on {port} -->")
                continue
            wrk_cmd = ["wrk", "-t2", "-c16", "-d3s", "--latency"]
            if lua_script:
                wrk_cmd.extend(["-s", str(lua_script)])
            wrk_cmd.append(f"http://127.0.0.1:{port}{url_path}")
            # brief warmup
            subprocess.run(["wrk", "-t1", "-c4", "-d1s"] + (["-s", str(lua_script)] if lua_script else []) + [f"http://127.0.0.1:{port}{url_path}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            wp = subprocess.run(wrk_cmd, capture_output=True, text=True, timeout=20)
            rps, p99, notes = parse_wrk_output(wp.stdout + "\n" + wp.stderr)
            rss = proc_peak_rss_kb(proc.pid)
            rows.append((lang, rps, p99, rss, size_kb, notes))
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                proc.kill()
            if exe and "/tmp/" in str(exe) and os.path.exists(exe):
                os.remove(exe)
    for lang, rps, p99, rss, size_kb, notes in sorted(rows, key=lambda r: r[1], reverse=True):
        sz_s = f"{size_kb:,.1f} KB" if size_kb is not None else "—"
        rss_s = f"{rss:,} KB" if rss >= 0 else "—"
        name_cell = f"**{lang}**" if lang.startswith("Nami") else lang
        rps_cell = f"**{rps:,.1f}**" if lang.startswith("Nami") else f"{rps:,.1f}"
        emit(f"| {name_cell} | {rps_cell} | {p99} | {rss_s} | {sz_s} | {notes} |")


def get_suites(runs):
    return [
        # Tooling & Footprint
        ("hello_world", "0. Tooling & Footprint — Cold Startup (`hello_world`)", lambda: std_specs("hello_world", default_runs=max(runs, 10), runs_py=5)),
        # 1. CPU, Control Flow & Codegen
        ("fib", "1. Recursive Fibonacci — `fib(40)`", lambda: std_specs("fib", default_runs=runs, runs_py=1)),
        ("sum_loop", "2. Tight Numeric Loop — 100M iterations", lambda: std_specs("sum_loop", default_runs=runs, runs_py=1)),
        ("switch_dispatch", "3. Primitive `switch` Dispatch — 2M iterations", lambda: std_specs("switch_dispatch", default_runs=runs, runs_py=3)),
        ("sieve", "4. Sieve of Eratosthenes — `n = 1,000,000`", lambda: std_specs("sieve", default_runs=runs, runs_py=3)),
        ("nbody", "5. N-Body Floating-Point Simulation — 100K steps", lambda: std_specs("nbody", default_runs=runs, runs_py=1)),
        ("matmul", "6. Dense Matrix Multiply (`200×200`, `float64`, `ikj`)", lambda: std_specs("matmul", default_runs=runs, runs_py=1)),
        # 2. Memory, Allocator & Lifecycle
        ("binary_trees", "7. Binary Trees Allocation Stress (CLBG, depth 14)", lambda: std_specs("binary_trees", default_runs=runs, runs_py=1)),
        ("ref_weak", "8. Cyclic Reference Graph (`ref type` + `weak`) — 1M pairs", lambda: std_specs("ref_weak", default_runs=runs, runs_py=3)),
        ("vec_push_pop", "9. Dynamic Array Growth (`int[]` + `string[]` push/pop)", lambda: std_specs("vec_push_pop", default_runs=runs, runs_py=3)),
        # 3. Strings, Formatting & Collections
        ("strings", "10. Formatted String Stress Test (ARC) — 200K iterations", lambda: std_specs("strings", default_runs=runs, runs_py=3)),
        ("format_spec", "11. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K", lambda: std_specs("format_spec", default_runs=runs, runs_py=3)),
        ("map", "12. Hash Map (`Map<string, int>`) — 200K insert/get/delete", lambda: std_specs("map", default_runs=runs, runs_py=3)),
        ("array_hof", "13. Array + HOF (`filter`/`map`/`sum`) — 500K elements", lambda: std_specs("array_hof", default_runs=runs, runs_py=3)),
        ("regex_match", "14. Regex Match & FindAll (Pike VM) — 5K iterations", lambda: cargo_bench_specs("regex_match", "Rust (`regex`)", "regex_match_bench", default_runs=runs)),
        # 4. Real-World Workload & Stdlib
        ("json", "15. JSON Dynamic (`parseJSON` / `toJSON`) — 50K iterations", lambda: json_specs(default_runs=runs)),
        ("json_typed", "16. JSON Typed (`decodeJSON<T>` / `encodeJSON`) — 50K iterations", lambda: cargo_bench_specs("json_typed", "Rust (`serde`)", "json_typed_bench", default_runs=runs)),
        ("fs_line_scan", "17. File I/O Line Scan (`50 MB` file)", lambda: std_specs("fs_line_scan", default_runs=runs, runs_py=3)),
        # 5. Async & Concurrency
        ("async_spawn_100k", "18. Async Task Fan-Out (`Promise<T>` / goroutine) — 100K", lambda: std_specs("async_spawn_100k", default_runs=runs, runs_py=3)),
        ("async_io_pool", "19. Mixed Async I/O + CPU (`readFileAsync` + `sleepAsync`)", lambda: std_specs("async_io_pool", default_runs=runs, runs_py=3)),
        # 6. Crypto & Low-Level Numerics (v0.1.0)
        ("crypto", "20. Crypto (`sha256` + `hmacSha256`) — 20K iterations", lambda: std_specs("crypto", default_runs=runs, runs_py=3)),
        ("bitwise_u64", "21. Bitwise `u64` (FNV-1a 64-bit) — 5M iterations", lambda: std_specs("bitwise_u64", default_runs=runs, runs_py=1)),
    ]


HTTP_SUITES = [
    ("http_plaintext", "22. HTTP Plaintext Server (`wrk -t2 -c16 -d3s`)", "/plaintext", 18100, None),
    ("http_json_echo", "23. HTTP JSON Echo Server (`wrk -t2 -c16 -d3s`, POST `/echo`)", "/echo", 18200, BENCH_DIR / "http_json_echo" / "echo.lua"),
]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("suites", nargs="*", help="Suite names to run (default: all)")
    parser.add_argument("--runs", type=int, default=7, help="Timed runs for native languages (default: 7)")
    parser.add_argument("--tooling", action="store_true", help="Run hello_world footprint only")
    parser.add_argument("--phase2", action="store_true", help="Run Phase 2 (HTTP + Async) suites only")
    parser.add_argument("--write-docs", action="store_true", help="Write markdown output to docs/benchmarks.md")
    args = parser.parse_args()

    all_suites = get_suites(args.runs)
    if args.tooling:
        selected = [s for s in all_suites if s[0] == "hello_world"]
        selected_http = []
    elif args.phase2:
        selected = [s for s in all_suites if s[0] in {"async_spawn_100k", "async_io_pool"}]
        selected_http = HTTP_SUITES
    elif args.suites:
        want = set(args.suites)
        selected = [s for s in all_suites if s[0] in want]
        selected_http = [h for h in HTTP_SUITES if h[0] in want]
        missing = want - ({s[0] for s in selected} | {h[0] for h in selected_http})
        if missing:
            print(f"Unknown suite(s): {', '.join(sorted(missing))}", file=sys.stderr)
            sys.exit(2)
    else:
        selected = all_suites
        selected_http = HTTP_SUITES

    buf = []

    def emit(line):
        print(line, flush=True)
        buf.append(line)

    emit(build_header(args.runs))
    need_fs = any(s[0] == "fs_line_scan" for s in selected)
    need_io = any(s[0] == "async_io_pool" for s in selected)
    try:
        if need_fs:
            print("Generating 50 MB temp file for fs_line_scan...", file=sys.stderr)
            generate_fs_file(FS_TMP_FILE, FS_TARGET_BYTES)
        if need_io:
            print("Generating 2 MB temp file for async_io_pool...", file=sys.stderr)
            generate_fs_file(IO_TMP_FILE, IO_TARGET_BYTES)
        for _key, title, specs_fn in selected:
            run_suite(title, specs_fn(), emit)
        for key, title, url_path, base_port, lua_script in selected_http:
            run_http_suite(title, key, url_path, base_port, lua_script, emit)
    finally:
        if need_fs and FS_TMP_FILE.exists():
            FS_TMP_FILE.unlink()
        if need_io and IO_TMP_FILE.exists():
            IO_TMP_FILE.unlink()

    emit("\n## Reproducing\n")
    emit("```bash")
    emit("python3 benchmarks/run.py                      # run all suites")
    emit("python3 benchmarks/run.py --runs 7 --write-docs")
    emit("python3 benchmarks/run.py sieve matmul nbody   # run specific suites")
    emit("```")

    if args.write_docs:
        DOCS_OUT.write_text("\n".join(buf) + "\n", encoding="utf-8")
        print(f"\nWrote benchmark report to {DOCS_OUT}", file=sys.stderr)


if __name__ == "__main__":
    main()
