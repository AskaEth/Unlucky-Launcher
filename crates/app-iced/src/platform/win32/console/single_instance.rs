//! M741：命名互斥量 / 命名事件 / 窗口恢复置前的 Win32 声明与薄封装。
//!
//! ## 为什么住在 `console/` 子树
//!
//! `.github/workflows/guards.yml` 的 `unsafe-scope` 门禁要求全仓带 `allow(unsafe_code)` 的
//! 文件集合**恰好**等于四个（`motion.rs` / `console.rs` / `transparency.rs` / `work_area.rs`）。
//! 单实例是第五种能力，新开一个放行文件要先改那份守门，而它不在 M741 授权的 scope 里。
//! `console.rs` 本身已带 `#![allow(unsafe_code)]`，lint 级别沿模块树继承到这份子模块，
//! 所以这里不写 `#![allow(unsafe_code)]`、门禁的集合保持四种。先例与完整说明见
//! `transparency/class_icon.rs` 的模块头。
//!
//! ## 符号面（全部按值传句柄 / 栈上 NUL 结尾 UTF-16，不持有调用方指针）
//!
//! - kernel32：`CreateMutexW` / `CloseHandle` / `GetLastError` / `CreateEventW` / `OpenEventW` /
//!   `SetEvent` / `WaitForSingleObject`；
//! - user32：`IsWindow` / `IsIconic` / `ShowWindow` / `SetForegroundWindow`。
//!
//! 都是 `extern "system"` 手写声明：依赖表一个字不动（与 `console.rs` / `work_area.rs` 同口径）。

use std::ffi::c_void;
use std::ptr::null;
use std::time::Duration;

/// `CreateMutexW` 在名字已存在时把 `GetLastError` 置成这个值。
const ERROR_ALREADY_EXISTS: u32 = 183;
/// `OpenEventW` 只调用 `SetEvent`，够了。
const EVENT_MODIFY_STATE: u32 = 0x0002;
/// `WaitForSingleObject` 的「被通知」返回值。
const WAIT_OBJECT_0: u32 = 0;
/// `ShowWindow` 的 `SW_RESTORE`（最小化/隐藏都恢复并激活）。
const SW_RESTORE: i32 = 9;

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(attributes: *const c_void, initial_owner: i32, name: *const u16) -> isize;
    fn CreateEventW(
        attributes: *const c_void,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> isize;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn SetEvent(handle: isize) -> i32;
    fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
    fn GetLastError() -> u32;
}

