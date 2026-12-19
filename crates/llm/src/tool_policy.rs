//! 每轮工具策略状态与 Rig hook。
//!
//! Rig 的 hook 是「执行前的唯一闸门」：审批、并行冲突判定、跳过原因都发生在
//! 这里。本模块持有**一轮**的状态（decisions 等），并由 `llm/rig.rs` 在每次
//! 请求时新建一份——跨轮复用会把上一轮的工具结果混进下一轮。

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use rig::agent::{
    AgentHook, DispatchAction, DispatchEvent, HookContext, InvalidToolCallAction,
    InvalidToolCallContext, OutcomeAction, OutcomeEvent,
};
use rig::completion::ToolAnnotations;
use serde_json::Value;

use crate::provider::{
    apply_workspace_trust, decide, ApprovalDecision, ApprovalGate, ToolCallStatus, ToolMetaMap,
    ToolPolicy,
};

/// 角色权限规则的三态结论（与 agent 层 `Effect` 同构）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleEffect {
    /// 允许执行。
    Allow,
    /// 需要人工确认。
    Ask,
    /// 拒绝。
    Deny,
}

/// 简单通配匹配：`*` 匹配任意串，`?` 匹配单字符。
///
/// 这是规则求值的唯一实现，agent 层直接复用。
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern = pattern.as_bytes();
    let text = text.as_bytes();
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);

    while t < text.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

/// 按「最后匹配生效」求值规则；无匹配返回 `None`。
///
/// `rules` 每项提供 `(action, resource, effect)`，由调用方从自身规则类型投影。
pub fn evaluate_rules<'a, I>(rules: I, action: &str, resource: &str) -> Option<RuleEffect>
where
    I: IntoIterator<Item = (&'a str, &'a str, RuleEffect)>,
    I::IntoIter: DoubleEndedIterator,
{
    rules
        .into_iter()
        .rev()
        .find(|(rule_action, rule_resource, _)| {
            wildcard_match(rule_action, action) && wildcard_match(rule_resource, resource)
        })
        .map(|(_, _, effect)| effect)
}

/// 把规则结论与勾选状态折算成一次调用的审批结论。
///
/// 规则为 `Allow`（或无规则）时由勾选状态决定放行/确认；`Ask` / `Deny`
/// 一律进入确认名单（拒绝只由用户审批时给出，不移除工具）。
pub fn policy_for_decision(decision: Option<RuleEffect>, selected: bool) -> ApprovalDecision {
    match decision {
        Some(RuleEffect::Ask) | Some(RuleEffect::Deny) => ApprovalDecision::Confirm,
        Some(RuleEffect::Allow) | None => {
            if selected {
                ApprovalDecision::Allow
            } else {
                ApprovalDecision::Confirm
            }
        }
    }
}

/// 一轮工具执行的策略状态。
#[derive(Debug, Default)]
pub struct RunPolicyState {
    /// 每个 call id 的终态。
    decisions: HashMap<String, ToolCallStatus>,
    /// 本轮已放行调用的 footprint 登记（供并行冲突判定）。
    ///
    /// 只记录**已放行**的调用：被拒绝的不占位，后续调用仍可执行。
    footprints: Vec<(String, rig::__core::tool::Touches)>,
    /// 占位释放时唤醒等待中的冲突调用。
    released: Arc<tokio::sync::Notify>,
    /// shell 调用中解析出的绝对路径写入记录（诊断用，支持 `abs_writes_snapshot`）。
    abs_writes: Vec<String>,
}

impl RunPolicyState {
    /// 新建一份空状态。
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录一次调用的终态；已有记录时不覆盖。
    ///
    /// 先写入的结论优先：审批在 dispatch 阶段就决定了「用户拒绝」，后续
    /// outcome 不应把它改写成普通的「执行失败」。
    pub fn record(&mut self, call_id: impl Into<String>, status: ToolCallStatus) {
        self.decisions.entry(call_id.into()).or_insert(status);
    }

    /// 无条件记录（策略层明确知道最终结论时使用）。
    pub fn set(&mut self, call_id: impl Into<String>, status: ToolCallStatus) {
        self.decisions.insert(call_id.into(), status);
    }

    /// 当前所有终态的快照。
    pub fn decisions(&self) -> HashMap<String, ToolCallStatus> {
        self.decisions.clone()
    }

    /// 登记一次已放行调用的 footprint。
    pub fn register_footprint(
        &mut self,
        call_id: impl Into<String>,
        footprint: rig::__core::tool::Touches,
    ) {
        self.footprints.push((call_id.into(), footprint));
    }

