# 可复用澄清流程设计（Clarification Flow）

- 日期：2026-12-17
- 状态：待评审
- 关联：任务规划（`todo_write` / `plan_dag`）、工具审批通道（`crates/agent/src/tools/approval.rs`）

## 1. 背景与意图

任务规划阶段，模型在生成任务清单（线性 `todo_write` 或依赖图 `plan_dag`）时，经常遇到
多方案并列或信息不足的情况。今天的做法是在正文里用自然语言反问，用户只能文本回答，
既慢又容易被误读。

本设计要做的：提供一条**独立、可复用的澄清流程**。模型在需要时调用澄清工具，向用户
抛出结构化问题（单选 / 多选，每题可选兜底自由输入）。用户在**输入框上方的操作面板**
（非模态弹窗）作答，答案以工具结果形式回到**同一回合**，模型继续生成任务清单。

澄清流程本身与业务解耦：澄清结束时通过**回调**把结果交给发起方。任务规划是第一个
接入方，后续其他业务（如意图路由、记忆写入确认）可以复用同一套流程。

## 2. 目标与非目标

### 目标

- 模型可在回合中途发起澄清，阻塞等待答案后继续本回合。
- 问题支持：单选、多选、每题可选的兜底自由输入；一次调用携带多道题、一次性提交。
- 澄清流程可复用：核心服务不依赖任务规划，业务方通过回调/等待句柄接入。
- 用户界面：输入框上方弹出操作区域，复用 `ToolApprovalBar` 的挂载位置与交互风格。
- 用户可随时"跳过"，跳过后模型按默认方案继续，不卡死回合。

### 非目标

- 不改动意图路由现有的文本澄清（`routing.clarify` + `clarification_sessions`）；它保持原样，
  未来可作为新流程的一个接入方再迁移。
- 不做模态弹窗、不做独立页面。
- 不支持 DAG 节点执行期间的澄清：节点回合是隔离、静默的，本流程只服务规划回合。
- 不支持条件题 / 嵌套题 / 富文本选项。

### 反目标（技术上成立也算失败）

- 面板出现后用户无法跳过或取消，回合被永久挂起。
- 澄清结果在历史里不可读（只剩一个空工具调用）。
- 模型每一步都滥用澄清，把规划变成问卷。
- 业务方为了接入澄清而复制粘贴一大段通道代码。

## 3. 约束

- 桌面端是瘦客户端，经 JSON-RPC 连 `agent-server`；事件与答复必须走和工具审批相同的
  链路（事件推送 + IPC/RPC 方法），不能只在前端本地实现。
- 工具在 dispatch 边界同步等待，参考 `ToolApprovalService`：`oneshot` 通道 +
  `Mutex<HashMap<id, sender>>`。
- `clippy.toml` 禁止 `unwrap`/`expect`；注释用简体中文。
- 前端不得使用 `as any` / `@ts-ignore`。

## 4. 方案对比

| 方案 | 说明 | 结论 |
|------|------|------|
| A. 阻塞式澄清工具 + 输入框上方面板 + 通用 broker 回调 | 模型调用工具 → 面板 → 答案回填工具结果 → 同回合继续 | **采用** |
| B. 扩展意图澄清（文本问答，下一回合恢复） | 复用 `clarification_sessions` | 不满足"同回合继续生成清单"，且只有文本回答 |
| C. 模型输出约定标记，前端拦截渲染 | 不改工具层 | 侵入模型输出格式，无法被其他业务复用，历史不可读 |

采用 A。B、C 的问题正是本设计要避免的。

## 5. 设计

### 5.1 分层与数据模型

核心类型放 `crates/core`（叶层，可被 agent / api / features / server 复用），
例如 `crates/core/src/clarify.rs`：

```rust
/// 一道澄清题。
pub struct ClarificationQuestion {
    pub id: String,            // 内部生成（q1、q2…），不由模型指定
    pub header: Option<String>,// 短标签，UI 用
    pub prompt: String,        // 问题正文
    pub options: Vec<ClarificationOption>,
    pub multi: bool,           // false = 单选，true = 多选
    pub allow_freeform: bool,  // 是否展示兜底自由输入
}

/// 一个选项。
pub struct ClarificationOption {
    pub value: String,        // 返回给模型的稳定值（同一题内唯一）
    pub label: String,        // 展示文案
    pub description: Option<String>,
}

/// 用户对一道题的回答。
pub struct ClarificationAnswer {
    pub question_id: String,
    pub selected: Vec<String>,     // 选中的 value
    pub freeform: Option<String>,  // 兜底输入内容
}

/// 一次澄清的结局。
pub enum ClarificationOutcome {
    Answered(Vec<ClarificationAnswer>),
    Skipped,      // 用户点了跳过
    Cancelled,    // 回合被中止
}
```

### 5.2 通用澄清 broker（可复用核心）

`ClarificationBroker`（放 `crates/core`，持有 `Arc<dyn EventSink>`）：

- `ask(request) -> impl Future<Output = ClarificationOutcome>`：登记一条 pending 请求、
  推送事件、await 结果。工具适配器直接 await。
- `ask_with(request, callback)`：登记请求并在结果到达时调用
  `Box<dyn FnOnce(ClarificationOutcome) + Send>`。**这是"澄清结束的回调"边界**：
  不同业务注册自己的后续处理，broker 不关心业务语义。
- `respond(id, outcome) -> bool`：由 RPC 层调用，唤醒等待者或触发回调；找不到 id 返回
  `false`（可能已取消）。
- `cancel_turn(session_id)`：回合中止时把所有 pending 请求以 `Cancelled` 解决，
  保证工具循环正常展开。

请求生命周期只在内存中，不落库。

### 5.3 事件与 RPC 通道

照抄工具审批的做法：

