//! 数据驱动的意图打分器与 LLM reranker。
//!
//! rerank prompt 由 [`IntentRecord`] 行拼装而成，候选的描述与示例都存放在
//! 数据库里，而不是硬编码的表格。LLM 这一步在任何失败下都返回 `None`；决策与
//! fallback 始终由路由器负责。

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use chrono::Utc;
use tokio::sync::Mutex;

use crate::intent::scope::{build_scope_prompt, parse_scope_reply, CatalogTool, ScopeDraft};
use crate::intent::ClarifyContext;
use crate::provider::ProviderRegistry;
use agent_core::db::models::{IntentRecord, Message};
use agent_core::llm_trace::TraceCtx;
use agent_core::prompts::{ids, snapshot, PromptCatalog, PromptStore};

/// 澄清上下文写进拆解 prompt 时的字符上限（含模板文字）。
const MAX_CLARIFY_CHARS: usize = 3000;

/// 拆解输入携带的最近消息条数（与 `ROUTE_HISTORY_LIMIT` 的 6 条保持一致）。
const DECOMPOSE_HISTORY_LIMIT: usize = 6;

/// 一次 rerank 的结果。
///
/// 必须把「模型明确说没有候选匹配」与「没拿到可用回答」分开：前者是可信
/// 语义结论，路由器应停止降级；后者才允许继续用 embedding / 规则兜底。
#[derive(Debug, Clone, PartialEq)]
pub enum RerankOutcome {
    /// 模型在候选集内选中了一个意图。
    Picked { intent_id: String, confidence: f32 },
    /// 模型明确回答 `none`：候选都不匹配。
    NoMatch,
    /// 调用失败、超时或回复无法解析；路由器可继续降级。
    Unavailable,
}

/// 一次拆解里的单条任务：每个任务恰绑一个意图，顺序即执行顺序。
#[derive(Debug, Clone, PartialEq)]
pub struct DecomposedItem {
    pub intent_id: String,
    pub instruction: String,
    pub confidence: f32,
}

/// 拆解调用结果。
#[derive(Debug, Clone, PartialEq)]
pub enum DecomposeOutcome {
    /// 模型返回了可解析的意图列表（可能为空 = 零意图）。
    Parsed(Vec<DecomposedItem>),
    /// 调用失败、超时或无可用候选；上层应走普通聊天兜底。
    Unavailable,
}

/// 上下文感知的拆解器边界，可在测试中注入替身。
///
/// `session_id` 用于提示缓存路由（最终映射为供应商请求的 `cache_key`）；
/// 无会话上下文传 `None`。
#[async_trait::async_trait]
pub trait IntentDecomposer: Send + Sync {
    async fn decompose(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        session_id: Option<&str>,
    ) -> DecomposeOutcome;

    /// 第二级路由：在候选资源里挑出本回合要用的子集。
    ///
    /// 默认实现不参与收窄，因此既有测试替身无需改动；只有真实 LLM 实现覆盖它。
    async fn narrow_scope(
        &self,
        _message: &str,
        _resources: &[CatalogTool],
        _session_id: Option<&str>,
    ) -> Option<ScopeDraft> {
        None
    }

    /// 带澄清上下文的拆解。
    ///
    /// 默认实现直接忽略澄清信息，测试替身因此无需改动；真实实现会把原问题
    /// 与已经答过的轮次一起写进 prompt，让「路由模块」这类短回答能接回原来的
    /// 问题。
    async fn decompose_with_clarify(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        clarify: Option<&ClarifyContext>,
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        let _ = clarify;
        self.decompose(message, recent_messages, candidates, session_id)
            .await
    }

    /// 生成下一轮追问。
    ///
    /// 默认实现不提供，调用方回落到固定模板；追问必须总能被问出来，不能因为
    /// 模型这一步失败就卡住澄清流程。
    async fn clarify_question(
        &self,
        _clarify: &ClarifyContext,
        _session_id: Option<&str>,
    ) -> Option<String> {
        None
    }

    /// 带原文留痕的拆解；默认忽略 `trace`，由真实 LLM 实现覆盖。
    async fn decompose_traced(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        clarify: Option<&ClarifyContext>,
        trace: Option<&TraceCtx>,
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        let _ = trace;
        self.decompose_with_clarify(message, recent_messages, candidates, clarify, session_id)
            .await
    }

    /// 带原文留痕的资源收窄；默认忽略 `trace`。
    async fn narrow_scope_traced(
        &self,
        message: &str,
        resources: &[CatalogTool],
        trace: Option<&TraceCtx>,
        session_id: Option<&str>,
    ) -> Option<ScopeDraft> {
        let _ = trace;
        self.narrow_scope(message, resources, session_id).await
    }
}

/// 上下文感知的 reranker 边界，可在测试中注入替身。
#[async_trait::async_trait]
pub trait IntentReranker: Send + Sync {
    async fn rerank(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        session_id: Option<&str>,
    ) -> RerankOutcome;
}

/// 上下文感知的 reranker：接收最近消息与收窄后的候选集，并允许回答 `"none"`。
pub struct LlmReranker {
    providers: Arc<Mutex<ProviderRegistry>>,
    model_id: Option<String>,
    prompts: PromptStore,
}

impl LlmReranker {
    pub fn new(providers: Arc<Mutex<ProviderRegistry>>, model_id: Option<String>) -> Self {
        Self {
            providers,
            model_id,
            prompts: agent_core::prompts::builtin_store(),
        }
    }

    /// 注入提示词快照句柄；热加载后下一次路由自动读到新正文。
    pub fn with_prompts(mut self, prompts: PromptStore) -> Self {
        self.prompts = prompts;
        self
    }

