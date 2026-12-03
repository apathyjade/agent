# 代码风格与规范

> 承接根 [AGENTS.md](../../AGENTS.md) 第 2 段。本文是编码细则，按需加载；架构见 [architecture.md](architecture.md)。

## 注释与文档

Rust 后端（`crates/desktop/`）注释统一用**简体中文**：

| 类型 | 语言 | 说明 |
|---|---|---|
| `//` | 中文 | 解释「为什么」，不逐行复述代码 |
| `///` | 中文 | 说明意图、约束、边界；不复述签名 |
| `//!` | 中文 | 说明模块职责 |

保持英文：标识符、字符串字面量、`log::` 消息、`AppError` Display、IPC 事件名、`serde` 属性值。

- **同一文件内不中英混排**。
- 领域术语保留英文（`embedding`、`checkpoint`、`rerank`、`LTS`），rustdoc 链接（`` [`Foo`] ``）不翻译。
- 历史：2026-11-05 起由英文改为中文，范围见 `openspec/changes/src-tauri-readability/`。

**文档门**：`cargo make docs-check` 扫 `crates/desktop/src`——无中文的注释判失败；每个 `#[tauri::command]` 函数**属性上方**必须有 `///` 文档（`crates/desktop/src/app/commands/` 下）。

## 类型与安全

- **敏感信息**：禁止硬编码 API Key / 密码 / Token，统一走 `process.env` 或 keychain。
- **SQL**：全部参数化（`rusqlite::params!`），禁止字符串拼接：

```rust
// ✅
conn.execute("UPDATE sessions SET title = ?1 WHERE id = ?2", params![title, id])?;
// ❌
let sql = format!("UPDATE sessions SET title = '{}' WHERE id = '{}'", title, id);
```

- **日志脱敏**：不打印明文密码 / key / 隐私；Provider 输出时遮盖为 `"sk-...xxxx"`。
- **类型安全**：禁止 `as any`、`@ts-ignore`、`@ts-expect-error`；Rust 优先强类型枚举；TS 严格模式 `noUnusedLocals` / `noUnusedParameters`（未用参数加 `_`）。
- `crates/desktop/clippy.toml` 禁 `unwrap`/`expect`；CI 以 `-D warnings` 跑 clippy。

## 字符串与编码

- **禁止按字节切片**：`&s[..s.len().min(n)]` 会切在多字节字符中间 panic（`byte index N is not a char boundary`）。所有预览/截断用 `core::util::truncate_chars(s, n)`；注意 `s.len()` 是字节数。
- **源码 UTF-8 无 BOM**：PowerShell 写 `.rs` 用 `UTF8Encoding($false)`。仓库 `core.autocrlf=true` 且无 `.gitattributes`，工作区 CRLF、仓库内 LF。

## 第三方依赖

原生优先：字符串/数组用 std 或 ES6+，日期用 `chrono` / `Intl.DateTimeFormat`，HTTP 用 `reqwest` / `fetch`，校验用 `serde` / `zod`。

- **允许**：`reqwest`、`fetch`、`zod`、`serde` / `serde_json`。
- **禁用**：已废弃的 `request`、`moment.js`。
- 引入新包前：`cargo audit` / `npm audit` 查 CVE → 确认 MIT / Apache-2.0 → 看社区活跃度 → 优先单一功能轻量模块，拒绝"全家桶"。

## 项目配置约定

- **CSP**：`connect-src` 白名单在 `crates/desktop/tauri.conf.json`；新增 provider 或改 base URL 需同步添加。
- **`beforeDevCommand`**：写成对象 `{ "script": "npm run dev", "cwd": "./frontend" }`，不依赖 `dirs.frontend` 推断；改回字符串会在 `crates/desktop` 下执行，vite 起不来。
- **锁文件**：workspace 只保留根 `Cargo.lock`，子目录跑 cargo 不要生成第二份。

## 自检

- 提交前手动跑：`cargo make docs-check`、`cargo make ui-lint`（CI 不跑这两项）。
- 完整校验走 `cargo make ci`；命令全表见根 [AGENTS.md](../../AGENTS.md) 第 1 段。
