//! M683：内容安装摘要的**端到端中文**用例（从 `tests.rs` 拆出：那边加完文件头已 360 行）。
//!
//! 两条判据：
//! 1. 9 句安装摘要在 ZhCn 目录里**逐字**等于改前 `addon/plan.rs` / `addon/install.rs` 的原文
//!    （对照表见 `dto::content_reasons`）；
//! 2. 失败面板（`RetryPanel.summary`）与 Toast（`wording_of`）对**同一份** `message_reasons`
//!    渲染逐字相同——不允许一处键化、一处拼 prose。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    content_install_reason, InstallFailureKind, InstallFailureView, InstallProgressView,
    InstallStage, Reason, CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
    CONTENT_INSTALL_DEPENDENCY_LINE_CODE, CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
    CONTENT_INSTALL_FILE_CODE, CONTENT_INSTALL_INCOMPATIBLE_CODE,
    CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE, CONTENT_INSTALL_RETRY_ONLY_CODE,
    CONTENT_INSTALL_SKIPPED_CODE, CONTENT_INSTALL_UNREACHABLE_CODE,
    CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
};
use unlucky_presenter::toast::{Toast, ToastKind};

use super::super::{render_reason, wording_of};

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 一条失败 + 可重试名单的进度快照（面板存在的最低条件：`Failed` + `has_retry`）。
fn failed_progress(reasons: Vec<Reason>) -> InstallProgressView {
    InstallProgressView {
        version: "Sodium".to_string(),
        instance: "survival".to_string(),
        stage: InstallStage::Failed,
        retry: vec![InstallFailureView::new(
            "P7dR8mSH",
            "",
            InstallFailureKind::Incompatible,
            "no matching version",
        )],
        message: "fallback prose".to_string(),
        message_reasons: reasons,
        ..InstallProgressView::new()
    }
}

/// `Reason` → 与生产同形的 Toast（`text = prose`、`key = code`、`args` 原样）。
fn toast_of(reason: &Reason) -> Toast {
    Toast {
        id: 0,
        kind: ToastKind::Error,
        text: reason.prose.clone(),
        key: reason.code.clone(),
        args: reason.args.clone(),
        remaining_ms: 0,
    }
}

/// 一条逐字用例：码 / 参数 / 期望的 ZhCn 渲染。
type Case = (&'static str, Vec<(&'static str, String)>, &'static str);

/// **9 句逐字**：码 + 参数 → ZhCn 渲染 == 改前中文原文。
///
/// 抓得住：码接错目录条目 / 占位符名字漂了 / 中文模板被改写。抓不住：英文翻译好坏。
#[test]
fn nine_install_summary_sentences_render_the_old_chinese_verbatim() {
    let cases: &[Case] = &[
        (
            CONTENT_INSTALL_INCOMPATIBLE_CODE,
            vec![("count", "1".to_string())],
            "不兼容所选版本/加载器 1 个",
        ),
        (
            CONTENT_INSTALL_UNREACHABLE_CODE,
            vec![("count", "2".to_string())],
            "取不到（网络 / 项目不存在）2 个",
        ),
        (
            CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
            vec![("count", "1".to_string())],
            "已装入 1 个文件（已下好的不回滚）",
        ),
        (
            CONTENT_INSTALL_RETRY_ONLY_CODE,
            vec![
                ("count", "1".to_string()),
                ("items", "P7dR8mSH".to_string()),
            ],
            "可只重试这 1 个：P7dR8mSH",
        ),
        (
            CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
            vec![
                ("project", "P7dR8mSH".to_string()),
                (
                    "message",
                    "没有匹配所选游戏版本/加载器（1.20.1 / fabric）的版本".to_string(),
                ),
                ("required_by", "AANobbMI".to_string()),
            ],
            "P7dR8mSH（没有匹配所选游戏版本/加载器（1.20.1 / fabric）的版本；被 AANobbMI 要求）",
        ),
        (
            CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE,
            vec![
                ("count", "2".to_string()),
                ("dependencies", "1".to_string()),
            ],
            "装了 2 个文件（含 1 个前置）",
        ),
        (
            CONTENT_INSTALL_DEPENDENCY_LINE_CODE,
            vec![
                ("file", "fabric-api.jar".to_string()),
                ("required_by", "AANobbMI".to_string()),
            ],
            "fabric-api.jar（前置，被 AANobbMI 要求）",
        ),
        (
            CONTENT_INSTALL_SKIPPED_CODE,
            vec![
                ("count", "1".to_string()),
                ("names", "yacl.jar".to_string()),
            ],
            "跳过 1 个（目录里已存在，没有重复下载）：yacl.jar",
        ),
        (
            CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
            vec![("count", "1".to_string())],
            "有 1 条必备前置只给了版本/文件名、没有项目 id，无法自动解析",
        ),
    ];
    for (code, args, expected) in cases {
        let reason = content_install_reason(code, args.clone());
        assert_eq!(
            render_reason(Lang::ZhCn.catalog(), &reason),
            *expected,
            "{code} 的 ZhCn 渲染必须逐字等于改前原句"
        );
    }
}

/// **面板与 Toast 同一句**：同一份 `message_reasons`，面板摘要 == Toast 文案。
/// 抓得住：面板自己拼 prose、或 Toast 退回 `text`（码本身）。抓不住：多行摘要的**其余行**
/// （Toast 只画主句，这是胶囊的既有形状）。
#[test]
fn the_install_failure_panel_and_the_toast_speak_the_same_chinese() {
    let reason = content_install_reason(
        CONTENT_INSTALL_INCOMPATIBLE_CODE,
        vec![("count", "1".to_string())],
    );
    let progress = failed_progress(vec![reason.clone()]);
    let panel = crate::pages::content::RetryPanel::of(&progress, Lang::ZhCn.catalog())
        .expect("失败 + 有重试项 ⇒ 面板必须存在");
    let summary = panel.summary.expect("有码段就必须给摘要");
    let judged = wording_of(Lang::ZhCn.catalog(), &toast_of(&reason));

    assert_eq!(summary, judged, "面板摘要与 Toast 必须逐字相同");
    assert_eq!(summary, "不兼容所选版本/加载器 1 个");
    assert!(
        !summary.contains(CONTENT_INSTALL_INCOMPATIBLE_CODE),
        "稳定码不许上屏：{summary}"
    );

    let en = crate::pages::content::RetryPanel::of(&progress, Lang::En.catalog())
        .and_then(|panel| panel.summary)
        .expect("英文目录也要有摘要");
    assert!(!en.chars().any(is_cjk), "英文界面画英文句，不露中文：{en}");
}

/// **r1 的根文件名一句**：`content.install.file` 的 zh/en 都带文件名（成功摘要不再静默丢它）。
#[test]
fn the_root_file_line_keeps_the_filename() {
    let reason = content_install_reason(
        CONTENT_INSTALL_FILE_CODE,
        vec![("file", "sodium.jar".to_string())],
    );
    assert_eq!(
        render_reason(Lang::ZhCn.catalog(), &reason),
        "装了 sodium.jar"
    );
    assert_eq!(
        render_reason(Lang::En.catalog(), &reason),
        "Installed sodium.jar"
    );
}
