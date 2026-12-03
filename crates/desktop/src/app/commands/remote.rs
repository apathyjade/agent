//! `rpc` 代理：把前端的协议调用转给常驻 daemon。
//!
//! 只有远程模式注册了 [`RemoteState`]；本地模式下调用本命令会得到
//! `state not managed`，这是有意的——本地模式仅供后端调试，界面走协议。

use tauri::State;

use crate::app::remote::{map_client_error, RemoteState};

/// 通用协议入口。
///
/// `window.*` 由桌面端本地处理（窗口属于外壳，不属于 agent 协议），
/// 其余方法原样转发给 daemon。
#[tauri::command]
pub async fn rpc(
    window: tauri::Window,
    state: State<'_, RemoteState>,
    method: String,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let params = params.unwrap_or(serde_json::Value::Null);
    if let Some(action) = method.strip_prefix("window.") {
        return window_action(&window, action, &params);
    }

    state
        .client
        .request(&method, params)
        .await
        .map_err(map_client_error)
}

/// 窗口相关的本地动作。
fn window_action(
    window: &tauri::Window,
    action: &str,
    params: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    match action {
        "set_window_position" => {
            let x = int_param(params, "x")?;
            let y = int_param(params, "y")?;
            window
                .set_position(tauri::PhysicalPosition::new(x, y))
                .map_err(|error| error.to_string())?;
            Ok(serde_json::Value::Null)
        }
        other => Err(format!("unknown window method `{other}`")),
    }
}

/// 读取必填的整数参数。
fn int_param(params: &serde_json::Value, key: &str) -> Result<i32, String> {
    params
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .map(|value| value as i32)
        .ok_or_else(|| format!("missing integer parameter `{key}`"))
}
