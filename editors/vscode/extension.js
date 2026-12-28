"use strict";

const vscode = require("vscode");
const { spawn } = require("child_process");
const fs = require("fs");
const path = require("path");
const os = require("os");

let proc = null;
let reqId = 1;
const pending = new Map();
let recvBuf = Buffer.alloc(0);
let diagCollection = null;
let output = null;

// Built-in rich hover documentation & examples (v0.1.0)
// Shown alongside or when `nami lsp` has no hover info.
const HOVER_DOCS = {
  // === Tier 1 & Tier 2 Types ===
  int: "**`int`** (`int64_t`) — **Tier 1 default** signed 64-bit integer.\n\nDefined wrapping 2's-complement `+`, `-`, `*`. Division/modulo by `0` panics cleanly; `INT64_MIN / -1` wraps to `INT64_MIN`.\n```ts\nconst count: int = 42\nconst hex: int = 0xff\n```",
  float: "**`float`** (`double`) — **Tier 1 default** 64-bit IEEE 754 floating-point.\n```ts\nconst ratio: float = 3.14159\nconst sum = toFloat(1) + ratio\n```",
  u8: "**`u8`** (`uint8_t`) — Tier 2 unsigned byte (`0..=255`). Use for binary buffers, files, HTTP bodies, and crypto.\n```ts\nconst b: u8 = toU8(255) + toU8(1) // wraps to 0\n```",
  i32: "**`i32`** (`int32_t`) — Tier 2 fixed-width 32-bit signed integer. Use for C FFI (SQLite, POSIX, status codes).\n```ts\nconst code: i32 = toI32(200)\n```",
  u32: "**`u32`** (`uint32_t`) — Tier 2 fixed-width 32-bit unsigned integer. Use for bitwise masks, hashing, and binary protocols.\n```ts\nconst flags: u32 = toU32(0x0f) & toU32(0x0a)\n```",
  u64: "**`u64`** (`uint64_t`) — Tier 2 fixed-width 64-bit unsigned integer. Supports literals > `INT64_MAX` (emitted as `UINT64_C(...)`).\n```ts\nconst fnv: u64 = 14695981039346656037\nprintln(`${fnv:016x}`)\n```",
  f32: "**`f32`** (`float`) — Tier 2 compact 32-bit IEEE 754 floating-point for graphics, audio, or large matrices.\n```ts\nconst x: f32 = toF32(1.5)\n```",
  bool: "**`bool`** — Strictly `true` or `false` (no implicit truthiness).\n```ts\nif (count > 0) { println(\"ok\") }\n```",
  string: "**`string`** (`nami_str_t`) — UTF-8 string managed with compile-time ARC (`rc == NULL` for literals).\n```ts\nconst msg = `hello ${name}`\n```",
  void: "**`void`** — Indicates a function returns no value.",
  ptr: "**`ptr` / `ptr?`** (`void*`) — Opaque pointer for `extern \"C\"` interop.",
  Error: "**`Error`** (`nami_error_t`) — Built-in error value with `.message: string`.\n```ts\nreturn [0, Error(\"invalid port\")]\n```",
  Map: "**`Map<K, V>`** — Built-in hash map.\n```ts\nlet scores: Map<string, int> = {}\nlet nested: Map<string, Map<string, int>> = {}\n```",
  Promise: "**`Promise<T>`** — Returned by `async function`. In `v0.1.0`, straight-line `await sleepAsync(0)` lowers to a stackless coroutine state machine on the cooperative FIFO microtask queue.\n```ts\nasync function work(x: int): Promise<int> {\n  await sleepAsync(0)\n  return x * 2\n}\n```",
  HttpRequest: "**`http.Request`** (`HttpRequest`) — Incoming HTTP request (`method`, `path`, `headers`, `body`, `bodyBytes?`, `remoteAddr?`).",
  HttpResponse: "**`http.Response`** (`HttpResponse`) — Outgoing HTTP response (`status`, `headers`, `body`, `bodyBytes?`, `setCookies?`, `rawHeaders?`).",
  ServeOptions: "**`ServeOptions`** — Options for `serveWithOptions`: `maxHeaderBytes` (default `65536`), `maxBodyBytes` (default `10 MiB`), `idleTimeoutMs`, `readTimeoutMs`, `shutdownTimeoutMs`, `captureBodyBytes`.",

  // === Keywords ===
  const: "**`const`** — **Deeply immutable** binding (cannot reassign, mutate fields/elements, or call mutating methods).\n```ts\nconst nums: int[] = [1, 2, 3]\n// nums.push(4) // compile error\n```",
  let: "**`let`** — Mutable binding (still respects `!` immutable struct fields).\n```ts\nlet count = 0\ncount = count + 1\n```",
  as: "**`as`** — Namespace import alias.\n```ts\nimport * as http from \"std/http\"\nimport * as crypto from \"std/crypto\"\n```",
  ref: "**`ref type`** — Heap-allocated ARC reference type (use `weak T?` to break reference cycles).\n```ts\nref type Node = {\n  value: int\n  parent?: weak Node\n}\n```",
  weak: "**`weak T?`** — Non-owning weak reference that expires to `null` when the target is released.",
  async: "**`async function`** — Declares an asynchronous function returning `Promise<T>`.",
  await: "**`await`** — Awaits a `Promise<T>`. `sleepAsync(0)` yields cooperatively on the FIFO microtask queue; `readFileAsync`/`sleepAsync(>0)` run on the OS worker pool.",
  switch: "**`switch`** — Exhaustive expression/statement matching with `case =>` and `default =>`.\n```ts\nconst label = switch (code) {\n  case 200 => \"ok\"\n  default => \"other\"\n}\n```",
  test: "**`test`** — Built-in unit test block executed via `nami test`.\n```ts\ntest \"math works\" {\n  assertEq(1 + 1, 2)\n}\n```",

  // === Explicit Conversions ===
  toInt: "**`toInt(x)`** → `int` / `int?`\n\nExplicit conversion to `int` (`int64_t`). Float/f32 uses safe IEEE-754 clamping (`>= 2^63 → INT64_MAX`, `NaN → 0`).\n```ts\nconst n = toInt(3.9) // 3\nconst p = toInt(\"8080\") // int?\n```",
  toI32: "**`toI32(x)`** → `i32` — Explicit narrowing conversion (wrapping for integers, safe clamp for float/f32).",
  toU8: "**`toU8(x)`** → `u8` — Explicit narrowing conversion (`toU8(300) == 44`, `toU8(-1) == 255`).",
  toU32: "**`toU32(x)`** → `u32` — Explicit conversion to `uint32_t` (wrapping for integers, safe clamp for float/f32).",
  toU64: "**`toU64(x)`** → `u64` — Explicit conversion to `uint64_t` (`>= 2^64 → UINT64_MAX`, `NaN → 0`).",
  toFloat: "**`toFloat(x)`** → `float` — Explicit conversion to 64-bit `double`.",
  toF32: "**`toF32(x)`** → `f32` — Explicit conversion to 32-bit `float`.",
  toString: "**`toString(x)`** → `string` — Explicit conversion to UTF-8 string.",
  toBool: "**`toBool(x)`** → `bool` — Explicit conversion to boolean.",

  // === std/* Functions ===
  println: "**`io.println(value)`** (`std/io`) — Writes value followed by `\\n` to `stdout`.\n```ts\nimport { println } from \"std/io\"\nprintln(`id=${id:06d}`)\n```",
  print: "**`io.print(value)`** (`std/io`) — Writes value to `stdout` without trailing newline.",
  eprintln: "**`io.eprintln(value)`** (`std/io`) — Writes value followed by `\\n` to `stderr`.",
  eprint: "**`io.eprint(value)`** (`std/io`) — Writes value to `stderr` without trailing newline.",
  read: "**`fs.read(path)`** (`std/fs`) → `[string, Error?]` — Reads an entire UTF-8 file.",
  write: "**`fs.write(path, content)`** (`std/fs`) → `[bool, Error?]` — Writes string content to a file.",
  readAsync: "**`fs.readAsync(path)`** (`std/fs`) → `Promise<[string, Error?]>` — Reads a file on the OS worker pool.",
  sleepAsync: "**`time.sleepAsync(ms)`** (`std/time`) → `Promise<void>` — `ms <= 0` yields on the cooperative FIFO microtask queue; `ms > 0` sleeps on the OS worker pool.",
  parse: "**`json.parse(raw)`** (`std/json`) → `[JsonValue, Error?]` — Parses a JSON string dynamically.",
  stringify: "**`json.stringify(val)`** (`std/json`) → `string` — Serializes a `JsonValue` to JSON.",
  decode: "**`json.decode<T>(raw)`** (`std/json`) → `[T, Error?]` — Zero-AST typed JSON decoding into struct `T`.",
  encode: "**`json.encode(val)`** (`std/json`) → `string` — Direct typed JSON serialization.",
  serveOn: "**`http.serveOn(host, port, handler)`** (`std/http`) → `[bool, Error?]` — Starts the hardened HTTP/1.1 server (`epoll`/`kqueue`/`WSAPoll`).\n```ts\nhttp.serveOn(\"127.0.0.1\", 8080, (req: http.Request) => http.text(200, \"ok\"))\n```",
  serveWithOptions: "**`http.serveWithOptions(host, port, opts, handler)`** (`std/http`) → `[bool, Error?]` — Starts HTTP/1.1 server with custom limits and timeouts.",
  text: "**`http.text(status, body)`** (`std/http`) → `http.Response` — Plaintext UTF-8 HTTP response.",
  json: "**`http.json(status, body)`** (`std/http`) → `http.Response` — JSON HTTP response (`Content-Type: application/json`).",
  redirect: "**`http.redirect(status, location)`** (`std/http`) → `http.Response` — HTTP redirect response.",
  match: "**`regex.match(pattern, text)`** (`std/regex`) → `[bool, Error?]` — Uses `NAMI_TLS` 16-slot LRU cache + growable ASCII Lazy DFA (16→256 states) with Pike VM fallback.",
  findAll: "**`regex.findAll(pattern, text)`** (`std/regex`) → `[string[], Error?]` — Leftmost-first match extraction (Lazy DFA prefilter + Pike VM confirmation).",
  sha256: "**`crypto.sha256(input)`** (`std/crypto`) → `string` — Pure ISO C11 SHA-256 hex digest.",
  hmacSha256: "**`crypto.hmacSha256(key, msg)`** (`std/crypto`) → `string` — HMAC-SHA256 hex digest with key zeroization.",
  randomHex: "**`crypto.randomHex(bytes)`** (`std/crypto`) → `[string, Error?]` — OS CSPRNG random hex string (`getrandom` / `arc4random_buf` / `BCryptGenRandom`).",
  timingSafeEqual: "**`crypto.timingSafeEqual(a, b)`** (`std/crypto`) → `bool` — Constant-time string comparison (safe against timing attacks).",
  signCookie: "**`http.signCookie(value, secret)`** (`std/http`) → `string` — HMAC-SHA256 signed cookie value (base64url).",
  verifyCookie: "**`http.verifyCookie(cookie, secret)`** (`std/http`) → `string?` — Constant-time verification returning original value or `null`.",
};

