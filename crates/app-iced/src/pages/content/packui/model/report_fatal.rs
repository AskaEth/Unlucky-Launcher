//! 致命块的数据：阶段 → 标题 / 图标，码 → 大类名，原因 → 目录句子（M161 / M336 / M692）。
//!
//! 从 `report.rs` 拆出（那边贴 400 行硬线，M692 要给 `fatal_of` 接原因键化）。
//!
//! ## 三行各来自哪
//!
//! | 行 | 来源 |
//! |---|---|
//! | 标题（预检未通过 / 已回滚 / 回滚不完整） | `failure_stage`（M161，机器位） |
//! | 大类名 | 码 → 目录（`keys::pack_import_label`）；认不出才回退 DTO 的 `label` |
//! | 具体是什么 | `reason` → `render_reason`；缺 reason 才回退 DTO 的 `message` 并留 diag |
//!
//! 改前后两行是 core / 宿主的中文原话**原文直画**（M689 判定表）。现在句子在目录里，
//! `message` 降级为日志与老事件回退——「中文界面显示中文、英文界面不冒中文」由目录保证。

use unlucky_i18n::Catalog;
use unlucky_presenter::dto::{ImportErrorView, ImportFailureStageView};

use crate::app::view::toast::{failure_detail, pack_import_label, FailureDomain};

use super::report::{Fatal, FatalKind};

/// 一次致命失败 → 致命块。
///
/// 判据只用 `failure_stage`（core 的机器位，不看文案）；`None` 退回「已回滚」是旧行为，
/// 只有拿不到阶段时才会走到（例如未来的旧版对端）。
pub(super) fn fatal_of(
    error: &ImportErrorView,
    stage: Option<ImportFailureStageView>,
    catalog: Catalog,
) -> Fatal {
    let kind = match stage {
        Some(ImportFailureStageView::NotStarted) => FatalKind::NotStarted,
        Some(ImportFailureStageView::RollbackIncomplete) => FatalKind::RollbackIncomplete,
        _ => FatalKind::RolledBack,
    };
    let title = match kind {
        FatalKind::NotStarted => catalog.text(unlucky_i18n::Key::PackFatalTitleNotStarted),
        FatalKind::RolledBack => catalog.text(unlucky_i18n::Key::PackFatalTitle),
        FatalKind::RollbackIncomplete => catalog.text(unlucky_i18n::Key::PackFatalTitleIncomplete),
    };
    let label = pack_import_label(&error.code)
        .map(|key| catalog.text(key).to_owned())
        .unwrap_or_else(|| error.label.clone());
    let message = failure_detail(
        error.reason.as_ref(),
        &error.message,
        FailureDomain::Import,
        catalog,
    )
    .unwrap_or_else(|| error.message.clone());
    Fatal {
        kind,
        title: title.to_owned(),
        label,
        message,
        hint: error.hint.clone(),
    }
}