    /// 让 LLM 为 `message` 从候选中挑一个。
    ///
    /// 调用失败、超时或回复不可解析都返回 [`RerankOutcome::Unavailable`]；
    /// 模型显式回答 `"none"` 返回 [`RerankOutcome::NoMatch`]。超时由调用方负责。
    pub async fn rerank(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        session_id: Option<&str>,
    ) -> RerankOutcome {
        if candidates.is_empty() {
            return RerankOutcome::Unavailable;
        }

        let Ok(provider) = self
            .providers
            .lock()
            .await
            .resolve_or_default(self.model_id.as_deref())
        else {
            return RerankOutcome::Unavailable;
        };

        let preamble = build_rerank_prompt(candidates, &snapshot(&self.prompts));
        let prompt = build_rerank_input(message, recent_messages);
        match provider.prompt(&preamble, &prompt, session_id).await {
            Ok(reply) => parse_rerank_reply(&reply, candidates),
            Err(_) => RerankOutcome::Unavailable,
        }
    }
}

#[async_trait::async_trait]
impl IntentReranker for LlmReranker {
    async fn rerank(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        session_id: Option<&str>,
    ) -> RerankOutcome {
        LlmReranker::rerank(self, message, recent_messages, candidates, session_id).await
    }
}

impl LlmReranker {
    /// 让 LLM 把用户输入拆解为**零个或多个**候选意图。
    ///
    /// 调用失败、超时或没有候选时返回 [`DecomposeOutcome::Unavailable`]；
    /// 解析失败视为零意图。超时由调用方负责。
    pub async fn decompose(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        self.decompose_with_clarify(message, recent_messages, candidates, None, session_id)
            .await
    }

    /// 同 [`Self::decompose`]，但把进行中的澄清问答一并交给模型。
    pub async fn decompose_with_clarify(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        clarify: Option<&ClarifyContext>,
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        self.decompose_with_clarify_traced(
            message,
            recent_messages,
            candidates,
            clarify,
            None,
            session_id,
        )
        .await
    }

    /// 同 [`Self::decompose_with_clarify`]，并把请求/响应原文投递给留痕出口。
    pub async fn decompose_with_clarify_traced(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        clarify: Option<&ClarifyContext>,
        trace: Option<&TraceCtx>,
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        if candidates.is_empty() {
            return DecomposeOutcome::Unavailable;
        }

        let Ok(provider) = self
            .providers
            .lock()
            .await
            .resolve_or_default(self.model_id.as_deref())
        else {
            return DecomposeOutcome::Unavailable;
        };

        let preamble = build_decompose_prompt(candidates, &snapshot(&self.prompts));
        let prompt = build_decompose_input_with_clarify(message, recent_messages, clarify);
        let schema = build_bind_turn_intent_schema(candidates);
        let request = serde_json::json!({
            "kind": "route",
            "system": preamble,
            "user": prompt,
            "tool": BIND_TURN_INTENT_TOOL,
            "schema": schema,
        });
        let model = self.model_id.as_deref();
        let started_at = Utc::now();
        let clock = Instant::now();

        // 强制工具调用优先；后端拒绝强制 `tool_choice` 时降级为 Auto 重试一次。
        // 两次都没拿到工具调用则回退旧的自由 JSON 解析，保证会话不被阻塞。
        let args = match provider
            .call_tool(
                &preamble,
                &prompt,
                BIND_TURN_INTENT_TOOL,
                schema.clone(),
                true,
                session_id,
            )
            .await
        {
            Ok(args) => Ok(args),
            Err(_) => {
                provider
                    .call_tool(
                        &preamble,
                        &prompt,
                        BIND_TURN_INTENT_TOOL,
                        schema,
                        false,
                        session_id,
                    )
                    .await
            }
        };

        match args {
            Ok(args) => {
                if let Some(ctx) = trace {
                    ctx.record_ok(
                        model,
                        started_at,
                        clock.elapsed().as_millis() as i64,
                        &request,
                        &serde_json::json!({
                            "kind": "route",
                            "mode": "tool_call",
                            "args": &args,
                        }),
                    );
                }
                DecomposeOutcome::Parsed(parse_bind_turn_intent_args(&args, candidates))
            }
            Err(tool_error) => match provider.prompt(&preamble, &prompt, session_id).await {
                Ok(reply) => {
                    if let Some(ctx) = trace {
                        ctx.record_ok(
                            model,
                            started_at,
                            clock.elapsed().as_millis() as i64,
                            &request,
                            &serde_json::json!({
                                "kind": "route",
                                "mode": "text",
                                "text": &reply,
                            }),
                        );
                    }
                    DecomposeOutcome::Parsed(parse_decompose_reply(&reply, candidates))
                }
                Err(error) => {
                    if let Some(ctx) = trace {
                        ctx.record_err(
                            model,
                            started_at,
                            clock.elapsed().as_millis() as i64,
                            &request,
                            &format!("tool: {tool_error}; prompt: {error}"),
                        );
                    }
                    DecomposeOutcome::Unavailable
                }
            },
        }
    }

    /// 让模型针对「原问题 + 已经答过的轮次」生成下一轮追问。
    ///
    /// 失败、超时（由调用方控制）或回复为空都返回 `None`，调用方回落到固定
    /// 模板。
    pub async fn clarify_question(
        &self,
        clarify: &ClarifyContext,
        session_id: Option<&str>,
    ) -> Option<String> {
        let Ok(provider) = self
            .providers
            .lock()
            .await
            .resolve_or_default(self.model_id.as_deref())
        else {
            return None;
        };
        let input = build_clarify_question_input(clarify);
        let prompts = snapshot(&self.prompts);
        match provider
            .prompt(prompts.get(ids::ROUTING_CLARIFY), &input, session_id)
            .await
        {
            Ok(reply) => parse_clarify_question_reply(&reply),
            Err(_) => None,
        }
    }

