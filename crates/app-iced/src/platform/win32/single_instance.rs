//! GUI 单实例激活（M741）：键派生 + 命名互斥量 + 命名激活事件（Windows 先行）。
//!
//! ## 解决什么
//!
//! 同一个数据根双击两次：第二个 GUI 会撞数据根的 `.lock`（`core::platform::data_lock`）
//! 报「数据根已被另一个启动器实例占用」退出（退出码 75），用户看起来像「程序坏了」。
//! 现在的行为：第二个实例在**取数据根锁之前**先做单实例判定；判定命中就通知第一个实例把
//! 窗口恢复/置前，然后自己以退出码 0 立刻退出，不弹数据根锁错误。
//!
//! ## 键 = 数据根的规范化路径
//!
//! 判定键不是「程序名」而是**数据根**：不同数据根的两个 GUI 允许并存（判据 B），同数据根才拦截。
//! 派生（[`normalized_root`] / [`key_for`]）：
//!
//! 1. 相对路径先补当前目录；词法消掉 `.` / `..`；
//! 2. 对**已存在的最深前缀**调 `fs::canonicalize`（解析符号链接 / 8.3 短名 / 盘符大小写），
//!    不存在的尾部逐段拼回；去掉 Windows `\\?\` 逐字前缀；
//! 3. 分隔符统一成 `/`，Windows 上大小写折叠（路径大小写不敏感），去尾部 `/`；
//! 4. 规范化串做 128 位 FNV-1a（两个偏移）→ 32 位小写十六进制。
//!
//! 互斥量名 = `Local\ULL-SingleInstance-<key>`；激活事件名 = `Local\ULL-Activate-<key>`。
//! 用 `Local\`（会话级）而不是 `Global\`：桌面双击的两个实例在同一登录会话，也避免跨用户
//! 会话撞名字/需要额外权限。名字只含十六进制，不含路径里的反斜杠/冒号，长度固定。
//!
//! ## 通知机制（命名事件 + 首实例监听线程）
//!
//! 第二个实例拿到 `ERROR_ALREADY_EXISTS` 后 `OpenEventW` + `SetEvent`（重试最多 2 s：首实例
//! 在拿到互斥量与建出事件之间有一个极短窗口），然后自己退出。首实例在拿互斥量后起一条
//! `ull-single-instance` 线程等这个自动复位事件；被唤醒时取已登记的 `HWND` 调
//! `ShowWindow(SW_RESTORE)` + `SetForegroundWindow`。窗口还没开出来时先记 `PENDING`，等
//! `note_window`（开窗后 `class_icon` 那一步）拿到 `HWND` 后立刻补做激活。
//!
//! 为什么不用 `FindWindow` + 自定义消息：窗口标题/类名不携带数据根，不同数据根的 GUI 并存时
//! 会激活错窗口；命名事件的名字由键派生，天然一对一。为什么不用 named pipe / 新依赖：
//! 事件只需一次 `SetEvent`，FFI 面最小。
//!
//! 句柄生命周期与数据根锁对齐（`app::boot::data_lock`）：GPU 降级重开与
//! 自更新「立即重启」都要先放掉互斥量与监听线程（事件句柄随之关闭），否则子进程会看到
//! 「已有实例」而立刻以 0 退出、窗口根本起不来。
//!
//! ## 非 Windows
//!
//! [`try_claim`] 恒返回 `Claim::Unsupported`，[`release_owned`] / [`note_window`] 空实现：
//! 行为与 M741 之前完全一致（数据根锁是唯一互斥），Unix 单实例未做。
//!
//! 守门：Win32 FFI 住在 `console/single_instance.rs`（`console.rs` 已有 `#![allow(unsafe_code)]`，
//! 继承到子模块；`unsafe-scope` 门禁的允许文件集合保持四个）。本文件零 `unsafe`，纯逻辑可断言。

// 非 Windows：键派生等纯函数只被测试用到（生产 `try_claim` 直接 `Unsupported`）。与
// `transparency/class_icon.rs` 同款：别让 Linux CI 的 `-D warnings` 把判据判成 dead_code。
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use std::path::{Component, Path, PathBuf};

#[cfg(target_os = "windows")]
use crate::app::diag::diag;
#[cfg(target_os = "windows")]
use crate::platform::win32::console::single_instance as ffi;

#[cfg(target_os = "windows")]
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
#[cfg(target_os = "windows")]
use std::sync::{Arc, Mutex, PoisonError};

