//! M580（B）取证：**窗口事件时间线 + 样式位逐位采样**（只在 `ULL_PERF_LOG` 打开时生效）。
//!
//! ## 要回答的问题
//!
//! 用户报「卡顿期间 Windows 标题栏出现在自绘标题栏上面，然后被覆盖掉」。可测的一半是：
//!
//! 1. 卡顿那一刻 **iced 的窗口事件流长什么样**（`Resized` / `RedrawRequested` / `Focused` /
//!    `Unfocused` / `Rescaled` 各自的时间点）——UI 线程阻塞时 `RedrawRequested` 会出现空档，
//!    这个空档就是 DWM 有机会画系统框的窗口；
//! 2. 窗口**实际带的样式位**（`GWL_STYLE` / `GWL_EXSTYLE`）——若 `WS_CAPTION` / `WS_THICKFRAME`
//!    一直在，那「系统框被 DWM 画出来」就不需要「某条路径改了装饰」这个前提。
//!
//! 采样点是「启动拿到句柄之后」与「每次路由变化」（[`App::probe_route_frame`] 由
//! `state/refresh.rs` 调，那是全仓唯一的路由漏斗）。
//!
//! ## 默认零行为
//!
//! 每一行都在 [`perf::evidence_enabled`] 后面；关着时本文件只被调用一次函数调用 + 一次
//! `OnceLock` 读，不格式化、不碰 FFI。

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::window;
use unlucky_presenter::router::Route;

use crate::app::diag::diag;
use crate::platform::win32::transparency::style_bits;

use super::perf;
use super::state::App;

/// `RedrawRequested` **不走** `window::events()`（见 [`note_redraw`]），这条只记其余窗口事件。
///
/// `Message::Window` 的一条事件 → 一行带时间戳的取证。
///
/// M602：`id=` 是 iced 的窗口身份（`window::events()` 给的就是 `(Id, Event)`）。本 mission 只有
/// 一扇窗，这一栏仍照打——它的作用是让「两窗日志混成一条时间线」在真出现时**一眼可归因**，
/// 而不是等 M590 再补。
pub(super) fn log_event(id: window::Id, event: &window::Event) {
    if !perf::evidence_enabled() {
        return;
    }
    let Some(now) = perf::since_start_ms() else {
        return;
    };
    diag!("[win] event={event:?} id={id} t={now:.0}ms");
}

thread_local! {
    /// 上一次 `RedrawRequested`（= `Message::Frame`）的时刻；只在 `ULL_PERF_LOG` 打开时被写。
    static LAST_REDRAW: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// **重绘时间线**：两条 `Frame` 之间隔了多久（超过 50 ms 才落一行）。
///
/// ## 为什么 `RedrawRequested` 要单独记
///
/// iced 的 `window::events()` **故意过滤掉** `RedrawRequested`（`iced_futures-0.14.0/src/event.rs`
/// 的 `listen_with`：它把 `Event::Window(RedrawRequested(_))` 映射成 `None`，避免「重绘 → 消息 →
/// 再重绘」自持循环）。唯一能看到它的是 `window::frames()`（`listen_raw`）——本工程的落点是
/// `Message::Frame`。所以这里量的是**两次 `Frame` 之间的墙钟**：UI 线程被一段同步活挡住时这个
/// 间隔会突然变成几百毫秒到几秒，那正是 DWM 有机会画系统框的窗口。
///
/// 只在盯帧时（`needs_frames()` 为真）才会收到 `Frame` ⇒ 空闲态不会刷屏。
///
/// **读数的 caveat（M649）**：`Frame` 只在订阅 `window::frames()` 的区间里到达；「没有帧」的
/// 区间（空闲 / 退订 / 动画轨道到期）根本不会调用本函数，`LAST_REDRAW` 因此停在上一次退订前的
/// 旧时刻——**重新订阅的第一帧会把整段空档算进 `gap`**。所以 `gap` 大 ≠ 「UI 线程卡了这么久」：
/// 必须与同期 `[perf] msg` / `[perf] phase` 的 span 对照，那边没有对应的长区间，才是 DWM 有机会
/// 画系统框的那个窗口。`ULL_PERF_LOG_ALL=1` 下尤其要看这一条（它会连未超门槛的区间也记）。
pub(super) fn note_redraw() {
    if !perf::evidence_enabled() {
        return;
    }
    let now = Instant::now();
    let Some(stamp) = perf::since_start_ms() else {
        return;
    };
    LAST_REDRAW.with(|slot| {
        let previous = slot.replace(Some(now));
        if let Some(previous) = previous {
            let gap = now.saturating_duration_since(previous);
            if gap > Duration::from_millis(50) {
                diag!(
                    "[win] redraw gap={:.0}ms t={stamp:.0}ms",
                    gap.as_secs_f64() * 1000.0
                );
            }
        }
    });
}

impl App {
    /// 采一次样式位（`context` 是人读的采样点：`boot` / `route=…`）。
    ///
    /// M602 起 `id=` 是 iced 的窗口身份；M604 再加 `window=main|crash` 一栏，按窗各采一行。
    pub(super) fn probe_frame(&self, context: &str) {
        if !perf::evidence_enabled() {
            return;
        }
        let Some(now) = perf::since_start_ms() else {
            return;
        };
        // M604：按窗各采一行（主窗 / 崩溃窗的样式位互不覆盖）。
        for (kind, id) in self.windows.with_id() {
            match self.windows.hwnd(kind) {
                Some(hwnd) => diag!(
                    "[win] frame context={context} id={id} window={} t={now:.0}ms hwnd=0x{hwnd:X} {}",
                    kind.name(),
                    style_bits(hwnd)
                ),
                None => diag!(
                    "[win] frame context={context} id={id} window={} t={now:.0}ms hwnd=none style=?",
                    kind.name()
                ),
            }
        }
    }

    /// 路由变了才采一次（`refresh_view` 是全仓唯一的路由漏斗，见它的模块文档）。
    ///
    /// 为什么按「路由变了」而不是每次刷新都采：刷新在忙碌态是每 33 ms 一次，按帧采样会把
    /// `launcher.log` 刷满；导航是用户点出来的、有界的。
    pub(super) fn probe_route_frame(&mut self, route: &Route) {
        if !perf::evidence_enabled() {
            return;
        }
        if self.probed_route.as_ref() == Some(route) {
            return;
        }
        self.probed_route = Some(route.clone());
        self.probe_frame(&format!("route={route:?}"));
    }
}
