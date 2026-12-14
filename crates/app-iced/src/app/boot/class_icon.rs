//! 开窗之后的一步：把品牌图标挂到**窗口类**上（M600），另带一个取证专用的冻结钩子。
//!
//! ## 为什么在开窗之后
//!
//! 类图标要 `HWND`，而 iced 只给 `window::Id`；取句柄的唯一入口是 `window::run(id, …)`
//! （`app/window_alpha.rs` 的模块文档解释了为什么没有别的路，`window_fit` 也走这一条）。
//! 所以这一步与 [`super::window_fit::task`] 并列：同一条 iced 启动 `Task` 链，都在开窗之后。
//!
//! **形状**：只加**一条** `Task`（[`task_for`]），`launch()` 的函数签名、返回类型不变。
//! M600 落地时 `launch()` 还是 `iced::application`；M602 换成 `iced::daemon` 后，主窗由
//! boot 返回的 `Task` 里 `window::open` 开出，所以入口从「自己问 `window::latest()`」改成
//! **显式收主窗 `Id`**（`task_for(id)`），并由 `boot::launch` 把它排进 `open.then(..)` 的
//! 同一条链里 —— 「开窗之后才装」这条判据不变，只是 Id 的来源从猜变成参数。
//!
//! ## 为什么任务是「装类图标」而不是「再发一次 WM_SETICON」
//!
//! 窗口级那段（`window::Settings::icon` → winit 的 `WM_SETICON`）保持原样：它答的是「问窗口」。
//! 窗口卡住时 Explorer 问不到窗口，退到**窗口类**（那一格一直是空的，依据见
//! `platform/win32/transparency/class_icon.rs` 的模块头）—— 这里补的就是那一格。
//!
//! ## `ULL_FREEZE_MS`（取证专用，不是产品旋钮）
//!
//! 用户报的故障是「窗口**未响应**时任务栏掉图标」，而在没有交互桌面的会话里没法手动拖住窗口。
//! 所以给一个只在环境变量开着时生效的钩子：让**窗口线程**在开窗之后睡指定毫秒 ——
//! 线程不泵消息 ⇒ 窗口进入 not responding ⇒ 任务栏那一格就是「卡住时」的样子。
//!
//! 三条硬要求：
//!
//! 1. **默认零行为**：不设这个变量时只多一次 `std::env::var` 查询，没有睡眠、没有日志、**也不多排
//!    任何 `Task` 动作**（[`schedule_freeze`] 在 `None` 那条路上直接 `Task::none()`）；
//! 2. **不进常开的产品分支**：判据在 [`freeze_ms`] 的测试里（`None` / `空` / `0` / 非数字 一律不冻）；
//! 3. **睡在窗口线程上**，不是睡在 `Task` 里、更不是 `App::update` 里 —— iced 的 `Task` 跑在
//!    `thread-pool` 的工作线程上（实测 sleep 期间窗口照常响应），睡在那里等于什么都没冻。
//!    落点因此是 `window::run` 的回调（事件循环线程执行），理由写在 [`freeze_for`] 上。
//!
//! 冻结上限 60 s：这条钩子的用途只是「拍一张卡住的图」，手滑写个 `120000` 不该把窗口挂一整天。

use std::time::Duration;

use iced::{window, Task};

use crate::app::diag::diag;
use crate::platform::win32::transparency::{install, SMALL_ICON_SIZE};

use super::super::message::Message;
use super::super::window_alpha::probe_hwnd;
use super::diagnostics::{ICON_PIXELS, ICON_SIZE};

/// 冻结毫秒数的硬上限（见模块头第 3 段）。
const FREEZE_MAX_MS: u64 = 60_000;

/// 排进 iced 启动 `Task` 链的一步（与 [`super::window_fit::task`] 并列，都在 `window::open` 之后）。
///
/// M602（daemon）：主窗 Id 由 `boot::launch` 的 boot 闭包从 `window::open(settings)` 拿到，
/// **显式传进来**——不再用 `window::latest()` 猜「最新一窗」（PlanDoc/15 §2.2）。
/// 拿不到句柄时**如实打日志**；取证冻结另走一趟 `window::run`（见 [`freeze_for`]）。
pub(super) fn task_for(id: window::Id) -> Task<Message> {
    window::run(id, probe_hwnd).then(move |hwnd| {
        apply(hwnd);
        schedule_freeze(id)
    })
}

/// 装类图标 + 打一行判据（`before=` / `big=` / `small=` 都在那一行里）。
fn apply(hwnd: Option<isize>) {
    match hwnd {
        Some(hwnd) => {
            // M741：主窗句柄登记给单实例激活（第二个实例的激活请求在这里补做）。
            super::single_instance::note_window(hwnd);
            let outcome = install(hwnd, ICON_PIXELS, ICON_SIZE);
            // `big=` / `small=` 是判据 ① 的两格（读回来的 `HICON`，非 0 才算装上）
            diag!(
                "[icon] 窗口类图标 hwnd=0x{hwnd:x} src={ICON_SIZE}px small={SMALL_ICON_SIZE}px {}",
                outcome.describe()
            );
            if !outcome.installed() {
                diag!(
                    "[icon] 类图标没全部写进去（回读 0 的那格见上一行）：卡住时会掉回系统默认图标"
                );
            }
        }
        None => diag!("[icon] hwnd=none（拿不到窗口句柄：类图标无法安装）"),
    }
}

