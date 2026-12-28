# Winc JSON / JSONC 语言服务（Rust）

基于纯 Rust 语言服务器 `winc-json-lsp` 的 Winc 声明式插件，零 Node.js 依赖，常驻内存低。

## 特性

- 严格区分 `json`（注释与尾逗号报错）与 `jsonc`（放行注释与尾逗号，支持 `.jsonc`、`.code-workspace`、`tsconfig*.json`、`jsconfig.json`）。
- 支持 JSON Schema（Draft 4–2020-12）校验、补全、悬停提示、文档符号、格式化、折叠、选区扩展、颜色预览与 `$ref` 跳转。
- 支持相对路径本地 `$schema` 解析与远程 Schema 本地磁盘缓存。
- 内置常用 `$schema` 代码片段。

## 安装 `winc-json-lsp`

从 [GitHub Releases](https://github.com/subframe7536/winc-json-lsp-rs/releases) 下载对应平台的预编译二进制文件，并将 `winc-json-lsp`（Windows 为 `winc-json-lsp.exe`）放入 `PATH`；或通过 Cargo 从源码安装：

```sh
cargo install --git https://github.com/subframe7536/winc-json-lsp-rs
```
