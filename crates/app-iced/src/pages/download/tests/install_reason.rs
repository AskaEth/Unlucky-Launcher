//! M684：版本安装失败文案的**端到端**用例（下载页面板）。
//!
//! 判据：面板读 `InstallProgressView.message_reasons`，逐句走 `render_reason`（与 Toast 同一个
//! 函数），所以「2 个文件没下成…」这句中文**逐字**上屏、稳定码不上屏；老事件没有码段才回退
//! `message`（并留一行 diag）。
//!
//! 抓得住：面板自己拼 prose / 把码画上屏 / 丢日志路径行。抓不住：英文译文的好坏。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    install_reason, InstallProgressView, InstallStage, INSTALL_INCOMPLETE_CODE,
    INSTALL_LOG_HINT_CODE,
};

use super::super::model::InstallView;

fn failed_progress() -> InstallProgressView {
    InstallProgressView {
        version: "1.21.9".to_string(),
        stage: InstallStage::Failed,
        message_reasons: vec![
            install_reason(
                INSTALL_INCOMPLETE_CODE,
                vec![
                    ("failed", "2".to_string()),
                    ("total", "10".to_string()),
                    ("details", "a.jar: timeout, b.jar: 404".to_string()),
                ],
            ),
            install_reason(
                INSTALL_LOG_HINT_CODE,
                vec![("path", "C:/ULL/logs/install.log".to_string())],
            ),
        ],
        ..InstallProgressView::new()
    }
}

#[test]
fn the_failure_panel_draws_the_chinese_reason_and_the_log_path() {
    let view = InstallView::of(&failed_progress(), Lang::ZhCn.catalog());
    let panel = view.reason.expect("失败进度必须有码段");
    assert_eq!(
        panel,
        "2 个文件没下成（共 10 个）：a.jar: timeout, b.jar: 404\n日志：C:/ULL/logs/install.log",
        "面板逐行画码段（主句 + 日志路径）"
    );
    assert!(
        !panel.contains(INSTALL_INCOMPLETE_CODE),
        "稳定码不许上屏：{panel}"
    );
}

#[test]
fn the_english_panel_has_no_chinese() {
    let view = InstallView::of(&failed_progress(), Lang::En.catalog());
    let panel = view.reason.expect("英文目录也要有码段");
    assert!(
        !panel.chars().any(|ch| matches!(
            ch as u32,
            0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
        )),
        "英文界面画英文句，不露中文：{panel}"
    );
    assert!(panel.contains("C:/ULL/logs/install.log"), "日志路径不翻译");
}

/// 老事件（只有 `message`、没有码段）回退原文并留 diag——不静默空白。
#[test]
fn an_old_event_falls_back_to_its_message() {
    let progress = InstallProgressView {
        version: "1.21.9".to_string(),
        stage: InstallStage::Failed,
        message: "旧事件的原文".to_string(),
        ..InstallProgressView::new()
    };
    let view = InstallView::of(&progress, Lang::En.catalog());
    assert_eq!(view.reason.as_deref(), Some("旧事件的原文"));
}
