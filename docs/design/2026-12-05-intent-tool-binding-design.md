# 意图路由强制工具调用设计

> 状态：待批准
> 日期：2026-12-05
> 相关：`docs/prd/intent-per-turn-clarification.md`、`crates/llm/src/intent/classifier.rs`

## 1. 为什么

当前每轮路由让模型在提示词里输出自由 JSON（`classifier.rs:354` 的 `build_decompose_prompt`），再靠宽松解析兜底。模型可以夹带解释文本，字段缺失只能重试；识别结果也没有和「当次问题」建立可查询的绑定，只以 `turn_intent` 事件一次性发给前端。

## 2. 目标

- 用户消息落库后，模型必须通过**强制工具调用**返回结构化的意图结果，而不是自由文本。
- 结果按 `turn_id + session_id` 落库，与当次用户消息绑定，可追溯。
- 保留每轮路由、澄清、chat/clarify 兜底与计划预览的现有语义。
- provider 不支持强制 `tool_choice` 时有明确降级，不阻塞会话。

## 3. 非目标

- 不改计划组装（`intent_plan`）与预览/确认流程。
- V1 不改会话级领域绑定规则：领域仍是会话 `pinned` 的硬过滤。
- 不做跨领域的意图合并。

## 4. 约束（已核实）

- Rig 0.46 的 `CompletionRequest` 支持 `.tool_choice(ToolChoice::Required | Specific { function_names })`（`rig-core-0.46.0/src/completion/request.rs:1625`、`message.rs:1558`）。
- Anthropic 会拒绝强制 `tool_choice`（`spec.rs:296`、`request.rs:1175` 的 `rejects_forced_tool_choice`），必须有降级。
- 分类器当前只经 `ProviderBox::prompt(preamble, prompt)` 调用（`classifier.rs:201`），没有工具通道。
- `session_turn_logs` 已有 `turn_id` 主键与 `entries_json`（`repository.rs:353`），但没有意图字段。

## 5. 方案（已选 A：强制工具调用）

### 5.1 Provider 通道

在 `crates/llm/src/provider.rs` 的 `ProviderBox` 增加：

```rust
async fn call_tool(
    &self,
    preamble: &str,
    prompt: &str,
    tool_name: &str,
    parameters: serde_json::Value, // JSON Schema
    force: bool,
) -> Result<serde_json::Value>; // 返回工具参数
```

`RigProvider` 用 `CompletionRequest` + `.tools([ToolDefinition])` + `.tool_choice(ToolChoice::Specific { function_names: vec![tool_name] })` 实现；`force=false` 时用 `ToolChoice::Auto`。只取返回消息里的 tool call 参数，不执行工具。

### 5.2 工具契约

工具名 `bind_turn_intent`，参数：

```json
{
  "type": "object",
  "required": ["intents"],
  "additionalProperties": false,
  "properties": {
    "intents": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["intent_id", "instruction", "confidence"],
        "properties": {
          "intent_id": { "type": "string", "enum": ["<本回合候选 id>"] },
          "instruction": { "type": "string" },
          "confidence": { "type": "number", "minimum": 0, "maximum": 1 }
        }
      }
    }
  }
}
```

服务端二次校验：`intent_id` 必须属于本回合候选（`enum` 不可信），`confidence` 越界丢弃该条。通过后仍交给 `classify_outcome` 产出 `Chat / Clarify / Task / Unavailable`，保持单一判定入口。

### 5.3 绑定落库

- `session_turn_logs` 增加 `intent_json TEXT`（迁移，旧行为 NULL）。
- 路由成功后写入 `{ intents, source: "tool_call", confidence, at }`。
- **会话不保存意图**：意图只解释当次问题，不写 `sessions`，也不派生「会话当前意图」。

### 5.4 降级与失败

1. provider 返回「不支持强制 tool_choice」→ 以 `force=false` 重试一次。
2. 仍未产生 tool call → 回退现有自由 JSON 解析（保留一个版本），并记 trace `source=fallback`。
3. 超时沿用 `route_timeout_ms` → `Unavailable`，不落绑定。

## 6. 已定

- **意图 ≠ 会话字段**：意图只描述当次问题，按 `turn_id` 落 `session_turn_logs.intent_json`，不写会话、不派生会话当前意图。
- **领域是会话字段且锁定**：会话第一次问题之前必须选定意图领域；发出第一条消息后不可修改。新会话不再自动绑定全局 active 领域，未选领域时发送被拒绝。
- 领域仍是路由硬过滤；工具只返回意图，不返回 `domain_id`。

## 7. 影响文件

- `crates/llm/src/provider.rs`、`crates/llm/src/rig.rs`（工具通道）
- `crates/llm/src/intent/classifier.rs`、`router.rs`（新调用 + 校验）
- `crates/core/src/db/`（迁移 + 读写）
- `crates/api/src/session.rs`（落库、事件）
- 测试：fake provider 返回 tool call、候选外 id 拒绝、降级路径、绑定落库
