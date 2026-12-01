//! 中文字体就绪这一**步**（M641，债务台账 P18）：构造之后由应用显式发起，构造期零网络。
//!
//! ## 为什么单独一个文件
//!
//! `update.rs` 贴着 400 行硬线（M119/M602 一直在往外拆）；这一步的判据、执行、可见性三件事
//! 放在一起读最顺：
//!
//! ```text
//! font_step()          → Task（iced 执行器上跑，不占 UI 线程）
//!   └ install_for      → 按 ui.language 再判一次 + 执行（已核验的命中就地 / 否则起线程）
//! FontPrepared(state)  → note_font_status：状态变了就重建视图 + 失败弹 Toast
//! ```
//!
//! ## 谁在什么时候调 [`App::font_step`]
//!
//! | 调用点 | 时机 | 说明 |
//! |---|---|---|
//! | `on_boot` | 窗口开出来之后（`Message::Boot`） | 中文用户不必先切一次语言才有字形 |
//! | `set_language` | 用户手选语言 | 与「构造之后」同一条显式步骤 |
//! | 设置页「重试」 | 失败之后用户点按钮 | 与上一条同一条步骤（`plan` 的幂等闸保证不会重复下载） |
//!
//! 构造路径（`App::with_presenter` / `seed_fields` → `log_cjk`）**只探测**，不经过这里。
//!
//! ## 可见性
//!
//! * 进度：状态槽里的 `Downloading { bytes }`（设置页那一行，1 Hz 心跳比对）；
//! * 失败：`Failed { class, .. }` + 一条**错误 Toast**（设置页可能不在屏上，失败不能只写日志）；
//! * 可重试：失败那一行旁边的「重试」按钮（`pages/settings/general.rs` → `Message::RetryFont`）。
//!
//! ## 诚实边界
//!
//! - **抓得住**：这一步被请求了几次（测试计数器）、状态变了会重建视图、失败会弹一条 Toast、
//!   切语言返回的是**同一个** `Task`（同步路径不联网）；
//! - **抓不住**：Task 真的被执行（单测不跑 iced 执行器）、Toast 真的画出来（那要截图）、
//!   真机下载耗时（引擎不给进度回调，状态只有「下载中 + 字节数」）。

use iced::Task;

use unlucky_i18n::catalog::Key;
use unlucky_presenter::toast::ToastKind;

use crate::fonts::install::{CjkInstall, FetchClass};

use super::super::message::Message;
use super::super::state::App;

impl App {
    /// 发起「中文字体就绪」这一步（构造之后；**不是**构造期）。
    ///
    /// 返回的 `Task` 在 iced 执行器线程上探测 + 执行（已核验的缓存就地注册，否则起
    /// 下载线程）。单测只拿得到这个返回值、不会跑它——所以「构造/同步路径不联网」有测试可打。
    pub(in crate::app) fn font_step(&self) -> Task<Message> {
        #[cfg(test)]
        self.font_steps.set(self.font_steps.get() + 1);

        let setting = self.lang.choice().setting_value().map(str::to_owned);
        Task::perform(
            async move { crate::fonts::install::install_for(setting.as_deref()) },
            Message::FontPrepared,
        )
    }

    /// [`Message::FontPrepared`] 的落点：状态真的变了才重建视图；失败弹一条 Toast。
    pub(super) fn on_font_prepared(&mut self, state: CjkInstall) {
        self.note_font_status(state);
        self.refresh_view();
    }

    /// 比对并落字体状态（心跳与 `FontPrepared` 共用）：变了才重建视图，`Failed` 只弹一次。
    ///
    /// 「只弹一次」的判据是**前值也不是 Failed**：重复的失败（同一类）不再打断用户，但
    /// 「下载中 → 失败」「已就绪 → 失败」都会弹。
    pub(in crate::app) fn note_font_status(&mut self, status: CjkInstall) {
        let previous = std::mem::replace(&mut self.font_seen, status.clone());
        if previous == status {
            return;
        }
        self.view_dirty = true;
        if let CjkInstall::Failed { class, .. } = status {
            if !matches!(previous, CjkInstall::Failed { .. }) {
                let catalog = self.lang().catalog();
                let text = catalog.render(
                    Key::FontCjkToastFailed,
                    &[("reason", catalog.text(reason_key(class)))],
                );
                self.state.toasts.push(ToastKind::Error, text);
            }
        }
    }
}

/// 失败类别 → 原因文案（与设置页那一行同一张表）。
fn reason_key(class: FetchClass) -> Key {
    match class {
        FetchClass::Network => Key::FontCjkReasonNetwork,
        FetchClass::Integrity => Key::FontCjkReasonIntegrity,
        FetchClass::Disk => Key::FontCjkReasonDisk,
    }
}

#[cfg(test)]
#[path = "font/tests.rs"]
mod tests;
