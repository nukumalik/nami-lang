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

function send(msg) {
  if (!proc || !proc.stdin || proc.stdin.destroyed) return;
  const body = Buffer.from(JSON.stringify(msg), "utf8");
  const header = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, "ascii");
  proc.stdin.write(Buffer.concat([header, body]));
}

function request(method, params) {
  const id = reqId++;
  return new Promise((resolve) => {
    pending.set(id, resolve);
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
        if (!res || !res.contents) return null;
        return new vscode.Hover(new vscode.MarkdownString(res.contents.value));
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
    send({ jsonrpc: "2.0", id: reqId++, method: "shutdown", params: null });
    send({ jsonrpc: "2.0", method: "exit", params: null });
    proc.kill();
    proc = null;
  }
}

module.exports = { activate, deactivate };
