# 代码风格与规范

> 承接根 [AGENTS.md](../../AGENTS.md) 第 2 段。本文是编码细则，按需加载；架构见 [architecture.md](architecture.md)。

## 代码注释与说明文档

- **禁止在代码与配置中添加任何注释**：Rust 的 `//`、`///`、`//!`、`/* */`，前端的 `//`、`/* */`、JSDoc、JSX 注释，以及脚本、CSS、TOML、YAML、JSONC、`.gitignore` 注释一律不允许；shebang（`#!`）除外。
- 需要说明的业务规则、边界条件、设计取舍与示例写到 `docs/code-notes/` 对应模块文档（索引见 [README](../code-notes/README.md)），或写到 `docs/agents/`、`docs/design/`、`docs/prd/` 等说明文档，不要写进代码。
- 保持英文：标识符、字符串字面量、`log::` 消息、`AppError` Display、IPC 事件名、`serde` 属性值。
- **文档门**：`cargo make docs-check` 与 `cargo make ci` 运行 `scripts/check-no-comments.mjs`，命中任意代码注释即失败；提交前另需手动跑 `cargo make docs-check`。

## 类型与安全

- **敏感信息**：禁止硬编码 API Key / 密码 / Token，统一走 `process.env` 或 keychain。
- **SQL**：全部参数化（`rusqlite::params!`），禁止字符串拼接：

正确写法：

```rust
conn.execute("UPDATE sessions SET title = ?1 WHERE id = ?2", params![title, id])?;
```

错误写法：

```rust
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

- **CSP**：`crates/desktop/tauri.conf.json` 的 `connect-src` 仅允许本地 IPC（`'self' ipc: http://ipc.localhost`）；模型请求由 daemon 发出，新增 provider 或改 base URL 无需修改桌面 CSP。
- **`beforeDevCommand`**：写成对象 `{ "script": "npm run dev", "cwd": "./frontend" }`，不依赖 `dirs.frontend` 推断；改回字符串会在 `crates/desktop` 下执行，vite 起不来。
- **锁文件**：workspace 只保留根 `Cargo.lock`，子目录跑 cargo 不要生成第二份。

## 自检

- `cargo make ci` 已包含无代码注释校验与 `ui-lint`；提交前另手动跑 `cargo make docs-check`、`cargo make board-check`、`cargo make flow-check`（提示词/看板/阶段门不在 `ci` 内）。
- 完整校验走 `cargo make ci`；命令全表见根 [AGENTS.md](../../AGENTS.md) 第 1 段。
