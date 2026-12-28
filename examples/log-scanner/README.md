# Nami Log Scanner (`examples/log-scanner`)

A fast CLI log/text scanner built with `std/cli`, `std/fs`, `std/path`, and the pure C11 Pike VM `std/regex` engine. Full UTF-8 support across Linux, macOS, and Windows.

## Run & Build

From the repository root:

```bash
# Run unit tests
nami test examples/log-scanner/main.nm

# Scan bundled UTF-8 sample logs
nami run examples/log-scanner/main.nm -- --dir examples/log-scanner/sample_logs --pattern "ERROR|WARN"

# Build optimized binary
nami build examples/log-scanner/main.nm --release -o log_scanner
```
