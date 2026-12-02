//! 设置页的**强制态**（`--force-state`）两个入口：[`resolve_state`] / [`forced_button`]（M285）。
//!
//! M393 从 `settings/mod.rs` 原样搬出来，只为行数（那个文件撞了 400 行硬线）。函数体、文档与断言
//! 一字未动；`mod.rs` 用 `pub(super) use` 留住 `pages::settings::{resolve_state, forced_button}`
//! 这两个路径，全仓调用点一行都不用改。
//!
//! 为什么条目本身是 `pub(crate)`（搬前是 `pub(super)`）：`mod interaction;` 私有，而 `mod.rs` 要把
//! 它们再导出到 `pages`（`pub(super)`），条目自身的可见性就必须至少到 `pub(crate)`——与
//! `registry::Group` 同一条形状。对 `settings` 之外可见性没变：路径仍要经过私有的 `interaction`。

use iced::widget::button;

use crate::app::components::buttons::Button;
use crate::app::components::interaction::Interaction;

/// 这一帧某个控件**实际要画**的交互态：`forced`（`--force-state`）优先，否则退回观测到的 `status`。
///
/// **全仓唯一的 resolve 点（M285）**：语言档 / 主题档 / 日志 `action_button` / 外观 `choice` 一律调它
/// ——各自再写一遍 `unwrap_or_else` 就是把同一行语义复制四份，下次只改三处就等着漂。语义与
/// `pages/instances.rs` 的 `forced_state` 相同（`Some` 覆盖、`None` 不动），只是裸 `iced::button` 没有
/// `.state()`，覆盖只能发生在样式闭包**里面**（换掉它拿到的那一态）。
pub(crate) fn resolve_state(forced: Option<Interaction>, status: button::Status) -> Interaction {
    forced.unwrap_or_else(|| Interaction::from_status(status))
}

/// 把一个 `components::buttons::Button` 钉到 `forced` 那一态（`pages/instances.rs` 的 `forced_state`
/// 在设置页的这一份）：`Some` ⇒ `.state(..)`，`None` ⇒ 原样返回。
///
/// ⚠️ **优先级是 `state` 赢**（`Button::forced()` = `self.state.or(没有消息 ⇒ Disabled)`，`state` 在前）
/// ⇒ `forced_button(Button::disabled(..), Some(Hovered))` 会把禁用按钮**画成 hover**。今天 7 个站点都
/// 写在**启用分支里**所以安全，**别**套到 `if..else` 外面。第二份不是抽象：三次法则到 2。
pub(crate) fn forced_button<'a, M>(
    button: Button<'a, M>,
    forced: Option<Interaction>,
) -> Button<'a, M> {
    match forced {
        Some(state) => button.state(state),
        None => button,
    }
}

/// **三判据的公共取样架（M536）**：把站点自己的颜色入口放进一条**与运行期同形**的过渡里求值。
///
/// 运行期那条链有两半：`components/interaction/hover.rs` 的包装控件在 `update` 里
/// `Layer::retarget(state, motion::scale())`，在 `draw` 里 `layer::with_current(..)` 把这一帧的层
/// 压栈；站点的样式闭包再经 `layer_color` 读栈。单测造不出 `iced::Renderer` 实例（`Widget::draw`
/// 要它），所以这里搭的是**后一半**：同一个 `Layer`、同一个 `retarget`、同一个 `with_current`
/// ——站点求值出来的就是它真画时那一份，不是另写一份颜色算术。
///
/// 返回 `(这一拍要不要帧, 求值结果)`；`frames` 就是 `motion::needs_frames()`（判据③问的那个函数）。
/// `advance_ms` 是「起跑后过多久」：50ms 的腿（`layer::ENTER`）推进一帧（16ms）落在中途，推到
/// `>= 50` 就到位。起手 / 收尾各一次 `motion::reset()`：时间轴是**线程局部**的，同线程并行的用例
/// 不许互相借时间。
///
/// ⚠️ 它**不**证明包装控件在真 `draw` 里压了栈——那一环由各站点自身的「元素被包着」断言 +
/// `components/interaction/hover.rs` 的实现守（见 M536 报告「没验的部分」）。
#[cfg(test)]
pub(crate) mod probe {
    use iced::widget::button;
    use unlucky_design::color::{Role, SchemeFlavor};
    use unlucky_design::motion::MotionScale;
    use unlucky_design::typography::Platform;

    use super::Interaction;
    use crate::app::components::interaction::layer;
    use crate::app::components::interaction::{layer_color, overlay_color};
    use crate::app::components::motion;
    use crate::theme::{Families, Ui};

    /// 一步 = 16ms（约一帧）。**故意不叫 `FRAME_MS`**：`pages/**` 有一条源码守卫
    /// （`app/subscription.rs` 的 `pages_cannot_reach_for_a_duration`）不许页面层出现那个符号
    /// ——页面只能说「我要换页了」，时长归 `transition.rs` 那张表。这里推进多少毫秒只是测试的取样
    /// 位置，不参与任何时长决策。
    pub(crate) const STEP_MS: f64 = 16.0;

    pub(crate) fn during<R>(
        to: Interaction,
        scale: MotionScale,
        advance_ms: f64,
        sample: impl FnOnce() -> R,
    ) -> (bool, R) {
        motion::reset();
        let mut state = layer::Layer::new();
        state.retarget(to, scale);
        layer::advance_by(advance_ms);
        let frames = motion::needs_frames();
        let value = layer::with_current(state, sample);
        motion::reset();
        (frames, value)
    }

