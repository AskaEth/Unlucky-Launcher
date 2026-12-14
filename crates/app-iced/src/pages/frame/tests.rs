//! `frame` 的断言：空态 / 卡片 / 页头规格与一屏字号档。
use super::pieces::{EMPTY_ICON_BLOCK, EMPTY_ICON_GLYPH};
use super::*;

use unlucky_design::color::{Role, SchemeFlavor};
use unlucky_design::elevation::MaterialLayer;
use unlucky_design::shape::ShapeScale;
use unlucky_design::typography::Platform;

use crate::app::components::interaction::Base;
use crate::pages::layout::{self, frame_metrics, PaneKit};
use crate::theme::Families;

fn ui() -> Ui {
    Ui::with_platform(
        SchemeFlavor::Light,
        Platform::Windows,
        Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    )
}

#[test]
fn empty_state_follows_the_12b_reference() {
    // 15.1 图标块 96×96、圆角 Large(16)；15.2 标题 HeadlineSmall；15.3 副文案 BodySmall
    let spec = Component::EmptyState.spec();
    assert_eq!(EMPTY_ICON_BLOCK, 96.0);
    assert_eq!(spec.shape, ShapeScale::Large);
    assert_eq!(spec.text, TypeRole::HeadlineSmall);
    assert_eq!(ui().style(spec.text).size_px, 24.0);
    assert_eq!(spec.support, Some(TypeRole::BodySmall));
    assert_eq!(ui().style(TypeRole::BodySmall).size_px, 12.0);
    // 字形 32~48（[估]）
    assert!((32.0..=48.0).contains(&EMPTY_ICON_GLYPH));
    const { assert!(EMPTY_ICON_GLYPH < EMPTY_ICON_BLOCK) };
}

/// 卡片圆角取**规格卡**的 16（M229 换肤），组件表 `OutlinedCard` 的 12 只作为对照保留。
#[test]
fn card_uses_the_spec_corner_not_the_component_table() {
    let ui = ui();
    assert_eq!(ui.card_shape(), ShapeScale::Large);
    assert_eq!(ui.radius_dp(ui.card_shape()).top_left, 16.0);
    // 组件表的官方值仍是 12（表不动，差异登记在 `inkcat` 模块与 M229 报告里）。
    assert_eq!(Component::OutlinedCard.spec().shape, ShapeScale::Medium);
    assert_eq!(ui.radius_dp(ShapeScale::Medium).top_left, 12.0);
}

#[test]
fn page_header_uses_the_two_documented_heights() {
    let ui = ui();
    assert_eq!(ui.metrics().header_height(false), 56.0);
    assert_eq!(ui.metrics().header_height(true), 84.0);
}

/// 一屏字号 ≤4 档（rubric D4）。规格表来源：12b §16.4 / §15 / 3.x OutlinedCard。
#[test]
fn every_screen_keeps_at_most_four_text_sizes() {
    let ui = ui();

    let header = ui.emphasized(Component::TopAppBar.spec().text).size_px;
    let row_title = ui.style(Component::ListItem.spec().text).size_px;
    let row_support = ui
        .style(Component::ListItem.spec().support.unwrap())
        .size_px;
    let action = ui.style(Component::TextButton.spec().text).size_px;
    let body = ui.style(TypeRole::BodyMedium).size_px;
    let empty_title = ui.style(Component::EmptyState.spec().text).size_px;

    let screens: [(&str, &[f32]); 3] = [
        // 实例页（list-detail 与窄窗单列）：页头 + 行标题 + 行副文案 + 操作/正文
        ("instances", &[header, row_title, row_support, action, body]),
        // 设置页：页头 + 分组项/操作 + 行标签 + 行值 + 空态标题
        (
            "settings",
            &[header, action, row_support, body, empty_title],
        ),
        // 下载 / 日志：页头 + 空态标题 + 空态副文案 + 操作
        ("empty-pages", &[header, empty_title, row_support, action]),
    ];

    for (name, sizes) in screens {
        let mut unique = sizes.to_vec();
        unique.sort_by(f32::total_cmp);
        unique.dedup();
        assert!(
            unique.len() <= 4,
            "{name} 一屏用了 {} 档字号 {unique:?}，超过 rubric D4 的 4 档",
            unique.len()
        );
        assert!(unique[0] >= 12.0, "{name} 出现小于 12px 的字号");
        assert!(unique[unique.len() - 1] <= 24.0, "{name} 字号过大");
    }
}

