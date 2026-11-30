//! M481：provider 行的 label 竖直对位。
//!
//! 守的是 [`super::provider_chips::layout_label_first_line`] 那一条判据：**单行 label 与「可能折行的
//! 块」并排时，label 对的是首行，不是块的中线**。
//!
//! ## 怎么量
//!
//! 与 `settings/tests/scroll_fit.rs` 同一条路：真跑 iced 的布局（`iced_core` 在 debug 构建下给 `()`
//! 实现了整套渲染器 trait），不开窗、不上 GPU。所以本文件里的文字是**量不出宽高的**（那个桩
//! `Paragraph::bounds()` 返回 `Size::ZERO`）——这里刻意**不依赖字体度量**：用例用固定尺寸的替身
//! chip（高 = `ChipGeometry` 的 32，宽 = `Space::X8` 的 32）撑出「一块、两块」两种块高，判据只说
//! 「折行时 label 对首行」「单行时行高 == chip 行高」，任何字体都成立。
//!
//! 真实字体下**这一行在产品里到底折不折行**由像素工具量（`DevDocs/artifacts/chiprow/measure.py`：
//! 列内宽 382，EN 需 387、ZH 需 390 ⇒ 两种语言都折），不在这里断言。
//!
//! ## 抓得住 / 抓不住
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`wrapped_block_pins_the_label_to_the_first_line`] | 把行的 `align_y(Start)` 改回 `Center`、或把 label 的 32 高槽去掉 ⇒ label 中心回到块中线，红 | 像素（那是 `DevDocs/artifacts/chiprow/` 的图）；chip 组件的内部排版 |
//! | [`single_line_block_keeps_the_old_geometry`] | 把排法改成「永远堆叠」（label 进 `column`、块另起一行）⇒ 行高不再是 32、两心不再同轴，红 | 同上；也抓不住「槽高正好等于 chip 高」的**像素**后果（那由真图与 `ChipGeometry` 令牌担保） |

use iced::advanced::layout::Limits;
use iced::advanced::widget::Tree;
use iced::widget::{container, row, space};
use iced::{Alignment, Element, Length, Rectangle, Size, Theme};
use unlucky_design::color::SchemeFlavor;
use unlucky_design::spacing::Space;
use unlucky_design::typography::Platform;

use crate::app::components::selection::geometry::ChipGeometry;
use crate::pages::Message;
use crate::theme::{Families, Ui};

use super::provider_chips::layout_label_first_line;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn ui() -> Ui {
    Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES)
}

/// chip 行高（32 = `Space::X8`，从组件几何取，不写字面量）。
fn chip_height() -> f32 {
    ChipGeometry::of(&ui()).height
}

/// label 的替身：`()` 渲染器量不出文字（桩 `Paragraph` 的 `bounds()` 是 `Size::ZERO`），所以这里
/// 给一个 `2 × Space::X8`（64）宽的零高空盒——判据只看它的**竖直**位置；宽度取两格栅格只是为了让
/// 120 的行宽切到行内只剩一块（`no_hardcoded_tokens` 连测试替身里的尺寸字面量也扫，宽度也得走令牌）。
fn stub_label<'a>(ui: &'a Ui) -> Element<'a, Message, Theme, ()> {
    container(space())
        .width(Length::Fixed(ui.space(Space::X8) * 2.0))
        .into()
}

/// 折行块的替身：四颗 `32×(Space::X8)` 的方盒，间距取 `Space::X2`，`.wrap()` 与产品同一条规则。
fn stub_block<'a>(ui: &'a Ui) -> Element<'a, Message, Theme, ()> {
    let side = ui.space(Space::X8);
    let mut chips = row![]
        .spacing(ui.space(Space::X2))
        .align_y(Alignment::Center);
    for _ in 0..4 {
        chips = chips.push(
            container(space())
                .width(Length::Fixed(side))
                .height(Length::Fixed(chip_height())),
        );
    }
    chips.wrap().into()
}

