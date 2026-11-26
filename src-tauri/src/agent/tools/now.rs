//! `now` 工具：返回当前时间（UTC、本地、偏移、Unix 毫秒）。

use chrono::{DateTime, Local};
use rig::completion::ToolAnnotations;
use rig::tool::{Tool, ToolContext, ToolExecutionError};
use schemars::JsonSchema;
use serde::Deserialize;

/// `now` 无参数。
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NowArgs {}

/// 当前时间工具。
#[derive(Clone, Copy, Debug, Default)]
pub struct Now;

impl Tool for Now {
    const NAME: &'static str = "now";
    type Args = NowArgs;
    type Output = String;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "Return the current time as UTC, local time, offset and unix milliseconds".to_string()
    }

    fn parameters(&self) -> serde_json::Value {
        rig::__core::tool::args_schema::<NowArgs>()
    }

    fn annotations(&self) -> ToolAnnotations {
        ToolAnnotations::default()
            .with_title("Now")
            .with_read_only(true)
            .with_destructive(false)
            .with_open_world(false)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        _args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        Ok(render_now(Local::now()))
    }
}

/// 渲染四行时间信息。
pub fn render_now(now: DateTime<Local>) -> String {
    let utc = now.with_timezone(&chrono::Utc);
    format!(
        "utc: {}\nlocal: {}\noffset: {}\nunix_ms: {}",
        utc.format("%Y-%m-%dT%H:%M:%SZ"),
        now.format("%Y-%m-%d %H:%M:%S"),
        now.format("%:z"),
        now.timestamp_millis()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn renders_four_parseable_lines() {
        let at = Local
            .with_ymd_and_hms(2026, 11, 24, 17, 12, 33)
            .unwrap();
        let out = render_now(at);
        let expected_utc = at
            .with_timezone(&chrono::Utc)
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string();
        assert!(out.contains(&format!("utc: {expected_utc}")), "{out}");
        assert!(out.contains("local: 2026-11-24 17:12:33"), "{out}");
        assert!(out.contains("offset: "), "{out}");
        assert!(
            out.contains(&format!("unix_ms: {}", at.timestamp_millis())),
            "{out}"
        );
        assert_eq!(out.lines().count(), 4, "{out}");
    }
}