    /// 第二级路由：让模型从资源摘要里挑出本回合要用的工具。
    ///
    /// 失败、超时（由调用方控制）或回复不可解析都返回 `None`——收窄失败必须
    /// 退回「不收窄」，而不是把工具全部裁掉。
    pub async fn narrow_scope(
        &self,
        message: &str,
        resources: &[CatalogTool],
        session_id: Option<&str>,
    ) -> Option<ScopeDraft> {
        self.narrow_scope_traced(message, resources, None, session_id)
            .await
    }

    /// 同 [`Self::narrow_scope`]，并把请求/响应原文投递给留痕出口。
    pub async fn narrow_scope_traced(
        &self,
        message: &str,
        resources: &[CatalogTool],
        trace: Option<&TraceCtx>,
        session_id: Option<&str>,
    ) -> Option<ScopeDraft> {
        if resources.is_empty() {
            return None;
        }
        let Ok(provider) = self
            .providers
            .lock()
            .await
            .resolve_or_default(self.model_id.as_deref())
        else {
            return None;
        };
        let preamble = build_scope_prompt(resources, &snapshot(&self.prompts));
        let request = serde_json::json!({
            "kind": "scope",
            "system": preamble,
            "user": message,
            "catalog_size": resources.len(),
        });
        let model = self.model_id.as_deref();
        let started_at = Utc::now();
        let clock = Instant::now();

        match provider.prompt(&preamble, message, session_id).await {
            Ok(reply) => {
                let draft = parse_scope_reply(&reply, resources);
                if let Some(ctx) = trace {
                    ctx.record_ok(
                        model,
                        started_at,
                        clock.elapsed().as_millis() as i64,
                        &request,
                        &serde_json::json!({
                            "kind": "scope",
                            "text": reply,
                            "parsed": draft.is_some(),
                        }),
                    );
                }
                draft
            }
            Err(error) => {
                if let Some(ctx) = trace {
                    ctx.record_err(
                        model,
                        started_at,
                        clock.elapsed().as_millis() as i64,
                        &request,
                        &error.to_string(),
                    );
                }
                None
            }
        }
    }
}

#[async_trait::async_trait]
impl IntentDecomposer for LlmReranker {
    async fn decompose(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        LlmReranker::decompose(self, message, recent_messages, candidates, session_id).await
    }

    async fn narrow_scope(
        &self,
        message: &str,
        resources: &[CatalogTool],
        session_id: Option<&str>,
    ) -> Option<ScopeDraft> {
        LlmReranker::narrow_scope(self, message, resources, session_id).await
    }

    async fn decompose_with_clarify(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        clarify: Option<&ClarifyContext>,
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        LlmReranker::decompose_with_clarify(
            self,
            message,
            recent_messages,
            candidates,
            clarify,
            session_id,
        )
        .await
    }

    async fn clarify_question(
        &self,
        clarify: &ClarifyContext,
        session_id: Option<&str>,
    ) -> Option<String> {
        LlmReranker::clarify_question(self, clarify, session_id).await
    }

    async fn decompose_traced(
        &self,
        message: &str,
        recent_messages: &[Message],
        candidates: &[IntentRecord],
        clarify: Option<&ClarifyContext>,
        trace: Option<&TraceCtx>,
        session_id: Option<&str>,
    ) -> DecomposeOutcome {
        LlmReranker::decompose_with_clarify_traced(
            self,
            message,
            recent_messages,
            candidates,
            clarify,
            trace,
            session_id,
        )
        .await
    }

    async fn narrow_scope_traced(
        &self,
        message: &str,
        resources: &[CatalogTool],
        trace: Option<&TraceCtx>,
        session_id: Option<&str>,
    ) -> Option<ScopeDraft> {
        LlmReranker::narrow_scope_traced(self, message, resources, trace, session_id).await
    }
}

/// 渲染 rerank 的候选列表。`none` 是显式合法的回答；模板在 `routing.rerank`。
pub fn build_rerank_prompt(candidates: &[IntentRecord], catalog: &PromptCatalog) -> String {
    let mut entries = String::new();
    for intent in candidates {
        let examples = intent
            .examples
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ");
        entries.push_str(&format!(
            "- id: {}\n  name: {}\n  when: {}\n  examples: {}\n",
            intent.id, intent.name, intent.description, examples
        ));
    }

    catalog
        .get(ids::ROUTING_RERANK)
        .replace("{{candidates}}", entries.trim_end())
}

/// 渲染当前消息，并附上一段有长度上限的最近对话。
pub fn build_rerank_input(message: &str, recent_messages: &[Message]) -> String {
    const MAX_TOTAL_CHARS: usize = 2000;
    const MAX_MESSAGE_CHARS: usize = 500;

    let mut input = String::new();
    if !recent_messages.is_empty() {
        input.push_str("近期对话（从旧到新）：\n");
        let mut used = 0usize;
        for recent in recent_messages {
            if used >= MAX_TOTAL_CHARS {
                break;
            }
            let role = match recent.role.as_str() {
                "assistant" => "助手",
                "system" => "系统",
                "tool" => "工具",
                _ => "用户",
            };
            let content: String = recent.content.chars().take(MAX_MESSAGE_CHARS).collect();
            let line = format!("{role}：{content}\n");
            used += line.chars().count();
            input.push_str(&line);
        }
        input.push('\n');
    }

    input.push_str("当前用户消息：\n");
    input.push_str(message);
    input
}

