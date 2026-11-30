//! M580 取证：`ULL_PERF_WALK=<n>` —— 空闲态按 1 Hz 依次发出**真实消息**，量一遍用户流程。
//!
//! ## 为什么需要它（本机递不进合成输入）
//!
//! 复审 r1 的实测记录（`update/boot_env.rs` 的 `env_motion_fixture_at` 文档）写着：本机工作区
//! 所在会话没有前台窗口（`GetForegroundWindow()==0`），`mouse_event` 与
//! `PostMessage(WM_LBUTTONDOWN)` 都递不进 iced 的输入层。所以「切三页 + 点两次按钮 + 进一次详情」
//! 只能由**同一条消息通路**驱动：这里发的是与控件回调**同一个** [`Message`]，`update` 之后走的
//! 代码完全一样（`perf` 的计时层看见的也是同一条消息）。
//!
//! ## 与另外两条取证钩子的分工
//!
//! | 钩子 | 做什么 | 为什么不能替代 |
//! |---|---|---|
//! | `ULL_MOTION_FIXTURE_AT` | 第 N 次心跳跳**一次**路由 | 只有一跳，且直接 `state.navigate`（绕过 `Message`） |
//! | `ULL_NAV_FOLD_FIXTURE` | 发一条 `ToggleNav` | 只碰左轨 |
//! | **`ULL_PERF_WALK`** | 按拍发一串真实 `Message`（导航 / 按钮 / 详情） | —— |
//!
//! 纪律与其它 `ULL_*` 取证开关一致：**只影响这一次进程**，产品路径读不到（[`boot_env::env_perf_walk`]
//! 返回 `None` 时本文件只做一次环境读取）。

use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

impl App {
    /// 一拍走一步（只有 `ULL_PERF_WALK` 打开时才动）。
    ///
    /// 计数是**进程级**的：一次运行只走一轮，重复调用（忙碌帧）不重放。
    pub(in crate::app) fn perf_walk(&mut self) {
        let Some(steps) = boot_env::env_perf_walk() else {
            return;
        };
        /// 已经走过几步（只有取证开关打开时才会用到）。
        static WALKED: AtomicU32 = AtomicU32::new(0);
        let beat = WALKED.fetch_add(1, Ordering::Relaxed) + 1;
        if beat > steps {
            return;
        }
        let Some(message) = self.perf_walk_message(beat) else {
            return;
        };
        diag!("[perf] walk beat={beat} → {message:?}");
        // 与控件回调同一条路：进 `App::update`（⇒ 消息级计时 + `sync_motion` + 订阅表）。
        let _ = self.update(message);
    }

    /// 第 `beat` 步要发什么（`None` = 这一步在本机没有可点的东西）。
    fn perf_walk_message(&self, beat: u32) -> Option<Message> {
        let page = |message| Some(Message::Page(message));
        match beat {
            // 先在日志页停留一拍（此时还没打开大 JSONL，页面渲染不会被 200k 行拖住）
            1 => page(pages::Message::Navigate(Route::Logs)),
            // **在别的页上**打开一场历史会话：日志行落进快照，而日志页不在屏上。
            // 这一拍之后每一次 `refresh_view` 都是「隐藏页模型」的代价（M580 的修复点）。
            2 => page(pages::Message::Navigate(Route::Instances)),
            3 => {
                let id = self
                    .state
                    .log_sessions
                    .first()
                    .map(|session| session.id.clone())?;
                page(pages::Message::LogsOpenSession(id))
            }
            // 用户流程：切三页 + 点两次按钮 + 进一次详情
            4 => page(pages::Message::Navigate(Route::Settings)),
            5 => page(pages::Message::Navigate(Route::Download)),
            6 => Some(Message::ToggleNav),
            7 => page(pages::Message::Navigate(Route::Instances)),
            8 => {
                let id = self.state.tiles().first()?.instance.id.clone();
                page(pages::Message::Navigate(Route::Detail(id)))
            }
            9 => Some(Message::ToggleNav),
            10 => page(pages::Message::Navigate(Route::Download)),
            _ => None,
        }
    }
}