    /// 一段元素是不是**正好被取样控件包着**：`Tree::tag` 与一枚已知的 `interaction::tracked(..)`
    /// 相同（`Tag` 就是一个 `TypeId`，比较即「根控件的状态类型一样」）。
    ///
    /// ⚠️ **别用子节点数当判据**：`iced` 的 `button` 自己也带 1 个子节点（它的内容），摘掉包装
    /// 数量不变——M536 的第一版判据就是这么假绿的（变异①实测：删掉包装，`children.len()` 仍是 1）。
    pub(crate) fn wrapped<M: 'static>(element: &iced::Element<'_, M>) -> bool {
        use iced::advanced::widget::Tree;

        let sampler: iced::Element<'_, M> = crate::app::components::interaction::tracked(
            iced::widget::container(iced::widget::text("")),
            true,
        );
        Tree::new(element.as_widget()).tag == Tree::new(sampler.as_widget()).tag
    }

    const FAMILIES: Families = Families {
        text: "Segoe UI",
        display: "Segoe UI",
        mono: "Consolas",
    };

    fn ui() -> Ui {
        Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES)
    }

    /// **取样架自己对不对**——否则挂在它上面的站点判据全在同一条假绿上。
    ///
    /// 抓得住：①取样闭包读的是 `overlay_color` 而不是 `layer_color`（中途那条变回终点——本节这条
    /// 用例头一版就是这么红的）；②`with_current` 没压栈（同上）；③`NONE` 档仍登记到期（`frames` 红）；
    /// ④`during` 忘了推进时钟（中途 = 起点）。
    /// 抓不住：真渲染里 `Tracked::draw` 有没有调用 `with_current`（那是包装控件的实现，见
    /// `components/interaction/hover.rs`）。
    #[test]
    fn the_scaffold_reproduces_a_running_transition() {
        let ui = ui();
        // ⚠️ 站点喂给 `during` 的是**经 `layer_color` 求值的样式闭包**；这里必须同口径，
        // 否则「中途」永远等于终点（`overlay_color` 不看栈），这条用例就成了假绿。
        let at = |state: Interaction| layer_color(&ui, state, Role::OnSurface, Role::Surface);
        let status = |status: button::Status| at(Interaction::from_status(status));
        let endpoint = overlay_color(&ui, Interaction::Hovered, Role::OnSurface, Role::Surface)
            .expect("hover 有颜色");

        let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
            at(Interaction::Hovered)
        });
        let mid = mid.expect("过渡中必须有颜色");
        assert!(frames, "前提：STANDARD 档起跑之后必须订阅帧");
        assert_ne!(mid, endpoint, "中途不许等于终点（那就是硬切）");
        assert_ne!(
            mid,
            ui.color(Role::Surface),
            "中途也不许还停在起点（静息无底，补的是 `Surface`）"
        );

        let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
            at(Interaction::Hovered)
        });
        assert!(!frames, "`MotionScale::NONE` 一帧都不许订阅（判据③）");
        assert_eq!(instant, Some(endpoint), "NONE 档当拍就是终值（逐位）");

        let (frames, rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
            status(button::Status::Active)
        });
        assert!(!frames, "静息态没有过渡可跑");
        assert_eq!(rest, None, "静息无底（`overlay_color(Enabled)` 的返回值）");
    }
}

#[cfg(test)]
mod resolve_tests {
    use super::*;

    /// 两条语义各钉一次（M285）：`forced_button` 的 `Some` 钉态 / `None` 原样（**禁用态也会被 `state`
    /// 盖掉**——`Button::forced()` 里 `state` 在 disabled 默认之前，钉住实际行为，别让站点踩）、
    /// `resolve_state` 的 `Some` 覆盖观测 status / `None` 退回观测值。`Button::state` 没有 getter，
    /// 所以断 derived Debug 的那一格。抓不住：按钮真画成那色（出图负责）、站点传错 forced（只有像素）。
    #[test]
    fn forced_button_forces_only_when_asked() {
        let plain = Button::new("x", ());
        let forced = format!(
            "{:?}",
            forced_button(plain.clone(), Some(Interaction::Hovered))
        );
        assert!(
            forced.contains("state: Some(Hovered)"),
            "forced 必须钉到那一态：{forced}"
        );
        let untouched = format!("{:?}", forced_button(plain, None));
        assert!(
            untouched.contains("state: None"),
            "没给 forced 时必须原样返回：{untouched}"
        );
        // 禁用按钮同样会被钉态（`state` 覆盖 disabled 默认，类型层不挡）：
        let disabled: Button<'_, ()> =
            forced_button(Button::disabled("x"), Some(Interaction::Hovered));
        assert!(
            format!("{disabled:?}").contains("state: Some(Hovered)"),
            "state 在 disabled 默认之前 ⇒ 禁用按钮也会被画成 hover/pressed"
        );
    }

    #[test]
    fn forced_state_wins_over_the_observed_status() {
        assert_eq!(
            resolve_state(Some(Interaction::Hovered), button::Status::Pressed),
            Interaction::Hovered,
            "forced 必须覆盖观测到的 status，否则 --force-state 在这四个控件上等于没接线"
        );
        assert_eq!(
            resolve_state(None, button::Status::Pressed),
            Interaction::Pressed,
            "没给 forced 时必须退回观测值（既有行为不变）"
        );
    }
}
