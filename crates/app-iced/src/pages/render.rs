//! 一页怎么**画**（M530 从 `pages/mod.rs` 整块搬出）：两支位移 + 「页头 + 正文」的装配。
//!
//! **本模块在动效里的位置**：页面层取帧只此一处——[`render`] 每帧只采样一次 [`motion::frame`]
//! （「标识变了就起跑」在 update 侧，见 `app/update/motion_sync.rs`）。但这句**不是全仓口径**：
//! [`motion`] 门面对全仓开放，列表 / 导航 / 设置各自取自己那一帧。全仓口径上的唯一性是另外两条：
//! **唯一条时间轴**（`components/motion/mod.rs` 的 thread-local `PUMP`）与**唯一订阅判据**
//! `motion::needs_frames()`——产品代码里只有 `app/subscription.rs` 拿它决定订不订帧
//! （`app/update/motion_sync.rs` 也问它，但只为清旧页快照，不订帧）。`pages/mod.rs` 此前贴着
//! 400 行零余量，动效第二批要往这附近加行，所以先把这块挪出来腾余量。
//!
//! **纯搬移**：函数体 / doc / 属性一字未改，可见性只从「`mod.rs` 的私有项」变成 `pub(super)`
//! （调用者只有兄弟模块 `pages::play`）。页面各层讲这一层时写 `pages/render.rs::render`
//! （`文件::符号`，M407 口径）——`pages::render` 现在只会解析到**本模块**，指不到那个每帧调一次的函数。

use iced::widget::column;
use iced::{Element, Length};

use unlucky_design::spacing::Space;

use crate::app::components::motion;
use crate::theme::Ui;

use super::{content, download, instances, layout, logs, settings, update};
use super::{Language, Message, Model, Screen};

#[allow(clippy::too_many_arguments)]
pub(super) fn render<'a>(
    ui: &'a Ui,
    model: &'a Model,
    previous: Option<&'a Model>,
    states: settings::States<'a>,
    language: Language,
    launch_form: &'a instances::LaunchForm,
    view: instances::ViewMode<'a>,
) -> Element<'a, Message> {
    // M192 / M256：主体入场（首屏 / 同级换页 / 进深层）。**这里只采样**——「标识变了就起跑」
    // 在 update 侧（`App::sync_motion`）：iced 先算订阅表后建视图，在 view 里插轨道当拍订阅不上。
    let frame = motion::frame();
    let current = motion::shifted(
        body(ui, model, states, language, launch_form, view),
        frame.enter,
    );

    // 旧页反向退场：退场腿没走完才画（`exiting` 一假就丢掉）；`opaque` 让幽灵**吃掉**自己的点击。
    let Some(older) = previous.filter(|_| frame.exiting) else {
        return current;
    };
    let ghost = motion::shifted(
        body(ui, older, states, language, launch_form, view),
        frame.exit,
    );
    iced::widget::stack![iced::widget::opaque(ghost), current].into()
}

/// 一页的完整主体：页头 + 内容列，外加自更新提示条（M159）。
#[allow(clippy::too_many_arguments)]
fn body<'a>(
    ui: &'a Ui,
    model: &'a Model,
    states: settings::States<'a>,
    language: Language,
    launch_form: &'a instances::LaunchForm,
    view: instances::ViewMode<'a>,
) -> Element<'a, Message> {
    let metrics = layout::frame_metrics(model.screen.kit(), model.window_width)
        .with_banner(model.update.banner_reserve());

    let page = match model.screen {
        Screen::Instances => instances::view(ui, metrics, model, launch_form, view),
        // M106：下载页此前写死成 `Lang::En`，现在跟 `model.lang`（页面文案跟着界面语言走）。
        Screen::Download => download::view_sized(
            ui,
            metrics,
            &model.download,
            model.lang,
            model.window_height,
        ),
        // M109：内容库页同样跟 `model.lang`
        // M161：内容库要按**窗口高度**选版面（矮窗口不能把列表压扁），
        // 正文可用高由 `frame::body_height` 从窗口高减掉外壳算出（唯一来源）。
        Screen::Content => {
            content::view(ui, metrics, &model.content, model.lang, model.window_height)
        }
        // M159：设置页「更新」组要画 presenter 的更新快照（不在 `States` 里，理由见该组文档）。
        Screen::Settings => {
            settings::view(ui, metrics, states, language, &model.update, model.forced)
        }
        Screen::Logs => logs::view(ui, metrics, &model.logs, model.lang),
    };

    // M159：自更新提示条挂在**每一页**的页头之上（有新版 / 正在下载 / 已就位时才出现）。
    // 为什么在这里而不是外壳里：外壳（`shell`）只认窗口装饰与导航，页面层才能按快照决定画什么；
    // 而「每一页都要能看见」这条要求又决定了它不能只挂在实例页上。
    //
    // M357（P1-1）：提示条的 76px（条 64 + 间距 12）**真的从预算里扣**——`banner_reserve` 灌进
    // `metrics.banner`，页面经 `frame::body_height` 拿到扣完的正文高。修前这里只是把页面往下推
    // （`column` 少给了它 76px），而喂给页面的仍是原始 `model.window_height`：页面的「规划量」
    // 与「拿到的那块」差 76px，矮窗上就是各种按错量算出来的版面。
    match update::banner(ui, &model.update, model.lang.catalog()) {
        Some(banner) => column![banner, page]
            .spacing(ui.space(Space::X3))
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        None => page,
    }
}
