//! M692：导入**告警**与**致命失败**都画目录里的中文，不画码、不画 core 原话。
//!
//! 两条判据（对照 M689 的判定表）：
//!
//! 1. `ImportIssueView.message`（core 的中文细节）不再上屏；`reason` 的码经 `render_reason`
//!    变成目录句子；
//! 2. 致命块的 `label` / `message` 同样是译文，`ImportErrorView.message` 只进日志。
//!
//! 变异①：把 `pack_import::TABLE` 里 `pack_traversal` 对应的 key 换错（例如指到 `PackFatalIo`）⇒
//! 逐字断言红。变异②：把夹具的 `{path}` 值换成中文 ⇒ 守卫 A（`args_guard`）红，不是本用例。

use std::path::PathBuf;

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    pack_import_fatal_reason, pack_import_issue_reason, ImportCancelView, ImportErrorView,
    ImportFailureStageView, ImportIssueView, ImportReportView, ImportStatusView, PackFormatView,
    IMPORT_BASELINE_UNREADABLE_CODE, IMPORT_FATAL_PACK_TRAVERSAL_CODE,
};

use super::super::report::report_of;
use super::super::PackPageState;

fn minimal() -> ImportReportView {
    ImportReportView {
        status: ImportStatusView::Partial,
        format: Some(PackFormatView::Modrinth),
        pack_name: Some("Better MC".to_string()),
        pack_version: None,
        game_version: None,
        loader: None,
        loader_installed: false,
        processors: None,
        version_id: None,
        target: PathBuf::from("C:/ULL/instances/Better MC"),
        files: Vec::new(),
        conflicts: Vec::new(),
        missing: Vec::new(),
        rejected: Vec::new(),
        warnings: Vec::new(),
        error: None,
        registered: None,
        bytes_written: 0,
        rolled_back: true,
        failure_stage: None,
        cancel: ImportCancelView::NotRequested,
    }
}

const BASELINE_PATH: &str = "C:/ULL/instances/Better MC/.ull/pack-baseline.json";

/// **判据①**：告警画中文句子，core 的 `message`（带 serde 错误原文）不上屏。
#[test]
fn an_import_warning_renders_the_catalog_sentence_not_the_core_detail() {
    let mut report = minimal();
    report.warnings.push(ImportIssueView::warning_keyed(
        IMPORT_BASELINE_UNREADABLE_CODE,
        "基线读不出来，本次按「没有基线」处理：expected value at line 1 column 1",
        pack_import_issue_reason(
            IMPORT_BASELINE_UNREADABLE_CODE,
            "基线读不出来，本次按「没有基线」处理：expected value at line 1 column 1",
            vec![("path", BASELINE_PATH.to_string())],
        )
        .expect("已登记的码"),
    ));

    let block = report_of(&report, &PackPageState::default(), Lang::ZhCn.catalog());
    assert_eq!(
        block.warnings,
        vec![format!(
            "整合包基线读不出来（{BASELINE_PATH}），本次按「没有基线」处理：磁盘上已有的同名文件一律算用户自己的。"
        )],
        "告警必须画目录里的中文句子"
    );
    assert!(
        !block.warnings[0].contains("expected value"),
        "core 的细节不许上屏：{}",
        block.warnings[0]
    );
    assert!(
        !block.warnings[0].contains(IMPORT_BASELINE_UNREADABLE_CODE),
        "稳定码不许上屏"
    );

    let en = report_of(&report, &PackPageState::default(), Lang::En.catalog());
    assert!(
        en.warnings[0].starts_with("The pack baseline at C:/ULL/instances/Better MC/.ull/"),
        "{}",
        en.warnings[0]
    );
    assert!(
        !en.warnings[0]
            .chars()
            .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF)),
        "英文界面不许出现中文：{}",
        en.warnings[0]
    );
}

/// **判据②**：致命块的大类名与具体原因都来自目录；`message`（core 原话）不上屏。
#[test]
fn an_import_fatal_renders_the_catalog_label_and_sentence() {
    let mut report = minimal();
    report.status = ImportStatusView::Failed;
    report.failure_stage = Some(ImportFailureStageView::NotStarted);
    report.error = Some(ImportErrorView {
        code: IMPORT_FATAL_PACK_TRAVERSAL_CODE.to_string(),
        label: "路径穿越".to_string(),
        message: "overrides/../../etc/passwd".to_string(),
        reason: Some(pack_import_fatal_reason(
            IMPORT_FATAL_PACK_TRAVERSAL_CODE,
            "overrides/../../etc/passwd",
            Vec::new(),
        )),
        hint: None,
    });

    let block = report_of(&report, &PackPageState::default(), Lang::ZhCn.catalog());
    let fatal = block.fatal.expect("失败态必须有致命块");
    assert_eq!(fatal.label, "路径穿越");
    assert_eq!(fatal.message, "包里有一条会跳出实例目录的路径。");
    assert!(
        !fatal.message.contains("../etc/passwd") && !fatal.message.contains("pack_traversal"),
        "细节与码都不许上屏：{}",
        fatal.message
    );
}
