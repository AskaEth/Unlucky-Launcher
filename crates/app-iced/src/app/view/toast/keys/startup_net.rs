//! M687：启动联网失败（`dto::startup_net_reasons`）的稳定码 → 目录 `Key`。
//!
//! 码定义在 `unlucky_presenter::dto::startup_net_reasons`（字符串常量）；这里只负责「这个码用哪条
//! 译文」。段位与 `content::TABLE` / `install::TABLE` / `settings::TABLE` / `versions::TABLE` 同形，
//! 由父模块 [`super::table`] 串成一条序列。
//!
//! 三条码参数都为空：句子外壳（含两条重试入口）全在目录里，presenter 不再拼中文片段。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    STARTUP_NET_BOTH_CODE, STARTUP_NET_UPDATE_CODE, STARTUP_NET_VERSIONS_CODE,
};

/// 启动联网失败（M687）的接线表。
pub(super) const TABLE: &[(&str, Key)] = &[
    (STARTUP_NET_VERSIONS_CODE, Key::ToastStartupNetVersions),
    (STARTUP_NET_UPDATE_CODE, Key::ToastStartupNetUpdate),
    (STARTUP_NET_BOTH_CODE, Key::ToastStartupNetBoth),
];
