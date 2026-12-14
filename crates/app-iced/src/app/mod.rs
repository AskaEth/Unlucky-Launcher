//! Elm 三件套：`State` / `Message` / `update` + `view` 接线，以及启动序列。
//!
//! 启动序列：①探测渲染后端并写 `ICED_BACKEND`（必须在 `run()` 之前，M60 Q1）→ ②求值字体栈
//! （D28 前半）→ ③`iced::daemon(..).run()`（M602/M604；boot 里 `window::open` 开主窗，1180×760、
//! 无边框自绘标题栏；崩溃类结局时另开一扇崩溃报告窗）→ ④首个 `view()` 打耗时；截图模式第 3 帧
//! 落盘后退出（无边框窗首帧可能是旧尺寸，M60 坑 #5）。
//!
//! ## 为什么拆成目录（M90）
//!
//! 本文件原来是**单个 400 行的 `app.rs`**：正好卡在「单文件 ≤400 行、动它前必须先拆」的硬门槛上
//! （AGENTS 的文件上限 + 本 mission 的第一条任务）。拆法与职责：
//!
//! | 文件 | 职责（**只做这一件事**） |
//! |---|---|
//! | [`state`] | [`state::App`] 字段 + 构造（presenter 三件在此持有）+ 主题切换 |
//! | [`message`] | [`Message`] 枚举与「导航项 → 路由」的翻译 |
//! | [`update`] | 全部 `Message` 分支 + 「用户动作 → `AppCommand`」的派发与事件回流 |
//! | [`subscription`] | 帧事件（截图）与 presenter 的 TICK 节拍 |
//! | [`view`] | `view` / `theme` / `title` |
//! | [`boot`] | [`run`]：后端探测 → 字体 → `iced::daemon(..)`（boot 闭包里 `window::open`） |
//!
//! 拆分的每一步都保持**可观察行为不变**（截图四件套 `--screenshot` / `--screenshot-theme` /
//! `--screen=gallery` / `--diff` 出图逐字节相同），presenter 接线是在拆分**之后**另一步做的。
//!
//! ## 组件库为什么还在本模块下声明
//!
//! `src/lib.rs` 是五条组件线共用的文件，改它必然冲突；`#[path]` 保证物理路径仍是
//! `src/components/`（组件目录自己的归属规则不变），逻辑路径仍是 `crate::app::components`
//! （组件源码里的文档与测试都按这个路径写）。

mod adopt;
mod appearance;
mod backend;
mod boot;
// M605：崩溃页的 AI 分析（六条门槛 / 提示词 / 按钮两态 / 失败提示）
mod crash_analysis;
// M604：崩溃报告窗的开/关/去重与内容（第二扇窗的唯一状态机）
mod crash_window;
pub(crate) mod diag;
mod dialog;
pub(crate) mod logs_folder;
mod message;
// M580：`ULL_PERF_LOG` 计时层（默认关 ⇒ 零开销、零日志）
mod perf;
mod state;
mod subscription;
mod update;
// M679：页面层（`crate::pages::instances`）要调 `view::toast::render_reason`（Toast 与页内红字
// 共用同一个渲染入口）；只放宽这一层可见性，不改行为。
pub(crate) mod view;
mod window_alpha;
// M580（B）：窗口事件时间线 + `GWL_STYLE` / `GWL_EXSTYLE` 取证（同一开关，默认关）
mod window_probe;
// M604：两扇窗的身份 / 句柄 / 圆角指纹（PlanDoc/15 §2.2 的 `Windows { main, crash }`）
mod windows;

#[cfg(test)]
mod tests;

pub(crate) use boot::run;
pub(crate) use message::{CrashChrome, Message};

// 组件库（D39）在本文件声明：`src/lib.rs` 是五条组件线共用的文件，改它必然冲突；
// `#[path]` 保证物理路径仍是 `src/components/`（组件目录自己的归属规则不变）。
//
// M90：可见性从 `mod` 放到 `pub(crate) mod` —— 页面层（`src/pages/**`）要**用**真组件
// （`components::buttons` / `navigation` / `divider`），而 `app` 不是它的父模块。
// 只放开 crate 内可见，组件目录的归属规则一字不改。
#[path = "../components/mod.rs"]
pub(crate) mod components;

/// 验收窗口尺寸（1180×760 @100% DPI —— D30 的硬要求）。
pub const WINDOW_SIZE: iced::Size = iced::Size {
    width: 1180.0,
    height: 760.0,
};

/// 产品名（自绘标题栏的标题；`'static` 好让 view 借用）。
pub const APP_TITLE: &str = "Unlucky Launcher";

/// 窗口最小尺寸（再小骨架会挤坏：88 导航 + 页面留白 + 卡片）。
const MIN_SIZE: iced::Size = iced::Size {
    width: 880.0,
    height: 560.0,
};

/// 崩溃报告窗的默认尺寸（M604）。
///
/// 比主窗窄一档（900 宽足够放下诊断卡 4:2 的两块 + 日志行），高 700 让「一条完整结论」可见
/// （M95 r2 的量：1180×760 下诊断滚动视口 ~184px 才放得下一条）。窗口可缩放，`min_size` 见
/// [`CRASH_MIN_SIZE`]。
pub const CRASH_WINDOW_SIZE: iced::Size = iced::Size {
    width: 900.0,
    height: 700.0,
};

/// 崩溃报告窗的最小尺寸（M604）：再窄就没有可读的诊断结论了。
///
/// 720 也是 `WidthClass` 的 medium 下界之上的值：崩溃窗没有左导航轨，布局换算要把「轨宽」
/// 补回窗口宽（见 `app/view/daemon.rs`），720 + 88 仍在同一档（medium / expanded 的页边距同值）。
const CRASH_MIN_SIZE: iced::Size = iced::Size {
    width: 720.0,
    height: 520.0,
};

/// 崩溃窗相对主窗的错位（逻辑 px）：开在主窗右下方一点，不正好盖住它。
const CRASH_OFFSET: f32 = 48.0;

/// 截图落盘的帧号（见模块文档）。
const CAPTURE_AT_FRAME: u32 = 3;
