//! M339：core `ImportIssueLevel` → DTO `ImportIssueLevelView` 这条**接缝**的守门用例。
//!
//! 为什么单列一条：core 侧的用例只证 core 判对了档，app-iced 侧的夹具直接造 DTO 级别——
//! 于是 `convert.rs` 里那两个 match 分支写反（`Warning → Note`）**两层各自全绿**，用户在界面上
//! 看到的分档却反了。跨这条缝的用例只有这一份，必须走真函数 [`report_view`]。

use std::path::{Path, PathBuf};

use unlucky_core::addon::import::{keys, ImportIssue, ImportReport};

use crate::dto::ImportIssueLevelView;

use super::issue::issue_view_with_baseline_path;
use super::report_view;

/// 级别与**顺序**都照 core 那份搬（顺序错 = 界面上分档段落里的条目归错类）。
///
/// 变异：把 `convert.rs` 那两个分支互换 ⇒ 第 2 条断言红（`warnings[0].level` 成了 `Note`）。
/// 变异：把 `.map(...)` 换成只搬 `message` 的旧写法 ⇒ 编译不过（`warnings` 不再是 `Vec<String>`）。
#[test]
fn report_view_carries_the_level_and_keeps_cores_order() {
    let target = PathBuf::from("C:/tmp/instance");
    let mut report = ImportReport::empty(target.clone());
    report.warnings.push(ImportIssue::warning(
        keys::NOTE_LOADER_NOT_INSTALLED,
        "清单要求 fabric 0.15.11，但这次导入没装加载器",
    ));
    report.warnings.push(ImportIssue::note(
        keys::NOTE_REGISTERED,
        "已登记实例 \"Survival\"",
    ));

    let view = report_view(&report, Path::new("C:/tmp/instance"), false);

    assert_eq!(view.warnings.len(), 2, "两条都要搬过来");
    assert_eq!(
        view.warnings[0].level,
        ImportIssueLevelView::Warning,
        "第一条是 core 的告警（加载器没装）"
    );
    assert_eq!(
        view.warnings[1].level,
        ImportIssueLevelView::Note,
        "第二条是 core 的注记（登记成功）"
    );
    // 机器通道：`--json` 与日志靠 slug 认档，别只在枚举层对。
    assert_eq!(view.warnings[0].level.slug(), "warning");
    assert_eq!(view.warnings[1].level.slug(), "note");
    // 原文照搬（这一层不重算任何结论，只翻译级别）。
    assert!(view.warnings[0].message.contains("没装加载器"));
    assert!(view.warnings[1].message.contains("已登记实例"));
    // 这两条不在 M692 的码表里 ⇒ 不假装已键化：`reason` 空，界面走回退 + diag。
    assert!(view.warnings[0].reason.is_none());
    assert!(view.warnings[1].reason.is_none());
}

/// **M692**：登记过的码同时带走 `code`、`reason`（码 + 参数）与 `message`（细节）。
///
/// 变异：把 `convert/issue.rs` 里 `pack_import_issue_reason(..)` 删掉 ⇒ `reason` 断言红；
/// 把 `message` 换成 `String::new()` ⇒ 细节断言红（「仅存码时不得丢 detail」）。
#[test]
fn keyed_issues_carry_code_and_args_without_losing_the_core_detail() {
    let target = PathBuf::from("C:/tmp/instance");
    let mut report = ImportReport::empty(target.clone());
    report.warnings.push(ImportIssue::warning(
        unlucky_core::game::install::pack_dir::BIND_FAILED_CODE,
        "实例已登记但没能绑到导入目录（读设置失败）：启动前请把该实例的运行目录指到 C:/tmp/instance",
    ));
    report.warnings.push(ImportIssue::warning(
        keys::NOTE_BASELINE_UNREADABLE,
        "基线读不出来，本次按「没有基线」处理：bad json",
    ));

    let view = report_view(&report, &target, false);
    let bind = &view.warnings[0];
    assert_eq!(
        bind.code.as_deref(),
        Some(unlucky_core::game::install::pack_dir::BIND_FAILED_CODE)
    );
    let reason = bind.reason.as_ref().expect("绑定失败已登记");
    assert_eq!(
        reason.code.as_deref(),
        Some(unlucky_core::game::install::pack_dir::BIND_FAILED_CODE)
    );
    assert_eq!(
        reason.args,
        vec![("target".to_string(), "C:/tmp/instance".to_string())]
    );
    assert!(
        bind.message.contains("读设置失败"),
        "细节必须留在 message 里"
    );

    let baseline = &view.warnings[1];
    let reason = baseline.reason.as_ref().expect("基线告警已登记");
    assert_eq!(reason.code.as_deref(), Some(keys::NOTE_BASELINE_UNREADABLE));
    assert_eq!(reason.args[0].0, "path");
    assert!(reason.args[0].1.ends_with("pack-baseline.json"));
    assert!(
        baseline.message.contains("bad json"),
        "细节必须留在 message 里"
    );
}

/// **M712**：基线 `{path}` 清洗后为空时，`code` 与 `reason.code` 同源换成缺参码；
/// 含 U+200B 的真实路径先清洗再进 `{path}`。
#[test]
fn an_empty_baseline_path_switches_code_and_reason_to_the_missing_code() {
    let issue = ImportIssue::warning(keys::NOTE_BASELINE_UNREADABLE, "基线读不出来");
    let target = Path::new("C:/tmp/instance");

    for bad in ["", "\u{202e}"] {
        let view = issue_view_with_baseline_path(&issue, target, bad);
        assert_eq!(
            view.code.as_deref(),
            Some(crate::dto::IMPORT_PATH_MISSING_CODE),
            "baseline_path={bad:?}"
        );
        let reason = view.reason.as_ref().expect("缺参码已登记");
        assert_eq!(
            reason.code.as_deref(),
            Some(crate::dto::IMPORT_PATH_MISSING_CODE),
            "view.code 与 reason.code 必须同源"
        );
        assert!(reason.args.is_empty(), "{:?}", reason.args);
    }

    let view = issue_view_with_baseline_path(&issue, target, "C:/a\u{200b}b.json");
    assert_eq!(view.code.as_deref(), Some(keys::NOTE_BASELINE_UNREADABLE));
    assert_eq!(
        view.reason.as_ref().expect("reason").args,
        vec![("path".to_string(), "C:/ab.json".to_string())]
    );
}
