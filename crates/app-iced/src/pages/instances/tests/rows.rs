//! **整行视口**：列表可视区按行高取整、末行不切半——几何算术与真视口接线。
//!
//! M527 从 `tests.rs` 的 8 条内联用例里搬出来（纯搬移：函数体与断言一字未改，只把
//! `include_str!` 与 `super::` 的路径按新位置改写）。两条用例盯的是同一条链：
//!
//! | 用例 | 抓什么 |
//! |---|---|
//! | [`list_viewport_fits_whole_rows_and_still_overflow`] | 卡片高 → 卡内距 → 搜索行 → 列头 → 内缩 → 整行数（纯算术，常量就是页面真源） |
//! | [`the_list_viewport_stops_on_a_row_boundary`] | 880×560 / 1180×900 的真视口高，以及 `viewport_height` 真被当成定高 |
//!
//! 想改页面常量（`ROW_SPACING` / `LIST_BOTTOM_INSET` / 搜索行高）先看这两条。

use unlucky_design::spacing::Space;

use crate::pages::frame;
use crate::pages::layout::{frame_metrics, PaneKit, WidthClass};
use crate::theme::Ui;

use super::super::list;
use super::super::search;
use super::super::{demo, Model, DEMO, LIST_BOTTOM_INSET, ROW_SPACING};

/// **M102 几何判据**：列表可视区正好放下整数行——末行不会被卡片底边切半行。
///
/// 算式里的页面真源**直接引用**（不写字面量），所以改页面常量会让这条立刻红：
/// [`LIST_BOTTOM_INSET`]（滚动区底部内缩）、[`ROW_SPACING`]（页级行距，`None` = 0）、
/// `search::row_height`（M457 起卡里多了一条搜索行）。
///
/// ```text
/// 卡片高 = 760 − 标题栏 48 − 两行页头 84 − 2×gutter 24      = 580
/// 卡内距 = LM.card_padding（M594 起上内距）                   = 16
/// 搜索行 = search::row_height（56 药丸 + 4 间距 + 32 chip 行） = 92（M646 加来源 chip 行）
/// 列头   = 上 12 + LabelMedium 16 + 下 4                     = 32
/// 内缩   = LIST_BOTTOM_INSET = Space::X2                     = 8
/// 可视区 = 580 − 16 − 92 − 32 − 8                            = 432
/// 行高   = ListItem 两行档 44 + 16                           = 60
/// pitch  = 行高 + ROW_SPACING（None ⇒ 0）                    = 60
/// 整行数 = floor(432 / 60) = 7 行 = 420（余 12 落在内缩带里）
/// ```
///
/// **抓得住**：页面把内缩换档（`LIST_BOTTOM_INSET` → `X1` 立刻除不尽）、行距真源被改、
/// 列头算错、搜索行高度被换档（`row_height` 少算 56 ⇒ 8 行变 9 行、裁切线落进行中间）、
/// 演示数据被缩到不够滚（独立滚动条消失）；
/// **抓不住**：`list_column()` 里被另写一层 `.spacing(…)`（那一条由
/// `list_column_spaces_rows_only_from_the_shared_constant` 扫源码守）。
#[test]
fn list_viewport_fits_whole_rows_and_still_overflow() {
    use unlucky_design::spacing::LayoutMetrics;
    use unlucky_design::typography::TypeRole;

    let ui = Ui::with_platform(
        unlucky_design::color::SchemeFlavor::Light,
        unlucky_design::typography::Platform::Windows,
        crate::theme::Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    );
    let lm = LayoutMetrics::DESKTOP;
    let gutter = WidthClass::Expanded.gutter();

    let card = 760.0 - lm.titlebar_height - lm.header_height(true) - 2.0 * gutter;
    assert_eq!(card, 580.0, "1180×760 下列表卡片的内部高度");

    let head = Space::X3.dp() + TypeRole::LabelMedium.style().line_height_px + Space::X1.dp();
    let search = search::row_height(&ui);
    let room = card - lm.card_padding - search - head - LIST_BOTTOM_INSET.dp();
    assert_eq!(
        room, 432.0,
        "滚动区可用高必须以「卡片 − 卡内距 − 搜索行 − 列头 − 内缩」算（搜索行 = {search}）"
    );

    // 页级行距的**唯一真源**：None = 这一层不加间距
    let gap = ROW_SPACING.map_or(0.0, Space::dp);
    let row = lm.row_height + Space::X4.dp();
    let pitch = row + gap;
    assert_eq!(pitch, 60.0, "行节奏 = ListItem 两行档 60（不留页级行距）");

    // 整行：`whole_rows_by` 的语义是「装得下的整行」，余量必须 < 一行。
    let rows = (room / pitch).floor();
    let visible = rows * pitch;
    assert_eq!(
        rows, 7.0,
        "432 / 60 ⇒ 7 整行（ROW_SPACING={ROW_SPACING:?}）"
    );
    assert_eq!(visible, 420.0);
    assert!(
        room - visible < pitch,
        "可视区 {room} 与整行 {visible} 之间余 {} ≥ 一行",
        room - visible
    );

    // 同时必须还能滚：12 行内容高过可视区，截图里才看得到独立滚动条
    let content = DEMO.len() as f32 * pitch;
    assert!(
        content > visible,
        "列表内容 {content} 不比可视区 {visible} 高，截图里看不到独立滚动条"
    );
}

