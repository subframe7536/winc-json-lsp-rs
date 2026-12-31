# winc-json-lsp

A lightweight, pure-Rust JSON / JSONC Language Server and declarative [Winc](https://winc.si) plugin, forked from `light-json-lsp` (MIT). Zero Node.js dependency, sub-15 MB RSS memory footprint, and full support for JSON Schema drafts 4 through 2020-12.

Built on [tree-sitter](https://tree-sitter.github.io/) for incremental, error-recovering parsing and [lsp-server](https://github.com/rust-lang/rust-analyzer/tree/master/lib/lsp-server) for synchronous LSP transport.

## Key Features

- **Strict JSON vs. JSONC**: Uses LSP `languageId` to enforce strict JSON (reporting comments and trailing commas as errors for `json`) while allowing comments and trailing commas in `jsonc` (`.jsonc`, `.code-workspace`, `tsconfig*.json`, `jsconfig.json`).
- **JSON Schema (Drafts 4–2020-12)**: Validation, completion, hover, `$ref` navigation, relative local `$schema` resolution (`./schema.json`, `../schemas/...`), cross-platform `file://` URI decoding (including Windows drive paths and percent-encoded UTF-8/spaces), and remote schema disk caching (24h TTL + `ETag` + offline fallback).
- **Winc Declarative Plugin (`plugin/`)**: MIT-licensed `manifestVersion: 1` declarative plugin with `jsonc` language registration, `winc-json-lsp --stdio` language server binding, `en-US` / `zh-CN` locales, and `$schema` snippets.
- **Editor Features**: Document symbols, document/range formatting, key sorting (`json.sort`), folding ranges, selection ranges, color pickers/presentations, and document links / go-to-definition.

## CLI Usage

```sh
winc-json-lsp --stdio     # Run LSP server over stdio (default)
winc-json-lsp --version   # Print version
winc-json-lsp --help      # Print help
```

Logging defaults to `winc_json_lsp=info` on stderr; override with `RUST_LOG=debug`.

## Building & Installing

Requires Rust 2024 edition (1.85+).

```sh
cargo build --release
# or install to ~/.cargo/bin
cargo install --path .
```

Prebuilt binaries for Linux (`x86_64`, `aarch64`), macOS (Apple silicon, `aarch64`), Windows (`x86_64`, `aarch64`), and the Winc plugin archive (`json-lsp-rs-<version>.zip`) are published on [GitHub Releases](https://github.com/subframe7536/winc-json-lsp-rs/releases).

## Winc Plugin

Validate or load the declarative plugin in `plugin/`:

```sh
winc plugin check plugin/
```

Or install `json-lsp-rs-<version>.zip` in Winc via **Settings → Plugins → Add Plugin → Choose ZIP Archive**.

If `winc-json-lsp` is not in `PATH`, the plugin offers an **Install winc-json-lsp** command that downloads the prebuilt binary from the latest GitHub Release (`~/.local/bin` on macOS/Linux, `~\.local\bin` on Windows when it exists, otherwise `%LOCALAPPDATA%\Programs\winc-json-lsp`, added to the user `PATH` if needed). No Rust toolchain is required.

## Schema Configuration

Schema associations are supported via both `initializationOptions` and `workspace/didChangeConfiguration`:

```json
{
  "json": {
    "schemas": [
      {
        "fileMatch": ["package.json"],
        "url": "https://json.schemastore.org/package.json"
      },
      {
        "fileMatch": ["tsconfig*.json"],
        "url": "https://json.schemastore.org/tsconfig.json"
      }
    ]
  }
}
```

Documents can also declare `"$schema"` inline (remote HTTP/HTTPS URL, `file://` URI, or relative path).

## Tests

```sh
cargo test
```

## License

MIT
