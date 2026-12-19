//! 变异操作（安装/删除/更新/检查）结果判定与错误细节。

use agent_core::error::{AppError, Result};

use super::cli;

/// 把 `skills check` 的结果归类为 `(has_updates, has_failures)`。
///
/// CLI 用退出码 1 同时表示「有更新」与「检查失败」。失败关键词
/// （`failed`、`error`、`denied`、`cannot`）优先于 `update` 一词，因此
/// "failed to check for updates" 判为失败；否则非零退出且输出提到 `update`
/// 判为有更新，其余非零退出判为失败。退出码缺失（进程被杀）始终判为失败。
pub fn interpret_check(code: Option<i32>, output: &str) -> (bool, bool) {
    match code {
        Some(0) => (false, false),
        _ => {
            let output = output.to_lowercase();
            let failed = ["failed", "error", "denied", "cannot"]
                .iter()
                .any(|keyword| output.contains(keyword));
            if failed {
                (false, true)
            } else if output.contains("update") {
                (true, false)
            } else {
                (false, true)
            }
        }
    }
}

/// 接受一次写调用：成功返回 stdout，否则返回带 CLI 诊断的错误。
/// 写操作没有值得保留的「部分成功」语义；调用方事后会重新列出以显示真实
/// 状态。
pub(super) fn accept_mutation(output: cli::CliOutput) -> Result<String> {
    if output.success {
        return Ok(output.stdout.trim().to_string());
    }

    Err(AppError::Skill(mutation_failure_detail(&output)))
}

/// 优先用 stderr，其次 stdout，最后退出码。
pub(super) fn mutation_failure_detail(output: &cli::CliOutput) -> String {
    let stderr = output.stderr.trim();
    if !stderr.is_empty() {
        return stderr.to_string();
    }

    let stdout = output.stdout.trim();
    if !stdout.is_empty() {
        return stdout.to_string();
    }

    output
        .code
        .map(|code| format!("exit code {code}"))
        .unwrap_or_else(|| "unknown error".to_string())
}
