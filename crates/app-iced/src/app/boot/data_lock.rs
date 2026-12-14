//! GUI 侧的数据根锁接线（M662）。
//!
//! ## 取锁点为什么不在 `main()`
//!
//! `GraphicsCreationFailed` 的**交互**路径会 `respawn` 起同一个二进制的新进程并等它退出
//! （`boot/fallback.rs`），父进程此时仍活着：若在 `main()` 顶部就取锁，子进程会拿到 `Held`，
//! GPU 降级整条路失败（M661 复审提醒 1）。所以取锁在 [`super::run`] 里、渲染后端探测与降级
//! 决策**之后**。
//!
//! ## 锁存在哪、什么时候放
//!
//! 取到之后挂进进程级槽 [`HELD`]（GUI 一生一份；CLI 不用这个槽，它是 `run()` 内的局部句柄）。
//! 两条「换进程」路径都必须在 spawn 前显式放锁：
//!
//! - GPU 降级：[`release_before_respawn`]（`respawn` 是 `-> !`，局部句柄的 `Drop` 不会执行）；
//! - 自更新「立即重启」：[`release_then_spawn`]（`update_action.rs` 在 spawn 前调用）。
//!
//! 两条都只是 [`release_for_restart`] 的薄封装，顺序由函数体固定，用例用注入的 spawn 钉住
//! （见 `boot/lock_tests.rs`）。
//!
//! ## 数据根从哪来
//!
//! 不在这里另拼一条路径：`unlucky_presenter::settings_bridge::launcher_home_for` 是
//! `SettingsBridge` 落点（presenter 内部的 `settings_file`）的**同一个**解析——`--data-dir` 钉根 + 便携
//! `launcher.json` 四键；解析失败时它给 `SettingsBridge::open` 实际会用的便携回退根
//! `<exe>/.ULL`（M662 r1 P2-2）。没有「解析不出来就跳过」这条路：拿不到 exe 目录是
//! `PlatformError::NoExecutableDir`，锁文件不可用是 `LockError::Io`，两者都拒绝启动。

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use unlucky_core::platform::data_lock::DataRootLock;
use unlucky_core::platform::error::PlatformError;

use crate::cli::Options;

/// GUI 一生持有的数据根锁（`Drop` 即释放）。
///
/// 进程级槽只服务 GUI：两条 spawn 路径（降级重开 / 立即重启）在 **App/更新动作** 里也要能
/// 放锁，而那个位置拿不到 `boot::run` 的栈变量。
static HELD: Mutex<Option<DataRootLock>> = Mutex::new(None);

/// 用例互斥：本槽是进程级状态，两条用例并发会看到对方的锁。
#[cfg(test)]
pub(super) static TEST_SERIAL: Mutex<()> = Mutex::new(());

/// 本进程会写的数据根（`ResolvedData::launcher_home`，含解析失败时的便携回退根）。
///
/// `exe_dir` 显式传入只为可测；产品路径用 [`current_exe_dir`]。
pub(super) fn resolved_launcher_home_in(
    options: &Options,
    exe_dir: Option<&Path>,
) -> Result<PathBuf, PlatformError> {
    let pin = options.data_dir.as_deref();
    match exe_dir {
        Some(dir) => Ok(unlucky_presenter::settings_bridge::launcher_home_for(
            dir, pin,
        )),
        // 钉根分支不读 exe 目录：presenter 的 `resolve_for(pin)` 只读 `<pin>/.ULL/...`。
        None if pin.is_some() => Ok(unlucky_presenter::settings_bridge::launcher_home_for(
            Path::new(""),
            pin,
        )),
        // 既没 exe 目录也没钉根：没有任何「桥会写的那棵树」可锁 —— fail closed。
        None => Err(PlatformError::NoExecutableDir),
    }
}

fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

/// 本进程会写的数据根（产品路径；M741 单实例门与数据根锁共用同一解析）。
pub(super) fn resolved_launcher_home(options: &Options) -> Result<PathBuf, PlatformError> {
    resolved_launcher_home_in(options, current_exe_dir().as_deref())
}

