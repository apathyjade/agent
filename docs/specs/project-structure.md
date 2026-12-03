# 项目结构规格：前端目录布局

> 来源：OpenSpec change `rename-frontend-dir`（已归档）
> 状态：生效中
> 最后更新：2026-12-03

## 概述

前端项目位于 `crates/desktop/frontend/`，与 Tauri 壳同处一个目录，使 **Tauri 项目自包含**：壳代码（Rust）、其 UI（前端）与其配置（`tauri.conf.json`、`capabilities/`、`icons/`）集中在 `crates/desktop/` 内。

## 目录布局

```
crates/desktop/
├── src/                 # Rust 壳代码
├── frontend/            # React 前端（Vite + TypeScript）
│   ├── src/
│   ├── package.json
│   └── pnpm-lock.yaml
├── tauri.conf.json      # 前端路径 / CSP / 打包配置
├── capabilities/        # Tauri 权限
├── icons/               # 应用图标（必须保持 git 跟踪）
└── Cargo.toml
```

前端目录名 SHALL 直接表达其角色，不使用 `src-` 这类历史前缀。不存在名为 `src-ui` 的目录。

## 关键约束

### Cargo workspace 不误收前端

workspace 的 `members = ["crates/*"]` glob 只匹配**一层**，`crates/desktop/frontend/` SHALL NOT 被识别为 package。

验证：`cargo metadata --no-deps` 的 package 数应为 10（纯 Rust crate 数），不含前端。

### Tauri 构建配置

`crates/desktop/tauri.conf.json` 以 `./frontend` 指向前端目录（注意是**同级**子目录，不是 `../frontend`）：

| 配置项 | 值 |
|---|---|
| `build.frontendDist` | `./frontend/dist` |
| `build.beforeDevCommand.cwd` | `./frontend` |
| `build.beforeBuildCommand.cwd` | `./frontend` |

`./frontend` 相对于 `crates/desktop/` 解析；`../frontend` 会指向不存在的 `crates/frontend`。

### 构建任务与 CI

- `Makefile.toml` 的全部 `ui-*` 任务在 `crates/desktop/frontend/` 下执行
- CI 前端 job 使用 `working-directory: ./crates/desktop/frontend`
- 项目由 **pnpm** 管理（`pnpm-lock.yaml` + `pnpm-workspace.yaml`，无 `package-lock.json`）：
  - 安装依赖用 `pnpm install --frozen-lockfile`，**不要用 `npm ci`**（对 pnpm 项目无效）
  - CI 中 `pnpm/action-setup@v4` 必须置于 `actions/setup-node@v4` **之前**，否则 `setup-node` 的 `cache: 'pnpm'` 找不到 pnpm
  - `cache-dependency-path` 指向 `crates/desktop/frontend/pnpm-lock.yaml`

### 开发环境配置

以下 SHALL 全部指向 `crates/desktop/frontend/`：

| 文件 | 配置项 |
|---|---|
| `.vscode/settings.json` | `typescript.tsdk`、`eslint.workingDirectories`、`files.exclude`、`search.exclude` |
| `.vscode/tasks.json` | 任务 `cwd` |
| `.vscode/launch.json` | `webRoot` |
| `.github/dependabot.yml` | 前端 `directory` |

### E2E 测试

`crates/desktop/frontend/playwright.config.ts` 的 `webServer.command` SHALL 从**配置文件所在目录**出发定位前端根目录，SHALL NOT 依赖硬编码的 `../src-ui`。当前写法为 `npm run dev`（playwright 默认在配置文件所在目录执行）。

### 文档同步

描述**当前**目录结构的文档 SHALL 引用 `crates/desktop/frontend/`：

- `README.md`（Project Structure 树 + 构建命令）
- `AGENTS.md`（构建章节 + 速查表）
- `docs/agents/overview.md`（目录树）
- `docs/agents/traps.md`（`tauri.conf.json` cwd 警告）

历史设计/计划文档（`docs/design/`、`docs/plans/`、`docs/roadmap/`）SHALL NOT 被改写——它们记录的是特定时间点的架构。仓库先例：`src-tauri` → `crates/desktop` 迁移时同样没有回改这些文档。

## 已知坑

### pnpm 目录搬移后需重装依赖

pnpm 用 symlink 存 store（`node_modules/.pnpm/`）。**搬动整个前端目录**后，所有链接可能指向旧路径，`npx tsc` 会报 `MODULE_NOT_FOUND`。

处理：删除 `node_modules` 后 `pnpm install --frozen-lockfile` 重装。锁文件未变即证明原本一致。

### `.gitignore` 的 png 规则不能过宽

`crates/desktop/icons/*.png` 是 Tauri 应用图标，**必须保持 git 跟踪**。`.gitignore` 只忽略前端截图产物（`crates/desktop/frontend/*.png`），不得用 `**/*.png`。
