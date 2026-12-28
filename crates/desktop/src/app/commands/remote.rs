use tauri::State;

use crate::app::remote::{map_client_error, RemoteState};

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

fn int_param(params: &serde_json::Value, key: &str) -> Result<i32, String> {
    params
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .map(|value| value as i32)
        .ok_or_else(|| format!("missing integer parameter `{key}`"))
}