function send(msg) {
  if (!proc || !proc.stdin || proc.stdin.destroyed) return;
  const body = Buffer.from(JSON.stringify(msg), "utf8");
  const header = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, "ascii");
  proc.stdin.write(Buffer.concat([header, body]));
}

function request(method, params) {
  if (!proc || !proc.stdin || proc.stdin.destroyed) {
    return Promise.resolve(null);
  }
  const id = reqId++;
  return new Promise((resolve) => {
    const timer = setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        resolve(null);
      }
    }, 1500);
    pending.set(id, (result) => {
      clearTimeout(timer);
      resolve(result);
    });
    send({ jsonrpc: "2.0", id, method, params });
  });
}

function handleMessage(msg) {
  if (msg.id !== undefined && pending.has(msg.id)) {
    const resolve = pending.get(msg.id);
    pending.delete(msg.id);
    resolve(msg.result);
    return;
  }
  if (msg.method === "textDocument/publishDiagnostics" && msg.params && diagCollection) {
    const uri = vscode.Uri.parse(msg.params.uri);
    const diags = (msg.params.diagnostics || []).map((d) => {
      const range = new vscode.Range(
        new vscode.Position(d.range.start.line, d.range.start.character),
        new vscode.Position(d.range.end.line, d.range.end.character)
      );
      const sev = d.severity === 1 ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning;
      const out = new vscode.Diagnostic(range, d.message, sev);
      out.source = d.source || "nami";
      return out;
    });
    diagCollection.set(uri, diags);
  }
}

