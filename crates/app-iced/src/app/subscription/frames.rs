//! 订阅表的**主体**（从 `app/subscription.rs` 纯搬出，M602：那个文件带着测试正好 396 行）。
//!
//! 三个方法只做「这一拍要订什么」的判断：`subscription` 拼表，`wants_frames` 是截图闸门，
//! `needs_frames` 是时钟条件。模块文档（为什么按需、为什么心跳、已知代价）留在 `super`。

use std::time::Instant;

use iced::{window, Subscription};

use crate::app::components::motion;
use crate::app::message::Message;
use crate::app::state::App;

impl App {
    /// 本次进程的订阅表。
    pub(in crate::app) fn subscription(&self) -> Subscription<Message> {
        let frames = if self.needs_frames() {
            window::frames().map(|_| Message::Frame)
        } else {
            Subscription::none()
        };

        // 断点 600 / 840 要跟着真窗口宽度走；截图模式的窗口尺寸由参数钉死，不吃 resize。
        let events = if self.has_screenshot() {
            Subscription::none()
        } else {
            window::events().map(|(id, event)| Message::Window(id, event))
        };

        // M602：窗口生命周期。
        //
        // - `close_events`：**无条件**订阅（截图通道也要）——daemon 不会因空窗退出，主窗 `Closed`
        //   必须显式转成 `iced::exit()`（`update/window.rs::on_window_closed` 的模块文档有整条链路）。
        // - `open_events`：每开一扇窗 ⇒ 一行 `[window] open`（本进程开过几扇窗的证据）。截图通道
        //   **不订**：它只产出一条额外消息 / 一次额外重绘，而 D30 要帧序列可复现（截图通道本来
        //   也不写 `launcher.log`，这一行在那里没有读者）。
        let closed = window::close_events().map(Message::WindowClosed);
        let opened = if self.has_screenshot() {
            Subscription::none()
        } else {
            window::open_events().map(|id| Message::WindowReady(Some(id)))
        };

        // 键盘（M104）：`Esc` 收栗 / `Tab` 走焦点环 / `Enter` 激活焦点键。
        //
        // 为什么订阅整条键盘流而不是自己挑键：`iced::keyboard::listen()` 是唯一的全窗键盘入口，
        // 挑键与「什么状态下该做什么」的解释权放在 `app/update/agent.rs`（一眼看完），
        // 订阅表只负责搬运。截图通道不开它——D30 要可复现，键盘事件一个都不该进图。
        let keys = if self.has_screenshot() {
            Subscription::none()
        } else {
            iced::keyboard::listen()
                .map(|event| Message::Agent(crate::shell::agent::Message::Key(event)))
        };

        Subscription::batch([frames, opened, closed, events, keys])
    }

    /// 是否订阅帧事件（= 截图模式要帧数闸门）。
    pub(in crate::app) fn wants_frames(&self) -> bool {
        self.has_screenshot()
    }

    /// 现在要不要**时钟**（见模块文档的表）。
    pub(in crate::app) fn needs_frames(&self) -> bool {
        self.has_screenshot()
            // M192：只有动画在跑时才多这一条（帧泵清空轨道后立刻为假 ⇒ 退回 1 Hz 心跳）。
            || motion::needs_frames()
            || !self.state.toasts.is_empty()
            || !self.state.running().is_empty()
            // M175：Java 扫描进行中（进度 3/7 要动起来，否则用户只看到「正在扫描」卡着）。
            || self.settings.java.scanning.is_some()
            || self
                .watch_until
                .is_some_and(|deadline| Instant::now() < deadline)
    }
}
