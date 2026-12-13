//! `pick` 的单测（M537 从 `pick.rs` 拆出来：那个文件加了 A8 接线断言之后到 414 行，
//! AGENTS.md §3-1 的单文件 400 行硬线撑不住；`tabs.rs` / `list_item.rs` 是同一个拆法）。
//!
//! 判据与注释一字未动，只是**换文件**：`pick.rs` 里改成 `#[cfg(test)] mod tests;`，
//! 模块路径仍是 `adopt::pick::tests`（`super::*` 拿到的还是 `pick` 的作用域）。

//! 候选行底色的判据（M296）：选中行**也**吃 hover / pressed。

use super::*;
use unlucky_design::color::SchemeFlavor;
use unlucky_design::typography::Platform;

use crate::theme::Families;

fn ui(flavor: SchemeFlavor) -> Ui {
    Ui::with_platform(
        flavor,
        Platform::Windows,
        Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    )
}

/// 未选中的行**永远**不画底（M296 之前也是 `selected.then(..)`）。
///
/// 抓得住：有人为了让「未选中也有反馈」把底色给到未选中行——那会整列变色，
/// `--screenshot` 的 rest 图 md5 与「未选中态逐字节不变」的判据立刻红。
#[test]
fn an_unselected_candidate_row_never_paints_a_background() {
    let ui = ui(SchemeFlavor::Light);
    for state in Interaction::ALL {
        assert_eq!(row_fill(&ui, state, false), None, "{state:?} 未选中不画底");
    }
}

/// 选中行：静息实色，hover / pressed 叠状态层，三态两两不同。
///
/// 抓得住：选中分支写回「选中就不叠层」（`hover == pressed == rest` 一起红）。
/// 抓不住：真画出来的像素——向导没有 `--force-state` 通道（见 M296 报告的「没验的部分」），
/// 所以这一条只钉颜色求值，图上的证据只有 rest 一张。
#[test]
fn a_selected_candidate_row_reacts_to_hover_and_press() {
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        let ui = ui(flavor);
        let fill = |state| row_fill(&ui, state, true).expect("选中行有底");
        let rest = fill(Interaction::Enabled);
        let hover = fill(Interaction::Hovered);
        let pressed = fill(Interaction::Pressed);
        assert_eq!(rest, ui.color(Role::SecondaryContainer));
        assert_ne!(hover, rest, "{flavor:?}：选中 + hover 必须与静息不同");
        assert_ne!(pressed, rest, "{flavor:?}：选中 + pressed 必须与静息不同");
        assert_ne!(hover, pressed, "{flavor:?}：8% 与 10% 必须能区分");
        assert_eq!(hover.a, 1.0, "{flavor:?}：结果必须不透明（D27）");
        assert_eq!(
            hover,
            interaction::selected_fill(
                &ui,
                Interaction::Hovered,
                Role::OnSecondaryContainer,
                Role::SecondaryContainer
            ),
            "{flavor:?}：叠层必须经唯一入口求值"
        );
    }
}

/// **M537 / A8：候选行接上取样控件**——三判据补齐（站点 = `candidate_row` 末尾的
/// `with_sampler`）。
///
/// 入口只有一条：[`interaction::selected_fill`]（[`row_fill`]）。**未选中支恒 `None`**——它连
/// 状态层都不吃（静息 / hover / pressed 全 `None`），所以这一行的过渡只对**选中行**有意义：
/// 选中行的 hover 8% 从此是淡入而不是硬切。三判据就钉在选中支上。
///
/// 变异证明（各自单列）：把 `with_sampler` 从 `candidate_row` 摘掉 ⇒ 最后那条 `wrapped` 红；
/// 把 `row_fill` 的静息改成插值结果 ⇒ 判据②第一句红。
///
/// 抓不住：像素与观感（向导没有 `--force-state` 通道，见 M296 报告的「没验的部分」）。
#[test]
fn a_candidate_row_is_wired_into_the_interaction_sampler() {
    use crate::app::components::interaction::Interaction;
    use crate::app::components::navigation::hover_coverage::{during, wrapped, STEP_MS};
    use unlucky_design::motion::MotionScale;
    use unlucky_presenter::dto::AdoptCandidateView;

    let ui = ui(SchemeFlavor::Light);
    let form = Form {
        selected: Some("1.20.1".to_string()),
        ..Form::default()
    };
    let candidate = AdoptCandidateView {
        version_id: "1.20.1".to_string(),
        jar_present: true,
        inherits: Vec::new(),
        registered: Vec::new(),
        problems: Vec::new(),
    };

    // 判据②：选中支静息 = 实色端点（逐位），且与 `selected_fill(Enabled)` 同源。
    let (_, rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        row_fill(&ui, Interaction::Enabled, true)
    });
    assert_eq!(
        rest,
        Some(ui.color(Role::SecondaryContainer)),
        "判据②：选中行静息必须逐位等于 `SecondaryContainer`（`selected_fill` 的静息端点）"
    );
    let endpoint = row_fill(&ui, Interaction::Hovered, true);
    let (_, hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        row_fill(&ui, Interaction::Hovered, true)
    });
    assert_eq!(
        hover, endpoint,
        "判据②：悬停端点必须逐位等于 `selected_fill(Hovered)`"
    );

    // 判据①：中途色两端都不是。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        row_fill(&ui, Interaction::Hovered, true)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧（判据③的反面）");
    assert_ne!(mid, rest, "判据①：中途色不许等于静息实色");
    assert_ne!(mid, hover, "判据①：中途色不许等于悬停终点（那就是硬切）");

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        row_fill(&ui, Interaction::Hovered, true)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, endpoint, "NONE 档当拍就是终点（逐位）");

    // 未选中支：不吃状态层（前面那条用例钉着），插值对它等于「恒 None」。
    let (_, unselected) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        row_fill(&ui, Interaction::Hovered, false)
    });
    assert_eq!(
        unselected, None,
        "未选中行恒不画底（时间轴对它没有可插的值）"
    );

    // 接线：真造一行，它必须**就是**那块取样控件。
    let element = candidate_row(&ui, &form, &candidate, unlucky_i18n::Lang::En.catalog());
    assert!(
        wrapped(&element),
        "可点的候选行必须被 `interaction::tracked` 包着（摘掉包装 ⇒ 根控件的 tag 换成 button 自己的）"
    );
}