struct Measured {
    row: Rectangle,
    label_slot: Rectangle,
    chips: Rectangle,
    first_chip: Rectangle,
}

fn centre_y(rect: Rectangle) -> f32 {
    rect.y + rect.height / 2.0
}

fn measure(width: f32) -> Measured {
    let ui = ui();
    let mut element: Element<'_, Message, Theme, ()> =
        layout_label_first_line(&ui, stub_label(&ui), stub_block(&ui));
    let mut tree = Tree::new(element.as_widget());

    let node = element.as_widget_mut().layout(
        &mut tree,
        &(),
        &Limits::new(Size::ZERO, Size::new(width, 600.0)),
    );

    let label = &node.children()[0];
    let chips = &node.children()[1];

    Measured {
        row: node.bounds(),
        label_slot: label.bounds(),
        chips: chips.bounds(),
        first_chip: chips.children()[0].bounds(),
    }
}

/// 折行时：label 与**首行的 chip** 同中线，且不落在块的中线上（那正是 M481 的缺陷）。
#[test]
fn wrapped_block_pins_the_label_to_the_first_line() {
    let chip = chip_height();
    // 行宽 120 减掉 label 替身的 64 与行距 8，chip 块只剩 48：一行只放得下一颗 32 的替身
    // ⇒ 四颗必折成四行。这个结论与字体无关（替身尺寸是固定的）。
    let m = measure(120.0);

    assert!(
        m.chips.height >= 2.0 * chip,
        "这个宽度下替身 chip 必须折行，否则用例没有对象（实测块高 {}）",
        m.chips.height
    );

    let first = centre_y(m.first_chip);
    assert!(
        (centre_y(m.label_slot) - first).abs() < 0.5,
        "label 必须与首行的中线同轴：label={} 首行={first}",
        centre_y(m.label_slot)
    );

    let block = centre_y(m.chips);
    assert!(
        centre_y(m.label_slot) < block - chip / 2.0,
        "label 不许落在折行块的中线上（缺陷就是它落在那里）：label={} 块中线={block}",
        centre_y(m.label_slot)
    );

    assert!(
        (m.row.height - m.chips.height).abs() < 0.5,
        "label 的槽不许把行撑高：行高={} 块高={}",
        m.row.height,
        m.chips.height
    );
    assert!(
        (m.label_slot.height - chip).abs() < 0.5,
        "label 槽高必须正好一行 chip（令牌 ChipGeometry::height）：实测 {}",
        m.label_slot.height
    );
}

/// 单行时：行高 == chip 行高、label 与 chip 同中线、槽不撑高（= 改前的几何）。
#[test]
fn single_line_block_keeps_the_old_geometry() {
    let chip = chip_height();
    let m = measure(1200.0);

    assert!(
        (m.chips.height - chip).abs() < 0.5,
        "1200 宽下四颗替身 chip 必须在一行（实测块高 {}）",
        m.chips.height
    );
    assert!(
        (m.row.height - chip).abs() < 0.5,
        "单行时行高必须仍是 chip 行高 {chip}（改前的几何）：实测 {}",
        m.row.height
    );
    assert!(
        (centre_y(m.label_slot) - centre_y(m.first_chip)).abs() < 0.5,
        "单行时 label 与 chip 必须同中线：label={} chip={}",
        centre_y(m.label_slot),
        centre_y(m.first_chip)
    );
    assert!(
        (m.row.height - m.label_slot.height).abs() < 0.5,
        "单行时槽高（{}）与行高（{}）必须相等——这正是改前「整行居中」的等价条件",
        m.label_slot.height,
        m.row.height
    );
}

/// 这条不是断言布局，是钉住「替身用的高度就是产品的令牌」：槽高、chip 高、`Space::X8` 是同一个数。
#[test]
fn the_slot_height_is_the_chip_token() {
    assert!((chip_height() - Space::X8.dp()).abs() < f32::EPSILON);
}
