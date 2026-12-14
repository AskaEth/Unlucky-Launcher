//! Win32 专属的窗口能力。
//!
//! | 子模块 | 是什么 | 有没有 `unsafe` |
//! |---|---|---|
//! | [`transparency`] | D36 定案的整窗 α 唯一实现落点（也是 M116 的 DWM 圆角落点） | **有**（落点之一） |
//! | [`corner`] | M116 的圆角**判据**：策略 × 系统版本 × 渲染档 → 来源与原因码 | 没有（纯函数） |
//! | [`console`] | M196：GUI 子系统进程的输出接回父进程控制台（`AttachConsole`） | **有**（落点之二） |
//! | [`work_area`] | M371：窗口所在显示器的**工作区**（`GetMonitorInfoW` 的 `rcWork`） | **有**（落点之四；第三处是 `platform::motion`，不在本目录。**序数按入仓先后**，`unsafe-scope::EXPECTED` 的行序是字母序，见 `motion` 模块头） |
//! | `single_instance` | M741：GUI 单实例（命名互斥量 + 激活事件；键 = 规范化数据根） | 没有（FFI 寄居 `console/single_instance.rs`，沿用第二个允放落点） |
//!
//! 目录形态（而非 `win32.rs` 单文件）是为了让「每个平台一份实现」在路径上一眼可见：
//! 将来 macOS / Wayland 的对应能力各自成目录，互不干扰。
//!
//! **非 Windows 平台也在编译**：`transparency` 里的公开函数有同签名的空实现，
//! `corner` 的判据在探测不到系统版本时给出「直角 + `unknown-os`」，`console` 返回
//! [`console::ConsoleOutcome::NotWindows`]，`work_area` 的 [`work_area::probe`] 恒 `None`
//! （M371 只在 Windows 实现了工作区，其它平台回退到显示器尺寸），所以调用点不需要 `#[cfg]`，
//! 行为（返回「本平台不支持」）可被测试断言。

pub mod console;
pub mod corner;
pub(crate) mod single_instance;
pub mod transparency;
pub mod work_area;
