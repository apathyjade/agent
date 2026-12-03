//! 运行时能力层：工具链检测/安装与应用级项目环境探测。
//!
//! 只依赖 `agent-core`；与 `agent-llm` 并列，二者互不依赖。

pub mod project_env;
pub mod toolchain;
