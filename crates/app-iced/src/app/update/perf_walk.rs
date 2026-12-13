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
        walk_beat(beat, message, |message| {
            // 与控件回调同一条路：进 `App::update`（⇒ 消息级计时 + `sync_motion` + 订阅表）。
            let _ = self.update(message);
        });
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

/// 发一拍并落 `[perf] walk` 行；`[perf]` 行只在 `ULL_PERF_LOG` 打开时落（M649 §21.3）。
///
/// `dispatch` 是「与控件回调同一条路」的那一步（生产 = `App::update`；用例 = 空闭包）。
/// 单独拎出来是为了让闸门能被一条**不构造 App**的用例量到：walk 本身仍会发消息
/// （它的产品语义是「走一遍真实通路」），但没开 perf 时不许留下 `[perf]` 行。
fn walk_beat(beat: u32, message: Message, dispatch: impl FnOnce(Message)) {
    if crate::app::perf::evidence_enabled() {
        diag!("[perf] walk beat={beat} → {message:?}");
    }
    dispatch(message);
}

#[cfg(test)]
mod tests {
    use super::{walk_beat, Message};

    /// 子进程标记（防递归：父进程起子进程，子进程直接走判据）。
    const CHILD_ENV: &str = "ULL_PERF_WALK_GATE_CHILD";

    /// `[perf] walk` 只在 `ULL_PERF_LOG` 打开时落行（M649 §21.3）。
    ///
    /// 为什么要换进程：`perf::enabled()` 是进程级 `OnceLock`，同一 test binary 里一旦被谁读过就
    /// 定死了；只有新进程才能让「开关关着」这件事对尺子生效。
    ///
    /// 抓得住：删掉 `walk_beat` 里那道 `evidence_enabled()` 闸门（子进程 1 的 stderr 出现
    /// `[perf] walk`）。
    /// 抓不住：`ULL_PERF_WALK` 本身的解析（`boot_env` 的用例）与真实 UI 上的转发效果。
    #[test]
    fn the_walk_line_obeys_the_perf_switch() {
        if std::env::var_os(CHILD_ENV).is_some() {
            walk_once();
            return;
        }
        let without = run_child(false);
        let stderr = String::from_utf8_lossy(&without.stderr);
        assert!(
            !stderr.contains("[perf] walk"),
            "没开 ULL_PERF_LOG 却落了 `[perf] walk`（闸门没了）：\n{stderr}"
        );
        // 正对照：开着 ULL_PERF_LOG 的子进程必须落行——否则上面那条可能只是「根本没走到」。
        let with = run_child(true);
        let stderr = String::from_utf8_lossy(&with.stderr);
        assert!(
            stderr.contains("[perf] walk"),
            "开着 ULL_PERF_LOG 也没落 `[perf] walk`（正对照失效，前一条断言证明不了闸门）：\n{stderr}"
        );
    }

    /// 子进程里真的走一拍：不构造 App（只量 `walk_beat` 的闸门与落行）。
    fn walk_once() {
        walk_beat(1, Message::ToggleNav, |_| {});
    }

    fn run_child(perf_log: bool) -> std::process::Output {
        let exe = std::env::current_exe().expect("取本 test binary 的路径");
        let name = "app::update::perf_walk::tests::the_walk_line_obeys_the_perf_switch";
        let mut command = unlucky_core::platform::child::quiet(&exe);
        command
            .args(["--exact", "--nocapture", "--test-threads=1", name])
            .env(CHILD_ENV, "1")
            .env("ULL_PERF_WALK", "1")
            .env_remove("ULL_PERF_LOG")
            .env_remove("ULL_PERF_LOG_ALL");
        if perf_log {
            command.env("ULL_PERF_LOG", "1");
        }
        let output = command
            .output()
            .unwrap_or_else(|error| panic!("起不了隔离子进程 {}：{error}", exe.display()));
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success(),
            "隔离子进程里的判据红了（退出码 {:?}）\n--- stdout ---\n{stdout}\n--- stderr ---\n{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            stdout.contains("1 passed"),
            "子进程里必须**真**跑了一条用例（`--exact` 名字对不上会 0 passed 退出 0，那是假绿）：\n{stdout}"
        );
        output
    }
}