/// 渲染拆解的候选清单。零意图是显式合法的回答（空数组）；模板在 `routing.decompose`。
pub fn build_decompose_prompt(candidates: &[IntentRecord], catalog: &PromptCatalog) -> String {
    let mut entries = String::new();
    for intent in candidates {
        let examples = intent
            .examples
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(" | ");
        entries.push_str(&format!(
            "- id: {}\n  name: {}\n  when: {}\n  examples: {}\n",
            intent.id, intent.name, intent.description, examples
        ));
    }

    catalog
        .get(ids::ROUTING_DECOMPOSE)
        .replace("{{candidates}}", entries.trim_end())
}

/// 拆解工具名。
pub const BIND_TURN_INTENT_TOOL: &str = "bind_turn_intent";

/// 构造 `bind_turn_intent` 的 JSON Schema；`intent_id` 的 enum 只含本回合候选。
pub fn build_bind_turn_intent_schema(candidates: &[IntentRecord]) -> serde_json::Value {
    let ids: Vec<&str> = candidates.iter().map(|intent| intent.id.as_str()).collect();
    serde_json::json!({
        "type": "object",
        "required": ["tasks"],
        "additionalProperties": false,
        "properties": {
            "tasks": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["intent_id", "instruction", "confidence"],
                    "additionalProperties": false,
                    "properties": {
                        "intent_id": { "type": "string", "enum": ids },
                        "instruction": { "type": "string" },
                        "confidence": { "type": "number", "minimum": 0, "maximum": 1 }
                    }
                }
            }
        }
    })
}

/// 校验工具返回的参数：候选外的 id 丢弃，confidence 钳到 `0..=1`，
/// 全部无效时等价于零意图。
pub fn parse_bind_turn_intent_args(
    args: &serde_json::Value,
    candidates: &[IntentRecord],
) -> Vec<DecomposedItem> {
    // 复用自由 JSON 的校验逻辑（enum 不可信，必须二次校验）。
    parse_decompose_reply(&args.to_string(), candidates)
}

/// 渲染拆解的输入：最近对话（最多 [`DECOMPOSE_HISTORY_LIMIT`] 条）与当前消息。
pub fn build_decompose_input(message: &str, recent_messages: &[Message]) -> String {
    let start = recent_messages
        .len()
        .saturating_sub(DECOMPOSE_HISTORY_LIMIT);
    build_rerank_input(message, &recent_messages[start..])
}

/// 在常规拆解输入后面补一段 `<clarification>`：原问题 + 已答轮次。
///
/// 澄清段不占 `DECOMPOSE_HISTORY_LIMIT` 的配额，整体截到
/// [`MAX_CLARIFY_CHARS`] 个字符，避免长会话把 prompt 撑爆。
pub fn build_decompose_input_with_clarify(
    message: &str,
    recent_messages: &[Message],
    clarify: Option<&ClarifyContext>,
) -> String {
    let mut input = build_decompose_input(message, recent_messages);
    let Some(clarify) = clarify else {
        return input;
    };
    input.push('\n');
    input.push_str(&build_clarification_section(clarify));
    input
}

/// 渲染澄清段落。`round` 是已经问过几轮，用于告诉模型还剩多少轮。
fn build_clarification_section(clarify: &ClarifyContext) -> String {
    let mut section = format!(
        "已澄清内容（第 {} 轮）：\n原始请求：{}\n",
        clarify.round, clarify.original_content
    );
    for (index, round) in clarify.rounds.iter().enumerate() {
        let turn = index + 1;
        section.push_str(&format!("问{turn}：{}\n", round.question));
        if !round.answer.is_empty() {
            section.push_str(&format!("答{turn}：{}\n", round.answer));
        }
    }
    let section = agent_core::util::truncate_chars(&section, MAX_CLARIFY_CHARS);
    format!("<clarification>\n{section}\n</clarification>")
}

/// 渲染追问生成的输入：原问题 + 已答轮次 + 当前是第几问。
pub fn build_clarify_question_input(clarify: &ClarifyContext) -> String {
    let mut input = format!("原始请求：{}\n", clarify.original_content);
    for (index, round) in clarify.rounds.iter().enumerate() {
        let turn = index + 1;
        input.push_str(&format!("问{turn}：{}\n", round.question));
        if !round.answer.is_empty() {
            input.push_str(&format!("答{turn}：{}\n", round.answer));
        }
    }
    let input = agent_core::util::truncate_chars(&input, MAX_CLARIFY_CHARS);
    format!("{input}\n这是第 {} 个问题（最多 3 个）。", clarify.round + 1)
}

/// 取模型回复的第一行非空内容，剥掉常见的包裹符号。
///
/// 回复为空或只有空白时返回 `None`，调用方回落到固定模板。
pub fn parse_clarify_question_reply(reply: &str) -> Option<String> {
    let line = reply
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?
        .trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '`' | '「' | '」' | '“' | '”' | '*' | '-') || c.is_whitespace()
        });
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

