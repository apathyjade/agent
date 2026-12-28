//! `initialize` 握手的载荷与管道命名规则。
//!
//! 客户端与服务端共用这些类型，避免两侧各写一遍字段名。字段一律可缺省，
//! 便于旧客户端继续握手。

use serde::{Deserialize, Serialize};

use crate::PROTOCOL_VERSION;

/// 客户端在握手时提交的信息。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InitializeParams {
    /// 客户端版本，仅用于日志与诊断。
    #[serde(default)]
    pub client_version: String,
    /// 断线重连时的最后已收序号；缺省表示不补发。
    #[serde(default)]
    pub since_seq: Option<u64>,
}

/// 服务端握手结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitializeResult {
    /// 协议版本；与客户端不一致时不得继续交互。
    pub protocol_version: u32,
    /// 服务端构建版本，供升级排障。
    pub server_version: String,
    /// 是否有进行中的回合；决定升级时能否安全终止旧 daemon。
    pub busy: bool,
    /// 事件流当前最大序号；客户端据此判断补发是否出现缺口。
    pub last_seq: u64,
    /// 服务端进程 id；旧版本或字段缺失时为 0。
    ///
    /// 只有确认协议版本不兼容、且服务端空闲时，客户端才会用它终止旧进程。
    #[serde(default)]
    pub pid: u32,
}

impl InitializeResult {
    /// 协议版本是否与本地一致。
    pub fn is_compatible(&self) -> bool {
        self.protocol_version == PROTOCOL_VERSION
    }
}

/// Windows 命名管道的固定前缀。
#[cfg(windows)]
const PIPE_PREFIX: &str = r"\\.\pipe\agent-";

/// 把用户名规整成可放进端点名的一段：小写，非字母数字折叠为 `-`。
///
/// 空结果回落到 `default`，避免生成空 slug。
fn user_slug(user: &str) -> String {
    let mut slug = String::new();
    let mut pending_dash = false;
    for ch in user.chars() {
        let ch = ch.to_ascii_lowercase();
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(ch);
        } else {
            pending_dash = true;
        }
    }

    if slug.is_empty() {
        slug.push_str("default");
    }
    slug
}

/// 生成指定用户的本地 IPC 端点名。
///
/// - Windows：`\\.\pipe\agent-<slug>`（命名管道）。
/// - Unix：`$XDG_RUNTIME_DIR/agent-<slug>.sock`，缺省为
///   `<temp_dir>/agent-<slug>.sock`（文件系统域套接字）。
pub fn pipe_name_for(user: &str) -> String {
    let slug = user_slug(user);
    #[cfg(windows)]
    {
        format!("{PIPE_PREFIX}{slug}")
    }
    #[cfg(unix)]
    {
        let file = format!("agent-{slug}.sock");
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()) {
            return std::path::Path::new(&dir)
                .join(&file)
                .to_string_lossy()
                .into_owned();
        }
        std::env::temp_dir()
            .join(&file)
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(not(any(windows, unix)))]
    {
        format!("agent-{slug}")
    }
}

/// 当前用户的默认本地 IPC 端点：`pipe_name_for(<USER>)`。
pub fn default_pipe_name() -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    pipe_name_for(&user)
}
