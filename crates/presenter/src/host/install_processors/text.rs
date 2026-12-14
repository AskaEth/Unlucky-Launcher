//! 处理器段的**文案助手**（M684 从 `install_processors.rs` 拆出：先拆再键化，守 400 行）。
//!
//! 纯函数：输入 core 的 outcome / error / report，输出「日志行」或「界面码段」。
//! 父模块（`install_processors`）只负责编排（下载 / 选 Java / 串行执行）。
//!
//! ## 日志仍写中文，界面只拿码
//!
//! 装日志的 `step_line`（中文原文）留**父模块**（CJK 守卫按文件路径记账，搬走它等于新增一条）；
//! 界面走这里的 `step_reason` 稳定码（`install.processors.step*`），中文只在 `catalog/toast.rs`
//! 里有一份。两者由同一个 `StepOutcome` 派生，不会漂。诊断 / 缺 Java / 库失败 / 元数据缺同理：
//! `diagnostic` / `java_missing` / `libraries_failed` / `metadata_missing` 直接产 [`Reason`]，
//! 装日志落 `code arg=value` 机器串（core 的中文说明作为 `prose` 追加在日志行尾）。
//! `diagnostic` 的码是 core 的 `processor_*`，句子在 `catalog/install_failure.rs`。

use std::path::Path;

use unlucky_core::addon::loader::processors::{ProcessorError, StepOutcome, StepStatus};
use unlucky_core::game::install::InstallReport;
use unlucky_core::game::java::{JavaRequirement, JavaRuntime};

use crate::dto::{
    install_reason, Reason, INSTALL_JAVA_MISSING_CODE, INSTALL_LIBRARIES_FAILED_CODE,
    INSTALL_METADATA_MISSING_CODE, INSTALL_PROCESSORS_STEP_CODE,
    INSTALL_PROCESSORS_STEP_SKIPPED_CODE,
};

use super::StageInput;

/// 一步的码段（界面用；与父模块的 `step_line` 同一个 `StepOutcome` 派生）。
pub(super) fn step_reason(outcome: &StepOutcome, total: usize) -> Reason {
    let index = outcome.index.to_string();
    let total = total.to_string();
    match outcome.status {
        StepStatus::Skipped => install_reason(
            INSTALL_PROCESSORS_STEP_SKIPPED_CODE,
            vec![
                ("index", index),
                ("total", total),
                ("label", outcome.label.clone()),
            ],
        ),
        StepStatus::Executed => install_reason(
            INSTALL_PROCESSORS_STEP_CODE,
            vec![
                ("index", index),
                ("total", total),
                ("label", outcome.label.clone()),
                ("ms", outcome.elapsed_ms.to_string()),
            ],
        ),
    }
}

/// processor 错误 → 码段（core 的 `processor_*` 码 + 语言中立参数）。
///
/// 中文说明 / 提示 / stderr 尾部仍在 `error.message()` / `error.hint()`（日志与 `prose`），
/// 不再作为 `{message}` / `{hint}` 参数上屏。
pub(super) fn diagnostic(error: &ProcessorError) -> Reason {
    Reason::keyed(
        error.code(),
        error.to_string(),
        error
            .args()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// 缺 Java 运行时的专用码段（比通用错误多给一条「去哪装」）。
pub(super) fn java_missing(requirement: &JavaRequirement, managed: &Path) -> Reason {
    install_reason(
        INSTALL_JAVA_MISSING_CODE,
        vec![
            ("required", requirement.describe().to_string()),
            ("managed", managed.display().to_string()),
        ],
    )
}

/// 依赖库没下全 → 列前三条失败明细的码段。
pub(super) fn libraries_failed(report: &InstallReport) -> Reason {
    install_reason(
        INSTALL_LIBRARIES_FAILED_CODE,
        vec![
            ("failed", report.failed().to_string()),
            ("total", report.files.len().to_string()),
            ("details", failure_details(report)),
        ],
    )
}

/// 前三条失败明细（`name: 下载大类码`，ASCII 分隔；presenter 不写中文标点）。
///
/// `FileFailure.message` 是 core / 引擎的人读原话（可能中文），只留在内存报告与 GUI 装日志
/// （`Job::journal_report` 写 `.ULL/logs/install.log`）/ CLI 输出里；本函数只取 `kind`。
fn failure_details(report: &InstallReport) -> String {
    report
        .failures(3)
        .iter()
        .filter_map(|outcome| {
            outcome
                .failure
                .as_ref()
                .map(|failure| format!("{}: {}", outcome.name, failure.kind.as_str()))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 需要 installer 但元数据不全（缓存半截 / 换线路重解析过）。
pub(super) fn metadata_missing(input: &StageInput<'_>) -> Reason {
    install_reason(
        INSTALL_METADATA_MISSING_CODE,
        vec![
            ("loader", input.kind.label().to_string()),
            ("version", input.version_id.to_string()),
        ],
    )
}

/// Java 的一行短标识（`Java 21 · managed`）。
///
/// 主版本未知时用语言中立的 `Java ?`（旧句是「Java 主版本未知」；这个片段只嵌在进度句里，
/// 下载页面当前不画进度句，偏离已登记在 `dto::install_reasons` 的文档里）。
pub(super) fn java_label(java: &JavaRuntime) -> String {
    match java.major {
        Some(major) => format!("Java {major} · {}", java.origin.as_str()),
        None => format!("Java ? · {}", java.origin.as_str()),
    }
}

/// 版本 id → 可做目录名的片段（`+` 与路径分隔符都换掉，与 CLI 同规则）。
pub(super) fn safe_name(raw: &str) -> String {
    raw.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_end_matches('.')
        .to_string()
}