/// 把 LLM 回复解析成已校验的意图项列表。
///
/// 校验规则（防幻觉）：
/// - `intent_id` 不在候选集合内 → 丢弃该项；
/// - `instruction` 为空 → 丢弃该项；
/// - `confidence` 缺失或非数值 → 记 `0.0`；
/// - 回复里没有可解析的 `tasks`（兼容旧 `intents`）数组 → 空列表（零任务）。
///
/// 保留模型给出的顺序；同一意图允许多次出现（每个任务独立）。
pub fn parse_decompose_reply(reply: &str, candidates: &[IntentRecord]) -> Vec<DecomposedItem> {
    let mut items: Vec<DecomposedItem> = Vec::new();

    for (start, _) in reply.match_indices('{') {
        let Some(end) = matching_brace_end(reply, start) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&reply[start..=end]) else {
            continue;
        };
        let entries = value
            .get("tasks")
            .or_else(|| value.get("intents"))
            .and_then(|v| v.as_array());
        let Some(entries) = entries else {
            continue;
        };

        for entry in entries {
            let Some(intent_id) = entry.get("intent_id").and_then(|v| v.as_str()) else {
                continue;
            };
            if !candidates.iter().any(|intent| intent.id == intent_id) {
                continue;
            }
            let instruction = entry
                .get("instruction")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .trim()
                .to_string();
            if instruction.is_empty() {
                continue;
            }
            let confidence = entry
                .get("confidence")
                .and_then(parse_confidence)
                .unwrap_or(0.0);
            items.push(DecomposedItem {
                intent_id: intent_id.to_string(),
                instruction,
                confidence,
            });
        }

        return items;
    }

    items
}

/// 纯靠已存数据驱动的兜底打分。
///
/// 1. 任何意图的 `examples` 出现在 `message` 中（大小写不敏感的子串）即得
///    `0.9`；多个命中时长 example 优先。
/// 2. 否则按消息与 `description` + `name` 的中文 bigram 重叠度（交并比）打分。
///
/// 返回最佳意图；所有分数都为 0 时返回 `None`。
pub fn score_intents(message: &str, intents: &[IntentRecord]) -> Option<(String, f32)> {
    let lowered_message = message.to_lowercase();

    let mut best_example: Option<(&IntentRecord, usize)> = None;
    for intent in intents {
        for example in &intent.examples {
            let lowered_example = example.trim().to_lowercase();
            // 单字 example（如「改」）几乎能匹配任何句子，会把决策从更可靠的
            // 信号手里抢走。
            if lowered_example.chars().count() < 2
                || !lowered_message.contains(lowered_example.as_str())
            {
                continue;
            }
            let matched_len = lowered_example.chars().count();
            let is_longer = match best_example {
                Some((_, best_len)) => matched_len > best_len,
                None => true,
            };
            if is_longer {
                best_example = Some((intent, matched_len));
            }
        }
    }
    if let Some((intent, _)) = best_example {
        // 故意低于 1.0：example 命中只是强提示，不是证明。
        return Some((intent.id.clone(), 0.9));
    }

    let message_bigrams = bigrams(&lowered_message);
    if message_bigrams.is_empty() {
        return None;
    }

    let mut best: Option<(&IntentRecord, f32)> = None;
    for intent in intents {
        let target = bigrams(&format!("{}{}", intent.description, intent.name).to_lowercase());
        if target.is_empty() {
            continue;
        }
        let intersection = message_bigrams.intersection(&target).count();
        let union = message_bigrams.union(&target).count();
        let score = intersection as f32 / union as f32;
        if score <= 0.0 {
            continue;
        }
        let is_better = match best {
            Some((_, best_score)) => score > best_score,
            None => true,
        };
        if is_better {
            best = Some((intent, score));
        }
    }

    best.map(|(intent, score)| (intent.id.clone(), score))
}

/// 把 LLM 回复解析成 [`RerankOutcome`]。
///
/// 容忍 markdown 代码围栏与前后文：使用第一个带 `intent` 的 JSON 对象。
/// `intent: "none"` 表示语义上的无匹配（`confidence` 可缺省）；未知 id、非有限
/// 分数或完全没有可用对象都视为 `Unavailable`。
pub fn parse_rerank_reply(reply: &str, intents: &[IntentRecord]) -> RerankOutcome {
    for (start, _) in reply.match_indices('{') {
        let Some(end) = matching_brace_end(reply, start) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&reply[start..=end]) else {
            continue;
        };
        let Some(intent) = value.get("intent").and_then(|v| v.as_str()) else {
            continue;
        };
        if intent == "none" {
            return RerankOutcome::NoMatch;
        }
        let Some(confidence) = value.get("confidence").and_then(parse_confidence) else {
            continue;
        };

        // 未知 id 只否定这一个对象；模型复述候选列表后，可能在回复更靠后的
        // 位置给出合法对象。
        if !intents.iter().any(|item| item.id == intent) {
            continue;
        }
        return RerankOutcome::Picked {
            intent_id: intent.to_string(),
            confidence,
        };
    }

    RerankOutcome::Unavailable
}

fn parse_confidence(value: &serde_json::Value) -> Option<f32> {
    let raw = value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse::<f64>().ok()))?;
    // `clamp` 不会清洗 NaN，而 NaN 会污染后续所有比较，因此非有限值让这个
    // 对象直接不可用。
    if !raw.is_finite() {
        return None;
    }
    Some((raw as f32).clamp(0.0, 1.0))
}

/// 找到从 `start` 开始的那个对象的右花括号，跳过 JSON 字符串内部的括号。
fn matching_brace_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;

    for (offset, byte) in bytes[start..].iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                in_string = false;
            }
            continue;
        }

        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(start + offset);
                }
            }
            _ => {}
        }
    }

    None
}

