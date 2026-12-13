//! 存档失败的两种回程形状（M690 / M709）：码 + 参数，或旧整句兜底。
//!
//! 从 `host/saves.rs` 拆出（那个文件加完写路径的失败映射之后贴 400 行硬线）。判据不变：
//! `detail` 只留日志/诊断，页内红字只读 `reason`（M679 的纪律）；`prose` 是认不出码时的兜底。

use unlucky_core::game::saves::SavesError;

use crate::dto::{saves_reason, Reason, SavesFailureKind, SavesFailureView};

/// 「游戏在跑」那条失败（**没有底层原文**，detail 为空；页面只画类别句）。
///
/// M690 起，带原文的路径都走 [`failure_reason`]（码 + 参数）；本函数只剩 `blocked` 一个调用点。
pub(super) fn failure(
    instance: &str,
    kind: SavesFailureKind,
    detail: impl Into<String>,
) -> SavesFailureView {
    let detail = detail.into();
    SavesFailureView {
        instance: instance.to_string(),
        file: String::new(),
        op: None,
        kind,
        // `detail` 只留日志/诊断，页内红字只读 `reason`（M679 的纪律）。
        reason: Some(Box::new(Reason::prose(&detail))),
        detail,
    }
}

/// 带**稳定码 + 参数**的失败（M679）：`reason` 整段带进视图，UI 按当前语言现求。
///
/// `detail` 留空——这一句的原文在 `reason.args` 里（`{path}` / `{reason}`），不必再存一份。
pub(super) fn failure_reason(
    instance: &str,
    kind: SavesFailureKind,
    reason: Reason,
) -> SavesFailureView {
    SavesFailureView {
        instance: instance.to_string(),
        file: String::new(),
        op: None,
        kind,
        detail: String::new(),
        reason: Some(Box::new(reason)),
    }
}

/// core 的错误 → 「目录不可用」+ 码（**不翻译**，翻译在 app 层）。
///
/// M690：`reason` 改成码 + 参数；`detail` 留空——旧整句（`path：detail`）只在 `prose` 兜底里，
/// 不再作为独立字段上屏。
pub(super) fn unusable(instance: &str, error: &SavesError) -> SavesFailureView {
    // M707：符号链接 / 不是目录各有自己的码（`saves.symlink` / `saves.not_dir`）；其余系统
    // 错误仍走 `saves.failure.fs` 的 `{path}` + `{reason}`。`prose` 是逐字未动的 `Display`。
    failure_reason(
        instance,
        SavesFailureKind::DirUnusable,
        saves_reason(error.effective_code(), error.to_string(), error.args()),
    )
}
