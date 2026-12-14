//! 启动失败/收尾的**文案**用例（从 `app/view/tests.rs` 拆出：那边 400 行到线）。
//!
//! 这里的断言都钉**具体句子**（不是「字符串非空」）：磁贴与 Toast 必须说同一件事，
//! 「没起来」与「起来又崩」不许共用一句（M161 复审 P1-1）。

use super::*;

/// 失败后磁贴要留「重试」，且行/详情文案按「哪一步 + reason」给。
#[test]
fn failed_instances_can_be_retried() {
    use unlucky_presenter::dto::{launch_failure_reason, LAUNCH_FAILURE_SPAWN_CODE};

    // 进程**没起来**：说「哪一步 + reason」。`detail` 是改前的原文（这里故意写成另一句，
    // 证明失败页不再画它）。
    let failed = instance(InstanceRuntime::Failed {
        cause: unlucky_presenter::dto::LaunchFailureCause::Stage {
            stage: unlucky_presenter::dto::LaunchFailureStage::Spawn,
            detail: "core 的原始文本（不该上屏）".to_string(),
            reason: Some(launch_failure_reason(
                LAUNCH_FAILURE_SPAWN_CODE,
                vec![("error", "os error 5".to_string())],
            )),
        },
    });
    // 列表行是**单行**：只放「哪一步」（reason 太长会被 `Wrapping::None` 裁成半截字）。
    assert_eq!(
        super::instances::runtime_status_row(&failed.runtime, Lang::En.catalog()).as_deref(),
        Some("Launch failed · Starting the game process")
    );
    // 详情页给全文（阶段 + reason）。
    assert_eq!(
        super::instances::runtime_status(&failed.runtime, Lang::En.catalog()).as_deref(),
        Some(
            "Launch failed · Starting the game process: The game process could not be started: os error 5"
        )
    );
    assert!(
        detail_of(&failed, Lang::En.catalog()).can_launch,
        "失败后要能重试"
    );
}

/// **「没起来」与「起来又崩」不许说成同一句**（复审 P1-1 的文案面）。
///
/// 抓得住：崩溃/静默失败被塞回 `LaunchFailureStage::Spawn`（磁贴会写「启动游戏进程失败」，
/// 而进程明明起来了）；退出码漏成 `Some(1)` 这种 Debug 文本；静默失败丢掉
/// 「exit 0 却没跑起来」这条信息。断言的是**具体句子**，不是「字符串非空」。
#[test]
fn a_crash_after_start_is_not_worded_as_a_start_failure() {
    use unlucky_presenter::dto::{LaunchFailureCause, LaunchFailureStage};

    let line = |cause: LaunchFailureCause, lang: Lang| {
        let runtime = InstanceRuntime::Failed { cause };
        let row = super::instances::runtime_status_row(&runtime, lang.catalog()).expect("行文案");
        let detail = super::instances::runtime_status(&runtime, lang.catalog()).expect("详情文案");
        (row, detail)
    };

    // ① 没起来：说阶段。
    let (row, detail) = line(
        LaunchFailureCause::Stage {
            stage: LaunchFailureStage::Spawn,
            detail: String::new(),
            reason: Some(unlucky_presenter::dto::launch_failure_reason(
                unlucky_presenter::dto::LAUNCH_FAILURE_SPAWN_CODE,
                vec![("error", "os error 5".to_string())],
            )),
        },
        Lang::En,
    );
    assert_eq!(row, "Launch failed · Starting the game process");
    assert_eq!(
        detail,
        "Launch failed · Starting the game process: The game process could not be started: os error 5"
    );

    // ② 起来又崩：说结局 + 数字退出码（不许出现 `Some(1)`）。
    let (row, detail) = line(LaunchFailureCause::Crashed { exit_code: Some(1) }, Lang::En);
    assert_eq!(row, "Launch failed · the game crashed (exit 1)");
    assert_eq!(detail, row, "结局类没有「原文」可加，行与详情同一句");
    assert!(!detail.contains("Some("), "退出码不许漏 Debug：{detail}");
    assert!(
        !detail.contains("Starting the game process"),
        "进程起来了，不许说「启动游戏进程」：{detail}"
    );

    // ③ 静默失败：exit 0 却没跑起来 —— 这条信息不能丢。
    let (row, zh) = line(
        LaunchFailureCause::SilentFailure { exit_code: Some(0) },
        Lang::ZhCn,
    );
    assert_eq!(row, "启动失败 · 退出码 0，没起来");
    assert_eq!(zh, row);
    assert!(row.contains("没起来"), "{row}");

    // ④ 平台没给退出码：只说崩溃，不编一个 0 出来。
    let (row, _) = line(LaunchFailureCause::Crashed { exit_code: None }, Lang::En);
    assert_eq!(row, "Launch failed · The game crashed");
}

