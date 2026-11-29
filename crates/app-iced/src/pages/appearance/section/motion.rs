//! 外观分组第 ⑩ 段：**页面切换的进场腿**（M466）——弹簧 / 纯定时，一个**可关的出口**。
//!
//! ## 为什么这一行在外观卡片里
//!
//! 它改的是动效，不是像素。设置页的分组表（`pages/settings` 的 `GROUPS`，本 mission 的 scope 之外）
//! 没有「动效」这一栏，而它与「预模糊背景」是同一批转正项（用户 2026-11-21「第 6 点可以要」）——
//! 两个开关挨在一起、都由外观卡片负责，比为一个开关新开一栏便宜得多。等设置页真的拆出「动效」
//! 分组时，这一段的 `push` 整块搬过去即可（它只依赖 `State` 的两个布尔与 `Change`）。
//!
//! ## 这个开关到底改了什么（一句话能说清的版本）
//!
//! **只改进场腿**：新页那 12 / 16 px 的位移由 `Spring::sample` 驱动（`components/motion/pump/
//! spring_leg.rs`），退场腿、模态、折叠、行增删一概不碰。关掉之后是**令牌时长 + `Easing`**，
//! 与 M432 之前逐帧相同（`motion::use_page_spring(None)` 那条路）。
//!
//! 系统的「减少动效」比它**高一级**：`MotionScale` 归零时（`ULL_MOTION=off` / 截图通道）连轨道都不
//! 插——弹簧开着也一样零帧（`Pump::play_page` 在 `is_off()` 时直接返回；用例
//! `components::motion::tests::spring_leg::a_spring_never_breaks_the_none_scale_contract`）。

use iced::Element;

use unlucky_design::color::Role;
use unlucky_i18n::catalog::Key;
use unlucky_i18n::Lang;

use crate::app::components::interaction::Interaction;
use crate::pages::Message;
use crate::theme::Ui;

use super::super::state::State;
use super::super::Change;
use super::{choice, choice_row, note_line, t};

/// 一行「弹簧 / 纯定时」+ 一行说明。
pub(super) fn push<'a>(
    ui: &'a Ui,
    state: &'a State,
    lang: Lang,
    forced: Option<Interaction>,
    rows: &mut Vec<Element<'a, Message>>,
) {
    rows.push(choice_row(
        ui,
        t(Key::SettingsAppearancePageSpring, lang),
        vec![
            choice(
                ui,
                t(Key::SettingsAppearanceOff, lang),
                !state.page_spring,
                Change::PageSpring(false),
                forced,
            ),
            choice(
                ui,
                t(Key::SettingsAppearanceOn, lang),
                state.page_spring,
                Change::PageSpring(true),
                forced,
            ),
        ],
    ));
    rows.push(note_line(
        ui,
        t(Key::SettingsAppearancePageSpringHint, lang),
        ui.color(Role::OnSurfaceVariant),
    ));
}
