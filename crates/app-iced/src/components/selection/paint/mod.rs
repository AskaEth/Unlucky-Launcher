//! 选择类家族的**角色映射**：`Interaction × 选中 × 错误 → 颜色`（公共件 + 各组件分文件）。
//!
//! ## 出处（全部 A1：`material3-android:1.4.0` 的 token 类，本机 AAR `javap` 复核，见报告）
//!
//! | 组件 | 静息 | hover / focus / pressed | 禁用 |
//! |---|---|---|---|
//! | Checkbox 未选中 | 描边 `OnSurfaceVariant` 2px | 描边提到 **`OnSurface`**（宽度仍 2） | 描边 `OnSurface`@38% |
//! | Checkbox 选中 | 填 `Primary` + 勾 `OnPrimary` | 填 `Primary`（不变） | 填 `OnSurface`@38% + 勾 `Surface` |
//! | Radio | 环 `OnSurfaceVariant` / 选中环+点 `Primary` | 未选中环提到 **`OnSurface`**；**选中态仍是 `Primary`** | 环+点 `OnSurface`@38% |
//! | Switch | 轨 `Primary`（选中）/`SurfaceContainerHighest`+2px `Outline`；滑块 `OnPrimary`/`Outline` | 滑块 `PrimaryContainer`/`OnSurfaceVariant` | 轨 `OnSurface`@12%；滑块 `Surface`/@38% |
//! | Chip | 未选中：透明+1px `OutlineVariant`，文字 `OnSurfaceVariant`；选中：`SecondaryContainer` **无描边** | 描边不变，状态层成为底色 | 描边 `OnSurface`@12%；文字/图标 @38% |
//!
//! **A1 改过参考表的三处**：`UnselectedHover/Focus/PressedOutlineColor` 与 Radio 的
//! `UnselectedHover/Focus/PressedIconColor` 都是 `OnSurface`（不是 `OnSurfaceVariant`）；
//! `SelectedDisabledIconColor` 是 `Surface`。α 一律从 [`interaction`] 取。
//!
//! ## 为什么拆成目录（复审 P2-5）
//!
//! 原来一个文件正好 400 行、零余量：再加一个态就得动它。按组件拆成
//! `check.rs` / `radio.rs` / `switch.rs` / `chip.rs`，公共件（[`Frame`]、状态层、禁用色）留在本文件，
//! **对外 API 一字不改**（`selection::paint::*` 的路径全部保持）。

use iced::widget::container;
use iced::{Background, Border, Color};

use unlucky_design::color::Role;

use crate::theme::Ui;

use super::super::interaction::{self, Base, Interaction};

mod check;
mod chip;
mod radio;
mod switch;

pub use check::{checkbox, checkbox_layer_role};
pub use chip::{chip, current_item, ChipVariant};
pub use radio::{radio, radio_layer_role};
pub use switch::{switch, switch_layer};

/// 一个「方框」的外观：填色 / 描边 / 线宽 / 半径。
///
/// Checkbox 的框、Radio 的环、Switch 的轨道、Chip 的容器都用它——差别只在颜色与线宽。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// 填充色；`None` = 透明（未选中的 Checkbox / Radio 外圈、Chip 的 flat 底）。
    pub fill: Option<Color>,
    /// 描边色；`None` = 不画描边。
    pub outline: Option<Color>,
    /// 描边宽度（Checkbox/Radio 2，Chip 1，Switch 未选中 2）。
    pub stroke: f32,
    /// 圆角半径（Checkbox 2 / Radio 10 / Switch 16 / Chip 8）。
    pub radius: f32,
}

impl Frame {
    /// 翻成 iced 的 `container::Style`（唯一把 Frame 变成像素的地方）。
    pub fn container_style(self) -> container::Style {
        container::Style {
            background: self.fill.map(Background::Color),
            border: Border {
                color: self.outline.unwrap_or(Color::TRANSPARENT),
                width: self.outline.map_or(0.0, |_| self.stroke),
                radius: iced::border::Radius::new(self.radius),
            },
            ..container::Style::default()
        }
    }
}

/// Checkbox 的外观：框 + 勾的颜色。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckboxPaint {
    /// 框（20×20）。
    pub frame: Frame,
    /// 勾 / 短横。
    pub glyph: Color,
}

/// Radio 的外观：环 + 内点。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadioPaint {
    /// 外圈（20×20，环线向内收 → 外缘恒 20）。
    pub ring: Frame,
    /// 内点（Ø10）；`None` = 未选中（不画点）。
    pub dot: Option<Color>,
}

/// Switch 的外观：轨道 + 滑块 + 滑块内图标。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwitchPaint {
    /// 轨道（52×32）。
    pub track: Frame,
    /// 滑块。
    pub thumb: Color,
    /// 滑块内图标（16）；`None` = 不画（未选中时官方色与轨道同色，画了也看不见）。
    pub icon: Option<Color>,
}

/// Chip 的外观：容器 + 文字/图标。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChipPaint {
    /// 容器。
    pub frame: Frame,
    /// 文字。
    pub label: Color,
    /// 前/后置图标。
    pub icon: Color,
}

