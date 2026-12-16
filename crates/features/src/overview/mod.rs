//! 项目概况：分层事实（L1）、指纹判脏、快照存储与提示词组装。
//!
//! 纯逻辑全部放在本模块，由上层 `api` 服务组合审批与模型调用。

pub mod facts;
pub mod fingerprint;
pub mod prompt;
pub mod store;