/// `text` 的相邻字符二元组。
fn bigrams(text: &str) -> HashSet<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 2 {
        return HashSet::new();
    }
    chars.windows(2).map(|pair| pair.iter().collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intent::ClarifyRound;
    use agent_core::db::models::IntentRecord;

    fn intent(
        id: &str,
        name: &str,
        description: &str,
        examples: &[&str],
        confidence_threshold: f64,
        fallback_intent: &str,
    ) -> IntentRecord {
        IntentRecord {
            id: id.to_string(),
            domain_id: "builtin.software_dev".to_string(),
            name: name.to_string(),
            description: description.to_string(),
            examples: examples.iter().map(|e| e.to_string()).collect(),
            workflow: String::new(),
            allowed_tools: Vec::new(),
            default_agent: String::new(),
            scope: "global".to_string(),
            enabled: true,
            version: 1,
            confidence_threshold,
            fallback_intent: fallback_intent.to_string(),
            path: "fast".to_string(),
            auto_escalate: false,
            system_prompt_appendix: String::new(),
            model_id: String::new(),
            max_iterations: None,
            role_config: Default::default(),
            sort_order: 0,
            created_at: "2026-11-04T00:00:00Z".to_string(),
            updated_at: "2026-11-04T00:00:00Z".to_string(),
        }
    }

    fn fixtures() -> Vec<IntentRecord> {
        vec![
            intent(
                "builtin.software_dev.implement",
                "实现功能",
                "把需求实现为代码，编写或修改源文件",
                &["把这段改成异步", "实现一个新函数"],
                0.7,
                "builtin.software_dev.clarify",
            ),
            intent(
                "builtin.software_dev.explain",
                "解释代码",
                "解释代码逻辑与设计原理",
                &["解释这段代码", "改成"],
                0.7,
                "",
            ),
            intent(
                "builtin.software_dev.refactor",
                "重构代码",
                "在不改变行为的前提下重构结构",
                &[],
                0.7,
                "",
            ),
            intent(
                "builtin.software_dev.clarify",
                "澄清需求",
                "当意图不明确时向用户提问",
                &[],
                0.7,
                "",
            ),
        ]
    }

    #[test]
    fn score_matches_example_substring() {
        let intents = fixtures();
        let scored = score_intents("帮我解释这段代码", &intents);
        assert_eq!(
            scored,
            Some(("builtin.software_dev.explain".to_string(), 0.9))
        );
    }

    #[test]
    fn score_prefers_longer_example_match() {
        let intents = fixtures();
        let scored = score_intents("把这段改成异步", &intents);
        assert_eq!(
            scored.map(|(id, _)| id),
            Some("builtin.software_dev.implement".to_string())
        );
    }

    #[test]
    fn score_returns_none_when_nothing_matches() {
        assert_eq!(score_intents("hello there", &fixtures()), None);
    }

    #[test]
    fn one_character_example_is_ignored() {
        let intents = vec![intent(
            "builtin.software_dev.implement",
            "实现功能",
            "写代码",
            &["改"],
            0.7,
            "",
        )];

        assert_eq!(score_intents("改一下这个", &intents), None);
    }

    #[test]
    fn parse_reply_accepts_json_fence() {
        let reply = "```json\n{\"intent\": \"builtin.software_dev.implement\", \"confidence\": 0.93, \"reason\": \"asks for code\"}\n```";
        assert_eq!(
            parse_rerank_reply(reply, &fixtures()),
            RerankOutcome::Picked {
                intent_id: "builtin.software_dev.implement".to_string(),
                confidence: 0.93,
            }
        );
    }

    #[test]
    fn parse_reply_accepts_surrounding_prose() {
        let reply = "Sure, here you go: {\"intent\": \"builtin.software_dev.explain\", \"confidence\": 0.6} Hope that helps.";
        assert_eq!(
            parse_rerank_reply(reply, &fixtures()),
            RerankOutcome::Picked {
                intent_id: "builtin.software_dev.explain".to_string(),
                confidence: 0.6,
            }
        );
    }

    #[test]
    fn parse_reply_rejects_unknown_intent() {
        let reply = "{\"intent\": \"builtin.software_dev.nope\", \"confidence\": 0.99}";
        assert_eq!(
            parse_rerank_reply(reply, &fixtures()),
            RerankOutcome::Unavailable
        );
    }

    #[test]
    fn explicit_none_is_a_match_failure_not_an_error() {
        let reply = "{\"intent\": \"none\", \"confidence\": 0.0}";
        assert_eq!(
            parse_rerank_reply(reply, &fixtures()),
            RerankOutcome::NoMatch
        );
    }

    #[test]
    fn none_without_confidence_is_still_a_match_failure() {
        let reply = "{\"intent\": \"none\"}";
        assert_eq!(
            parse_rerank_reply(reply, &fixtures()),
            RerankOutcome::NoMatch
        );
    }

    #[test]
    fn garbage_reply_is_unavailable() {
        assert_eq!(
            parse_rerank_reply("I cannot help with that.", &fixtures()),
            RerankOutcome::Unavailable
        );
    }

    #[test]
    fn bigram_overlap_scores_positive_without_example_match() {
        let intents = fixtures();
        // 没有 example 命中；重叠来自 refactor 意图描述里的「重构 / 结构」。
        let scored = score_intents("重构这个结构", &intents);
        let (id, score) = scored.expect("bigram overlap should score");
        assert_eq!(id, "builtin.software_dev.refactor");
        assert!(score > 0.0, "expected a positive score, got {score}");
    }

    #[test]
    fn non_finite_confidence_is_rejected() {
        for raw in ["NaN", "inf", "-inf"] {
            let reply = format!(
                "{{\"intent\": \"builtin.software_dev.implement\", \"confidence\": \"{raw}\"}}"
            );
            assert_eq!(
                parse_rerank_reply(&reply, &fixtures()),
                RerankOutcome::Unavailable,
                "confidence {raw} must be rejected"
            );
        }
    }

    fn message(role: &str, content: &str) -> Message {
        Message {
            id: uuid::Uuid::new_v4().to_string(),
            session_id: "session".to_string(),
            role: role.to_string(),
            content: content.to_string(),
            tool_calls: None,
            tool_call_id: None,
            tool_name: None,
            tokens: None,
            created_at: "2026-11-05T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn rerank_prompt_lists_candidates_and_none_option() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_rerank_prompt(&fixtures(), &catalog);
        assert!(prompt.contains("builtin.software_dev.implement"));
        assert!(prompt.contains("builtin.software_dev.explain"));
        assert!(prompt.contains("none"));
        assert!(prompt.contains("confidence"));
    }

    #[test]
    fn rerank_input_includes_recent_messages_and_current_message() {
        let recent = vec![
            message("user", "登录接口报 500"),
            message("assistant", "我先看日志"),
        ];

        let input = build_rerank_input("先看看日志", &recent);

        assert!(input.contains("用户：登录接口报 500"));
        assert!(input.contains("助手：我先看日志"));
        assert!(input.contains("当前用户消息：\n先看看日志"));
    }

    #[test]
    fn rerank_input_truncates_long_messages() {
        let long = "x".repeat(2000);
        let recent = vec![message("user", &long), message("assistant", &long)];

        let input = build_rerank_input("now", &recent);

        assert!(input.chars().count() < 2600);
        assert!(input.contains("当前用户消息：\nnow"));
    }

    #[test]
    fn rerank_reply_rejects_unknown_candidate() {
        let reply = "{\"intent\": \"builtin.software_dev.does_not_exist\", \"confidence\": 0.9}";
        assert_eq!(
            parse_rerank_reply(reply, &fixtures()),
            RerankOutcome::Unavailable
        );
    }

    #[test]
    fn decompose_prompt_lists_candidates_and_zero_task_contract() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_decompose_prompt(&fixtures(), &catalog);

        assert!(prompt.contains("builtin.software_dev.implement"));
        assert!(prompt.contains("builtin.software_dev.explain"));
        assert!(prompt.contains("name: 实现功能"));
        assert!(prompt.contains("when: 把需求实现为代码"));
        assert!(prompt.contains("examples: 把这段改成异步"));
        assert!(
            prompt.contains("{\"tasks\": []}"),
            "必须给出零任务的确定表达路径：{prompt}"
        );
    }

    #[test]
    fn decompose_prompt_requests_ordered_task_list() {
        let catalog = agent_core::prompts::builtin_catalog();
        let prompt = build_decompose_prompt(&fixtures(), &catalog);

        assert!(
            prompt.contains("任务清单"),
            "提示词必须要求产出任务清单：{prompt}"
        );
        assert!(
            prompt.contains("每个任务") && prompt.contains("一个意图"),
            "提示词必须要求每个任务恰绑一个意图：{prompt}"
        );
        assert!(
            prompt.contains("顺序"),
            "提示词必须要求按执行顺序排列任务：{prompt}"
        );
    }

    #[test]
    fn decompose_reply_parses_ordered_items() {
        let reply = r#"{"intents": [
            {"intent_id": "builtin.software_dev.implement", "instruction": "实现导出", "confidence": 0.91},
            {"intent_id": "builtin.software_dev.explain", "instruction": "解释现有实现", "confidence": 0.62}
        ]}"#;

        let items = parse_decompose_reply(reply, &fixtures());

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].intent_id, "builtin.software_dev.implement");
        assert_eq!(items[0].instruction, "实现导出");
        assert_eq!(items[0].confidence, 0.91);
        assert_eq!(items[1].intent_id, "builtin.software_dev.explain");
    }

    #[test]
    fn decompose_reply_empty_array_is_zero_intent() {
        assert!(parse_decompose_reply(r#"{"intents": []}"#, &fixtures()).is_empty());
    }

    #[test]
    fn decompose_reply_missing_confidence_becomes_zero() {
        let reply = r#"{"intents": [{"intent_id": "builtin.software_dev.implement", "instruction": "实现"}]}"#;

        let items = parse_decompose_reply(reply, &fixtures());

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].confidence, 0.0);
    }

    #[test]
    fn decompose_reply_drops_empty_instruction() {
        let reply = r#"{"intents": [
            {"intent_id": "builtin.software_dev.implement", "instruction": "  ", "confidence": 0.8},
            {"intent_id": "builtin.software_dev.explain", "instruction": "解释", "confidence": 0.8}
        ]}"#;

        let items = parse_decompose_reply(reply, &fixtures());

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].intent_id, "builtin.software_dev.explain");
    }

    #[test]
    fn decompose_reply_drops_hallucinated_intent() {
        let reply = r#"{"intents": [
            {"intent_id": "builtin.software_dev.does_not_exist", "instruction": "幻觉", "confidence": 0.99},
            {"intent_id": "builtin.software_dev.implement", "instruction": "实现", "confidence": 0.9}
        ]}"#;

        let items = parse_decompose_reply(reply, &fixtures());

        assert_eq!(items.len(), 1, "候选外的 id 必须被丢弃");
        assert_eq!(items[0].intent_id, "builtin.software_dev.implement");
    }

    #[test]
    fn parse_task_list_preserves_order() {
        let reply = r#"{"tasks": [
            {"intent_id": "builtin.software_dev.explain", "instruction": "先解释现状"},
            {"intent_id": "builtin.software_dev.implement", "instruction": "再实现"}
        ]}"#;

        let items = parse_decompose_reply(reply, &fixtures());

        assert_eq!(items.len(), 2);
        assert_eq!(items[0].intent_id, "builtin.software_dev.explain");
        assert_eq!(items[1].intent_id, "builtin.software_dev.implement");
    }

    #[test]
    fn parse_task_list_keeps_duplicate_intents_as_separate_tasks() {
        let reply = r#"{"tasks": [
            {"intent_id": "builtin.software_dev.implement", "instruction": "实现 A"},
            {"intent_id": "builtin.software_dev.implement", "instruction": "实现 B"}
        ]}"#;

        let items = parse_decompose_reply(reply, &fixtures());

        assert_eq!(items.len(), 2, "每个任务独立，同一意图可出现多次");
        assert_eq!(items[0].instruction, "实现 A");
        assert_eq!(items[1].instruction, "实现 B");
    }

    #[test]
    fn legacy_intents_key_still_parses_as_tasks() {
        let reply = r#"{"intents": [
            {"intent_id": "builtin.software_dev.implement", "instruction": "实现"}
        ]}"#;

        let items = parse_decompose_reply(reply, &fixtures());

        assert_eq!(items.len(), 1, "旧 intents 键必须容错读取");
        assert_eq!(items[0].intent_id, "builtin.software_dev.implement");
    }

    #[test]
    fn decompose_input_keeps_only_the_last_six_messages() {
        let recent: Vec<Message> = (1..=8)
            .map(|index| message("user", &format!("MESSAGE_{index}")))
            .collect();

        let input = build_decompose_input("now", &recent);

        assert!(!input.contains("MESSAGE_1"));
        assert!(!input.contains("MESSAGE_2"));
        assert!(input.contains("MESSAGE_3"));
        assert!(input.contains("MESSAGE_8"));
        assert!(input.contains("当前用户消息：\nnow"));
    }

    #[test]
    fn prompt_includes_original_message_and_qa() {
        let clarify = ClarifyContext {
            original_content: "帮我弄一下".to_string(),
            rounds: vec![ClarifyRound {
                question: "想改哪个模块？".to_string(),
                answer: "路由".to_string(),
            }],
            round: 1,
        };

        let prompt = build_decompose_input_with_clarify("路由模块", &[], Some(&clarify));

        assert!(prompt.contains("帮我弄一下"));
        assert!(prompt.contains("想改哪个模块？"));
        assert!(prompt.contains("路由"));
        assert!(prompt.contains("第 1 轮"));
    }

    #[test]
    fn without_clarification_the_input_is_unchanged() {
        assert_eq!(
            build_decompose_input_with_clarify("now", &[], None),
            build_decompose_input("now", &[])
        );
    }

    #[test]
    fn prompt_truncates_long_clarification_context() {
        let clarify = ClarifyContext {
            original_content: "长".repeat(5000),
            rounds: vec![],
            round: 0,
        };

        let prompt = build_decompose_input_with_clarify("now", &[], Some(&clarify));

        assert!(prompt.chars().count() <= MAX_CLARIFY_CHARS + 500);
    }

    #[test]
    fn clarify_question_input_reuses_answered_rounds() {
        let clarify = ClarifyContext {
            original_content: "帮我弄一下".to_string(),
            rounds: vec![ClarifyRound {
                question: "想改哪个模块？".to_string(),
                answer: "路由".to_string(),
            }],
            round: 1,
        };

        let input = build_clarify_question_input(&clarify);

        assert!(input.contains("帮我弄一下"));
        assert!(input.contains("想改哪个模块？"));
        assert!(input.contains("答1：路由"));
        assert!(input.contains("第 2 个问题"));
    }

    #[test]
    fn clarify_reply_takes_the_first_non_empty_line() {
        assert_eq!(
            parse_clarify_question_reply("\n\"路由的哪一段？\"\n多余的解释").as_deref(),
            Some("路由的哪一段？")
        );
        assert_eq!(parse_clarify_question_reply("   \n\t"), None);
    }

    #[test]
    fn bind_turn_intent_schema_limits_ids_to_candidates() {
        let schema = build_bind_turn_intent_schema(&fixtures());
        let ids = schema["properties"]["tasks"]["items"]["properties"]["intent_id"]["enum"]
            .as_array()
            .expect("intent_id 必须是枚举");

        assert_eq!(ids.len(), fixtures().len());
        assert!(ids.iter().any(|id| id == "builtin.software_dev.implement"));
    }

    #[test]
    fn bind_turn_intent_args_drop_unknown_ids_and_clamp_confidence() {
        let args = serde_json::json!({
            "tasks": [
                {"intent_id": "builtin.software_dev.implement", "instruction": "实现导出", "confidence": 2.5},
                {"intent_id": "ghost.intent", "instruction": "越权", "confidence": 0.9}
            ]
        });

        let items = parse_bind_turn_intent_args(&args, &fixtures());

        assert_eq!(items.len(), 1, "候选外的意图必须被丢弃：{items:?}");
        assert_eq!(items[0].intent_id, "builtin.software_dev.implement");
        assert_eq!(items[0].confidence, 1.0, "置信度必须钳到 0..=1");
    }

    #[test]
    fn bind_turn_intent_args_without_intents_is_zero_intent() {
        let args = serde_json::json!({ "tasks": [] });

        assert!(parse_bind_turn_intent_args(&args, &fixtures()).is_empty());
    }
}