/// 状态层颜色（**唯一入口**）：`content` 角色 @ 该态的 α 叠在 **`base`（控件脚下的底）** 上
/// （不透明；α 的唯一实现点是 [`interaction`]，本目录零 α 字面量）。
///
/// M234 复审 P2-3：禁用支跟了 `base`，hover/focus/pressed 这一支却仍写死 `Role::Surface`
/// —— 卡片里的 checkbox/radio/chip 抬起来时会把状态层叠在画布色上（口径不一致比那 1/255 的
/// 数值更麻烦）。现在两支同源。
///
/// ## M539 / A8：入口从 `overlay_color` 换成 `layer_color`
///
/// 这三件（checkbox / radio / switch）的 ring 到 M538 为止是**硬切**：入口只求当前态那一层颜色。
/// 现在它读 [`interaction::layer_color`]，也就是读**画栈**——由 [`interaction::tracked`] 把
/// 「这一帧处在哪条过渡上」压上去。两个端点的口径不变（没有包装控件时 `layer_color` 逐位等于
/// `overlay_color`），所以 `--force-state` 的取证图一字不差；变的是中途那几帧。
///
/// 未选中/未悬停时 Ring 多为 `None`（不画底），选中/开启时是实色——`layer_color` 的两端
/// 「缺一个端」时用**底**补一个不透明色插值，见那边的文档。
pub fn state_layer(ui: &Ui, base: Base, state: Interaction, content: Role) -> Option<Color> {
    layer_over(ui, state, content, base.role())
}

/// 同 [`state_layer`]，但合成的底由调用方给**角色**而不是 [`Base`]。
///
/// 只有 switch 需要它：switch 的 ring 压在**轨道**上（`Primary` / `SurfaceContainerHighest`），
/// 照别的控件那样叠 `base`/surface 会在轨道里画出一块更亮的补丁（见 [`switch_layer`]）。
pub(super) fn layer_over(ui: &Ui, state: Interaction, content: Role, back: Role) -> Option<Color> {
    interaction::layer_color(ui, state, content, back)
}

/// `OnSurface`@12% 叠 `base`（**容器**禁用色：Switch 轨道、Chip 未选中描边）。
///
/// `base` 是控件**脚下那一层的底**（M234）：画布 = [`Base::CANVAS`]、卡片 =
/// `surfaces::elevated::BASE`。M229 之前这里写死 `Role::Surface`，卡片里的禁用 chip
/// 于是把 12% 叠在画布色上。
///
/// 注意：Checkbox「选中且禁用」的**填充**不是这个 12%，A1 的
/// `SelectedDisabledContainerOpacity = 0.38` → 见 [`disabled_ink`]（复审 P2-3）。
pub(super) fn disabled_container(ui: &Ui, base: Base) -> Color {
    interaction::disabled_colors(ui, base).0
}

/// 内容禁用色：`role` @38% 叠在 `base` 上（`on_container = false`）。
pub(super) fn disabled_ink(ui: &Ui, base: Base, role: Role) -> Color {
    interaction::disabled_content_over_role(ui, base, role, false)
}

/// hover / focus / pressed（「抬起来」的三态）。
pub(super) fn lifted(state: Interaction) -> bool {
    matches!(
        state,
        Interaction::Hovered | Interaction::Focused | Interaction::Pressed
    )
}

/// **角色换色**的过渡（M540）：`state → Role` 的映射在两端的颜色之间插值。
///
/// ## 与 [`state_layer`] 是两条路（别合并）
///
/// [`state_layer`] 插的是**同一个角色**的不同 α（8% / 10% 叠出来那一层）；这里插的是
/// **角色本身被换掉**——Checkbox 未选中描边 `OnSurfaceVariant → OnSurface`、Radio 未选中环同一对、
/// Switch 滑块 `OnPrimary → PrimaryContainer`（选中）/ `Outline → OnSurfaceVariant`（未选中）。
/// A8 到 M539 为止只平滑了前者，后者是**实色跳变**（M539 复审点名的第一类遗留，比 8% 状态层显眼）。
///
/// ## 时间轴是**同一条**（不新开一条，也不再加一个 `Tracker`）
///
/// 端点从 `interaction::layer::current()` 读——就是 `hover::tracked` 那个包装控件在 `draw` 里压上来的
/// 那一条 `Layer`。所以同一件控件上的三件事（状态层、角色色、滑块几何）共用一条腿：同一拍起跑、
/// 同一拍到位，不会出现「颜色已经停下、宽度还在走」。**态 → 端点**这件事两边都问同一个 `Layer`，
/// 第二个 `Tracker` 在这里没有任何用处（它只会让两条腿各自滑动）。
///
/// ## 三档口径（与 A8 逐条对齐）
///
/// | 档 | `current()` | 返回 |
/// |---|---|---|
/// | 没有取样控件（`forced` 取证 / 禁用 / 未包装路径） | `None` | `ui.color(ink(state))`，逐位等于旧口径 |
/// | 到位（`p >= 1`，含 `MotionScale::NONE` 的 `ms = 0`） | `Some` | 终点角色色（`blend` 的端点逐位精确） |
/// | 过渡中 | `Some` | 两端**不透明**色的插值（D27：不产生 α） |
///
/// **只动颜色通道**：`ink` 只返回 `Role`，几何量（描边宽 / 半径 / 尺寸）不在本函数的参数里，
/// 所以「换色」永远不会顺手改布局。
///
/// 已知边界：一帧只有一条腿（`current()` 只看栈顶），所以角色换色与状态层共用一个 `p`。
/// 那不是近似——同一件控件的两个通道本来就该同进同出。
pub(super) fn role_ink(ui: &Ui, state: Interaction, ink: impl Fn(Interaction) -> Role) -> Color {
    let Some((from, to, progress)) = interaction::layer::current() else {
        return ui.color(ink(state));
    };
    interaction::layer::blend(ui.color(ink(from)), ui.color(ink(to)), progress)
}

/// 控件旁的标签色：`OnSurface`；禁用 → `OnSurface`@38%。
///
/// A1 里 checkbox/radio 都没有「标签色随 hover 变」的字段（标签不属于控件本体），
/// 所以这里只看禁用与否。
pub fn label(ui: &Ui, base: Base, state: Interaction) -> Color {
    if state.is_disabled() {
        disabled_ink(ui, base, Role::OnSurface)
    } else {
        ui.color(Role::OnSurface)
    }
}