/// **M357 / P2-2**：列表滚动视口按**整行**取高（不是 `Fill`）。
///
/// 修前是 `Length::Fill`：880×560 的裁切线落在第 5 行中间（末行只剩上半，`DevDocs/artifacts/
/// narrowfix/base/instances-880-dark-zh.png` 的 y=526）；1180×900 同样（第 11 行只露图标顶）。
///
/// **抓得住**：视口退回 `Fill`（那条链上 `viewport_height` 不再被调用 ⇒ 下面的数对不上）、
/// 卡内距（M594）/ 列头 / 内缩 / 提示条预算任何一项被改动、`ROW_SPACING` 从 `None` 变回有值。
/// **抓不住**：`list_column` 里把 `.height(Length::Fixed(..))` 又改回 `Fill`（那要源码扫描，
/// 与 `list_column_spaces_rows_only_from_the_shared_constant` 同一类），以及真像素
/// （见报告里的图与量测）。
#[test]
fn the_list_viewport_stops_on_a_row_boundary() {
    let ui = Ui::with_platform(
        unlucky_design::color::SchemeFlavor::Light,
        unlucky_design::typography::Platform::Windows,
        crate::theme::Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    );
    let mut model = Model::new(
        crate::pages::Screen::Instances,
        880.0,
        560.0,
        Some(unlucky_presenter::router::NavSection::Instances),
    );
    model.instances = demo(unlucky_i18n::Lang::En);

    // M457：卡里多了一条搜索行；M646 又在它下面加了来源 chip 行（56 + 4 + 32 = 92）。
    let search_row = search::row_height(&ui);
    assert_eq!(
        search_row, 92.0,
        "搜索行 = `LayoutMetrics::search_bar_height` 56 + 间距 4 + 来源 chip 行 32"
    );

    // 880×560：正文 304（提示条 76 已扣）− 卡内距 16 − 搜索行 92 − 列头 32 − 内缩 8 = 156
    // ⇒ 2 整行（60 一档）
    let metrics = frame_metrics(PaneKit::ListDetail, 880.0).with_banner(76.0);
    let body = frame::body_height(&ui, metrics, 560.0, true);
    assert_eq!(body, 304.0);
    assert_eq!(
        list::viewport_height(&ui, &list::Drawn::of(&ui, &model.instances, ""), body),
        120.0,
        "156 不是行节距整数倍 ⇒ 只留 2 整行（末行不切半）"
    );

    // 1180×900：正文 644 − 卡内距 16 − 92 − 32 − 8 = 496 ⇒ 8 整行 480
    let metrics = frame_metrics(PaneKit::ListDetail, 1180.0).with_banner(76.0);
    let body = frame::body_height(&ui, metrics, 900.0, true);
    assert_eq!(body, 644.0);
    assert_eq!(
        list::viewport_height(&ui, &list::Drawn::of(&ui, &model.instances, ""), body),
        480.0,
        "496 ⇒ 8 整行 480"
    );

    // **接线**：上面两个数只有真的被当成视口定高才起作用。滚动区退回 `Length::Fill`、
    // 或者页面不再调 `viewport_height`，几何判据照样绿（它算的是纯函数），所以这条必须扫源码
    // （与 `list_column_spaces_rows_only_from_the_shared_constant` 同一类断言）。
    // M457：这两处都在 `list_column` 里，而它已搬进 `instances/column.rs`（理由同另一条）。
    let page = include_str!("../column.rs");
    for needle in ["list::viewport_height(", "Length::Fixed(viewport)"] {
        assert!(
            page.contains(needle),
            "`pages/instances/column.rs` 里少了 `{needle}`：列表滚动视口退回裸 Fill，整行取高就没接线"
        );
    }
}