function onStdoutData(chunk) {
  recvBuf = Buffer.concat([recvBuf, chunk]);
  while (true) {
    const headerEnd = recvBuf.indexOf("\r\n\r\n");
    if (headerEnd === -1) return;
    const header = recvBuf.slice(0, headerEnd).toString("ascii");
    const match = /Content-Length:\s*(\d+)/i.exec(header);
    if (!match) {
      recvBuf = recvBuf.slice(headerEnd + 4);
      continue;
    }
    const len = parseInt(match[1], 10);
    const total = headerEnd + 4 + len;
    if (recvBuf.length < total) return;
    const body = recvBuf.slice(headerEnd + 4, total).toString("utf8");
    recvBuf = recvBuf.slice(total);
    try {
      handleMessage(JSON.parse(body));
    } catch (_) {
      // ignore malformed frame
    }
  }
}

function resolveNamiBinary(context) {
  const cfg = vscode.workspace.getConfiguration("nami");
  const configured = cfg.get("executablePath");
  if (configured && configured !== "nami" && fs.existsSync(configured)) {
    return configured;
  }
  const candidates = [];
  if (vscode.workspace.workspaceFolders) {
    for (const wf of vscode.workspace.workspaceFolders) {
      candidates.push(path.join(wf.uri.fsPath, "target", "release", "nami"));
      candidates.push(path.join(wf.uri.fsPath, "target", "debug", "nami"));
    }
  }
  candidates.push(path.resolve(context.extensionPath, "..", "..", "target", "release", "nami"));
  candidates.push(path.resolve(context.extensionPath, "..", "..", "target", "debug", "nami"));
  candidates.push(path.join(os.homedir(), ".cargo", "bin", "nami"));
  for (const c of candidates) {
    if (fs.existsSync(c)) return c;
  }
  return configured || "nami";
}

