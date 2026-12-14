//! M536：**本 mission 接的 5 处裸 `iced::widget::button` 的接线判据**（三判据 + 「包装还在不在」）。
//!
//! ## 别把这句读成「全仓只剩 5 处」
//!
//! r1 复审在 `de6a022` 上实测：`crates/app-iced/src` 里裸 `button` 构造点 **25 处**，其中「已经读
//! 时间轴入口（`layer_color` / `selected_fill`）却**没有** `interaction::tracked(`」的至少还有
//! **4 处**（`pages/appearance/section/mod.rs::choice`、`components/navigation/list_item.rs`、
//! `components/inputs/menu.rs`、`app/adopt/pick.rs`），另有 **2 个文件 / 3 个构造点**走的是
//! `overlay_color`（`components/feedback/action.rs` 两处、`components/navigation/app_bar.rs` 一处
//! ——套上 `tracked` 也还是硬切，必须同时换入口）。
//!
//! 这 **7 个构造点 / 6 个文件**（塔台口径「4 同型 + 2 overlay_color 族」，那 2 是文件数）**不在 M536
//! 的 scope**，由下一条 mission 接；本文件末尾那条扫描**只认下面列出的 5 个文件**，别处新写的裸
//! `button` 它看不见。
//!
//! ## 为什么站点 #1 的用例住在这里
//!
//! `frame.rs` 加完 `interaction::tracked` 就 393 行，把三判据塞回去必破 400 行硬线（AGENTS.md §3-1）。
//! 所以 `frame::group_item` / `frame::group_fill` 开成 `pub(super)`，断言整段搬出来——与
//! `frame/no_stray_empty_state.rs` 是同一个理由（M299 的先例：那条守门也是为行数搬出去的）。
//!
//! ## 三判据在哪儿
//!
//! | 站点 | 三判据用例 |
//! |---|---|
//! | #1 左列分组胶囊 | 本文件 [`the_group_pill_is_wired_into_the_interaction_sampler`] |
//! | #2 语言三档 / #3 主题三档 | `pages/settings/general/theme/tests.rs` 的 `both_chips_are_wired_*` |
//! | #4 日志行的两枚描边按钮 | `pages/settings/logs_row.rs` 的 `the_logs_action_button_is_wired_*` |
//! | #5 弹窗卡片路径行 | `app/dialog/view/motion_tests.rs` 的 `the_path_row_is_wired_*` |
//!
//! 外加本文件末尾那条**跨站点源码扫描**：上面这 5 个站点文件里各正好一处 `interaction::tracked(`，
//! 设置页那四处还必须在 `forced.is_none()` 后面——摘掉任何一个站点的包装，它就红。

use iced::widget::button;
use unlucky_design::color::{Role, SchemeFlavor};
use unlucky_design::elevation::MaterialLayer;
use unlucky_design::motion::MotionScale;
use unlucky_design::typography::Platform;

use crate::app::components::interaction::{self, Interaction};
use crate::pages::settings::frame::{group_fill, group_item};
use crate::theme::{Families, Ui};

use super::Group;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn ui() -> Ui {
    Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES)
}