/// 版面几何是页面唯一宽度来源：两列版面的正文列必须窄于可用宽度。
#[test]
fn two_pane_body_is_narrower_than_the_available_width() {
    let wide = frame_metrics(PaneKit::ListDetail, 1180.0);
    assert!(wide.column < wide.available);
    assert!(wide.secondary.is_some());
}

/// **`body_height` 用真的 `Ui::metrics` + `FrameMetrics` 算**（M161 复审 P2-2：这条函数此前
/// 一条测试都没有，而④的「最小窗口」用例是拿 56/88/32 反推的——三个数全错）。
///
/// 抓得住：①`titlebar_height` / `header_height` / `gutter` 任何一个被改（chrome 变了，
/// 下面的等式立刻红）；②把两行页头当单行算（`has_subtitle` 被忽略）；③把页边距只减一遍。
#[test]
fn body_height_subtracts_the_real_shell_chrome() {
    let ui = ui();
    let metrics = frame_metrics(PaneKit::Single, 880.0);
    let metrics_wide = frame_metrics(PaneKit::Single, 1180.0);

    let chrome = |two_line: bool| {
        ui.metrics().titlebar_height + ui.metrics().header_height(two_line) + 2.0 * metrics.gutter
    };

    // 真值来自 token：自绘标题栏 48 + 两行页头 84 + 上下页边距 2×24 = 180。
    assert_eq!(
        chrome(true),
        48.0 + 84.0 + 2.0 * 24.0,
        "chrome 与 design token 不一致（titlebar_height / page_header_tall_height / Expanded gutter）"
    );
    assert_eq!(body_height(&ui, metrics, 560.0, true), 560.0 - chrome(true));
    // 单行页头少 28（84 − 56 = `page_header_tall_height` − `page_header_height`）。
    assert_eq!(
        body_height(&ui, metrics, 560.0, false),
        560.0 - chrome(false)
    );
    assert!(
        body_height(&ui, metrics, 560.0, true) < body_height(&ui, metrics, 560.0, false),
        "带副标题的页头更高，正文可用高必须更小"
    );
    // 窄窗（Compact < 600）页边距更小 ⇒ 同样窗口高下正文更高。
    let compact = frame_metrics(PaneKit::Single, 560.0);
    assert_eq!(compact.class, crate::pages::layout::WidthClass::Compact);
    assert!(
        compact.gutter < metrics_wide.gutter,
        "Compact 档的页边距应小于 Expanded（16 < 24）"
    );
    assert!(
        body_height(&ui, compact, 560.0, true) > body_height(&ui, metrics_wide, 560.0, true),
        "页边距变小 ⇒ 正文可用高变大"
    );
    // 窗口比外壳还矮时不返回负数（不许把版面算成 NaN/负值）。
    assert_eq!(body_height(&ui, metrics, 100.0, true), 0.0);
}

/// **卡片导出的底 = 卡片真正画出来的底色**（M237）。
///
/// 抓得住：①`BASE` 被换成「看着像」的角色（`Surface` / `SurfaceContainer` /
/// `SurfaceContainerHighest` 都能通过「是个容器色」这种含糊的判据）；②`card()` 改画别的材质层
/// 而常量没跟上（两边漂一半，卡片里的禁用控件又会与卡底脱节）。
///
/// 抓不住：面板 α < 1 时的**半透明**合成——`Ui::layer` 会把角色乘 α，而 [`Base`] 只装得下
/// 一个 `Role`。CPU 验收档 α 恒 1，两者逐值相同；GPU 档的这条差已登记在 `pieces::BASE` 上。
///
/// 判据是**页面级像素**（截图量出来的那份，`pages/settings/tests/java_shot.rs`）的前置条件：
/// 这一条红了，那边的「叠卡片底」就是拿一个错的值在比。
#[test]
fn the_card_base_is_the_colour_the_card_actually_paints() {
    for flavor in [SchemeFlavor::Light, SchemeFlavor::Dark] {
        let ui = Ui::with_platform(
            flavor,
            Platform::Windows,
            Families {
                text: "Segoe UI",
                display: "Segoe UI",
                mono: "Consolas",
            },
        );

        assert_eq!(
            BASE.role(),
            MaterialLayer::Card.surface_role(),
            "{flavor:?}: 卡片底必须是 `card()` 画的那一层的角色"
        );
        assert_eq!(
            ui.layer(MaterialLayer::Card),
            ui.color(BASE.role()),
            "{flavor:?}: `card()` 画的颜色与 `BASE` 求出来的不是同一个值"
        );
        // 卡片底 ≠ 画布底：相等的话「卡片里的禁用控件叠哪一层」永远看不出区别（判据恒绿）
        assert_ne!(BASE, Base::CANVAS, "{flavor:?}: 卡片底不能是画布底");
        assert_ne!(
            ui.color(BASE.role()),
            ui.color(Role::Surface),
            "{flavor:?}: 卡片色与画布色必须可分"
        );
    }
}

