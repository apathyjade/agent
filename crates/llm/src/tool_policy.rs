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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleEffect {
    Allow,
    Ask,
    Deny,
}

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

#[derive(Debug, Default)]
pub struct RunPolicyState {
    decisions: HashMap<String, ToolCallStatus>,
    footprints: Vec<(String, rig::__core::tool::Touches)>,
    released: Arc<tokio::sync::Notify>,
    abs_writes: Vec<String>,
}

impl RunPolicyState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, call_id: impl Into<String>, status: ToolCallStatus) {
        self.decisions.entry(call_id.into()).or_insert(status);
    }

    pub fn set(&mut self, call_id: impl Into<String>, status: ToolCallStatus) {
        self.decisions.insert(call_id.into(), status);
    }

    pub fn decisions(&self) -> HashMap<String, ToolCallStatus> {
        self.decisions.clone()
    }

    pub fn register_footprint(
        &mut self,
        call_id: impl Into<String>,
        footprint: rig::__core::tool::Touches,
    ) {
        self.footprints.push((call_id.into(), footprint));
    }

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

    pub fn abs_writes_snapshot(&self) -> Vec<String> {
        self.abs_writes.clone()
    }

    pub fn forget_footprint(&mut self, call_id: &str) {
        self.footprints.retain(|(id, _)| id != call_id);
    }

    pub fn conflicts(&self, footprint: &rig::__core::tool::Touches) -> bool {
        self.footprints
            .iter()
            .any(|(_, existing)| existing.conflicts_with(footprint))
    }
}

pub type SharedPolicyState = Arc<Mutex<RunPolicyState>>;

pub fn shared_state() -> SharedPolicyState {
    Arc::new(Mutex::new(RunPolicyState::new()))
}

pub struct ToolPolicyHook {
    state: SharedPolicyState,
    approval: Option<Arc<dyn ApprovalGate>>,
    meta: Arc<ToolMetaMap>,
}

impl ToolPolicyHook {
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
            let annotations = tool_meta.map(|m| m.annotations.clone()).unwrap_or_else(|| {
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
                    guard.forget_footprint(&call_id.to_string());
                    guard.released.notify_waiters();
                }
            }
            OutcomeAction::Proceed
        }
    }
}

fn record(state: &SharedPolicyState, call_id: &str, status: ToolCallStatus) {
    if let Ok(mut guard) = state.lock() {
        guard.set(call_id, status);
    }
}

const RESERVE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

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

        state.record("call_1", ToolCallStatus::Rejected);
        state.record("call_1", ToolCallStatus::Completed);

        assert_eq!(
            state.decisions().get("call_1"),
            Some(&ToolCallStatus::Rejected)
        );
    }
}
