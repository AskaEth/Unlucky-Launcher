//! 模态进场的**可判读数值取证**（M256 / tower 门槛 E）：缩放值与遮罩色逐档钉住。
//!
//! 抓得住：把淡入做回「调 α」（`a < 1` 即红，D27）、把 `progress = 1` 做成近似值（与
//! `backdrop_color` 不等即红）、把缩放方向做反。抓不住：**观感**（截图见 artifacts/motion1）。

use super::*;
use crate::app::components::motion;
use unlucky_design::color::SchemeFlavor;
use unlucky_design::elevation::MaterialLayer;
use unlucky_design::typography::Platform;

const FAMILIES: crate::theme::Families = crate::theme::Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn luma(color: Color) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

/// 遮罩：`0` 是整块画布色（**把页面内容盖住**，不是透明）、`1` 是原遮罩（逐位相同）、
/// 全程不透明且单调变暗。
#[test]
fn the_scrim_fades_by_lerping_opaque_colors_never_by_alpha() {
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        let ui = crate::theme::Ui::with_platform(flavor, Platform::Windows, FAMILIES);
        let canvas = ui.layer(MaterialLayer::Canvas);
        let rest = backdrop_color(&ui);
        assert_eq!(
            backdrop_color_at(&ui, 0.0),
            canvas,
            "{flavor:?}: 起手同画布"
        );
        assert_eq!(
            backdrop_color_at(&ui, 1.0),
            rest,
            "{flavor:?}: 到位逐位相同"
        );

        let mut previous = luma(canvas);
        for step in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let color = backdrop_color_at(&ui, step);
            assert_eq!(color.a, 1.0, "{flavor:?}: 遮罩必须全程不透明（D27）");
            let current = luma(color);
            assert!(
                current <= previous + 1.0e-6,
                "{flavor:?}: 遮罩必须单调变暗（{previous} → {current}）"
            );
            previous = current;
            println!(
                "[motion1] {flavor:?} t={step:.2} scale={:.3} rgb({:.3},{:.3},{:.3})",
                motion::modal_scale(step),
                color.r,
                color.g,
                color.b
            );
        }
    }
}

/// 与 `pages/settings/interaction.rs::probe::during` **同形**的取样架（第二份）。
///
/// 为什么不共享：`settings::interaction` 是 `settings` 的私有子模块，跨子树取用要先把它抬成 crate
/// 面（那要动 `settings/mod.rs`，M536 的 scope 外）。三次法则到 2——再要第三份就抬。
fn during<R>(
    to: Interaction,
    scale: unlucky_design::motion::MotionScale,
    advance_ms: f64,
    sample: impl FnOnce() -> R,
) -> (bool, R) {
    use crate::app::components::interaction::layer;

    motion::reset();
    let mut state = layer::Layer::new();
    state.retarget(to, scale);
    layer::advance_by(advance_ms);
    let frames = motion::needs_frames();
    let value = layer::with_current(state, sample);
    motion::reset();
    (frames, value)
}

/// 与 `pages/settings/interaction.rs::probe::wrapped` **同形**的第二份（理由同上）。
///
/// 比 `Tree::tag`：`Tag` 就是一个 `TypeId`，根控件的状态类型一样就说明**这一层包装还在**。
/// ⚠️ 别数子节点：`iced` 的 `button` 自己也带 1 个（它的内容），摘掉包装数量不变。
fn wrapped<M: 'static>(element: &iced::Element<'_, M>) -> bool {
    use crate::app::components::interaction;
    use iced::advanced::widget::Tree;

    let sampler: iced::Element<'_, M> =
        interaction::tracked(iced::widget::container(iced::widget::text("")), true);
    Tree::new(element.as_widget()).tag == Tree::new(sampler.as_widget()).tag
}

/// **M536 站点 #5（卡片里的路径行）：本 mission 接的 5 处里**唯一**一处「底」被换掉的。**
///
/// 改前 `style` 把 `background` 写死成 `None`——悬停 / 按下**一个像素都不变**（卡片里唯一一枚不响应
/// 鼠标的按钮）。改后底走 `interaction::layer_color`、合成底取 `Base::OVERLAY`（卡片画的就是那块
/// 面板），并套上 `interaction::tracked`；**静息仍是 `None`**：逐位等于 `overlay_color(Enabled)`。
///
/// 三条判据逐条实测：①中途色 ≠ 两端任一；②两个端点**逐位**等于 `overlay_color`（判据②的反例
/// ——「把静息色改成插值结果」——正是让第一条 `assert_eq!` 红）；③`NONE` 档一帧不订阅。
/// 变异①「摘掉包装」红在最后那条 `wrapped`（比 `Tree::tag`；数子节点抓不到——`button` 自己也带 1 个）。
#[test]
fn the_path_row_is_wired_into_the_interaction_sampler() {
    use unlucky_design::motion::MotionScale;

    use crate::app::components::interaction;

    let flavor = SchemeFlavor::Light;
    let ui = crate::theme::Ui::with_platform(flavor, Platform::Windows, FAMILIES);
    let theme = ui.theme();
    let base = interaction::Base::OVERLAY.role();
    let at = |status| {
        interaction::overlay_color(&ui, Interaction::from_status(status), Role::OnSurface, base)
            .map(Background::Color)
    };
    let style = |status| super::path_row_style(&ui)(&theme, status).background;

    // 判据②：两个端点逐位等于唯一颜色入口。静息**必须是 `None`**（改前就是 None，位不变）。
    let rest = at(button::Status::Active);
    assert_eq!(rest, None, "前提：静息本来就不画底");
    assert_eq!(
        style(button::Status::Active),
        rest,
        "判据②：静息端点必须逐位等于 `overlay_color(Enabled)`（两个都是 None）"
    );
    let endpoint = at(button::Status::Hovered);
    assert_eq!(
        style(button::Status::Hovered),
        endpoint,
        "判据②：悬停终点必须逐位等于 `overlay_color(Hovered)`"
    );
    assert_eq!(
        style(button::Status::Pressed),
        at(button::Status::Pressed),
        "判据②：按下终点必须逐位等于 `overlay_color(Pressed)`"
    );

    // 判据①：中途色既不是静息（`None`）也不是悬停终点。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, 16.0, || {
        style(button::Status::Hovered)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧（判据③的反面）");
    assert_ne!(mid, rest, "判据①：中途色不许等于静息端点");
    assert_ne!(mid, endpoint, "判据①：中途色不许等于悬停终点（那就是硬切）");
    assert!(
        matches!(mid, Some(Background::Color(color)) if color.a == 1.0),
        "中间帧也必须是不透明实色（D27：不许把 α 交给渲染器）"
    );

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, 16.0, || {
        style(button::Status::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, endpoint, "NONE 档当拍就是终点（逐位）");

    // 接线：真造一条路径行，它必须**就是**那块取样控件。
    let row = super::path_row(&ui, "游戏目录", "/tmp/.minecraft", 0);
    assert!(
        wrapped(&row),
        "路径行必须被 `interaction::tracked` 包着（摘掉包装 ⇒ 根控件的 tag 变成 button 自己的）"
    );
}
