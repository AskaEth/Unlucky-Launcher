//! 安装失败的**码段构造**（M684 从 `install.rs` 拆出：键化后父文件 405 行，守 400 硬线）。
//!
//! 本文件只做「core 的错误 / 报告 → [`Reason`]」，不碰进度 / 日志 / 取消标志以外的状态；
//! 安装错误的句子住在 `crates/i18n/src/catalog/install_failure.rs`（core 的 `install_*` 码），
//! 其余 `install.*` 句子住在 `catalog/toast.rs`。这里只有码与参数；core 的中文 `Display` / hint
//! 只进 `prose`（日志 / 码认不出时的兜底），参数位只收语言中立值。
//!
//! 取消的判据是 **`job.cancel` 标志**而不是错误大类：core 的 `execute_with_cancel` 只在阶段边界
//! 与每个文件开工前看标志，取消与「最后一个文件刚好失败」可能同时成立——那种情况下用户点了取消，
//! 文案就该说取消（否则他会以为取消导致了失败）。

use std::sync::atomic::Ordering;

use unlucky_core::game::install::{InstallError, InstallReport};

use crate::dto::{
    install_plain_reason, install_reason, LoaderKind, Reason, INSTALL_INCOMPLETE_CODE,
    INSTALL_NO_VERSION_CODE, INSTALL_UNSUPPORTED_LOADER_CODE,
};

use super::{Job, CANCELLED};

/// 取消那条码段（判据与文案同源：`code == CANCELLED` 就是取消）。
pub(crate) fn cancel_reason() -> Reason {
    install_plain_reason(CANCELLED)
}

/// 不支持的加载器 → 给用户的可执行建议（码段；句子在目录 `install.unsupported_loader`）。
pub fn unsupported_reason(kind: LoaderKind) -> Reason {
    install_reason(
        INSTALL_UNSUPPORTED_LOADER_CODE,
        vec![("loader", kind.label().to_string())],
    )
}

/// 空版本号的拒绝（联网前就返回）。
pub(crate) fn no_version() -> Reason {
    install_plain_reason(INSTALL_NO_VERSION_CODE)
}

/// 安装错误 → 码段（取消优先于 core 的错误大类，理由见模块文档）。
pub(crate) fn job_error(job: &Job<'_>, error: InstallError) -> Reason {
    if job.cancel.load(Ordering::SeqCst) {
        return cancel_reason();
    }
    install_error(error)
}

/// 安装错误 → 码段：`error.effective_code()` + `error.args()`（**只收语言中立值**）。
///
/// `effective_code()` 在版本 id 被 `with_arg` 拒掉（空 / CJK）时换成
/// `install.version_missing`（模板不含 `{version}`）；`Reason.code` 与目录 key 因此同源。
/// 码是 core 的 `install_*`（目录句在 `catalog/install_failure.rs`）；中文 `Display` / hint 只进
/// `prose`（码认不出时的兜底与日志），不再塞进 `{error}` / `{hint}`。
pub(crate) fn install_error(error: InstallError) -> Reason {
    Reason::keyed(
        error.effective_code(),
        error.to_string(),
        error
            .args()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// 有文件失败就报错（列前三条明细）。
///
/// 明细用 `name: 下载大类码`（ASCII `": "` 与 `", "` 连接）：`FileFailure.message` 是 core / 引擎的
/// 人读原话（可能是中文），只留在内存报告与 GUI 装日志（`Job::journal_report` 写
/// `.ULL/logs/install.log`）/ CLI 输出里；参数位只取 `kind`，界面上不出现原文。
pub(crate) fn ensure_complete(report: &InstallReport) -> Result<(), Reason> {
    if report.is_complete() {
        return Ok(());
    }
    let details: Vec<String> = report
        .failures(3)
        .iter()
        .filter_map(|outcome| {
            outcome
                .failure
                .as_ref()
                .map(|failure| format!("{}: {}", outcome.name, failure.kind.as_str()))
        })
        .collect();
    Err(install_reason(
        INSTALL_INCOMPLETE_CODE,
        vec![
            ("failed", report.failed().to_string()),
            ("total", report.files.len().to_string()),
            ("details", details.join(", ")),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use unlucky_core::download::DownloadErrorKind;
    use unlucky_core::game::install::{FileFailure, FileOutcome, FileRole, FileStatus};

    use super::*;

    fn failed_outcome(name: &str, message: &str) -> FileOutcome {
        FileOutcome {
            role: FileRole::Library,
            name: name.to_string(),
            dest: name.into(),
            status: FileStatus::Failed,
            bytes: 0,
            source: None,
            failure: Some(FileFailure {
                kind: DownloadErrorKind::Network,
                message: message.to_string(),
            }),
        }
    }

    fn report(files: Vec<FileOutcome>) -> InstallReport {
        InstallReport {
            files,
            version_json: None,
            manifest: None,
            warnings: Vec::new(),
        }
    }

    fn arg<'a>(reason: &'a Reason, name: &str) -> &'a str {
        reason
            .args
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .unwrap_or_else(|| panic!("缺参数 {{{name}}}：{reason:?}"))
    }

    #[test]
    fn incomplete_details_are_download_codes_not_core_chinese() {
        let report = report(vec![
            failed_outcome("a.jar", "连接超时"),
            failed_outcome("b.jar", "404"),
        ]);
        let reason = ensure_complete(&report).expect_err("有文件失败就必须报错");
        assert_eq!(reason.code.as_deref(), Some(INSTALL_INCOMPLETE_CODE));
        assert_eq!(arg(&reason, "details"), "a.jar: network, b.jar: network");
        assert!(
            !arg(&reason, "details").contains("连接超时"),
            "core 的中文明细不许上屏：{reason:?}"
        );
    }

    #[test]
    fn install_error_reports_the_core_code_and_neutral_args() {
        let error = InstallError::version_not_found("1.20.1");
        let reason = install_error(error);
        assert_eq!(reason.code.as_deref(), Some("install_version_not_found"));
        assert!(reason.prose.contains("1.20.1"), "prose 仍是 Display 原文");
        assert_eq!(arg(&reason, "version"), "1.20.1");
        assert!(
            reason
                .args
                .iter()
                .all(|(_, value)| !value.chars().any(|ch| matches!(ch as u32, 0x4E00..=0x9FFF))),
            "参数位不许有中文：{reason:?}"
        );
    }

    /// M714：版本 id 被拒（CJK / 空）⇒ `Reason.code` 跟到缺参码，`{version}` 不再由模板引用。
    ///
    /// 变异：把 `install_error` 改回 `error.code()` ⇒ 本用例红（拿到 `install_version_not_found`，
    /// 而模板里的 `{version}` 会原样上屏）。
    #[test]
    fn a_non_neutral_version_reports_the_missing_code() {
        for id in ["版本一", ""] {
            let reason = install_error(InstallError::version_not_found(id));
            assert_eq!(
                reason.code.as_deref(),
                Some(InstallError::CODE_VERSION_MISSING),
                "{id:?}"
            );
            assert!(
                !reason.args.iter().any(|(name, _)| name == "version"),
                "{id:?}：{:?}",
                reason.args
            );
            assert!(
                reason.prose.contains(id),
                "prose 仍是带原始 id 的 core 原文：{reason:?}"
            );
        }
    }
}