///
/// 此前 `LaunchFinished.summary` 是 presenter 拼的中文，英文界面上弹的就是中文；
/// 现在 presenter 只给结构（结局 + 退出码 + 失败阶段），文案在这里按 key 现求。
///
/// 抓得住：①谁把中文串再写回 presenter（英文那一行会露中文）；②失败时丢掉 `detail`
/// （原文是取证信息，不许翻也不许删）；③「跑起来再崩」被说成「启动失败在某一步」。
#[test]
fn the_launch_toast_speaks_the_interface_language() {
    use unlucky_presenter::dto::{
        LaunchFailureStage, LaunchFailureView, LaunchFinished, LogOutcome,
    };

    let finished = |outcome, failure| LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "survival".to_string(),
        session: "20261031T120000-abcd12".to_string(),
        outcome,
        exit_code: Some(1),
        uptime_ms: 12_500,
        failure,
    };

    // 正常结束：只报结局 + 时长（`正常结束 · 12.5 秒` / `Finished normally · 12.5s`）。
    let ok = finished(LogOutcome::Ok, None);
    let en = super::instances::launch_toast(&ok, Lang::En);
    let zh = super::instances::launch_toast(&ok, Lang::ZhCn);
    assert_eq!(en, "Finished normally · 12.5s");
    assert_eq!(zh, "正常结束 · 12.5 秒");
    assert_ne!(en, zh, "切语言时提示语要变");

    // 装配阶段失败：说清**哪一步**，并把 reason 按当前语言画出来（`detail` 不再上屏）。
    let failed = finished(
        LogOutcome::Crashed,
        Some(LaunchFailureView::with_reason(
            LaunchFailureStage::InstanceConfig,
            "internal-only detail (must not reach the screen)",
            unlucky_presenter::dto::launch_failure_reason(
                unlucky_presenter::dto::LAUNCH_FAILURE_INSTANCE_CONFIG_CODE,
                vec![("error", "permission denied (os error 5)".to_string())],
            ),
        )),
    );
    let en = super::instances::launch_toast(&failed, Lang::En);
    let zh = super::instances::launch_toast(&failed, Lang::ZhCn);
    assert!(
        en.starts_with("Launch failed · Reading the instance settings"),
        "{en}"
    );
    assert!(zh.starts_with("启动失败 · 读实例设置"), "{zh}");
    for text in [&en, &zh] {
        assert!(
            text.contains("permission denied (os error 5)"),
            "reason 里的错误原文（取证信息）不许丢：{text}"
        );
        assert!(
            !text.contains("internal-only detail"),
            "detail 不再上屏（失败页只读 reason）：{text}"
        );
    }
    // 英文界面里不许出现中文（反之亦然）——这条是本次债的核心。
    assert!(!en.chars().any(is_cjk), "英文提示里混了中文：{en}");
    assert!(
        !zh.contains("Launch failed"),
        "中文提示里混了英文前缀：{zh}"
    );
}

/// **M607：用户主动停止的 Toast 不许出现「崩溃」字样。**
///
/// 同一个 `Crashed` 结局，只有 `killed` 一位不同：true ⇒「已停止」，false ⇒「游戏崩溃」。
/// 迁移自 README 待办 §40（Toast 曾把用户点停止读成「游戏崩溃」）。
///
/// 变异证明：把 `launch_toast` 的 `finished.killed` 分支删掉（回到只按 `outcome` 映射）⇒ 本用例红；
/// 把 `killed` 恒置 true ⇒ 第二段（真崩溃仍说「游戏崩溃」）红。
#[test]
fn a_user_stopped_toast_is_not_a_crash() {
    use unlucky_presenter::dto::{LaunchFinished, LogOutcome};

    let finished = |killed| LaunchFinished {
        killed,
        terminated_externally: false,
        id: "survival".to_string(),
        session: "20261031T120000-abcd12".to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 12_500,
        failure: None,
    };

    let stopped = finished(true);
    let en = super::instances::launch_toast(&stopped, Lang::En);
    let zh = super::instances::launch_toast(&stopped, Lang::ZhCn);
    assert_eq!(en, "Stopped by you · 12.5s");
    assert_eq!(zh, "已停止 · 12.5 秒");
    assert!(
        !en.to_lowercase().contains("crash"),
        "用户停止的英文 toast 混了崩溃文案：{en}"
    );
    assert!(
        !zh.contains("崩溃"),
        "用户停止的中文 toast 混了崩溃文案：{zh}"
    );

    let crashed = finished(false);
    assert_eq!(
        super::instances::launch_toast(&crashed, Lang::En),
        "The game crashed · 12.5s",
        "真崩溃仍要说崩溃（killed 只许压掉用户停止）"
    );
}

