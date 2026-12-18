//! LLM 接入层：模型目录、Rig 驱动、provider 注册与提示词组装。
//!
//! 只依赖 `agent-core`；与 `agent-runtime` 并列，二者互不依赖。

pub mod catalog;
pub mod embedding;
pub mod model;
pub mod prompt;
pub mod provider;
pub mod rig;
pub mod tool_policy;
pub mod util;
