# JSON / JSONC LSP (Rust) for Winc

Declarative Winc plugin backed by `winc-json-lsp`, a pure-Rust JSON / JSONC language server with zero Node.js dependency.

## Features

- Strict `json` mode (reports comments and trailing commas as errors) and `jsonc` mode (allows comments and trailing commas for `.jsonc`, `.code-workspace`, `tsconfig*.json`, `jsconfig.json`).
- JSON Schema validation (drafts 4–2020-12), completion, hover, document symbols, formatting, folding, selection ranges, color pickers, and `$ref` navigation.
- Relative local `$schema` resolution and disk caching for remote schemas.
- Common `$schema` snippets.

## Installing `winc-json-lsp`

Download the prebuilt binary for your platform from [GitHub Releases](https://github.com/subframe7536/winc-json-lsp-rs/releases) and place `winc-json-lsp` (or `winc-json-lsp.exe` on Windows) in a directory on your `PATH`, or install from source:

```sh
cargo install --git https://github.com/subframe7536/winc-json-lsp-rs
```