/// **源码结构**：`card()` 用 [`MaterialLayer::Card`] 画底，`BASE` 从**同一个**层取角色。
///
/// 为什么还要一条扫源码的：iced 的 `Element` 没有内省接口（容器样式是闭包），「画的是哪一层」
/// 在运行期拿不到；而这件事本身就是契约——容器画什么，就导出什么。换个写法（先存进局部变量）
/// 会绕过它，那属于重构后要一起改判据的正常代价（与 `pages/tests.rs` 里 `frame::body` 那两条同源）。
#[test]
fn the_card_base_and_the_card_paint_share_one_layer() {
    const PIECES: &str = include_str!("pieces.rs");

    let body = layout::source::function_body(PIECES, "pub fn card<'a>(");
    assert!(
        body.contains("ui.layer(MaterialLayer::Card)"),
        "`frame::card` 的底色必须取 `MaterialLayer::Card`（`BASE` 就是从它推出来的）：\n{body}"
    );

    let base = layout::source::statement(PIECES, "pub const BASE");
    assert!(
        base.contains("Base::of(") && base.contains("MaterialLayer::Card"),
        "`frame::BASE` 必须从 `card()` 画的那一层取角色：{base}"
    );
}

/// **M357 / P1-1**：提示条的高度**真的**从正文预算里扣掉（不是只把页面往上移）。
///
/// 修前 `chrome` 只有「标题栏 + 页头 + 页边距」三项：页面拿到的窗口高是原始值，于是 880×560 上
/// `body_height` 说 380、而页面真拿到 304（条 64 + 间距 12 = 76 被提示条白占了）。差的那 76px
/// 只在矮窗上露馅——1180×900 的余量把它吸收了，所以基线图看不出来。
///
/// **抓得住**：把 `metrics.banner` 从 `chrome` 里摘掉（还原成 M356 的形态）⇒ 下面三行立刻红；
/// 把 `banner` 当「只减一遍页边距」之类的近似 ⇒ 304 那一行红。
/// **抓不住**：`pages::body` 忘了调 `.with_banner(..)`（几何永远是 0）——那条由
/// `pages/tests/page_sources.rs` 的源码接线断言守；也抓不住条的实际像素高（那是
/// `pages/update/tests.rs` 的公式断言 + `DevDocs/artifacts/narrowfix/` 的图）。
#[test]
fn body_height_subtracts_the_banner() {
    let ui = ui();
    let metrics = frame_metrics(PaneKit::Single, 880.0);

    // 真值来自 token：560 − 标题栏 48 − 页头 84 − 2×24 = 380（无条）
    let bare = body_height(&ui, metrics, 560.0, true);
    assert_eq!(bare, 380.0, "无提示条时的正文可用高");

    // 提示条 64 + 与页面之间的 Space::X3 间距 12 = 76
    let with_banner = body_height(&ui, metrics.with_banner(76.0), 560.0, true);
    assert_eq!(with_banner, 304.0, "880×560 有提示条时的正文可用高");
    assert_eq!(bare - with_banner, 76.0, "提示条占多少就从预算里扣多少");

    // 1180×900：720 → 644（同样扣 76）
    let tall = frame_metrics(PaneKit::Single, 1180.0);
    assert_eq!(body_height(&ui, tall, 900.0, true), 720.0);
    assert_eq!(body_height(&ui, tall.with_banner(76.0), 900.0, true), 644.0);

    // 窗口比「外壳 + 条」还矮时仍然不返回负数
    assert_eq!(
        body_height(&ui, metrics.with_banner(900.0), 560.0, true),
        0.0
    );
}

