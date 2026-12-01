//! 标题栏的两条结构判据（M379 品牌标记 / M538 caption 过渡）。
//!
//! M604 从 `shell/tests.rs` 搬出：那边加上「崩溃窗多一路 chrome.drag()」的断言之后是 409 行，
//! 越过 400 行硬线（AGENTS.md §3-1）。断言内容一个没改，只多两条 M604 的归属断言。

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

/// **M379 结构判据**：标记必须画在**已有拖动热区的里层**，且全文件只出现一次。
///
/// 标题栏是拖动面。`iced_widget` 的 `image` 不实现 `on_event`（对鼠标事件 `Ignored`），所以
/// 「放进 `mouse_area(..).on_press(..)` 内部」是点图标也能拖窗的前提。
///
/// M604：拖动消息改成问 `chrome.drag()`（崩溃窗要打到它自己的 id 上）。所以这里额外钉住
/// `Chrome::Main.drag()` **仍然是** `Message::DragWindow`——主窗的拖动语义一个字没变。
///
/// 抓得住：谁把 `title_icon::view()` 提到 `mouse_area` 外面当第二个兄弟（那一块就成了点击死区），
/// 又塞了第二个标记进去，或者主窗的拖动消息被换成崩溃窗那一族。
/// 抓不住：真拖不拖得动（要真开窗手测；`DevDocs/artifacts/titleicon/README.md` 记了手测清单）。
#[test]
fn the_title_logo_lives_inside_the_drag_area() {
    let source = include_str!("mod.rs");

    assert_eq!(
        source.matches("title_icon::view()").count(),
        1,
        "标题栏里只许有一处标记"
    );

    let start = source
        .find("let drag_area = mouse_area(")
        .expect("拖动热区的构造点在 shell/mod.rs 里消失了");
    let rest = &source[start..];
    let end = rest
        .find(".on_press(chrome.drag())")
        .expect("拖动热区必须仍然接 `chrome.drag()`");
    let drag = &rest[..end];

    assert!(
        drag.contains("title_icon::view()"),
        "标记必须在拖动热区的里层，否则点图标拖不动窗"
    );
    assert!(
        drag.contains("label("),
        "标题文字必须与标记同在那个拖动热区里"
    );
    // 主窗的拖动语义没变：`Chrome::Main` 的 drag 仍是 M90 那条无参消息。
    assert!(
        matches!(Chrome::Main.drag(), Message::DragWindow),
        "主窗拖动消息被换掉了（应当仍是 `Message::DragWindow`）"
    );
    assert!(
        matches!(
            Chrome::Crash.drag(),
            Message::CrashChrome(crate::app::CrashChrome::Drag)
        ),
        "崩溃窗拖动必须带它自己的归属（`CrashChrome::Drag`）"
    );
}

/// **M538 / A8：标题栏三键接上取样控件**（三判据 + 接线）。
///
/// 「该不该有 hover 过渡」的结论是**该**（判据是用户看到的是不是硬切）：三键有真的
/// hover / pressed 分支——`OnSurface` 的 8% / 10% 叠在 `Surface` 上，静息才不画。不是「静态、
/// 无态」的画法，那两个分支就是反馈本身；硬切只是旧写法 `ui.state_over(..)` 绕过
/// `layer_color` 这一层的副作用。端点逐位不变：没有取样控件时 `layer_color` 逐位等于
/// `overlay_color`，`--force-state=rest` 又把状态压成 `Active`（底仍是 `None`），取证图一字不动。
///
/// 变异证明：把 `caption_style` 改回 `ui.state_over(..)` ⇒ 判据①红；摘掉 `caption` 末尾那个
/// `tracked` ⇒ 接线两条红。抓不住：像素与观感；也抓不住真 `draw` 里压没压栈。
#[test]
fn the_titlebar_captions_fade_instead_of_snapping() {
    use iced::widget::button;
    use unlucky_design::color::StateLayer;
    use unlucky_design::motion::MotionScale;

    use crate::app::components::interaction::Interaction;
    use crate::app::components::navigation::hover_coverage::{during, wrapped, STEP_MS};

    let ui = ui(SchemeFlavor::Light);
    let theme = ui.theme();
    let fill = |status| caption_style(&ui, None)(&theme, status).background;
    let hovered = Some(iced::Background::Color(ui.state_over(
        StateLayer::Hover,
        Role::OnSurface,
        Role::Surface,
    )));

    // 判据②：两个端点逐位等于旧口径（静息不画底 / 悬停 = state_over(Hover)）。
    let (_, at_rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Active)
    });
    assert_eq!(at_rest, None, "判据②：静息端点必须逐位不变（不画底）");
    let (_, at_hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        fill(button::Status::Hovered)
    });
    assert_eq!(at_hover, hovered, "判据②：悬停端点必须逐位等于旧写法的值");

    // 判据①：中途色两端都不是；判据③：`NONE` 档一帧不订阅、当拍是终点。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧");
    assert_ne!(mid, None, "判据①：中途色不许等于静息端点");
    assert_ne!(mid, hovered, "判据①：中途色不许等于悬停终点（那就是硬切）");
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, hovered, "NONE 档当拍就是终点");

    // 接线：运行期（`forced = None`）三键都套取样控件；取证强制态不套。
    let live: Element<'_, Message> = caption(&ui, IconKind::Close, Message::Close, None);
    assert!(
        wrapped(&live),
        "标题栏 caption 必须被 `interaction::tracked` 包着"
    );
    let forced: Element<'_, Message> = caption(
        &ui,
        IconKind::Close,
        Message::Close,
        Some(ForcedState::Rest),
    );
    assert!(
        !wrapped(&forced),
        "`forced` 取证态不套：那张图要端点，不许出中间帧"
    );
}