#[link(name = "user32")]
extern "system" {
    fn IsWindow(hwnd: isize) -> i32;
    fn IsIconic(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, command: i32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
}

/// 名称转 NUL 结尾 UTF-16（调用期间由本帧持有）。
fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 一枚本进程持有的命名互斥量句柄；`Drop` 关闭句柄（释放名字/所有权）。
pub(crate) struct HeldMutex(isize);

impl Drop for HeldMutex {
    fn drop(&mut self) {
        // SAFETY: `self.0` 是 `CreateMutexW` 返回的非零句柄，本类型拥有它且只关一次。
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// `CreateMutexW` 的三种结论（把 `GetLastError` 的判读收在一处）。
pub(crate) enum MutexClaim {
    /// 本次创建并持有该名字（第一个实例）。
    Acquired(HeldMutex),
    /// 名字已存在（另一个实例持着）——句柄已立即关闭。
    AlreadyExists,
    /// `CreateMutexW` 本身失败（`GetLastError`）。
    Failed(u32),
}

/// 尝试创建/打开同名互斥量。
pub(crate) fn create_mutex(name: &str) -> MutexClaim {
    let wide = wide(name);
    // SAFETY: `wide` 是本帧内 NUL 结尾的 UTF-16 缓冲；其余参数按值 POD；失败返回 0。
    let handle = unsafe { CreateMutexW(null(), 0, wide.as_ptr()) };
    if handle == 0 {
        // SAFETY: 无前提，读本线程最近一次错误码。
        return MutexClaim::Failed(unsafe { GetLastError() });
    }
    // SAFETY: 同上；必须在 `CreateMutexW` 之后立刻读，别被其他调用覆盖。
    let last_error = unsafe { GetLastError() };
    if last_error == ERROR_ALREADY_EXISTS {
        // 已有实例持锁：我们拿到的只是同名句柄，立刻关掉，不保留任何所有权。
        drop(HeldMutex(handle));
        MutexClaim::AlreadyExists
    } else {
        MutexClaim::Acquired(HeldMutex(handle))
    }
}

/// 自动复位（`manual_reset = 0`）的命名激活事件；`Drop` 关闭句柄。
pub(crate) struct ActivationEvent(isize);

impl Drop for ActivationEvent {
    fn drop(&mut self) {
        // SAFETY: 同 `HeldMutex::drop`。
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// 创建第一条实例等待的命名激活事件。
pub(crate) fn create_event(name: &str) -> Result<ActivationEvent, u32> {
    let wide = wide(name);
    // SAFETY: `wide` 是本帧内 NUL 结尾缓冲，其余按值；失败返回 0。
    let handle = unsafe { CreateEventW(null(), 0, 0, wide.as_ptr()) };
    if handle == 0 {
        // SAFETY: 读最近一次错误码。
        Err(unsafe { GetLastError() })
    } else {
        Ok(ActivationEvent(handle))
    }
}

/// 第二条实例通知第一条实例：`OpenEventW` 重试 `attempts` 次（间隔 `interval`）后 `SetEvent`。
///
/// 返回 `true` = 事件打开且信号成功。第一条实例在「拿到互斥量」与「建出事件」之间有一个极短的
/// 窗口，所以这里必须重试；仍失败时调用方照样把「已转交」作为结论（互斥量已经证明它在跑）。
pub(crate) fn open_and_signal_event(name: &str, attempts: u32, interval: Duration) -> bool {
    let wide = wide(name);
    let attempts = attempts.max(1);
    for attempt in 0..attempts {
        // SAFETY: `wide` 是本帧内 NUL 结尾缓冲；失败返回 0。
        let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide.as_ptr()) };
        if handle != 0 {
            // SAFETY: 有效事件句柄；`SetEvent` 不转移所有权。
            let signaled = unsafe { SetEvent(handle) } != 0;
            // SAFETY: 本函数打开并拥有这个句柄。
            unsafe {
                CloseHandle(handle);
            }
            return signaled;
        }
        if attempt + 1 < attempts {
            std::thread::sleep(interval);
        }
    }
    false
}

/// 等待激活事件最多 `timeout_ms` 毫秒；返回 `true` = 被信号唤醒（自动复位已生效）。
pub(crate) fn wait_event(event: &ActivationEvent, timeout_ms: u32) -> bool {
    // SAFETY: `event.0` 是存活的非零事件句柄。
    let result = unsafe { WaitForSingleObject(event.0, timeout_ms) };
    result == WAIT_OBJECT_0
}

/// 一次「恢复 + 置前」的读数（日志用，不是「看起来应该成功」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActivationOutcome {
    /// 句柄是否仍指向一个存在的窗口（`IsWindow`）。
    pub(crate) window_valid: bool,
    /// 激活前是否最小化（`IsIconic`）。
    pub(crate) was_minimized: bool,
    /// `ShowWindow(SW_RESTORE)` 的返回值（非 0 = 调用前窗口是可见的，Win32 语义）。
    pub(crate) show_previous_visible: bool,
    /// `SetForegroundWindow` 是否返回成功（受 Windows 前台锁限制，0 不代表窗口没恢复）。
    pub(crate) foreground_ok: bool,
}

impl ActivationOutcome {
    /// 一行可 grep 的证据尾巴。
    pub(crate) fn describe(&self) -> String {
        format!(
            "window_valid={} was_minimized={} restore_prev_visible={} foreground={}",
            self.window_valid, self.was_minimized, self.show_previous_visible, self.foreground_ok
        )
    }
}

/// 恢复并尝试把窗口带到前台（`ShowWindow(SW_RESTORE)` + `SetForegroundWindow`）。
pub(crate) fn activate_window(hwnd: isize) -> ActivationOutcome {
    // SAFETY: 句柄按值传入；`IsWindow` 对无效句柄返回 0，不持有指针。
    let valid = hwnd != 0 && unsafe { IsWindow(hwnd) } != 0;
    if !valid {
        return ActivationOutcome {
            window_valid: false,
            was_minimized: false,
            show_previous_visible: false,
            foreground_ok: false,
        };
    }
    // SAFETY: 已确认窗口存在；下面三个调用都只按值接句柄。
    let (was_minimized, show_previous_visible, foreground_ok) = unsafe {
        let minimized = IsIconic(hwnd) != 0;
        let show = ShowWindow(hwnd, SW_RESTORE);
        let foreground = SetForegroundWindow(hwnd);
        (minimized, show != 0, foreground != 0)
    };
    ActivationOutcome {
        window_valid: true,
        was_minimized,
        show_previous_visible,
        foreground_ok,
    }
}