/// **站点 #1（左列分组胶囊）：三条判据逐条实测，选中 / 未选中两支各测一次。**
///
/// 未选中支的端点就是 `overlay_color`（静息 `None`、悬停 8% 叠卡底）；**选中支的静息是
/// `SecondaryContainer` 实色**（`interaction::selected_fill` 那条既定第二入口，**不是**
/// `overlay_color`），所以它的端点判据挂在实色容器上——M536 没有碰它，只让过渡跑起来。
///
/// 变异证明（两条反例，各自单列）：
/// - **摘掉包装**（删掉 `group_item` 末尾那三行 `interaction::tracked`）⇒ 最后那条
///   `probe::wrapped` 红（根控件的 `Tree::tag` 从取样控件换成 `button` 自己的状态）；同一条变异
///   还会让 [`the_wired_sites_carry_exactly_one_sampler`] 红。
/// - **把静息色改成插值结果**（让 `group_fill` 的静息返回 `Some(叠过层的色)`）⇒ 判据②那条
///   `assert_eq!(rest, overlay_color(Enabled))` 红（`None` vs `Some`）。
///
/// 抓不住：像素；也抓不住「真 `draw` 里压没压栈」——单测没有 `iced::Renderer` 实例，`layer` 那
/// 半条链由 `probe` 复现（见 `pages/settings/interaction.rs::probe` 的文档）。
#[test]
fn the_group_pill_is_wired_into_the_interaction_sampler() {
    use crate::pages::settings::interaction::probe;

    let ui = ui();
    let base = MaterialLayer::Card.surface_role();

    // 判据②：未选中支的两个端点逐位等于唯一颜色入口。
    let (_, rest) = probe::during(
        Interaction::Enabled,
        MotionScale::STANDARD,
        probe::STEP_MS,
        || group_fill(&ui, false, None, button::Status::Active),
    );
    assert_eq!(
        rest,
        interaction::overlay_color(&ui, Interaction::Enabled, Role::OnSurface, base),
        "判据②：未选中支的静息端点必须逐位等于 `overlay_color(Enabled)`（两个都是 None）"
    );
    let endpoint = interaction::overlay_color(&ui, Interaction::Hovered, Role::OnSurface, base);
    let (_, hover) = probe::during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        group_fill(&ui, false, None, button::Status::Hovered)
    });
    assert_eq!(
        hover, endpoint,
        "判据②：未选中支的悬停端点必须逐位等于 `overlay_color(Hovered)`"
    );

    // 判据①：中途色既不是静息也不是终点（两端都在它之外）。
    let (frames, mid) = probe::during(
        Interaction::Hovered,
        MotionScale::STANDARD,
        probe::STEP_MS,
        || group_fill(&ui, false, None, button::Status::Hovered),
    );
    assert!(frames, "STANDARD 档起跑之后必须订阅帧（判据③的反面）");
    assert_ne!(mid, rest, "判据①：中途色不许等于静息端点");
    assert_ne!(mid, hover, "判据①：中途色不许等于悬停终点（那就是硬切）");

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = probe::during(
        Interaction::Hovered,
        MotionScale::NONE,
        probe::STEP_MS,
        || group_fill(&ui, false, None, button::Status::Hovered),
    );
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, endpoint, "NONE 档当拍就是终点（逐位）");

    // 选中支：静息是实色、中途照样落在两端之间（只测过渡，不改端点口径）。
    let selected_rest = group_fill(&ui, true, None, button::Status::Active);
    assert_eq!(
        selected_rest,
        Some(ui.color(Role::SecondaryContainer)),
        "前提：选中支静息 = `selected_fill` 的实色端点（不是 `overlay_color`）"
    );
    let selected_hover = group_fill(&ui, true, None, button::Status::Hovered);
    let (_, selected_mid) = probe::during(
        Interaction::Hovered,
        MotionScale::STANDARD,
        probe::STEP_MS,
        || group_fill(&ui, true, None, button::Status::Hovered),
    );
    assert_ne!(
        selected_mid, selected_rest,
        "判据①（选中支）：中途色不许等于静息实色"
    );
    assert_ne!(
        selected_mid, selected_hover,
        "判据①（选中支）：中途色不许等于悬停终点"
    );

    // 接线：真造一枚分组项，它必须**就是**那块取样控件（`Tree::tag` 比较，见 `probe::wrapped`）。
    let group = Group {
        name: "g",
        icon: unlucky_design::icons::IconKind::Settings,
        rows: &[],
        body: None,
    };
    let element = group_item(&ui, &group, "General", 0, false, None);
    assert!(
        probe::wrapped(&element),
        "分组项必须被 `interaction::tracked` 包着（摘掉包装 ⇒ 根控件的 tag 换成 button 自己的）"
    );
}

/// **本 mission 接的这 5 个站点文件里各正好一处取样控件，设置页那四处只在 `forced.is_none()` 时套。**
///
/// ⚠️ **`sites` 是白名单，不是全仓普查**：别处（`pages/appearance/section/mod.rs::choice`、
/// `components/navigation/list_item.rs`、`components/inputs/menu.rs`、`app/adopt/pick.rs` 这几处同型未接，
/// 以及 `components/feedback/action.rs` / `components/navigation/app_bar.rs` 走 `overlay_color` 的
/// 那一族）它一条都管不到——见模块文档「别把这句读成「全仓只剩 5 处」」。
///
/// 走源码扫描而不是元素内省：`hover::State` 是私有类型，单测 `downcast` 不到，而「包装还在不在」
/// 恰恰是最容易被下一次重构悄悄摘掉的一环（`shell/tests.rs` 的药丸用的也是这一招）。
///
/// 抓得住：上面任一站点摘掉 / 复制出第二处 `interaction::tracked(`；设置页某个站点把 `tracked` 套到
/// 强制态上（取证图就会出现过渡中间帧）。
/// 抓不住：**没列进 `sites` 的站点**（白名单之外它不扫）；`tracked` 里那个 `enabled` 传得对不对
/// （那是包装控件自己的事）；颜色换算（各站点的三判据用例管）。
#[test]
fn the_wired_sites_carry_exactly_one_sampler() {
    // (名字, 源码, 是否必须跟着 `forced.is_none()`)
    let sites = [
        ("pages/settings/frame.rs", include_str!("../frame.rs"), true),
        (
            "pages/settings/general/language.rs",
            include_str!("../general/language.rs"),
            true,
        ),
        (
            "pages/settings/general/theme.rs",
            include_str!("../general/theme.rs"),
            true,
        ),
        (
            "pages/settings/logs_row.rs",
            include_str!("../logs_row.rs"),
            true,
        ),
        // 弹窗卡片里没有 `--force-state` 通道（不出取证图），所以它恒套。
        (
            "app/dialog/view.rs",
            include_str!("../../../app/dialog/view.rs"),
            false,
        ),
    ];

    for (name, source, guarded) in sites {
        assert_eq!(
            source.matches("interaction::tracked(").count(),
            1,
            "{name}：本 mission 接的站点必须**正好一处** `interaction::tracked(`（摘掉包装 ⇒ 这条红；白名单外的站点不在本扫描范围）"
        );
        if guarded {
            assert!(
                source.contains("if forced.is_none()"),
                "{name}：取样控件只许在 `forced.is_none()` 时套（强制态 = 取证图，不许有过渡中间帧）"
            );
        }
    }
}