/// **M671：被外部程序结束的 Toast 不许出现「崩溃」字样。**
///
/// 同一个 `Crashed` 结局、同样 `killed == false`，只有 `terminated_externally` 一位不同。
/// 变异证明：把 `launch_toast` 的 `terminated_externally` 分支删掉（回到只按 `outcome` 映射）
/// ⇒ 本用例红。
#[test]
fn an_externally_terminated_toast_is_not_a_crash() {
    use unlucky_presenter::dto::{LaunchFinished, LogOutcome};

    let finished = LaunchFinished {
        killed: false,
        terminated_externally: true,
        id: "survival".to_string(),
        session: "20261031T120000-abcd12".to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 12_500,
        failure: None,
    };

    let en = super::instances::launch_toast(&finished, Lang::En);
    let zh = super::instances::launch_toast(&finished, Lang::ZhCn);
    assert_eq!(en, "Ended by another program · 12.5s", "{en}");
    assert_eq!(zh, "被外部结束 · 12.5 秒", "{zh}");
    assert!(
        !en.to_lowercase().contains("crash"),
        "外部结束的英文 toast 混了崩溃文案：{en}"
    );
    assert!(
        !zh.contains("崩溃"),
        "外部结束的中文 toast 混了崩溃文案：{zh}"
    );
}

/// **M608：用户主动停止的磁贴/状态行不许出现「崩溃」字样，颜色也不再是失败红。**
///
/// 与 M607 的 Toast 同一个权威事实（`LaunchFinished.killed`），只是换了一条投影：
/// presenter 的 `LaunchFailureCause::of` 把它落成 `Stopped` 变体，磁贴的行 / 详情 / 胶囊都读
/// 同一个 `InstanceRuntime::Failed { cause }`。
///
/// 变异证明：`LaunchFailureCause::of` 忽略 `killed`（回到只按 `outcome` 映射）⇒ 本用例红
/// （停止被画成「游戏崩溃」）；`pages::launch_tone` 不给 `Stopped` 单独一档 ⇒ 颜色断言红。
#[test]
fn a_user_stopped_tile_is_not_a_crash() {
    use unlucky_presenter::dto::{LaunchFailureCause, LogOutcome};

    // 同一份 `Crashed` 三值，只有 `killed` 一位不同 —— 判据只在 presenter 那一处。
    let cause = LaunchFailureCause::of(LogOutcome::Crashed, None, Some(1), true, false);
    assert_eq!(
        cause,
        LaunchFailureCause::Stopped { exit_code: Some(1) },
        "前提：killed 要落成 Stopped"
    );
    let runtime = InstanceRuntime::Failed { cause };

    let en = super::instances::runtime_status_row(&runtime, Lang::En.catalog()).expect("行文案");
    let zh = super::instances::runtime_status(&runtime, Lang::ZhCn.catalog()).expect("详情文案");
    assert_eq!(en, "Stopped by you");
    assert_eq!(zh, "已停止");
    assert!(
        !en.to_lowercase().contains("crash"),
        "停止的行文案混了崩溃：{en}"
    );
    assert!(!zh.contains("崩溃"), "停止的详情文案混了崩溃：{zh}");
    assert!(!zh.contains("启动失败"), "停止不是启动失败：{zh}");

    // 颜色：中性档（与启动中同一档的弱化色），不是失败红。
    assert_eq!(
        crate::pages::launch_tone(&runtime),
        Some(unlucky_design::color::Role::OnSurfaceVariant),
        "用户停止不许染红"
    );

    // 反向锚：真崩溃仍然说崩溃、仍然是红句。
    let crashed = LaunchFailureCause::of(LogOutcome::Crashed, None, Some(1), false, false);
    assert_eq!(crashed, LaunchFailureCause::Crashed { exit_code: Some(1) });
    let runtime = InstanceRuntime::Failed { cause: crashed };
    assert_eq!(
        super::instances::runtime_status_row(&runtime, Lang::En.catalog()).as_deref(),
        Some("Launch failed · the game crashed (exit 1)")
    );
    assert_eq!(
        crate::pages::launch_tone(&runtime),
        Some(unlucky_design::color::Role::Error),
        "真崩溃必须是红句"
    );
}

/// **M671：被外部程序结束的磁贴不说「崩溃」。**
///
/// 变异证明：`LaunchFailureCause::of` 忽略 `terminated_externally`（回到只按 `outcome` 映射）
/// ⇒ 本用例红（落成 `Crashed`，文案变成「游戏崩溃」）。
#[test]
fn an_externally_terminated_tile_is_not_a_crash() {
    use unlucky_presenter::dto::{LaunchFailureCause, LogOutcome};

    let cause = LaunchFailureCause::of(LogOutcome::Crashed, None, Some(1), false, true);
    assert_eq!(
        cause,
        LaunchFailureCause::ExternallyTerminated { exit_code: Some(1) },
        "前提：外部结束要落成 ExternallyTerminated"
    );
    let runtime = InstanceRuntime::Failed { cause };

    let en = super::instances::runtime_status_row(&runtime, Lang::En.catalog()).expect("行文案");
    let zh = super::instances::runtime_status(&runtime, Lang::ZhCn.catalog()).expect("详情文案");
    assert_eq!(en, "Ended by another program");
    assert_eq!(zh, "被外部结束");
    assert!(
        !en.to_lowercase().contains("crash"),
        "外部结束的行文案混了崩溃：{en}"
    );
    assert!(!zh.contains("崩溃"), "外部结束的详情文案混了崩溃：{zh}");
    assert!(!zh.contains("启动失败"), "外部结束不是启动失败：{zh}");
}
