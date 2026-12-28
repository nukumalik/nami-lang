# Nami VS Code Extension (`v0.1.0`)

Provides syntax highlighting (`.nm`), template string interpolation highlighting, namespace-qualified types (`http.Request`, `json.Value`), hex literals, bitwise operators, rich **hover hints & usage examples**, snippets, and LSP integration (`nami lsp`).

## Local Install

Symlink or copy this directory into your VS Code extensions folder:

```bash
# Desktop Linux/macOS
mkdir -p ~/.vscode/extensions
ln -sfn "$(pwd)/editors/vscode" ~/.vscode/extensions/nami-lang

# WSL / Remote - SSH
mkdir -p ~/.vscode-server/extensions
ln -sfn "$(pwd)/editors/vscode" ~/.vscode-server/extensions/nami-lang
```

Reload VS Code and open any `.nm` file.

## Features

- **Syntax Highlighting:** Keywords (incl. `as`, `test`, `ref`, `weak`), Tier 1 & Tier 2 numeric types (`int`, `float`, `u8`, `i32`, `u32`, `u64`, `f32`), hex literals (`0xff`), bitwise operators (`<<`, `>>`, `&`, `^`, `~`), template format specifiers (`:06d`, `:016x`, `:.2f`), and qualified types (`http.Request`).
- **Hover Hints & Examples:** Combines live `nami lsp` hover info with built-in Markdown docs and code examples for types, keywords, conversions (`to*`), and core `std/*` functions (even when `nami lsp` is unavailable).
- **Snippets:** `main`, `imp`, `impns`, `fn`, `test`, `reftype`, `iferr`, `asyncfn`, `httpserver`, `fnv1a`, `externc`, `switch`.
