# json-lsp-rs

基于纯 Rust 语言服务器 `winc-json-lsp` 的 Winc 声明式插件，零 Node.js 依赖，常驻内存低。

## 特性

- 严格区分 `json`（注释与尾逗号报错）与 `jsonc`（放行注释与尾逗号，支持 `.jsonc`、`.code-workspace`、`tsconfig*.json`、`jsconfig.json`）。
- 支持 JSON Schema（Draft 4–2020-12）校验、补全、悬停提示、文档符号、格式化、折叠、选区扩展、颜色预览与 `$ref` 跳转。
- 支持相对路径本地 `$schema` 解析与远程 Schema 本地磁盘缓存。
- 内置常用 `$schema` 代码片段。

## 安装 `winc-json-lsp`

未找到 `winc-json-lsp` 时，插件页会提供 **安装 winc-json-lsp**。它会在后台从最新的 [GitHub Release](https://github.com/subframe7536/winc-json-lsp-rs/releases) 下载适合当前系统的预编译二进制，完成后通过通知显示结果，无需安装 Rust。

- macOS（仅 Apple 芯片）和 Linux：使用 `sh` 和 `curl`（或 `wget`）安装到 `$XDG_BIN_HOME`，未设置时安装到 `~/.local/bin`。该目录需要在 shell 的 `PATH` 中。
- Windows：使用 PowerShell。`~\.local\bin`（`%USERPROFILE%\.local\bin`）存在时安装到该目录，否则安装到 `%LOCALAPPDATA%\Programs\winc-json-lsp`；目录不在 `PATH` 中时加入用户 `PATH`。安装到 `~\.local\bin` 时，会移除 `%LOCALAPPDATA%\Programs\winc-json-lsp` 中的旧版本及其 `PATH` 条目。如果仍提示找不到服务端，请重启 Winc。

再次运行该命令即可更新到最新版本。

也可以手动从 GitHub Releases 下载对应平台的压缩包，把 `winc-json-lsp`（Windows 为 `winc-json-lsp.exe`）放到 `PATH` 中的目录，或从源码构建：

```sh
cargo install --locked --git https://github.com/subframe7536/winc-json-lsp-rs
```