- 事件：新增 `clarification_request`（载荷：request id、session id、questions、
  可选 title）。前端 `listen` 接收，走 `StreamChunk` 的既有转发路径。
- 答复：新增协议方法常量 `clarification.respond`（`crates/protocol/src/methods.rs`），
  参数 `{ id, outcome }`；server dispatch 转给 broker。前端通过 `rpc()` 调用。
- 桌面端与 server 的装配位置、Tauri 事件名映射与审批一致。

### 5.4 工具适配器

新工具 `ask_user`（`crates/agent/src/tools/ask_user.rs`，在 `ToolRegistry` 注册）：

参数（面向模型，尽量简单）：

```json
{
  "title": "可选：一句话说明为什么要澄清",
  "questions": [
    {
      "header": "任务粒度",
      "prompt": "这次要拆成多细的任务？",
      "multi": false,
      "allow_freeform": true,
      "options": [
        { "label": "粗粒度（3-5 个任务）", "description": "先跑通主链路" },
        { "label": "细粒度（10+ 个任务）", "description": "每步可独立验收" }
      ]
    }
  ]
}
```

- `options` 可空：等价于纯开放问题（仅当 `allow_freeform = true` 时合法）。
- 数量上限：一次 ≤ 6 题、每题 ≤ 8 个选项；服务端校验并给出可读错误。
- 返回给模型的工具结果：逐题列出行/选项与兜底输入；`Skipped` 返回
  "用户跳过澄清，请按最合理的默认方案继续"；`Cancelled` 返回可被循环正常消费的取消结果。
- 防滥用：工具适配器在单回合内计数，默认最多 3 次 `ask_user`，超出返回错误文本要求模型
  自行决策。
- DAG 节点回合不注册该工具（节点回合静默隔离）。

### 5.5 前端

- 新组件 `ClarificationBar.tsx`（`crates/desktop/frontend/src/components/session/`），
  与 `ToolApprovalBar` 同位置挂载在输入框上方，非模态。
- 渲染：每题一个分组，单选用 radio / 分段按钮，多选用 checkbox；`allow_freeform`
  时在选项下附带紧凑输入框（"其他…"）。
- 每题必须有答案（选项或自由输入）才可提交；"提交"一次性发送全部，"跳过"随时可用。
- 状态：store 中保存当前 pending 请求（同审批的 slice 模式）；提交后清除并调用
  `clarification.respond`。
- 类型定义进 `types/index.ts` 与 `StreamChunk` 对应结构。

### 5.6 提示词接入

在任务协议提示词（`crates/core/src/prompts/builtin/task_protocol/{todo,dag,common}.md`）
加一段：生成任务清单前，若存在多个合理拆解方案或关键信息缺失，优先调用 `ask_user`
提供具体选项，而不是在正文反问；问题必须具体、给 2-8 个可区分的选项；不要询问自己能
合理决定的事。

### 5.7 取消与超时语义

- 不设任何自动超时：无人应答时永久等待（用户确认，2026-12-17），只有用户主动提交、
  跳过或中止回合才收场。
- 出口：用户提交、用户跳过、回合被用户中止（`Cancelled`）。
- 会话关闭 / 服务重启：pending 请求随进程消失，前端面板在断流时清除。

## 6. 验证思路

- Rust：broker 单测（answered / skipped / cancelled / 并发多请求 / respond 未知 id）；
  工具适配器测试（参数校验、上限、结果格式化）；协议往返测试。
- 前端：`ClarificationBar` 组件测试（单/多选、自由输入、提交载荷、跳过），
  参照 `ToolApprovalBar.test.tsx`。
- 端到端手测：在 todo 与 dag 两种模式各触发一次澄清，确认同回合继续执行。

## 7. Builder check 裁决（2026-12-17）

以陌生构建者视角评审后，问题的处置如下（"我的裁决"= 已写回本文档，直接采用）：

1. **回合中止与会话上下文**：`ask_user` 照 `SessionApprovalGate` 的做法包一层会话作用域
   （`crates/agent/src/tools/approval.rs:155-168`、`crates/agent/src/tools/registry.rs:230-239`），
   由它把 `session_id` 注入 broker；回合中止复用现有 turn cancellation 路径触发
   `cancel_turn`。具体挂载点由构建者定。
2. **并发范围（我的裁决）**：允许多个会话同时存在 pending 澄清。事件带 `session_id`，
   前端复用 `ToolApprovalBar` 的本地队列模式，跨会话请求照常显示并以 badge 标注
   （永久等待下若静默丢弃跨会话请求，对应会话会永远卡住）。
3. **`Cancelled` 的工具结果（我的裁决）**：返回普通文本结果（非 `is_error`），内容为
   "澄清已取消"；循环是否停止由外层的回合中止决定，不由工具结果决定。
4. **兜底输入与选项的关系（用户确认）**：可叠加——选中选项之外还可以补充文字，
   两者一起返回；UI 不强制互斥。
5. **断连/无人应答（用户确认）**：永久等待。面板挂着时回合保持阻塞，直到用户提交、
   跳过或手动中止回合/放弃澄清；不设自动超时。用户不操作就没有理由继续执行。
   前端断流时清空面板，服务端请求保持等待，由回合中止收场。
6. **`ask_user` 与审批策略（我的裁决）**：不走 `ToolPolicy` 审批——它本身就是用户交互，
   在策略表中显式放行。

## 8. 留给构建者的决定

- broker 挂载在具体哪个 state/服务结构里，以及与现有 `ToolApprovalService` 是否需要合一。
- 事件载荷是扩展 `StreamChunk` 字段还是新增并行结构（照审批现状选最一致的）。
- 面板的具体视觉细节（对齐 antd 6 与 Tailwind 现有风格）。
- 计数器上限是否做成配置项。
