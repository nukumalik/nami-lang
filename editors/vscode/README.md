# Nami VS Code Extension

Provides syntax highlighting (`.nm`), template string interpolation highlighting, bracket matching, comment toggling, and snippets for Nami.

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
