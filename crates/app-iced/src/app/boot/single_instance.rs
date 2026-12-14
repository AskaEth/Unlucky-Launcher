//! M741：GUI 单实例激活门（取数据根锁**之前**）。
//!
//! 判定的键是**数据根的规范化路径**（解析唯一真源与数据根锁同一个：
//! `data_lock::resolved_launcher_home` → `unlucky_presenter::settings_bridge::launcher_home_for`），
//! 所以同数据根才拦截、不同数据根并存。判定与激活机制在
//! [`crate::platform::win32::single_instance`]；这里只做接线与诊断日志。
//!
//! - 第二个实例命中已有实例 ⇒ 通知它恢复/置前窗口，本函数返回 `true` ⇒ `boot::run` 直接
//!   `Ok(())`（`main` 映射成退出码 0），**不取数据根锁、不弹 data_root_locked**；
//! - 第一个实例 ⇒ 返回 `false`，后续照旧走探测 / 字体 / 数据根锁；
//! - 数据根解析失败或互斥量不可用 ⇒ 返回 `false`，交给后面的数据根锁语义（不静默吞错误）；
//! - `--screenshot` 取证启动不参与：它必须真的出图，静默 exit 0 会变成「截了张空气还报成功」；
//! - 非 Windows ⇒ `Unsupported`，行为与 M741 之前一致（Unix 单实例未做）。

use crate::app::diag::diag;
use crate::cli::Options;
use crate::platform::win32::single_instance::{self, Claim};

use super::data_lock;

/// 单实例门：返回 `true` = 已转交给第一个实例（本进程应立刻 exit 0）。
pub(super) fn transfer_to_existing(options: &Options) -> bool {
    if options.screenshot.is_some() {
        return false;
    }
    let root = match data_lock::resolved_launcher_home(options) {
        Ok(root) => root,
        Err(error) => {
            diag!("[instance] 数据根解析失败（{error}），跳过单实例判定，交给数据根锁");
            return false;
        }
    };
    match single_instance::try_claim(&root) {
        Claim::Primary {
            key,
            activation_ready,
        } => {
            diag!(
                "[instance] 本进程为主实例 key={key} root={} activation={}",
                single_instance::normalized_root(&root),
                if activation_ready { "ok" } else { "FAILED" }
            );
            false
        }
        Claim::Secondary { key, activated } => {
            diag!(
                "[instance] 转交已有实例 key={key} root={} activated={activated}：\
                 已请求已有窗口恢复并置前，本进程以 exit 0 退出（不取数据根锁）",
                single_instance::normalized_root(&root)
            );
            true
        }
        Claim::Unavailable { key, error } => {
            diag!("[instance] 单实例互斥量不可用 key={key} GetLastError={error}：退回数据根锁语义");
            false
        }
        #[cfg(not(target_os = "windows"))]
        Claim::Unsupported => false,
    }
}

/// 主窗句柄就绪后登记（`class_icon` 的 `window::run` 回调里调用）。
pub(super) fn note_window(hwnd: isize) {
    single_instance::note_window(hwnd);
}

/// 换进程重启前放掉互斥量与监听线程（与数据根锁同一个释放时机）。
pub(super) fn release_for_restart() {
    single_instance::release_owned();
}

/// GPU 降级重开 spawn 失败后，与数据根锁一起重新取回单实例（best-effort）。
pub(super) fn reclaim_after_failed_spawn(options: &Options) {
    if options.screenshot.is_some() {
        return;
    }
    let root = match data_lock::resolved_launcher_home(options) {
        Ok(root) => root,
        Err(_) => return,
    };
    match single_instance::try_claim(&root) {
        Claim::Primary { key, .. } => {
            diag!("[instance] spawn 失败后重新取回单实例互斥量 key={key}");
        }
        Claim::Secondary { key, .. } => {
            diag!("[instance] spawn 失败后单实例互斥量已被他人持有 key={key}（数据根锁仍在手）");
        }
        Claim::Unavailable { key, error } => {
            diag!("[instance] spawn 失败后重取单实例互斥量失败 key={key} GetLastError={error}");
        }
        #[cfg(not(target_os = "windows"))]
        Claim::Unsupported => {}
    }
}