/// 一次单实例判定的结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Claim {
    /// 本进程是第一个实例：互斥量已持有；`activation_ready` = 监听线程与事件是否就绪。
    Primary {
        /// 键（32 位十六进制）。
        key: String,
        /// 激活事件与监听线程是否成功建立（失败只影响「第二个实例能否置前本窗口」）。
        activation_ready: bool,
    },
    /// 已有实例持着该键：已尝试通知它恢复/置前窗口，调用方应以退出码 0 结束。
    Secondary {
        /// 键。
        key: String,
        /// 激活事件是否打开并成功 `SetEvent`。
        activated: bool,
    },
    /// 互斥量创建本身失败（`GetLastError`）：退回数据根锁语义继续启动，不误拦截。
    Unavailable {
        /// 键。
        key: String,
        /// `CreateMutexW` 的 `GetLastError`。
        error: u32,
    },
    /// 非 Windows：未实现单实例，行为与今天一致。
    #[cfg(not(target_os = "windows"))]
    Unsupported,
}

/// 数据根规范化串（[`key_for`] 的输入；日志里可读，不含哈希）。
pub(crate) fn normalized_root(root: &Path) -> String {
    let absolute = absolute_lexical(root);
    let resolved = canonicalize_existing_prefix(&absolute);
    let text = resolved.to_string_lossy().replace('\\', "/");
    #[cfg(target_os = "windows")]
    let text = text.to_lowercase();
    let mut collapsed = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '/' && collapsed.ends_with('/') {
            continue;
        }
        collapsed.push(ch);
    }
    while collapsed.len() > 1 && collapsed.ends_with('/') && !is_drive_root(&collapsed) {
        collapsed.pop();
    }
    collapsed
}

/// 数据根的判定键（32 位小写十六进制）。
pub(crate) fn key_for(root: &Path) -> String {
    let text = normalized_root(root);
    let first = fnv1a64(text.as_bytes(), 0xcbf2_9ce4_8422_2325);
    let second = fnv1a64(text.as_bytes(), 0x6a09_e667_f3bc_c908);
    format!("{first:016x}{second:016x}")
}

/// 命名互斥量的完整名字。
pub(crate) fn mutex_name(key: &str) -> String {
    format!("Local\\ULL-SingleInstance-{key}")
}

/// 命名激活事件的完整名字。
pub(crate) fn event_name(key: &str) -> String {
    format!("Local\\ULL-Activate-{key}")
}

fn absolute_lexical(root: &Path) -> PathBuf {
    let joined = if root.is_absolute() {
        root.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(root),
            Err(_) => root.to_path_buf(),
        }
    };
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn canonicalize_existing_prefix(path: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(path) {
        return strip_verbatim(real);
    }
    let mut suffix = Vec::new();
    let mut current = path.to_path_buf();
    while let Some(name) = current.file_name().map(|name| name.to_os_string()) {
        let Some(parent) = current.parent().map(Path::to_path_buf) else {
            break;
        };
        suffix.push(name);
        current = parent;
        if let Ok(real) = std::fs::canonicalize(&current) {
            let mut merged = strip_verbatim(real);
            for part in suffix.iter().rev() {
                merged.push(part);
            }
            return merged;
        }
        if current.parent().is_none() {
            break;
        }
    }
    path.to_path_buf()
}

fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(text) = path.to_str() {
            if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
                return PathBuf::from(format!(r"\\{rest}"));
            }
            if let Some(rest) = text.strip_prefix(r"\\?\") {
                return PathBuf::from(rest);
            }
        }
    }
    path
}

fn is_drive_root(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/'
}

fn fnv1a64(bytes: &[u8], offset: u64) -> u64 {
    let mut hash = offset;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(target_os = "windows")]
struct OwnedInstance {
    mutex: ffi::HeldMutex,
    stop: Arc<AtomicBool>,
    waiter: Option<std::thread::JoinHandle<()>>,
}

#[cfg(target_os = "windows")]
static OWNED: Mutex<Option<OwnedInstance>> = Mutex::new(None);
#[cfg(target_os = "windows")]
static WINDOW_HWND: AtomicIsize = AtomicIsize::new(0);
#[cfg(target_os = "windows")]
static PENDING_ACTIVATE: AtomicBool = AtomicBool::new(false);

