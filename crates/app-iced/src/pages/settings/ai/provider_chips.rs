//! 助手页的「提供商」行（M481）：label 钉在**首行 chip 的中线**上。
//!
//! ## 缺陷
//!
//! 四颗 chip 在正文列里放不下——实测（`DevDocs/artifacts/chiprow/measure.py` 在真截图上量像素）：
//! 正文列内宽 **382**，EN 四颗 chip 宽 363 + 3×8 = **387**，ZH 366 + 3×8 = **390**，而留给 chip 块
//! 的只有 330 / 338。**两种语言都折行**，块高 88 = 32 + 8 + 32。
//!
//! 于是 `row![label, chips.wrap()]` 的第二个孩子是两行块，行上的 `align_y(Center)` 就把单行 label
//! 摆到**块的中线**——正好是两行之间的那条缝，看上去像在标第二行（英文界面里「Provider」对着
//! 「Disabled」，中文界面里「提供商」对着「已禁用」）。
//!
//! `.wrap()` 本身是对的（整颗换行，而不是把最后一颗压成竖排断字），缺陷**只在竖直对位**。
//!
//! ## 修法（不新开像素数）
//!
//! label 进一个**正好一行 chip 高**的槽（高度取 [`ChipGeometry::height`]，它就是 chip 的
//! `Space::X8`，不是新数值），行改 `align_y(Start)`：
//!
//! - 单行时：槽高 == 行高、label 在槽内居中 ⇒ 与改前**几何等价**（这是「零差异」的结构担保；
//!   真实字体下本页根本出不了单行，见上面那组数）；
//! - 折行时：槽贴顶 ⇒ label 与首行 chip 同中线；三行以上也一样（永远对首行）。
//!
//! ## 为什么排法单独抽成一个泛型函数
//!
//! [`layout_label_first_line`] 泛型于渲染器，好让 `provider_row_tests` 用 iced 的 `()` 桩渲染器
//! 真跑一遍布局、量出两个中心（与 `settings/tests/scroll_fit.rs` 同一条路）。产品路径**只经由它**
//! 排版，所以「把 `align_y` 改回 `Center`」这类变异跑不掉。

use iced::widget::{container, row};
use iced::{Alignment, Element, Length, Theme};

use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Key};

use crate::app::components::selection::geometry::ChipGeometry;
use crate::app::components::selection::{chip, Chip};
use crate::pages::frame::text_role_owned;
use crate::pages::settings::ai::state::{ProviderId, State};
use crate::pages::settings::ai::view::msg;
use crate::pages::settings::ai_about;
use crate::pages::Message;
use crate::theme::Ui;

/// 提供商行：`Provider` 标签 + 四颗 filter chip。
pub(super) fn provider_row<'a>(
    ui: &'a Ui,
    catalog: Catalog,
    state: &State,
) -> Element<'a, Message> {
    // `.wrap()`：放不下时**整颗换行**，而不是把最后一颗压成竖排（「已禁 / 用」那种断字）。
    // `Wrapping` 只提供 `push`，所以先建后 wrap。
    let mut chips = row![]
        .spacing(ui.space(Space::X2))
        .align_y(Alignment::Center);
    for provider in ProviderId::ALL {
        chips = chips.push(chip(
            ui,
            Chip::filter(
                catalog.text(provider.label()),
                state.provider == provider,
                msg(ai_about::Message::PickProvider(provider)),
            ),
        ));
    }
    let label = text_role_owned(
        ui,
        TypeRole::BodySmall,
        false,
        catalog.text(Key::SettingsAiProviderLabel).to_string(),
        ui.color(Role::OnSurfaceVariant),
    );
    layout_label_first_line(ui, label, chips.wrap().into())
}

/// 「单行 label + 可能折行的块」的排法（**唯一**决定竖直对位的地方，见模块文档）。
///
/// `pub(super)` 是给同组单测的：它要拿 `()` 渲染器把这一层真排一遍。
pub(super) fn layout_label_first_line<'a, R>(
    ui: &'a Ui,
    label: Element<'a, Message, Theme, R>,
    block: Element<'a, Message, Theme, R>,
) -> Element<'a, Message, Theme, R>
where
    R: iced::advanced::Renderer + 'a,
{
    let slot = ChipGeometry::of(ui).height;
    row![
        container(label)
            .height(Length::Fixed(slot))
            .align_y(Alignment::Center),
        block,
    ]
    .spacing(ui.space(Space::X2))
    .width(Length::Fill)
    .align_y(Alignment::Start)
    .into()
}