/// 取数据根独占锁（GUI / `--screenshot` 是完整启动，会写日志与设置 ⇒ 都要取）。
///
/// # Errors
///
/// 解析不出数据根（无 exe 目录）/ 另一实例持锁 / 同进程重入 / 锁文件不可用，都拒绝启动。
pub(super) fn acquire(options: &Options) -> Result<DataRootLock, PlatformError> {
    acquire_in(options, current_exe_dir().as_deref())
}

/// [`acquire`] 的可测形态（`exe_dir` 注入）。
pub(super) fn acquire_in(
    options: &Options,
    exe_dir: Option<&Path>,
) -> Result<DataRootLock, PlatformError> {
    let root = resolved_launcher_home_in(options, exe_dir)?;
    DataRootLock::try_acquire(root).map_err(Into::into)
}

/// 把锁挂到进程级槽（`super::run` 取到之后立刻调用）。
pub(super) fn install(lock: DataRootLock) {
    let mut slot = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    // GUI 只启动一次；万一重入，旧句柄随赋值 Drop（先放旧锁再持新锁）。
    *slot = Some(lock);
}

/// 进程级释放：GUI 两条「换进程」路径共用。返回是否真的放过一把数据根锁。
///
/// M741：单实例互斥量与监听线程也在这里一起放（子进程要先过单实例门再取数据根锁）。
pub(crate) fn release_for_restart() -> bool {
    let released = HELD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .is_some();
    super::single_instance::release_for_restart();
    released
}

/// GPU 降级重开：先放锁，再交给 `respawn`（`-> !`）。
pub(super) fn release_before_respawn() {
    let _ = release_for_restart();
}

/// 自更新「立即重启」：**先放锁、再 spawn**。顺序由本函数体固定；`update_action.rs` 只调它。
pub(crate) fn release_then_spawn<T>(spawn: impl FnOnce() -> T) -> T {
    let _ = release_for_restart();
    spawn()
}

/// 「立即重启」的完整锁生命周期结果。
#[derive(Debug)]
pub(crate) enum RestartDecision {
    /// spawn 成功（新进程 pid）。
    Spawned(u32),
    /// spawn 失败，但锁已重新取回并挂回进程级槽：GUI 可以继续运行。
    Recovered(io::Error),
    /// spawn 失败且**重取锁也失败**（另一实例已抢到 / IO）：必须退出，不能留下无锁 GUI。
    MustExit {
        /// 原始 spawn 失败。
        spawn: io::Error,
        /// 重取锁的失败原因。
        lock: PlatformError,
    },
}

/// 「先放锁 → spawn → 失败则重取锁」的唯一实现（M662 r2 P2-1）。
///
/// spawn 失败只放锁不重取，长驻 GUI 会在无锁状态下继续写配置，第二个实例可并发写同一数据根。
/// 因此 Err 分支必须 `acquire + install`；重取失败说明另一实例已抢到锁，调用方必须退出
/// （[`RestartDecision::MustExit`]），不允许留下无锁 GUI。
pub(crate) fn restart_process<F>(options: &Options, spawn: F) -> RestartDecision
where
    F: FnOnce() -> io::Result<u32>,
{
    match release_then_spawn(spawn) {
        Ok(pid) => RestartDecision::Spawned(pid),
        Err(spawn) => match reacquire_after_failed_spawn(options) {
            Ok(()) => RestartDecision::Recovered(spawn),
            Err(lock) => RestartDecision::MustExit { spawn, lock },
        },
    }
}

/// spawn 失败后的恢复：重新取锁并挂回进程级槽。
fn reacquire_after_failed_spawn(options: &Options) -> Result<(), PlatformError> {
    let lock = acquire(options)?;
    install(lock);
    super::single_instance::reclaim_after_failed_spawn(options);
    Ok(())
}