/// 尝试成为该数据根的第一个 GUI 实例；命中已有实例时通知它激活窗口。
#[cfg(target_os = "windows")]
pub(crate) fn try_claim(root: &Path) -> Claim {
    let key = key_for(root);
    let mutex = match ffi::create_mutex(&mutex_name(&key)) {
        ffi::MutexClaim::Acquired(mutex) => mutex,
        ffi::MutexClaim::AlreadyExists => {
            let activated = ffi::open_and_signal_event(
                &event_name(&key),
                40,
                std::time::Duration::from_millis(50),
            );
            return Claim::Secondary { key, activated };
        }
        ffi::MutexClaim::Failed(error) => return Claim::Unavailable { key, error },
    };
    let stop = Arc::new(AtomicBool::new(false));
    let waiter = match ffi::create_event(&event_name(&key)) {
        Ok(event) => {
            let stop_for_thread = Arc::clone(&stop);
            let key_for_thread = key.clone();
            std::thread::Builder::new()
                .name("ull-single-instance".to_owned())
                .spawn(move || waiter_loop(key_for_thread, event, stop_for_thread))
                .ok()
        }
        Err(_) => None,
    };
    let activation_ready = waiter.is_some();
    WINDOW_HWND.store(0, Ordering::SeqCst);
    PENDING_ACTIVATE.store(false, Ordering::SeqCst);
    {
        let mut slot = OWNED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(previous) = slot.take() {
            stop_and_join(previous);
        }
        *slot = Some(OwnedInstance {
            mutex,
            stop,
            waiter,
        });
    }
    Claim::Primary {
        key,
        activation_ready,
    }
}

#[cfg(target_os = "windows")]
fn waiter_loop(key: String, event: ffi::ActivationEvent, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        if ffi::wait_event(&event, 100) && !stop.load(Ordering::SeqCst) {
            activate_pending(Some(&key));
        }
    }
    drop(event);
}

#[cfg(target_os = "windows")]
fn activate_pending(key: Option<&str>) {
    let hwnd = WINDOW_HWND.load(Ordering::SeqCst);
    if hwnd != 0 {
        do_activate(hwnd, key);
        return;
    }
    PENDING_ACTIVATE.store(true, Ordering::SeqCst);
    let hwnd = WINDOW_HWND.load(Ordering::SeqCst);
    if hwnd != 0 && PENDING_ACTIVATE.swap(false, Ordering::SeqCst) {
        do_activate(hwnd, key);
    }
}

#[cfg(target_os = "windows")]
fn do_activate(hwnd: isize, key: Option<&str>) {
    let outcome = ffi::activate_window(hwnd);
    match key {
        Some(key) => diag!(
            "[instance] 收到激活请求 key={key} hwnd=0x{hwnd:x} {}",
            outcome.describe()
        ),
        None => diag!(
            "[instance] 激活请求在窗口就绪后补做 hwnd=0x{hwnd:x} {}",
            outcome.describe()
        ),
    }
}

#[cfg(target_os = "windows")]
fn stop_and_join(owned: OwnedInstance) {
    owned.stop.store(true, Ordering::SeqCst);
    if let Some(waiter) = owned.waiter {
        let _ = waiter.join();
    }
    drop(owned.mutex);
}

/// 放掉本进程持有的单实例互斥量与监听线程（换进程重启前调用）。
#[cfg(target_os = "windows")]
pub(crate) fn release_owned() {
    let taken = {
        let mut slot = OWNED.lock().unwrap_or_else(PoisonError::into_inner);
        slot.take()
    };
    WINDOW_HWND.store(0, Ordering::SeqCst);
    PENDING_ACTIVATE.store(false, Ordering::SeqCst);
    if let Some(owned) = taken {
        stop_and_join(owned);
    }
}

/// 登记主窗句柄（开窗之后调用；等待中的激活请求在这里补做）。
#[cfg(target_os = "windows")]
pub(crate) fn note_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    WINDOW_HWND.store(hwnd, Ordering::SeqCst);
    if PENDING_ACTIVATE.swap(false, Ordering::SeqCst) {
        do_activate(hwnd, None);
    }
}

/// 非 Windows：未实现单实例，行为与今天一致。
#[cfg(not(target_os = "windows"))]
pub(crate) fn try_claim(_root: &Path) -> Claim {
    Claim::Unsupported
}

/// 非 Windows：无句柄可放。
#[cfg(not(target_os = "windows"))]
pub(crate) fn release_owned() {}

/// 非 Windows：无窗口句柄可登记。
#[cfg(not(target_os = "windows"))]
pub(crate) fn note_window(_hwnd: isize) {}

#[cfg(test)]
#[path = "single_instance_tests.rs"]
mod tests;
