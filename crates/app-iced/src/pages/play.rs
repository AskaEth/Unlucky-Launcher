//! 一页怎么**交出去**（M530 从 `pages/mod.rs` 整块搬出）：六条入口 + 它们各自拿什么。
//!
//! 分工：这里只决定「谁该拿到什么」（[`Model`] / 设置组状态 / 语言 / 实例页档位），建树本身在
//! `pages/render.rs`。`pages/mod.rs` 用 `pub use play::{…}` 把六条入口再导出，所以
//! `pages::page` / `pages::page_with_settings_transition` / `pages::app_with_appearance` 这些路径
//! 一字未变（下游不用改 import）。
//!
//! **纯搬移**：函数体 / doc / 属性一字未改。

use iced::widget::{column, container, row};
use iced::{Element, Length};

use unlucky_design::elevation::MaterialLayer;

use crate::theme::Ui;

use super::frame::filled;
use super::render::render;
use super::titlebar::titlebar_placeholder;
use super::{appearance, instances, nav, settings};
use super::{Language, Message, Model};

/// **单页内容**（不含外壳）：交给 `shell::view_with_account` 塞进真标题栏与导航轨之间。
///
/// 产品路径（`app/view.rs`）走 [`page_with_settings`]：外壳由 `shell` 画（拖动/缩放/三个
/// caption 键、rail 88），这里只画「页头 + 内容列」。列宽仍按**整个窗口宽**算
/// （`layout::frame_metrics` 内部会扣掉 rail 88 与页边距），所以外壳换了不影响版面判据。
///
/// 视图模型由**调用方持有**（`App` 在状态变化时重建一次 `Model`），这里只借用：
/// `view(&self)` 不能返回一棵借用局部变量的树。
pub fn page<'a>(
    ui: &'a Ui,
    model: &'a Model,
    form: &'a instances::LaunchForm,
) -> Element<'a, Message> {
    render(
        ui,
        model,
        None,
        settings::States {
            appearance: None,
            groups: settings::demo_groups(),
            // harness 路径没有 presenter 快照：空切片 ⇒ 各组画演示行（`Model::settings` 此时是空的）。
            settings: &model.settings,
        },
        Language::fixture(model.lang),
        form,
        // harness 没有用户档位 ⇒ `ViewMode::default()`（`List` + `Medium` = M90 起的基线）。
        instances::ViewMode::default(),
    )
}

/// 同 [`page`]，但带上**外观状态**（设置页的「外观」分组要读当前值与诊断）。
///
/// 为什么另开一个入口而不是给 `Model` 加字段：`pages/model.rs` 是页面与 presenter 之间的展示
/// 契约（`Model` 只装「要画什么」），外观是**运行时状态**（滑块请求值、已解码的背景图、诊断），
/// 塞进去会让演示数据（`pages::demo`）也得伪造一份外观状态。
///
/// 这条入口拿的是**演示组状态**（`settings::demo_groups`）：页面层没有真组状态可用，
/// 产品路径走 [`page_with_settings`]。
pub fn page_with_appearance<'a>(
    ui: &'a Ui,
    model: &'a Model,
    appearance: &'a appearance::State,
    form: &'a instances::LaunchForm,
) -> Element<'a, Message> {
    render(
        ui,
        model,
        None,
        settings::States {
            appearance: Some(appearance),
            groups: settings::demo_groups(),
            settings: &model.settings,
        },
        Language::fixture(model.lang),
        form,
        instances::ViewMode::default(),
    )
}

