//! 滑块的颜色求值（M234 从 `slider.rs` 的 `draw` 里搬出来，顺手收一个 [`Base`]）。
//!
//! 搬出来的两个理由：① `slider.rs` 已顶到 399 行，加 `.base(..)` 之前必须腾地方；
//! ② 禁用态那三笔颜色原来在 `draw` 里写死 `Role::Surface` 当合成底（M234 的病灶），
//! 搬进纯函数后可以被单测直接钉住「叠在哪个底上」。

use iced::Color;

use unlucky_design::color::Role;

use crate::theme::Ui;

use super::super::super::interaction::{self, Base, Interaction};
use super::super::geometry::HANDLE_WIDTH_ACTIVE;

/// 滑块一笔要的三个颜色 + handle 宽。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Colors {
    /// 激活段（左侧已走部分）。
    pub(super) active: Color,
    /// 未激活段。
    pub(super) inactive: Color,
    /// handle（4×44 竖条）。
    pub(super) handle: Color,
    /// handle 宽：静息 4 / focus·pressed 2，**过渡中间帧**（M540）严格落在两端之间。
    pub(super) handle_width: f32,
}

/// 这一帧该按哪个离散态画（M540）：有取样控件时**就是**它压上来的那条腿的目标态。
///
/// ## 为什么需要它（「两套 `Tracker`」那笔账）
///
/// 滑块里有两个 `Tracker` 实例：`Slider::State` 里那个（自绘控件自己的状态机）与
/// `hover::tracked` 包装控件里那个（驱动 `Layer` 的那个）。两者是同一份状态机的**两个实例**，
/// 吃同一批事件、看同一个命中矩形，所以值恒等——但到 M539 为止它们仍是**两个来源**：
/// handle 的**宽度**跟前者（离散态，没有时间轴），handle 的**颜色**跟后者的 `Layer`（有）。
/// 于是「按下时颜色在滑、宽度当帧就跳完」——这正是 M539 复审点名的那条 finding。
///
/// M540 起把三者收到**一条腿**上：态先在这里对齐到 `current()` 的 `to`，颜色读 `layer_color` /
/// `role_ink`，宽度读 [`sampled_width`]。运行期只有包装控件的那个 `Tracker` 在驱动像素；内层那个
/// 退成两件事——①禁用的门（`Slider::enabled`）②**没有包装时**（禁用档 / `forced` 取证档）的态来源。
/// 单测 `the_width_follows_the_leg_not_the_observed_state` 钉住这件事：喂一个**过时**的离散态，
/// 宽度仍然跟着腿走。
pub(super) fn state_of(observed: Interaction) -> Interaction {
    interaction::layer::current().map_or(observed, |(_, to, _)| to)
}

/// 五态 → handle 宽（A1：静息 **4**、hover 仍 4、focus / pressed 收窄到 **2**）。
fn width_of(state: Interaction, rest: f32) -> f32 {
    match state {
        Interaction::Focused | Interaction::Pressed => HANDLE_WIDTH_ACTIVE,
        _ => rest,
    }
}

/// handle 宽的**过渡**（M540）：与颜色**共用同一条时间轴**，端点逐位精确。
///
/// 端点从 `interaction::layer::current()` 读——就是颜色读的那一条 `Layer`。所以按下时
/// 「颜色变 + 竖条收窄」同时起跑、同时到位，不存在第二条时钟，也不需要第二个 `Tracker`。
///
/// 三档与颜色逐条对齐（`blend` 的端点语义原样照搬）：
///
/// | 档 | `current()` | 返回 |
/// |---|---|---|
/// | 没有取样控件（禁用 / `forced` 取证） | `None` | 当态端点（4 / 2），逐位等于旧口径 |
/// | 到位（`p >= 1`，含 `MotionScale::NONE` 的 `ms = 0`） | `Some` | 终点宽（**当拍即端点**） |
/// | 过渡中（`0 < p < 1`） | `Some` | 两端之间的线性插值（严格落在开区间内） |
///
/// 为什么是「共用」而不是「几何自己一条更慢的腿」：宽度与颜色是**同一个按下的两个表现**，
/// 分开两条腿就要两个时长令牌（设计令牌里没有「几何过渡」这一档），而且会漂成
/// 「颜色到位了竖条还在收」。共用之后语义也更好读：`Layer` 那一条腿表达的是**态变了**，
/// 颜色与几何都是它的投影。
fn sampled_width(state: Interaction, rest: f32) -> f32 {
    let Some((from, to, progress)) = interaction::layer::current() else {
        return width_of(state, rest);
    };
    let (from, to) = (width_of(from, rest), width_of(to, rest));
    if progress <= 0.0 {
        return from;
    }
    if progress >= 1.0 {
        return to;
    }
    from + (to - from) * progress
}

/// 五态 → 三笔颜色 + handle 宽。
///
/// 禁用（11.6）：激活段与 handle `OnSurface`@38%、未激活轨 @12%，三者都叠在 `base` 上
/// ——`base` 是滑块**脚下那一层**（卡片 = `surfaces::elevated::BASE`），不是恒定的画布色。
///
/// M540：两个通道都从**同一条** `Layer` 取值（颜色 [`interaction::layer_color`]、宽度
/// [`sampled_width`]），所以「换色」与「收窄」不会各走一条腿。
pub(super) fn colors(ui: &Ui, base: Base, state: Interaction, handle: f32) -> Colors {
    if state.is_disabled() {
        return Colors {
            active: interaction::disabled_content_over_role(ui, base, Role::OnSurface, false),
            inactive: interaction::disabled_colors(ui, base).0,
            handle: interaction::disabled_content_over_role(ui, base, Role::OnSurface, false),
            handle_width: handle,
        };
    }
    // 状态层只叠在 handle 上（D16）：α 全部来自 interaction（hover 8 / focus 10 / pressed 10）。
    //
    // M539 / A8：入口从 `overlay_color` 换成 [`interaction::layer_color`]（读画栈）。没有取样控件
    // （`slider()` 在禁用 / `forced` 两档不套）时它**逐位**等于旧口径，所以静息与到位的像素不变，
    // 变的只有中途几帧。`back` 仍是 `Primary`：静息那一端不叠层，插值时用轨道色补一个不透明端。
    let handle_color = interaction::layer_color(ui, state, Role::OnSurface, Role::Primary)
        .unwrap_or_else(|| ui.color(Role::Primary));
    // M540：宽度走尺寸插值（与颜色同源：`sampled_width` 读的就是上面那条 `Layer`）。
    let handle_width = sampled_width(state, handle);
    Colors {
        active: ui.color(Role::Primary),
        inactive: ui.color(Role::SecondaryContainer),
        handle: handle_color,
        handle_width,
    }
}
