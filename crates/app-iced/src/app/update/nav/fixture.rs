//! M545：左轨折叠**中间帧**的出图夹具（`ULL_NAV_FOLD_FIXTURE`）。
//!
//! ## 它补的是哪一格
//!
//! `DevDocs` 里那四条取证钩子各管一件事，没有一条会**起跑**左轨那条宽度轨道：
//!
//! | 钩子 | 定义处 | 它做的唯一一件事 | 为什么压不出中间帧 |
//! |---|---|---|---|
//! | `ULL_MOTION_AT` | [`super::super::boot_env::env_motion_pin`] | 把时钟钉在某一毫秒 | 钉住的只是 `Pump::elapsed_ms`；没有轨道 ⇒ 采样恒为端值 |
//! | `ULL_NAV_COLLAPSED` | [`super::super::boot_env::env_nav_collapsed`] | 把**起点**钉在折叠端 | 它只写 `prefs.nav_collapsed`（`app/state/construct.rs:212`），`sync_motion` 随即 `snap_nav` 对表（`app/update/motion_sync.rs:61`）⇒ 不插轨道 |
//! | `ULL_MOTION_FIXTURE` | [`super::super::boot_env::env_motion_fixture`] | 一次路由跳 | 走的是 `state.navigate`（`app/update/motion_sync.rs:126`），只改屏键，不碰折叠档 |
//! | `ULL_MOTION_FIXTURE_AT` | [`super::super::boot_env::env_motion_fixture_at`] | 心跳到点跳一次路由 | 同上（`app/update/motion_sync.rs:164`） |
//!
//! 左轨的 `Option<RailTrack>` 只有一个写入口：`Pump::observe_nav`（`components/motion/pump/rail.rs:135`），
//! 而它唯一的调用点是 `Message::ToggleNav` 的落点（`app/update/nav.rs:47`）。四条钩子一次都不发那条消息
//! ⇒ `nav_progress()` 只走「没有轨道」那两个分支（`rail.rs:157`）⇒ 像素上只有 64 / 88。
//!
//! ## 为什么走消息、不直接写字段
//!
//! 与 `app/update/instances/view_mode.rs` 的两条布局夹具同一条纪律：`Message::ToggleNav` → `App::update`
//! → `App::on_toggle_nav` 是用户点折叠按钮的**同一条**路（按钮在
//! `crates/app-iced/src/shell/nav/toggle.rs:98` 的 `on_press(Message::ToggleNav)`）。
//! 绕过它直接写 `prefs.nav_collapsed` 或直接 `observe_nav` 拍出来的图证明不了接线：真正会被绕过的那一段
//! （`on_toggle_nav` 里的 `nav_running` 对表 + `observe_nav` 起跑 + 落盘）恰好是要拍的东西。
//!
//! ## 起点从哪来
//!
//! 起点由 `ULL_NAV_COLLAPSED` 定（不设 = 展开态起步，`=1` = 折叠态起步）。本夹具只说**终点**：
//! 「当前档已经在终点」时**不翻**——`ToggleNav` 是翻档，翻过去只会走到另一端，而那正是产品的行为，
//! 夹具有意不去绕开它（同族先例：`view_mode.rs` 的「已经是当前档」那一条）。
//!
//! ## 与 `ULL_MOTION_FIXTURE_AT` 的互斥
//!
//! 调用点在 `App::motion_fixture`（每进程只在第 1、2 帧各调一次），而那一支在
//! `ULL_MOTION_FIXTURE_AT` 给了值时整段被跳过（`app/update.rs:337`）。心跳那条真机取证路由此不跑本夹具。

use crate::app::message::Message;
use crate::app::state::App;

use super::super::boot_env::{self, NavFoldFixture};

impl App {
    /// 夹具入口（`App::motion_fixture` 每进程调用一次，实际生效一次）。
    ///
    /// 返回 `true` = 这一拍真的发了一条 `Message::ToggleNav`。
    pub(in crate::app) fn nav_fold_fixture(&mut self) -> bool {
        // 闸门①：只认截图通道。产品启动读不到这个变量（与 `ULL_NAV_COLLAPSED` 同一条纪律）。
        if !self.has_screenshot() {
            return false;
        }
        match boot_env::env_nav_fold_fixture() {
            Some(fixture) => self.run_nav_fold(fixture),
            None => false,
        }
    }

    /// 夹具本体：把左轨从**当前档**真的走到 `fixture` 那一端。
    ///
    /// 判据落在「同一帧内发一条消息」这一件事上：`prefs` 的翻转、落盘、`observe_nav` 的起跑
    /// 全在 `on_toggle_nav` 里，本函数一句都不重复。
    fn run_nav_fold(&mut self, fixture: NavFoldFixture) -> bool {
        let target = fixture.target_collapsed();
        let from = self.state.prefs.nav_collapsed;
        if from == target {
            // 已经在终点：`ToggleNav` 只会把它翻到**另一端**。这里不兜底、不改写起点——
            // 产品在「已在这一端」时点按钮就是走另一端，夹具有意与它一致。
            crate::app::diag::diag!(
                "[nav] ULL_NAV_FOLD_FIXTURE={} 与当前档相同 ⇒ 不翻（换个起点：ULL_NAV_COLLAPSED=1）",
                fixture.key()
            );
            return false;
        }
        crate::app::diag::diag!(
            "[nav] ULL_NAV_FOLD_FIXTURE={} → Message::ToggleNav（collapsed {from} → {target}）",
            fixture.key()
        );
        // 用户点折叠按钮的同一条路：消息 → `App::update` → `on_toggle_nav`（翻 prefs + 落盘 +
        // `motion::observe_nav` 起跑）→ 收尾的 `sync_motion`（左轨对表那一支当场让位）。
        let _ = self.update(Message::ToggleNav);
        true
    }
}

#[cfg(test)]
mod tests;