/// 取证专用：`ULL_FREEZE_MS` 开着才**多排一趟** `window::run`；关着时这条链一个动作都不多发。
fn schedule_freeze(id: window::Id) -> Task<Message> {
    let raw = std::env::var("ULL_FREEZE_MS").ok();
    match freeze_ms(raw.as_deref()) {
        Some(ms) => window::run(id, move |_| freeze_for(ms)).then(|()| Task::none()),
        None => Task::none(),
    }
}

/// 把窗口线程冻住 `ms` 毫秒（**只在 `ULL_FREEZE_MS` 开着时被调用**）。
///
/// ## 为什么必须睡在 `window::run` 的回调里
///
/// iced 的执行器在本 crate 里选的是 `thread-pool`（`crates/app-iced/Cargo.toml` 的 iced features），
/// 也就是说 `Task` 的 future **跑在工作线程上** —— 实测在任务里 `std::thread::sleep` 期间窗口照样
/// 响应：外部探针读到 `SendMessageTimeout(WM_NULL, 1500ms)` → `ok=1`、`IsHungAppWindow=false`，
/// 那一刻窗口根本没冻住（M600 的第一版就是这么翻车的）。
///
/// 而 `window::run(id, f)` 的 `f` 是**事件循环线程**执行（`iced_winit-0.14.1/src/lib.rs:1633-1637`
/// 的 `window::Action::Run` 就地调用），睡在这里才真正停住消息泵 —— 同一支探针在改完之后读到
/// `ok=0 / lastError=1460`（超时）与 `IsHungAppWindow=true`。**别把这段 sleep 挪回任务体里。**
fn freeze_for(ms: u64) {
    diag!("[icon] 取证冻结 {ms} ms（ULL_FREEZE_MS；睡在窗口线程上，产品路径不该看到这一行）");
    std::thread::sleep(Duration::from_millis(ms));
    diag!("[icon] 取证冻结结束");
}

/// 冻结毫秒数的判据（纯函数）：`None` = 不冻。
///
/// 只有「去空白后能解析成正整数」才算开了钩子：`""` / `"abc"` / `"0"` / `"-5"` 一律 `None`
/// （`-5` 走到 `u64` 解析就失败；`"0"` 显式排除，免得日志上出现一行「冻结 0 ms」的假证据）。
fn freeze_ms(raw: Option<&str>) -> Option<u64> {
    let value = raw?.trim().parse::<u64>().ok()?;
    (value > 0).then(|| value.min(FREEZE_MAX_MS))
}

#[cfg(test)]
mod tests {
    use super::{freeze_ms, FREEZE_MAX_MS};

    /// 默认零行为 + 边界：没设 / 空 / 非数字 / 0 / 负数 一律不冻；正整数照冻；超上限被夹。
    ///
    /// 抓得住：①把 `is_ok()` 当判据（`"0"` 会冻 0 ms，日志上多一行假证据）；
    /// ②不夹上限（手滑写 `120000` 把窗口挂两天）；③`trim` 掉了却漏了空格档。
    #[test]
    fn only_a_positive_integer_turns_the_freeze_on() {
        for none in [
            None,
            Some(""),
            Some("   "),
            Some("abc"),
            Some("0"),
            Some("-5"),
            Some("1.5"),
        ] {
            assert_eq!(freeze_ms(none), None, "{none:?} 不该冻结");
        }
        assert_eq!(freeze_ms(Some("12000")), Some(12_000));
        assert_eq!(freeze_ms(Some(" 3000 ")), Some(3_000));
        assert_eq!(
            freeze_ms(Some("999999999")),
            Some(FREEZE_MAX_MS),
            "超过上限要夹住，不是照睡"
        );
    }

    /// 真实资产走一遍 `install` 的「造图标」那段（无效句柄 ⇒ 写类失败，但**图标造得出来**）。
    ///
    /// 抓得住：①`ICON_PIXELS` 的长度与 `ICON_SIZE` 不自洽（那时 `create_icon` 直接 `failed(err=0)`）；
    /// ②`install` 没把资产交下去（换成一个长度不对的常量）—— 同上。
    /// 抓不住：真窗口上读回的 `HICON` 非 0（那要真窗口，见 M600 报告的取证）。
    #[test]
    fn the_brand_asset_gets_through_icon_creation() {
        let outcome =
            crate::platform::win32::transparency::install(0, super::ICON_PIXELS, super::ICON_SIZE);
        assert!(!outcome.installed(), "句柄 0 上不可能读回类图标");
        #[cfg(target_os = "windows")]
        assert!(
            outcome.describe().contains("status=not-applied"),
            "真实资产要能造出 HICON，只是写不进句柄 0：{}",
            outcome.describe()
        );
        #[cfg(not(target_os = "windows"))]
        assert!(
            outcome.describe().contains("status=unsupported"),
            "{}",
            outcome.describe()
        );
    }
}
