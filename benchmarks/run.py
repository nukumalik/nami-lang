#!/usr/bin/env python3
"""Reproducible benchmark runner for Nami vs C, Rust, Node.js, and Python.

Usage:
  python3 benchmarks/run.py          # run all benchmarks
  python3 benchmarks/run.py json     # run one or more specific benchmarks
"""

import os
import re
import statistics
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH_DIR = ROOT / "benchmarks"
NAMI_BIN = ROOT / "target" / "release" / "nami"


def compile_cmd(cmd, cwd=None):
    t0 = time.perf_counter()
    subprocess.run(cmd, cwd=cwd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    return (time.perf_counter() - t0) * 1000.0


def measure(cmd, runs):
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
    return statistics.median(times), min(times), rss, out


def run_suite(name, specs):
    print(f"\n### {name}")
    print("| Language | Median Time | Min Time | Compile Time | Binary Size | Peak RSS | vs Nami |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    rows = []
    expected = None
    for lang, ccmd, rcmd, exe, runs, cwd in specs:
        try:
            ct = compile_cmd(ccmd, cwd=cwd) if ccmd else None
        except Exception as e:
            print(f"Skipping {lang} for {name}: compile failed ({e})")
            continue
        size_kb = os.path.getsize(exe) / 1024.0 if exe and os.path.exists(exe) else None
        med, mn, rss, out = measure(rcmd, runs)
        if expected is None:
            expected = out
        elif out != expected:
            raise AssertionError(f"Output mismatch for {name} ({lang}): {out!r} != {expected!r}")
        rows.append((lang, med, mn, ct, size_kb, rss))
        if exe and "/tmp/" in str(exe) and os.path.exists(exe):
            os.remove(exe)

    nami_med = next((r[1] for r in rows if r[0].startswith("Nami")), None)
    for lang, med, mn, ct, size_kb, rss in sorted(rows, key=lambda r: r[1]):
        ct_s = f"{ct:.1f} ms" if ct is not None else "—"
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
        print(f"| {name_cell} | {med_cell} | {mn:,.2f} ms | {ct_s} | {sz_s} | {rss_s} | {vs} |")
    print(f"\nExpected output: `{expected}`")


def std_specs(bench, runs_py=3):
    d = BENCH_DIR / bench
    return [
        ("Nami v0.3", [str(NAMI_BIN), "build", str(d / "bench.nm"), "-o", f"/tmp/{bench}_nami"], [f"/tmp/{bench}_nami"], f"/tmp/{bench}_nami", 5, None),
        ("C (GCC -O2)", ["cc", "-O2", "-std=c11", str(d / "bench.c"), "-o", f"/tmp/{bench}_c"], [f"/tmp/{bench}_c"], f"/tmp/{bench}_c", 5, None),
        ("Rust (`-O`)", ["rustc", "-O", str(d / "bench.rs"), "-o", f"/tmp/{bench}_rs"], [f"/tmp/{bench}_rs"], f"/tmp/{bench}_rs", 5, None),
        ("Node.js", None, ["node", str(d / "bench.js")], None, 3, None),
        ("Python 3", None, ["python3", str(d / "bench.py")], None, runs_py, None),
    ]


def json_specs():
    d = BENCH_DIR / "json"
    rs_dir = d / "rust"
    rs_bin = rs_dir / "target" / "release" / "json_bench"
    return [
        ("Nami v0.3", [str(NAMI_BIN), "build", str(d / "bench.nm"), "-o", "/tmp/json_nami"], ["/tmp/json_nami"], "/tmp/json_nami", 5, None),
        ("C (GCC -O2)", ["cc", "-O2", "-std=c11", str(d / "bench.c"), "-o", "/tmp/json_c"], ["/tmp/json_c"], "/tmp/json_c", 5, None),
        ("Rust (`serde_json`)", ["cargo", "build", "--release", "-q"], [str(rs_bin)], str(rs_bin), 5, str(rs_dir)),
        ("Node.js", None, ["node", str(d / "bench.js")], None, 3, None),
        ("Python 3", None, ["python3", str(d / "bench.py")], None, 3, None),
    ]


SUITES = [
    ("fib", "1. Recursive Fibonacci — `fib(40)`", lambda: std_specs("fib", runs_py=1)),
    ("sum_loop", "2. Tight Numeric Loop — 100M iterations", lambda: std_specs("sum_loop", runs_py=1)),
    ("strings", "3. Formatted String Stress Test (ARC) — 200K iterations", lambda: std_specs("strings", runs_py=3)),
    ("ref_weak", "4. Cyclic Reference Graph (`ref type` + `weak`) — 1M iterations", lambda: std_specs("ref_weak", runs_py=3)),
    ("map", "5. Hash Map (`Map<string, int>`) — 200K insert/get/delete", lambda: std_specs("map", runs_py=3)),
    ("array_hof", "6. Array + HOF (`filter`/`map`/`sum`) — 500K elements", lambda: std_specs("array_hof", runs_py=3)),
    ("json", "7. JSON Parse + Lookup + Stringify — 50K iterations", json_specs),
    ("format_spec", "8. Template Format Specifiers (`:06d`, `:04x`, `:.2f`) — 100K iterations", lambda: std_specs("format_spec", runs_py=3)),
    ("switch_dispatch", "9. Primitive `switch` Dispatch — 2M iterations", lambda: std_specs("switch_dispatch", runs_py=3)),
]


def main():
    selected = set(sys.argv[1:])
    subprocess.run(["cargo", "build", "--release", "-p", "nami_cli", "-q"], cwd=ROOT, check=True)
    for key, title, spec_fn in SUITES:
        if selected and key not in selected:
            continue
        run_suite(title, spec_fn())


if __name__ == "__main__":
    main()
