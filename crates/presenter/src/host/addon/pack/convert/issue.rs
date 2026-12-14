//! core 的注记 / 致命失败 → DTO（M340 的 `issue_view` + M692 的键化接线）。
//!
//! 从 `convert.rs` 拆出：那边贴 400 行硬线，而 M692 要给两条 DTO 加 `reason` 字段。
//! 搬法仍然只此一处——报告的 `warnings` 与预检的 `notes` 都调 [`issue_view`]，于是同一份 core
//! `ImportIssue` 在两个阶段说同一句话（M340 的判据）。
//!
//! ## M692：码 → 上屏原因
//!
//! `reason` 只在**登记过的码**上出现（[`crate::dto::pack_import_issue_reason`]）；其余注记保持
//! `None`，界面回退 `message` 并留一行 diag——不把未接线的 core 注记假装成已键化。
//! `message` 仍是 core 原话（日志与回退用），**参数不塞中文**：基线给 `{path}`，绑定给 `{target}`，
//! 都是用户机器上的路径（白名单口径）。

use std::path::Path;

use unlucky_core::addon::import::baseline::PackBaseline;
use unlucky_core::addon::import::keys as core_keys;
use unlucky_core::addon::import::report::{ImportIssue, ImportIssueLevel};
use unlucky_core::addon::import::ImportError;

use crate::dto::{
    pack_import_fatal_reason, pack_import_issue_reason, ImportErrorView, ImportIssueLevelView,
    ImportIssueView, IMPORT_BASELINE_UNREADABLE_CODE, IMPORT_INSTANCE_BINDING_FAILED_CODE,
    IMPORT_INSTANCE_BOUND_CODE,
};

/// 一条 core 注记 → DTO。
///
/// 级别是枚举对枚举的穷尽匹配：core 加一档这里编译不过，不会静默落档。
/// `target` 是这次导入的**实例目录**：基线的绝对路径与绑定失败的目标都从它派生（与 core 同一份
/// `PackBaseline::path`），于是界面模板里的 `{path}` / `{target}` 与实际落点同源。
pub(super) fn issue_view(issue: &ImportIssue, target: &Path) -> ImportIssueView {
    let baseline_path = PackBaseline::path(target).display().to_string();
    issue_view_with_baseline_path(issue, target, &baseline_path)
}

/// 与 [`issue_view`] 同一条搬法，但基线的 `{path}` 由调用方给（单测用它造空路径）。
///
/// M712：`{path}` 先清洗（剥 Cc / Cf / Zl / Zp）再判空；清洗后为空时 `code` 与 `reason.code`
/// 一起换成 `pack.import.path_missing`（那条模板不含占位符）。
pub(super) fn issue_view_with_baseline_path(
    issue: &ImportIssue,
    target: &Path,
    baseline_path: &str,
) -> ImportIssueView {
    let raw_code = issue.message_key;
    let cleaned_baseline_path = (raw_code == IMPORT_BASELINE_UNREADABLE_CODE)
        .then(|| core_keys::clean_path_arg(baseline_path))
        .flatten();
    let code = core_keys::effective_issue_code(raw_code, cleaned_baseline_path.as_deref());
    let args: Vec<(&'static str, String)> = if raw_code == IMPORT_BASELINE_UNREADABLE_CODE {
        cleaned_baseline_path
            .into_iter()
            .map(|path| ("path", path))
            .collect()
    } else if raw_code == IMPORT_INSTANCE_BOUND_CODE
        || raw_code == IMPORT_INSTANCE_BINDING_FAILED_CODE
    {
        vec![("target", target.display().to_string())]
    } else {
        Vec::new()
    };
    ImportIssueView {
        level: match issue.level {
            ImportIssueLevel::Warning => ImportIssueLevelView::Warning,
            ImportIssueLevel::Note => ImportIssueLevelView::Note,
        },
        code: Some(code.to_string()),
        message: issue.message.clone(),
        reason: pack_import_issue_reason(code, &issue.message, args),
    }
}

/// 致命失败 → DTO（稳定码原样带走，与 `--json` 用的是同一串）。
///
/// **这一路（core 的 `pack_*` / `import_*`）没有日志行**：码与 core 的中文散文进 DTO 的
/// `code` / `message`（日志与老事件回退）。上屏只读 `reason`：`prose` 是 core 原话，认不出码时
/// 才画它。
pub(super) fn error_view(error: &ImportError) -> ImportErrorView {
    ImportErrorView {
        code: error.code().to_string(),
        label: error.kind().label().to_string(),
        message: error.message().to_string(),
        reason: Some(pack_import_fatal_reason(
            error.code(),
            error.message(),
            Vec::new(),
        )),
        hint: error.hint().map(str::to_string),
    }
}
