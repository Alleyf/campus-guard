//! 跨平台校园网守护核心。
//! 纯 Rust/std 实现，不含任何 GUI、Windows API 或系统托盘依赖；
//! 桌面端与 Android / iOS 移动端共用同一套门户探测、认证、自助服务与状态持久化逻辑。

pub mod adapter;
pub mod archive;
pub mod config;
pub mod connection;
pub mod diagnostics;
pub mod history;
pub mod lease;
pub mod mobile;
pub mod net;
pub mod platform;
pub mod report;
pub mod schools;
pub mod secrets;
pub mod selfservice;
pub mod state;
pub mod store;
pub mod update;