/// 产品路径：带上**设置页那份只读状态**（外观运行期状态 + 各组自己的状态）。
///
/// 为什么要单独一个入口：组状态的所有者是 `App`（`app/state.rs` 的 `settings` 字段），页面层只借用
/// 一帧；加/改某一组的字段不改变这条签名（`States` 里只有 `&Groups`）。`language` 是 M106 加的
/// （「当前档位 + 生效语言」只有 `App` 知道，设置页 General 组要画它）；harness 那三条入口用
/// [`Language::fixture`] 按 [`Model::lang`] 造一份（M353：此前写死英文，导致 `ULL_DL_LANG=zh`
/// 出不了中文设置页）。
pub fn page_with_settings<'a>(
    ui: &'a Ui,
    model: &'a Model,
    states: settings::States<'a>,
    language: Language,
    launch_form: &'a instances::LaunchForm,
) -> Element<'a, Message> {
    page_with_settings_transition(
        ui,
        model,
        None,
        states,
        language,
        launch_form,
        instances::ViewMode::default(),
    )
}

/// 同 [`page_with_settings`]，但带上**上一帧的模型**（M256：换页时旧页要反向退场）。
///
/// 另开一条而不是加形参：上面那条是全仓（含 `pages::harness` / `pages_demo`）的既有调用点，
/// 它们没有旧页可传。`previous` 必须由调用方（`App`）持有——`Element<'a>` 会借它里面的字符串，
/// 线程局部的借用守卫活不过函数体。
///
/// M455：末位形参是**实例页的视图档位**（`ui.instances.view` / `tile_size` 的当帧值）。
/// 它不能塞进 [`Model`]：`pages/model.rs` 是「presenter 快照 → 要画什么」的展示契约，而这两个
/// 是**用户档位**（与设置页的组状态同类，运行期状态由 `App` 持有）。
#[allow(clippy::too_many_arguments)]
pub fn page_with_settings_transition<'a>(
    ui: &'a Ui,
    model: &'a Model,
    previous: Option<&'a Model>,
    states: settings::States<'a>,
    language: Language,
    launch_form: &'a instances::LaunchForm,
    view: instances::ViewMode<'a>,
) -> Element<'a, Message> {
    render(ui, model, previous, states, language, launch_form, view)
}

/// 整窗（**harness 专用**）：标题栏留白带 + 导航轨 + 当前路由的页面。
///
/// 产品路径**不走这里**（它走 [`page`] + `shell::view_with_account`，用真标题栏）。这个入口留给
/// `pages_demo` example 与单测：它们要一张「只有页面、不接 app 消息」的独立图，而 `shell` 的
/// 回调类型是 `crate::app::Message`，套不进 `pages::Message` 的树里。
pub fn app<'a>(
    ui: &'a Ui,
    model: &'a Model,
    form: &'a instances::LaunchForm,
) -> Element<'a, Message> {
    app_with_appearance(ui, model, None, form)
}

/// 同 [`app`]，但可以带上**外观运行期状态**。
///
/// `Some(state)` ⇒ 设置页「外观」分组画**真控件**（`pages/appearance/section/`）；
/// `None` ⇒ 画演示行，与 [`app`] 逐像素等价。harness 的 `--appearance=real` 走的就是这一支：
/// M100 之前 harness 恒传 `None`，于是 D30 要的「带真实外观控件」那一屏**根本不存在**——
/// 报告上写着「设置页已接真控件」，图里却只有演示行（U1 的形状）。
pub fn app_with_appearance<'a>(
    ui: &'a Ui,
    model: &'a Model,
    appearance: Option<&'a appearance::State>,
    form: &'a instances::LaunchForm,
) -> Element<'a, Message> {
    // harness 路径没有真组状态：用演示状态（[`settings::demo_groups`]），外观状态照传。
    let body = render(
        ui,
        model,
        None,
        settings::States {
            appearance,
            groups: settings::demo_groups(),
            settings: &model.settings,
        },
        Language::fixture(model.lang),
        form,
        instances::ViewMode::default(),
    );

    let shell = row![nav::rail(ui, model.active, model.lang), body]
        .width(Length::Fill)
        .height(Length::Fill);

    let titled = column![titlebar_placeholder(ui), shell]
        .width(Length::Fill)
        .height(Length::Fill);

    container(titled)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_theme| filled(ui.layer(MaterialLayer::Canvas)))
        .into()
}
