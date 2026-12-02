//! 对话框**退场**的出图夹具（`ULL_MOTION_FIXTURE_CLOSE_AT`，M559）。
//!
//! ## 它补的是哪一格
//!
//! M549 给导入向导补了 `ULL_MOTION_FIXTURE_CLOSE_AT`（解析在
//! [`super::super::boot_env::env_motion_fixture_close_at`]，消费点 `App::adopt_close_fixture`
//! 在 `app/update/motion_sync.rs`），但对话框那一层没有对应的关。取证进程里能开出对话框的
//! 只有 `ULL_DIALOG_FIXTURE`（`app/update/dialog_fixture.rs::apply`），它只**开**不关；而
//! M256 的退场腿（`pump/modal.rs` 的 `Modal::Closing`）只有「框已经在关」才会起跑。于是
//! 「对话框退场」到今天只有单测证据（`app/update/motion_sync/tests.rs` 的
//! `the_exiting_dialog_is_already_closed_and_swallows_clicks`），没有一张像素证据。
//!
//! ## 为什么单位是**帧号**
//!
//! 出图通道的泵时钟通常被 `ULL_MOTION_AT` 钉住（`Pump::elapsed_ms()` 恒为钉住值，
//! `components/motion/pump/mod.rs`），任何按毫秒 / 秒计的触发条件都永远不会到点。会前进的量
//! 只有帧计数（`App::frames`，`on_frame` 每帧 +1；`CAPTURE_AT_FRAME = 3` 也只数帧）。
//!
//! ## 为什么发**真实消息**、不直接写泵状态
//!
//! 用户点遮罩那条路是 `Message::Dialog(DialogMessage::Dismiss)`
//! （`app/dialog/view.rs::layer` 的 `mouse_area(..).on_press`）→ `App::update` →
//! [`super::on_dialog`] → [`super::close`]（`app/update/dialog.rs`）→
//! `motion::begin_modal_close()` + `App::close_dialog()` + `App::refresh_view()`。
//! 直接调 `motion::begin_modal_close()` 会绕过「逻辑当拍关、画面留到退场走完」这一段——
//! 而那一段**正是**这张图要证明的东西（框在队列里已经清掉，`dialog_model` 还留着旧画面，
//! 退场第一帧在这一拍就画出来）。与 `app/update/nav/fixture.rs` 发 `Message::ToggleNav`
//! 同一条理由。
//!
//! ## 与 adopt 共用同一个变量
//!
//! 「第 N 帧真的关掉一个浮层」是**一件事**：两个变量会让一份出图命令里两个浮层的关帧各自
//! 漂移，也让同一条纪律（帧号、`has_screenshot` 闸门、不写泵状态）要写两遍。所以共用
//! `ULL_MOTION_FIXTURE_CLOSE_AT`，两个消费者各判各的前提：
//!
//! | 消费者 | 命中条件 | 发出的消息 |
//! |---|---|---|
//! | `App::adopt_close_fixture` | `adopt_form.open` | `Message::Adopt(AdoptMessage::Close)` |
//! | `App::dialog_close_fixture` | `state.dialogs.current().is_some()` | `Message::Dialog(DialogMessage::Dismiss)` |
//!
//! **同一帧两个浮层都开着**：各关各的。两层本来就是两条并列的轨道
//! （`pump/adopt.rs` / `pump/modal.rs`）与两份互不相干的「待关」（`take_adopt_closed` /
//! `take_modal_closed`），两条消息也各自只碰自己那层（`on_adopt` 不看 `state.dialogs`，
//! `on_dialog` 不看 `adopt_form`）——所以那一帧之后两层各自跑自己的退场腿，谁也不替谁关。
//! `App::sync_motion` 里的次序（对话框在前、向导在后）只为日志顺序可复现。
//!
//! ## 纪律
//!
//! 只影响这一次进程。**产品路径读不到它**：入口第一句就是
//! `if !self.has_screenshot() { return false; }`（与 `app/update/nav/fixture.rs` 同一个谓词，
//! `App::has_screenshot` 在 `app/state/theme.rs`）。

use crate::app::diag::diag;
use crate::app::dialog::Message as DialogMessage;
use crate::app::message::Message;
use crate::app::state::App;

impl App {
    /// 夹具入口：闸门 + 读环境变量（与 `App::adopt_close_fixture` 同构）。
    ///
    /// 返回 `true` = 这一拍真的发出了关闭消息。
    pub(in crate::app) fn dialog_close_fixture(&mut self) -> bool {
        // 闸门①：只认截图通道。产品启动读不到这个变量（与 `ULL_ADOPT_STATE` /
        // `ULL_DIALOG_FIXTURE` 同一条纪律）。
        if !self.has_screenshot() {
            return false;
        }
        let Some(at) = super::super::boot_env::env_motion_fixture_close_at() else {
            return false;
        };
        self.close_dialog_at(at)
    }

    /// 夹具本体：帧号命中、且队列里真的有框时，发**用户点遮罩**那一条消息。
    ///
    /// 收 `at` 而不是自己读环境变量：用例不能 `set_var`（进程级写，并行用例里别的线程正在读
    /// 环境），所以闸门与本体切开——与 `app/update/nav/fixture.rs` 的
    /// `nav_fold_fixture` / `run_nav_fold` 同一个分法。下面这一句就是产品路径真正执行的那一段。
    fn close_dialog_at(&mut self, at: u32) -> bool {
        if self.frames != at || self.state.dialogs.current().is_none() {
            return false;
        }
        diag!("[motion] ULL_MOTION_FIXTURE_CLOSE_AT={at} → Message::Dialog(Dismiss)");
        let _ = self.update(Message::Dialog(DialogMessage::Dismiss));
        true
    }
}

#[cfg(test)]
mod tests;
