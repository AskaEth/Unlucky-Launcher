//! M580 性能取证层：**只在 `ULL_PERF_LOG` 打开时**计时，默认零开销、不刷日志。
//!
//! ## 为什么需要它（用户的报障）
//!
//! 用户报「点按钮 / 换页会卡半秒，卡顿期间系统标题栏盖到自绘标题栏上」。这两件事必须分开量：
//! 一个百分点都靠猜的话，改完没人知道是「真修好了」还是「这次没赶上」。本层只做一件事——
//! 把 **UI 线程上每条消息 / 每个阶段** 的墙钟耗时打出来，超过 [`SLOW`] 的单独一行：
//!
//! ```text
//! [perf] msg Page(Navigate(Settings)) 523.4ms
//! [perf] phase refresh_view route=Settings 480.1ms
//! [perf] cmd RefreshAll 461.2ms  ← 只在确实派发时（含关键参数）
//! ```
//!
//! 缩进式（`msg` / `phase` / `cmd`）是刻意的：读者一眼看出「哪条消息里的哪一段慢」。
//!
//! ## 零开销的判据（生产默认）
//!
//! 每一处调用点都是 `perf::span(..)` —— *先*读 [`enabled`]（`OnceLock<bool>`，一次环境读取），
//! 关着就直接返回 `None`，**不格式化标签、不取 `Instant`、不分配**。消息标签只在开着时才
//! `format!("{message:?}")`，所以生产路径的成本是「一次 `OnceLock` 读」。
//!
//! ## 边界（抓得住什么 / 抓不住什么）
//!
//! - 抓得住：UI 线程上**同步**的耗时（`update` / `view` / `refresh_view` / `dispatch` / `pump`）；
//! - 抓不住：后台线程里的活（那是 presenter 的线程池），以及「DWM 在 UI 阻塞期间画了什么」——
//!   后者要靠 `app/window_probe.rs` 的窗口事件 + 样式位取证。

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::app::diag::diag;
use crate::app::message::Message;

/// 开关变量：存在且不为空 / 不为 `0` 即打开。
pub(super) const ENV: &str = "ULL_PERF_LOG";

/// 「慢」的门槛：严格大于它才落一行（任务书：`> 50ms`）。
pub(super) const SLOW: Duration = Duration::from_millis(50);

/// 标签上限：`Debug` 出来的消息 / 命令可能很长（版本 JSON、路径），日志行只留关键参数。
const LABEL_MAX: usize = 120;

/// 进程内只读一次的环境判定（`ULL_PERF_LOG` 不会在运行中变）。
fn enabled() -> bool {
    *ENABLED.get_or_init(|| {
        std::env::var(ENV)
            .ok()
            .is_some_and(|raw| !raw.trim().is_empty() && raw.trim() != "0")
    })
}

static ENABLED: OnceLock<bool> = OnceLock::new();

/// `ULL_PERF_LOG_ALL=1`：**连没超门槛的区间也落一行**（取证对比用；默认关，只记 > [`SLOW`] 的）。
///
/// 为什么需要它：修前 / 修后的差值可能落在 50 ms 以下（例如 96 ms → 40 ms），默认门槛会把
/// 「修后」全部吞掉，只剩一句「没进日志」。这一档只在显式打开时生效，口径与 `ULL_PERF_LOG`
/// 同一条（关掉后一行都不落）。
fn log_all() -> bool {
    *LOG_ALL.get_or_init(|| {
        std::env::var("ULL_PERF_LOG_ALL")
            .ok()
            .is_some_and(|raw| !raw.trim().is_empty() && raw.trim() != "0")
    })
}

static LOG_ALL: OnceLock<bool> = OnceLock::new();

/// 把一条 `Debug` 文本压到一行、压到 [`LABEL_MAX`] 个字符（按字符边界截，不切坏 UTF-8）。
fn short(text: String) -> String {
    let mut out = String::with_capacity(text.len().min(LABEL_MAX + 3));
    for (index, ch) in text.chars().enumerate() {
        if index == LABEL_MAX {
            out.push('…');
            break;
        }
        // 换行会把一行日志拆成两行，读者的 grep 就失配了。
        out.push(if ch.is_control() { ' ' } else { ch });
    }
    out
}

/// 一个计时区间：`Drop` 时若超过 [`SLOW`] 就落一行。**关着时它是 `None`**（不取时间、不分配）。
pub(super) struct Span {
    label: String,
    started: Instant,
}

