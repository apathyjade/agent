use agent_core::error::{AppError, Result};

use super::cli;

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

pub(super) fn accept_mutation(output: cli::CliOutput) -> Result<String> {
    if output.success {
        return Ok(output.stdout.trim().to_string());
    }

    Err(AppError::Skill(mutation_failure_detail(&output)))
}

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