function startServer(context) {
  output = vscode.window.createOutputChannel("Nami LSP");
  context.subscriptions.push(output);
  const namiPath = resolveNamiBinary(context);
  output.appendLine(`Starting Nami LSP: ${namiPath} lsp`);

  diagCollection = vscode.languages.createDiagnosticCollection("nami");
  context.subscriptions.push(diagCollection);

  try {
    proc = spawn(namiPath, ["lsp"], { stdio: ["pipe", "pipe", "pipe"] });
  } catch (err) {
    output.appendLine(`Failed to spawn: ${err}`);
    return;
  }
  proc.stdout.on("data", onStdoutData);
  proc.stderr.on("data", (chunk) => output.append(chunk.toString("utf8")));
  proc.on("error", (err) => {
    output.appendLine(`LSP process error: ${err.message}`);
    proc = null;
  });

  request("initialize", { processId: process.pid, capabilities: {} }).then(() => {
    send({ jsonrpc: "2.0", method: "initialized", params: {} });
    for (const doc of vscode.workspace.textDocuments) {
      if (doc.languageId === "nami") {
        send({
          jsonrpc: "2.0",
          method: "textDocument/didOpen",
          params: {
            textDocument: {
              uri: doc.uri.toString(),
              languageId: "nami",
              version: doc.version,
              text: doc.getText(),
            },
          },
        });
      }
    }
  });
}

