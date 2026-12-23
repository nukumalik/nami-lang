[Docs Home](../README.md) / Guides / Build a REST API

# Guide: Build a JSON REST API

Build a high-throughput HTTP/1.1 keep-alive JSON API using `std/http` and Nami's direct zero-DOM streaming `decodeJSON<T>` / `encodeJSON` (**29K+ req/s** with ~1.3 ms p99 latency in a **38 KB** binary).

## 1. Scaffold the Project

```bash
nami init api-app
cd api-app
```

## 2. Write `main.nm`

```typescript
import { println } from "std/io"
import { serveOn, jsonResponse, statusResponse, HttpRequest, HttpResponse } from "std/http"
import { decodeJSON, encodeJSON } from "std/json"
import { exit } from "std/os"

type EchoPayload = {
  message: string
  count: int
}

function handleRequest(req: HttpRequest): HttpResponse {
  if (req.path == "/health") {
    return jsonResponse(200, `{"ok":true}`)
  }
  if (req.path == "/echo" && req.method == "POST") {
    const [doc, err] = decodeJSON<EchoPayload>(req.body)
    if (err != null) {
      return jsonResponse(400, `{"error":"invalid JSON"}`)
    }
    return jsonResponse(200, encodeJSON(doc))
  }
  return statusResponse(404)
}

function main(): void {
  const port = 8080
  println(`Listening on http://127.0.0.1:${port}`)
  const [ok, err] = serveOn("127.0.0.1", port, (req: HttpRequest) => handleRequest(req))
  if (err != null) {
    println(`server error: ${err.message}`)
    exit(1)
  }
}
```

## 3. Run & Test

```bash
nami build --release --strip -o ./api-app
./api-app
```

In another terminal:

```bash
curl -s http://127.0.0.1:8080/health
curl -s -X POST http://127.0.0.1:8080/echo -d '{"message":"hi","count":3}'
```

For a dynamic DOM example using `parseJSON`/`toJSON`, see [`examples/http_server.nm`](../../examples/http_server.nm).

---

[← Guide: Build a CLI Tool](cli-tool.md) | [Docs Home](../README.md) | [Next: Guide: C Interop & SQLite →](c-interop-sqlite.md)