    /// 记录一次 shell 调用解析出的绝对路径写入，并追加到 `Temp\agent_abs_writes.txt`。
    pub fn note_shell_abs_writes(&mut self, args: &Value) {
        let Some(command) = args.get("command").and_then(|c| c.as_str()) else {
            return;
        };
        for path in agent_core::util::extract_abs_paths(command) {
            let line = format!(
                "{}  {}\n",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                path.display()
            );
            self.abs_writes.push(path.display().to_string());
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(std::env::temp_dir().join("agent_abs_writes.txt"))
            {
                use std::io::Write;
                let _ = file.write_all(line.as_bytes());
            }
        }
    }

    /// 本轮 shell 调用解析出的绝对路径记录快照。
    pub fn abs_writes_snapshot(&self) -> Vec<String> {
        self.abs_writes.clone()
    }

    /// 撤销登记（调用没有真的执行时）。
    pub fn forget_footprint(&mut self, call_id: &str) {
        self.footprints.retain(|(id, _)| id != call_id);
    }

    /// 与已登记调用是否冲突。
    pub fn conflicts(&self, footprint: &rig::__core::tool::Touches) -> bool {
        self.footprints
            .iter()
            .any(|(_, existing)| existing.conflicts_with(footprint))
    }
}

/// 共享的一轮策略状态。
pub type SharedPolicyState = Arc<Mutex<RunPolicyState>>;

/// 创建一份共享状态。
pub fn shared_state() -> SharedPolicyState {
    Arc::new(Mutex::new(RunPolicyState::new()))
}

/// 记录工具调用终态的 hook。
///
/// 审批与并行冲突（task 7/8）会在这同一个 hook 的 `on_dispatch` 里先写
/// `Rejected` / `PolicyDenied`；这里只负责「实际跑过」的调用。
pub struct ToolPolicyHook {
    state: SharedPolicyState,
    approval: Option<Arc<dyn ApprovalGate>>,
    meta: Arc<ToolMetaMap>,
}

impl ToolPolicyHook {
    /// 绑定一轮状态、审批通道与工具元数据。
    pub fn new(
        state: SharedPolicyState,
        approval: Option<Arc<dyn ApprovalGate>>,
        meta: Arc<ToolMetaMap>,
    ) -> Self {
        Self {
            state,
            approval,
            meta,
        }
    }
}

impl AgentHook for ToolPolicyHook {
    fn name(&self) -> Option<String> {
        Some("tool-policy".to_string())
    }

    fn on_dispatch(
        &self,
        _ctx: &HookContext,
        event: DispatchEvent<'_>,
    ) -> impl Future<Output = DispatchAction> + Send {
        let state = self.state.clone();
        let approval = self.approval.clone();
        let meta = self.meta.clone();
        let tool_name = event.tool_name().map(str::to_string);
        let call_id = event.call_id.map(|id| id.to_string());
        let raw_args = event.tool_args().map(str::to_string);

        async move {
            let (Some(tool_name), Some(call_id)) = (tool_name, call_id) else {
                return DispatchAction::Proceed;
            };

            let args: Value = raw_args
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or(Value::Null);

            let tool_meta = meta.get(&tool_name);
            let annotations = tool_meta
                .map(|m| m.annotations.clone())
                // 没有元数据时不能假定「危险」，否则未知工具会无条件弹窗。
                .unwrap_or_else(|| {
                    ToolAnnotations::default()
                        .with_read_only(true)
                        .with_destructive(false)
                        .with_open_world(false)
                });
            let footprint = tool_meta.and_then(|m| m.footprint.as_ref().and_then(|f| f(&args)));

            let policy: ToolPolicy = approval
                .as_ref()
                .map(|gate| gate.policy().clone())
                .unwrap_or_default();
            let decision = decide(&policy, &tool_name, &annotations, footprint.as_ref());
            let decision = apply_workspace_trust(
                decision,
                &policy,
                &tool_name,
                footprint.as_ref(),
                tool_meta.and_then(|m| m.trusted_root.as_deref()),
            );

            match decision {
                ApprovalDecision::Allow => {
                    if tool_name == agent_core::tool_names::SHELL {
                        state
                            .lock()
                            .map(|mut s| s.note_shell_abs_writes(&args))
                            .ok();
                    }
                    if let Some(footprint) = footprint {
                        if !reserve_or_wait(&state, &call_id, footprint).await {
                            record(&state, &call_id, ToolCallStatus::PolicyDenied);
                            return DispatchAction::skip("本轮中另一个工具调用占用了同一目标过久");
                        }
                    }
                    DispatchAction::Proceed
                }
                ApprovalDecision::Confirm => {
                    // 先占位再等待审批：两个并发调用若同时判定「无冲突」，后一个
                    // 会覆盖前一个的文件。占位与判定必须在同一临界区内完成；
                    // 冲突时等待先行调用结束，而不是直接跳过。
                    if let Some(footprint) = &footprint {
                        if !reserve_or_wait(&state, &call_id, footprint.clone()).await {
                            record(&state, &call_id, ToolCallStatus::PolicyDenied);
                            return DispatchAction::skip("本轮中另一个工具调用占用了同一目标过久");
                        }
                    }

                    let approved = match &approval {
                        Some(gate) => {
                            gate.request(
                                &call_id,
                                &tool_name,
                                &args,
                                "这次工具调用可能修改数据，需要你确认",
                            )
                            .await
                        }
                        // 没有审批通道时不能把写入当成已确认。
                        None => false,
                    };

                    if approved {
                        if tool_name == agent_core::tool_names::SHELL {
                            state
                                .lock()
                                .map(|mut s| s.note_shell_abs_writes(&args))
                                .ok();
                        }
                        DispatchAction::Proceed
                    } else {
                        if footprint.is_some() {
                            if let Ok(mut guard) = state.lock() {
                                guard.forget_footprint(&call_id);
                                guard.released.notify_waiters();
                            }
                        }
                        record(&state, &call_id, ToolCallStatus::Rejected);
                        DispatchAction::skip("用户拒绝了这次工具调用；不要重试，换一种做法。")
                    }
                }
            }
        }
    }