function activate(context) {
  startServer(context);

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (doc.languageId === "nami") {
        send({
          jsonrpc: "2.0",
          method: "textDocument/didOpen",
          params: {
            textDocument: {
              uri: doc.uri.toString(),
              languageId: "nami",
              version: doc.version,
              text: doc.getText(),
            },
          },
        });
      }
    }),
    vscode.workspace.onDidChangeTextDocument((ev) => {
      if (ev.document.languageId === "nami") {
        send({
          jsonrpc: "2.0",
          method: "textDocument/didChange",
          params: {
            textDocument: { uri: ev.document.uri.toString(), version: ev.document.version },
            contentChanges: [{ text: ev.document.getText() }],
          },
        });
      }
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId === "nami") {
        send({
          jsonrpc: "2.0",
          method: "textDocument/didClose",
          params: { textDocument: { uri: doc.uri.toString() } },
        });
      }
    }),
    vscode.languages.registerHoverProvider("nami", {
      async provideHover(doc, position) {
        const res = await request("textDocument/hover", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: position.line, character: position.character },
        });
        const wordRange = doc.getWordRangeAtPosition(position, /[A-Za-z_][A-Za-z0-9_]*/);
        const word = wordRange ? doc.getText(wordRange) : null;
        const builtinDoc = word && Object.prototype.hasOwnProperty.call(HOVER_DOCS, word)
          ? HOVER_DOCS[word]
          : null;

        if (res && res.contents && res.contents.value) {
          const md = new vscode.MarkdownString(res.contents.value);
          if (builtinDoc) {
            md.appendMarkdown("\n\n---\n\n" + builtinDoc);
          }
          return new vscode.Hover(md, wordRange);
        }
        if (builtinDoc) {
          return new vscode.Hover(new vscode.MarkdownString(builtinDoc), wordRange);
        }
        return null;
      },
    }),
    vscode.languages.registerDocumentFormattingEditProvider("nami", {
      async provideDocumentFormattingEdits(doc) {
        const edits = await request("textDocument/formatting", {
          textDocument: { uri: doc.uri.toString() },
          options: { tabSize: 2, insertSpaces: true },
        });
        if (!Array.isArray(edits)) return [];
        return edits.map((e) =>
          vscode.TextEdit.replace(
            new vscode.Range(
              new vscode.Position(e.range.start.line, e.range.start.character),
              new vscode.Position(e.range.end.line, e.range.end.character)
            ),
            e.newText
          )
        );
      },
    }),
    vscode.languages.registerCompletionItemProvider(
      "nami",
      {
        async provideCompletionItems(doc, position) {
          const items = await request("textDocument/completion", {
            textDocument: { uri: doc.uri.toString() },
            position: { line: position.line, character: position.character },
          });
          if (!Array.isArray(items)) return [];
          return items.map((it) => {
            const item = new vscode.CompletionItem(it.label, it.kind || vscode.CompletionItemKind.Text);
            if (it.detail) item.detail = it.detail;
            return item;
          });
        },
      },
      "."
    ),
    vscode.languages.registerDefinitionProvider("nami", {
      async provideDefinition(doc, position) {
        const loc = await request("textDocument/definition", {
          textDocument: { uri: doc.uri.toString() },
          position: { line: position.line, character: position.character },
        });
        if (!loc || !loc.uri || !loc.range) return null;
        return new vscode.Location(
          vscode.Uri.parse(loc.uri),
          new vscode.Range(
            new vscode.Position(loc.range.start.line, loc.range.start.character),
            new vscode.Position(loc.range.end.line, loc.range.end.character)
          )
        );
      },
    })
  );
}

function deactivate() {
  if (proc) {
    send({ jsonrpc: "2.0", method: "shutdown", params: null });
    send({ jsonrpc: "2.0", method: "exit", params: null });
    proc.kill();
    proc = null;
  }
}

module.exports = { activate, deactivate };