impl Span {
    fn start(label: String) -> Self {
        Self {
            label,
            started: Instant::now(),
        }
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        let elapsed = self.started.elapsed();
        if elapsed > SLOW || log_all() {
            diag!(
                "[perf] {} {:.1}ms",
                self.label,
                elapsed.as_secs_f64() * 1000.0
            );
        }
    }
}

/// 开一个命名区间（关着时返回 `None`，调用点零分支）。
pub(super) fn span(label: impl Into<String>) -> Option<Span> {
    enabled().then(|| Span::start(label.into()))
}

/// 同 [`span`]，但标签**延迟到开关打开才构造**（`format!` 的调用点用这个：关着时连一次分配都没有）。
pub(super) fn span_lazy(label: impl FnOnce() -> String) -> Option<Span> {
    enabled().then(|| Span::start(label()))
}

/// 消息级区间：标签是消息名 + 关键参数（`Debug`，压缩到一行）。
pub(super) fn message_span(message: &Message) -> Option<Span> {
    enabled().then(|| {
        // `Message::Frame` 是 `window::frames()` 的落点（`RedrawRequested` 被 `window::events()`
        // 过滤掉了，见 `window_probe::note_redraw`）——这里顺带记重绘间隔。
        if matches!(message, Message::Frame) {
            super::window_probe::note_redraw();
        }
        Span::start(format!("msg {}", short(format!("{message:?}"))))
    })
}

/// 命令级区间（`App::dispatch` 的 `backend.dispatch` 那一段）。
pub(super) fn command_span(command: &unlucky_presenter::dto::AppCommand) -> Option<Span> {
    enabled().then(|| Span::start(format!("cmd {}", short(format!("{command:?}")))))
}

/// 距 `run()` 开始多少毫秒（窗口事件 / 样式采样行的时间戳；口径与 `[boot] first frame` 一致）。
pub(super) fn since_start_ms() -> Option<f64> {
    super::state::STARTED
        .get()
        .map(|started| started.elapsed().as_secs_f64() * 1000.0)
}

/// 启动时一行（只在开关打开时打）：让日志自己说明「这次的数字是什么口径」。
pub(super) fn announce() {
    if enabled() {
        diag!(
            "[perf] ULL_PERF_LOG=on（只记 UI 线程上 > {}ms 的消息 / 阶段；关掉后零日志）",
            SLOW.as_millis()
        );
    }
}

/// 窗口事件 / 样式采样这类**一次性取证行**是否该打（与慢行同一条开关）。
pub(super) fn evidence_enabled() -> bool {
    enabled()
}

impl super::state::App {
    /// `view()` 的计时包装（iced 的**按窗** `view` 回调换成它，M602：daemon 的签名带 `Id`）。
    ///
    /// 为什么连树一起量：`refresh_view` 建的是**数据**，真正把 200 行实例 / 设置页几十个控件
    /// 变成控件树的活在这里；只量 update 会把「卡在布局前的那一段」漏掉。关着开关时它只是
    /// 一次 `Option::None` 转发。窗口身份校验在 `app/view/daemon.rs` 的 `view_for` 里。
    pub(super) fn view_timed_for(&self, window: iced::window::Id) -> iced::Element<'_, Message> {
        let _span = span_lazy(|| {
            format!(
                "view route={:?} w={:.0} h={:.0}",
                self.state.route(),
                self.width,
                self.height
            )
        });
        self.view_for(window)
    }
}

#[cfg(test)]
mod tests {
    use super::{short, LABEL_MAX};

    /// 抓得住：长标签把日志行撑爆（版本 JSON / 长路径），以及换行把一行拆成两行。
    /// 抓不住：开关打开时的真实耗时（那是运行期读数，见报告里的实测日志）。
    #[test]
    fn a_label_never_spans_lines_or_exceeds_the_budget() {
        let long = "x".repeat(LABEL_MAX * 2);
        let cut = short(long);
        assert!(cut.chars().count() <= LABEL_MAX + 1, "{}", cut.len());
        assert!(cut.ends_with('…'), "截断必须留下省略号：{cut}");

        let multiline = short("a\nb\r\nc".to_owned());
        assert!(!multiline.contains('\n') && !multiline.contains('\r'));
        assert_eq!(multiline, "a b  c");

        // 短标签原样保留（不白加省略号）
        assert_eq!(short("Boot".to_owned()), "Boot");
    }
}
