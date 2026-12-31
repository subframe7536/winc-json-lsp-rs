# json-lsp-rs

Declarative Winc plugin backed by `winc-json-lsp`, a pure-Rust JSON / JSONC language server with zero Node.js dependency.

## Features

- Strict `json` mode (reports comments and trailing commas as errors) and `jsonc` mode (allows comments and trailing commas for `.jsonc`, `.code-workspace`, `tsconfig*.json`, `jsconfig.json`).
- JSON Schema validation (drafts 4–2020-12), completion, hover, document symbols, formatting, folding, selection ranges, color pickers, and `$ref` navigation.
- Relative local `$schema` resolution and disk caching for remote schemas.
- Common `$schema` snippets.

## Installing `winc-json-lsp`

When `winc-json-lsp` is missing, the plugin page offers **Install winc-json-lsp**. It downloads the prebuilt binary for your system from the latest [GitHub Release](https://github.com/subframe7536/winc-json-lsp-rs/releases) in the background and shows the result in a notification. No Rust toolchain is needed.

- macOS (Apple silicon only) and Linux: installs to `$XDG_BIN_HOME`, or `~/.local/bin` when it is unset, using `sh` and `curl` (or `wget`). The directory must be in your shell `PATH`.
- Windows: uses PowerShell. Installs to `~\.local\bin` (`%USERPROFILE%\.local\bin`) when that folder exists, otherwise to `%LOCALAPPDATA%\Programs\winc-json-lsp`, and adds the folder to the user `PATH` if it is not there yet. When it installs to `~\.local\bin`, a previous install in `%LOCALAPPDATA%\Programs\winc-json-lsp` and its `PATH` entry are removed. Restart Winc if the server is still reported missing.

Run the command again to update to the latest release.

To install manually, download the archive for your platform from GitHub Releases and put `winc-json-lsp` (`winc-json-lsp.exe` on Windows) in a directory on your `PATH`, or build from source:

```sh
cargo install --locked --git https://github.com/subframe7536/winc-json-lsp-rs
```
