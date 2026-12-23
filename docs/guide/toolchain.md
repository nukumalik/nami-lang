[Docs Home](../README.md) / Guide / Toolchain & Packages

# Toolchain & Packages

The `nami` CLI bundles everything you need to scaffold, build, test, format, manage dependencies, and integrate with editors.

## CLI Command Reference

| Command | Description |
|---|---|
| `nami init [dir]` | Scaffold a new project (`nami.toml`, `main.nm`, `.gitignore`, `README.md`) |
| `nami run [file.nm] [-- args...]` | Compile to a temp binary, execute with optional args, and clean up |
| `nami build [file.nm] [-o out] [--release] [--strip]` | Compile to a native executable (default: debug `-O0 -g`) |
| `nami test [file_or_dir]` | Run built-in `test "..." { ... }` blocks with `assert` / `assertEq` |
| `nami fmt [file_or_dir] [--check]` | Format `.nm` source files (`--check` exits non-zero in CI if unformatted) |
| `nami check [file.nm]` | Parse and type-check without emitting C |
| `nami emit-c [file.nm]` | Print the generated ISO C11 source to `stdout` |
| `nami lex <file.nm>` | Inspect the token stream (including Go-style auto-inserted semicolons) |
| `nami parse <file.nm>` | Inspect the parsed AST |
| `nami add <git-url> [--name <alias>] [--tag <t> \| --branch <b> \| --rev <sha>]` | Add a Git dependency to `nami.toml` |
| `nami install` | Install all locked dependencies from `nami.toml` / `nami.lock` |
| `nami lsp` | Start the zero-dependency JSON-RPC Language Server over `stdio` |

> **Entry-point convention:** When omitting `[file.nm]` from `run`, `build`, `check`, or `emit-c`, `nami` looks for `./main.nm` first and then `./src/main.nm`.

## Build Profiles

| Flags | C Compiler Flags | Use case |
|---|---|---|
| *(default)* | `-O0 -g -std=c11` | Fast iteration, debugging with stack traces |
| `--release` | `-O2 -DNDEBUG -std=c11` | Production performance |
| `--release --strip` | `-O2 -DNDEBUG -std=c11` + `strip` | Smallest deployable binary (14–42 KB) |

Pass custom C include/library paths for `extern "C"` with `-I <dir>` and `-L <dir>`.

## Built-in Unit Testing (`nami test`)

```typescript
test "addition works" {
  assert(1 + 1 == 2)
  assertEq(2 * 3, 6)
}
```

Run with:

```bash
nami test examples/tests_demo.nm
```

`nami test` compiles all tests into a single native binary and runs them with zero external test runner overhead.

## Package Manager (`nami.toml` & `nami.lock`)

Nami includes an integrated Git-based package manager (no central registry required for `v1.0`):

```bash
nami init my-app
cd my-app
nami add https://github.com/org/my-lib.git --tag v1.0.0
nami install
```

Dependencies are pinned deterministically in `nami.lock` and stored under `.nami/packages/`.

## Editor Support (LSP & VS Code)

`nami lsp` provides:
- Live inline diagnostics (with `rustc`-style `help:` hints)
- Hover type info
- Document formatting (`nami fmt`)
- Autocompletion & go-to-definition

Install the zero-dependency VS Code extension from [`editors/vscode/`](../../editors/vscode/README.md).

---

[← From TypeScript](from-typescript.md) | [Docs Home](../README.md) | [Next: Syntax & Types →](../language/syntax-and-types.md)
