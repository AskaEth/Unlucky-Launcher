//! 壳层这条接线的判据：文案跟着语言走、对账把结论送到 toast、首帧判据不早不晚。
//!
//! 起不来的**真进程**不在单测范围（见报告「没验的部分」）。

use super::*;
use crate::theme::Families;
use unlucky_design::color::SchemeFlavor;
use unlucky_i18n::Lang;
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn app() -> App {
    App::with_presenter(
        crate::cli::Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(MockBackend::new()),
        SettingsBridge::memory_only(),
    )
}

fn notice(kind: NoticeKind, cause: RollbackCause) -> Notice {
    Notice {
        kind,
        from: "0.2.2".to_string(),
        to: "0.2.3".to_string(),
        cause,
        detail: String::new(),
    }
}

/// 回滚文案要把三件事说全：没启动的是哪个版本、退回的是哪个、原因是什么（中英各一遍）。
#[test]
fn the_rollback_toast_names_both_versions_and_the_reason() {
    for lang in Lang::ALL {
        let catalog = lang.catalog();
        let (kind, text) = line(
            &notice(NoticeKind::RolledBack, RollbackCause::Crash),
            catalog,
        );
        assert_eq!(kind, ToastKind::Warn);
        for part in [
            "0.2.3",
            "0.2.2",
            catalog.text(Key::UpdateRollbackReasonCrash),
        ] {
            assert!(text.contains(part), "{} 缺 {part}：{text}", lang.tag());
        }
        let (_, timed_out) = line(
            &notice(NoticeKind::RolledBack, RollbackCause::Timeout),
            catalog,
        );
        assert!(
            timed_out.contains(catalog.text(Key::UpdateRollbackReasonTimeout)),
            "超时那条要换原因：{timed_out}"
        );
        assert_ne!(text, timed_out, "两种原因不许说成同一句话");
    }
}

/// 首帧判据：事件循环刚起来（`frames == 0`）**不算**成功；一帧画出来才算。
#[test]
fn the_success_evidence_needs_a_rendered_frame() {
    assert!(!first_frame_proven(0, 0), "什么都没画过，不许判成功");
    assert!(!first_frame_proven(0, 5), "只有拍、没有帧 ⇒ 界面还没画出来");
    assert!(
        !first_frame_proven(1, 0),
        "帧到了但一拍都没走完（判据落在第一拍之后）"
    );
    assert!(first_frame_proven(1, 1), "一帧 + 一拍 ⇒ 这一版进得了主界面");
}

/// **判据可达性守卫**：对账必须排在 `build_backend` **之前**（源码级）。
///
/// 抓得住：把两行调换（r1 复审 P1-1 的那个缺陷）——`trial.started_ms` 只在 `reconcile` 里落地，
/// 排在后面的对账在「建后端就 panic」的版本上永远跑不到 ⇒ `trial` 恒 `None` ⇒ 超窗口判定
/// 不可达 ⇒ 无限 crash loop。这类缺陷运行期看不见（不崩就没区别），只能守源码顺序。
/// 抓不住：`reconcile_before_boot` 的实现被掏空（那是 core 侧用例的事）。
#[test]
fn the_reconcile_runs_before_the_backend_is_built() {
    let source = include_str!("../../state/construct.rs");
    let reconcile = source
        .find("rollback::reconcile_before_boot")
        .expect("construct.rs 里必须调对账");
    let backend = source
        .find("build_backend(")
        .expect("construct.rs 里必建后端");
    assert!(
        reconcile < backend,
        "对账必须早于 build_backend（否则在构建后端里崩的版本永远到不了对账 ⇒ 永不回滚）"
    );
}

/// `GaveUp` 与 `RollbackFailed` 两条文案分支各自说得清（r1 复审 P2-1 指出的空洞）。
#[test]
fn the_other_two_outcomes_say_what_happened() {
    for lang in Lang::ALL {
        let catalog = lang.catalog();
        let (kind, gave_up) = line(&notice(NoticeKind::GaveUp, RollbackCause::Crash), catalog);
        assert_eq!(kind, ToastKind::Warn);
        let tail = catalog
            .text(Key::UpdateRollbackGaveUp)
            .split("{version}")
            .nth(1)
            .unwrap_or_default();
        assert!(
            gave_up.contains("0.2.3") && gave_up.contains(tail),
            "{} 要说清是哪一版不再自动回退，且用 GaveUp 那条 key：{gave_up}",
            lang.tag()
        );

        let mut failed = notice(NoticeKind::RollbackFailed, RollbackCause::Timeout);
        failed.detail = "注入：第 1 次改名被拒".to_string();
        let (kind, text) = line(&failed, catalog);
        assert_eq!(kind, ToastKind::Error, "搬不动是错误档，不是警告档");
        assert!(
            text.contains("注入：第 1 次改名被拒"),
            "{} 必须把 core 的原因原样端出来：{text}",
            lang.tag()
        );
    }
}

/// 对账把结论送进 toast 中了（不是一个只写日志的空壳）：正常启动途中一句不说，
/// 超窗口回滚时说一句、且把两个版本都点出来。
#[test]
fn a_rolled_back_start_says_it_out_loud() {
    let tmp = std::env::temp_dir().join(format!("ull-m309-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let cache = tmp.join("cache");
    let site = tmp.join("install");
    std::fs::create_dir_all(&site).expect("建临时目录");
    let dest = site.join("launcher.exe");
    let backup = site.join(".launcher.exe.ullold-1-0");
    std::fs::write(&dest, b"new").expect("写新版");
    std::fs::write(&backup, b"old").expect("写旧版");
    let receipt = unlucky_core::update::install::InstallReceipt {
        dest: dest.clone(),
        backup: Some(backup),
        bytes: 3,
    };
    unlucky_core::update::rollback::arm(receipt, &cache, "0.2.2", version(), 1_000)
        .expect("落标记");

    let mut app = app();
    // 第一次启动：只登记，不回滚，也不弹任何东西。
    reconcile_with(&mut app, &cache, 2_000);
    assert!(app.state.toasts.is_empty(), "正常启动途中不该有提示");
    assert!(!app.state.update.applying, "更新域状态不该被这条机制动到");

    // 过了窗口再启动：回滚 + 一条提示。
    let expired = 2_000 + unlucky_core::update::rollback::TRIAL_DEADLINE_MS;
    reconcile_with(&mut app, &cache, expired);
    assert_eq!(
        std::fs::read(&dest).expect("读目标"),
        b"old",
        "旧版必须回到目标路径上"
    );
    let texts: Vec<&str> = app
        .state
        .toasts
        .items()
        .iter()
        .map(|toast| toast.text.as_str())
        .collect();
    assert_eq!(texts.len(), 1, "回滚要说一句，且只说一句：{texts:?}");
    assert!(
        texts[0].contains(version()) && texts[0].contains("0.2.2"),
        "文案要把两个版本都说出来：{}",
        texts[0]
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