/// **M357 / P2-2**：整行取高（`whole_rows` 是版本管理页那条规则的唯一实现，`whole_rows_by`
/// 是它的「行高不等」版本——实例页 / 内容库的行高随 `ListItem` 行数档变）。
///
/// **抓得住**：把取整退回 `room`（裸 `Fractional`）⇒ 前三条红；把 `whole_rows_by` 改成
/// 「拿第一条行高当节距」⇒ 最后一条红（44/76/60 混排会切在 76 那行中间）。
#[test]
fn whole_rows_stop_on_a_row_boundary() {
    assert_eq!(
        whole_rows(540.0, 60.0),
        540.0,
        "整好 9 行：一个像素都不许让"
    );
    assert_eq!(
        whole_rows(604.0, 60.0),
        600.0,
        "604 = 10 行 + 4px ⇒ 只留 10 整行"
    );
    assert_eq!(whole_rows(600.0, 44.0), 572.0, "600 / 44 = 13.6 ⇒ 13 整行");
    assert_eq!(
        whole_rows(10.0, 60.0),
        60.0,
        "放不下一行也给一行，视口不许塌成 0"
    );

    // 行高不等：按真实行高累加（76 + 60 = 136 ≤ 200，再加 76 会到 212 > 200 ⇒ 停在 136）
    assert_eq!(
        whole_rows_by(200.0, [76.0, 60.0, 76.0, 60.0]),
        136.0,
        "混排行高必须逐行累加，不许拿一个常数节距取整"
    );
    assert_eq!(
        whole_rows_by(200.0, []),
        0.0,
        "没有行 ⇒ 0（调用方退回 Fill）"
    );
    assert_eq!(whole_rows_by(50.0, [76.0]), 76.0, "第一行就装不下也给一行");
}

/// **M538 / A8：页头带文字动作接上取样控件**（三判据 + 接线）。
///
/// ## 该不该有 hover 过渡
///
/// 判据是「用户看到的是不是硬切」。这枚按钮**该有**：它有真的 hover / pressed 分支
/// （`OnSurface` 的 8% / 10% 叠在页头带的画布色上），静息只是不画底——不是「静态、无态」的画法。
/// 修前它直接 `ui.state_over(..)`（绕过了 `layer_color` 这一层，所以连时间轴都读不到）。
///
/// ## 端点为什么不变
///
/// 没有取样控件时 `layer_color` 逐位等于 `overlay_color`；静息 / 禁用两支都是 `None`。
///
/// ## 抓得住 / 抓不住
///
/// 抓得住：①入口被改回 `ui.state_over(..)`（判据①红）；②`text_action` 末尾那行 `tracked`
/// 被摘掉（接线那条红）；③降级档被写成「很快走完」（判据③红）。
/// 抓不住：像素与观感；也抓不住「真 `draw` 里压没压栈」（见 `navigation::hover_coverage` 的文档）。
#[test]
fn the_header_text_action_is_wired_into_the_interaction_sampler() {
    use iced::widget::button;
    use unlucky_design::color::StateLayer;
    use unlucky_design::motion::MotionScale;

    use crate::app::components::interaction::Interaction;
    use crate::app::components::navigation::hover_coverage::{during, wrapped, STEP_MS};
    use crate::pages::layout::source;
    use crate::pages::Action;

    let ui = ui();
    let theme = ui.theme();
    let fill = |status| super::pieces::text_action_style(&ui)(&theme, status).background;

    let rest = None;
    let hovered = Some(iced::Background::Color(ui.state_over(
        StateLayer::Hover,
        Role::OnSurface,
        Role::Surface,
    )));

    // 判据②：两个端点逐位等于旧口径。
    let (_, at_rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Active)
    });
    assert_eq!(at_rest, rest, "判据②：静息端点必须逐位不变（不画底）");
    let (_, at_hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        fill(button::Status::Hovered)
    });
    assert_eq!(
        at_hover, hovered,
        "判据②：悬停端点必须逐位等于 `state_over(Hover)`（旧写法的值）"
    );

    // 判据①：中途色两端都不是（入口还是 `ui.state_over(..)` 时这一条红）。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧");
    assert_ne!(mid, rest, "判据①：中途色不许等于静息端点");
    assert_ne!(mid, hovered, "判据①：中途色不许等于悬停终点（那就是硬切）");

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, hovered, "NONE 档当拍就是终点");

    // 接线：根控件就是取样控件（`text_action` 没有禁用档，永远可点 ⇒ 恒套）。
    let live: Element<'_, Message> = text_action(&ui, "刷新", Action::RefreshSources);
    assert!(
        wrapped(&live),
        "页头带文字动作必须被 `interaction::tracked` 包着"
    );
    let body = source::function_body(include_str!("pieces.rs"), "pub fn text_action<'a>(");
    assert!(
        body.contains("interaction::tracked("),
        "`text_action` 的返回值必须经 `tracked`（Element 没有包装内省，这里读源码）：\n{body}"
    );
}
