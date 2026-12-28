# Nami REST API (`examples/rest-api`)

A minimal SQLite-backed CRUD REST API built with `std/http` (`serveWithOptions`), `std/json` streaming (`decodeJSON<T>` / `encodeJSON`), `std/cli`, and `extern "C"` (`sqlite3`).

## Prerequisites

- C11 compiler (`gcc` or `clang`)
- SQLite3 development headers (`libsqlite3-dev` on Ubuntu/Debian, `sqlite` via Homebrew on macOS, `pkg install sqlite` on Termux)

## Run & Build

From the repository root:

```bash
# Type-check & unit test
nami check examples/rest-api/main.nm
nami test examples/rest-api/main.nm

# Build optimized binary
nami build examples/rest-api/main.nm --release -I . -o rest_api

# Run (Linux/macOS with SO_REUSEPORT)
./rest_api --port 8080 --db :memory:

# Run on Windows (disable SO_REUSEPORT)
./rest_api.exe --port 8080 --no-reuse-port --db notes.db
```

## Endpoints

- `GET /health` → `{"ok":true}`
- `GET /notes` → list notes JSON array
- `POST /notes` → body `{"title":"...","body":"..."}` → `201 Created`
- `DELETE /notes?id=<id>` → delete note by ID
