//! M687：启动联网失败提示的**稳定码**（`host/accounts/startup_net.rs`）。
//!
//! ## 为什么码住在 dto
//!
//! 与 [`crate::dto::host_reasons`] / [`crate::dto::versions_reasons`] 同一条理由：`unlucky_i18n::Key`
//! 过不了进程边界，presenter 只能给**字符串码**；UI 侧接线表（`app/view/toast/keys/startup_net.rs`）
//! 把码映到目录 `Key`。
//!
//! ## 这些码取代了什么
//!
//! 改前只有一条码 `toast.startup_net.failed`，句子外壳在目录里，但 `{names}`（「版本清单、自更新
//! 检查」）与 `{hint}`（「；可…重试」）仍由 presenter 拼中文参数——同一句话的两段中文分居两地，
//! 英文界面下必然露馅。这里把**哪一段失败 + 重试入口**一起搬进码本身：一个组合一条模板，参数为空。
//!
//! | 码 | 失败的那一段 | 参数 |
//! |---|---|---|
//! | [`STARTUP_NET_VERSIONS_CODE`] | 只有版本清单 | — |
//! | [`STARTUP_NET_UPDATE_CODE`] | 只有自更新检查 | — |
//! | [`STARTUP_NET_BOTH_CODE`] | 两段都失败 | — |
//!
//! 句子因此比改前短：不再有「{names}」与「{hint}」两句被替换进来，但两条重试入口仍逐条写在模板里
//! （见 `catalog/toast.rs` 链尾）。不逐字，属任务书明示的预期。

/// 只有版本清单没取到（`toast.startup_net.versions`）。
pub const STARTUP_NET_VERSIONS_CODE: &str = "toast.startup_net.versions";
/// 只有自更新检查没完成（`toast.startup_net.update`）。
pub const STARTUP_NET_UPDATE_CODE: &str = "toast.startup_net.update";
/// 版本清单与自更新检查都没完成（`toast.startup_net.both`）。
pub const STARTUP_NET_BOTH_CODE: &str = "toast.startup_net.both";

/// 全部 M687 稳定码（app-iced 的守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具。
pub const STARTUP_NET_REASON_CODES: &[&str] = &[
    STARTUP_NET_VERSIONS_CODE,
    STARTUP_NET_UPDATE_CODE,
    STARTUP_NET_BOTH_CODE,
];

// 旧码 `toast.startup_net.failed` 已在 M687 退役：常量 / `toast::CODES` / 接线表 / 夹具全部删除，
// 不再有生产者；目录里的 `Key::ToastStartupNetFailed` 保留为 legacy（金表是 `Key::ALL` 的 index
// 镜像，删 key 会平移其后全部 index）。