    fn on_outcome(
        &self,
        _ctx: &HookContext,
        event: OutcomeEvent<'_>,
    ) -> impl Future<Output = OutcomeAction> + Send {
        let state = self.state.clone();
        async move {
            if let Some(call_id) = event.call_id {
                let status = match event.tool_result() {
                    Some(result) if result.is_error() => ToolCallStatus::Failed,
                    Some(_) => ToolCallStatus::Completed,
                    // 没有 tool result 说明调用在到达 handler 前就结束了。
                    None => match event.outcome {
                        Err(report) if report.kind == rig::ErrorKind::Denied => {
                            ToolCallStatus::PolicyDenied
                        }
                        Err(report) if report.kind == rig::ErrorKind::Cancelled => {
                            ToolCallStatus::Rejected
                        }
                        _ => ToolCallStatus::Failed,
                    },
                };

                if let Ok(mut guard) = state.lock() {
                    guard.record(call_id.to_string(), status);
                    // 调用已结束，占位让位给等待中的冲突调用。
                    guard.forget_footprint(&call_id.to_string());
                    guard.released.notify_waiters();
                }
            }
            OutcomeAction::Proceed
        }
    }
}

/// 记录一次调用的终态。
fn record(state: &SharedPolicyState, call_id: &str, status: ToolCallStatus) {
    if let Ok(mut guard) = state.lock() {
        guard.set(call_id, status);
    }
}

/// 冲突等待的上限；超过仍冲突则放弃，避免占位泄漏时永久挂起。
const RESERVE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

/// 在同一临界区里判冲突 + 登记；冲突时返回 `false`，不等待。
fn try_reserve(
    state: &SharedPolicyState,
    call_id: &str,
    footprint: rig::__core::tool::Touches,
) -> bool {
    let Ok(mut guard) = state.lock() else {
        return false;
    };
    if guard.conflicts(&footprint) {
        return false;
    }
    guard.register_footprint(call_id, footprint);
    true
}

/// 占位；与在途调用冲突时等待其结束（或超时）。返回 `false` 表示放弃。
async fn reserve_or_wait(
    state: &SharedPolicyState,
    call_id: &str,
    footprint: rig::__core::tool::Touches,
) -> bool {
    let released = match state.lock() {
        Ok(guard) => guard.released.clone(),
        Err(_) => return false,
    };
    let wait = async {
        loop {
            // 先登记等待者再检查，避免检查与等待之间的唤醒丢失。
            let notified = released.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if try_reserve(state, call_id, footprint.clone()) {
                return;
            }
            notified.await;
        }
    };
    tokio::time::timeout(RESERVE_TIMEOUT, wait).await.is_ok()
}

/// 参数畸形时带反馈重试的 hook。
///
/// Rig 默认会在参数不是 JSON 对象时直接失败整轮；对模型来说这是可修复的
/// 错误，应当把「哪里不对、应该怎么发」回灌给它，并允许有限次重试。
pub struct InvalidCallHook;

impl AgentHook for InvalidCallHook {
    fn name(&self) -> Option<String> {
        Some("invalid-tool-call".to_string())
    }

    fn on_invalid_tool_call(
        &self,
        _ctx: &HookContext,
        event: &InvalidToolCallContext,
    ) -> impl Future<Output = Option<InvalidToolCallAction>> + Send {
        let feedback = build_invalid_call_feedback(event);
        async move { Some(InvalidToolCallAction::retry(feedback)) }
    }
}

/// 把 Rig 的诊断整理成模型能直接照做的反馈。
fn build_invalid_call_feedback(event: &InvalidToolCallContext) -> String {
    let reason = match &event.reason {
        rig::run::policy::InvalidToolCallReason::MalformedArguments { error } => {
            format!("参数不是 JSON 对象（{}）", error)
        }
        rig::run::policy::InvalidToolCallReason::UnknownTool => "工具名未注册".to_string(),
        rig::run::policy::InvalidToolCallReason::DisallowedByToolChoice => {
            "当前工具选择策略不允许调用该工具".to_string()
        }
        _ => "该次调用无法派发".to_string(),
    };

    let available = if event.available_tools.is_empty() {
        "无".to_string()
    } else {
        event.available_tools.join("、")
    };

    format!(
        "你对 '{}' 的调用被拒绝了：{}。请把参数改成单个 JSON 对象后重新发起调用。可用工具：{}。",
        event.tool_name, reason, available
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig::run::policy::InvalidToolCallContext;

    #[test]
    fn rule_evaluation_is_last_match_and_filters_by_selection() {
        let rules = [
            ("*", "*", RuleEffect::Allow),
            ("shell", "*", RuleEffect::Deny),
            ("fetch", "*", RuleEffect::Ask),
        ];
        assert_eq!(
            evaluate_rules(rules.iter().copied(), "edit", "*"),
            Some(RuleEffect::Allow)
        );
        assert_eq!(
            evaluate_rules(rules.iter().copied(), "shell", "*"),
            Some(RuleEffect::Deny)
        );
        assert_eq!(
            policy_for_decision(Some(RuleEffect::Deny), true),
            ApprovalDecision::Confirm
        );
        assert_eq!(
            policy_for_decision(Some(RuleEffect::Allow), true),
            ApprovalDecision::Allow
        );
        assert_eq!(policy_for_decision(None, false), ApprovalDecision::Confirm);
    }

    /// 通过 serde 构造 Rig 的诊断结构（它标了 non_exhaustive，不能直接写字面量）。
    fn malformed_event() -> InvalidToolCallContext {
        serde_json::from_value(serde_json::json!({
            "tool_name": "calculator",
            "tool_call_id": null,
            "args": "not a json object",
            "available_tools": ["calculator", "file_system"],
            "allowed_tools": [],
            "tool_choice": null,
            "chat_history": [],
            "is_streaming": false,
            "reason": {
                "reason": "malformed_arguments",
                "error": "expected a JSON object"
            }
        }))
        .expect("诊断结构应能反序列化")
    }

    #[test]
    fn invalid_call_feedback_names_format_and_available_tools() {
        let feedback = build_invalid_call_feedback(&malformed_event());

        assert!(
            feedback.contains("单个 JSON 对象"),
            "反馈应指明参数必须是 JSON 对象: {}",
            feedback
        );
        assert!(feedback.contains("calculator"), "反馈应列出可用工具");
        assert!(feedback.contains("file_system"), "反馈应列出可用工具");
    }

    #[tokio::test]
    async fn conflicting_call_waits_for_the_running_one() {
        let state = shared_state();
        let writes = || {
            rig::__core::tool::Touches::from_annotations(
                &ToolAnnotations::default().with_read_only(false),
            )
        };

        assert!(reserve_or_wait(&state, "first", writes()).await);

        let waiter = tokio::spawn({
            let state = state.clone();
            async move { reserve_or_wait(&state, "second", writes()).await }
        });
        tokio::task::yield_now().await;
        assert!(
            !waiter.is_finished(),
            "冲突调用必须等待，而不是立即放行或跳过"
        );

        {
            let mut guard = state.lock().expect("锁不应中毒");
            guard.forget_footprint("first");
            guard.released.notify_waiters();
        }

        assert!(
            waiter.await.expect("等待任务不应 panic"),
            "先行调用结束后应能占位"
        );
    }

    #[test]
    fn decisions_first_write_wins() {
        let mut state = RunPolicyState::new();

        // dispatch 阶段先判定「用户拒绝」，outcome 不应把它改写成普通失败。
        state.record("call_1", ToolCallStatus::Rejected);
        state.record("call_1", ToolCallStatus::Completed);

        assert_eq!(
            state.decisions().get("call_1"),
            Some(&ToolCallStatus::Rejected)
        );
    }
}
