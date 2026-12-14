//! 数据根独占锁（`core::platform::data_lock`，M661）。
//!
//! 真正需要「两个进程」的用例由**同一个测试二进制再起一个自己**完成：子进程跑
//! `lock_cases::holder_child`，拿锁后写 `child-ready` 标记；父进程等标记再尝试获取。
//! 这样不引额外依赖，也不需要把测试辅助代码放进产品 crate。
//!
//! 强杀用例依赖操作系统的锁语义（Unix `flock` / Windows `LockFileEx` 随进程死亡释放），
//! 不是靠 pid 探测或超时兜底。释放后立刻重取统一走 [`reacquire_after_release`]：Linux 上
//! 多线程测试进程 `fork()` 出的子进程会短暂继承锁 fd，见该函数的文档。

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use unlucky_core::platform::data_lock::{DataRootLock, LockError};
use unlucky_core::platform::error::{PlatformError, EXIT_DATA_ROOT_LOCKED};
use unlucky_core::platform::layout::LauncherLayout;

/// 子进程模式环境变量（值 = `graceful` / `kill`）。
const CHILD_ENV: &str = "ULL_CORE_DATA_LOCK_CHILD";
/// 子进程数据根环境变量。
const CHILD_ROOT_ENV: &str = "ULL_CORE_DATA_LOCK_ROOT";
/// 子进程拿到锁后写的标记文件（在数据根里）。
const CHILD_READY: &str = "child-ready";

/// 子进程侧：拿锁 → 写标记 → 按模式等待。
///
/// 正常 `cargo test` 里环境变量不存在，本函数立即返回（算一条通过的空用例）。
#[test]
fn holder_child() {
    let Some(mode) = std::env::var_os(CHILD_ENV) else {
        return;
    };
    let root = PathBuf::from(std::env::var_os(CHILD_ROOT_ENV).expect("子进程缺数据根环境变量"));
    let lock = DataRootLock::try_acquire(&root).expect("子进程必须拿到锁");
    std::fs::write(root.join(CHILD_READY), b"ready").expect("写 child-ready");

    if mode.to_string_lossy() == "graceful" {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        drop(lock);
    } else {
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

#[test]
fn second_process_gets_structured_rejection() {
    let root = temp_dir("held");
    let mut child = spawn_holder(&root, "graceful");
    wait_ready(&mut child, &root);

    let error = DataRootLock::try_acquire(&root).expect_err("第二个进程必须被结构化拒绝");
    match &error {
        LockError::Held {
            root: got_root,
            lock_path,
        } => {
            assert_eq!(got_root, &root);
            assert_eq!(lock_path, &root.join(".lock"));
        }
        other => panic!("期望 Held（另一个进程持锁），实际 {other:?}"),
    }
    assert_eq!(error.exit_code(), Some(EXIT_DATA_ROOT_LOCKED));
    assert_ne!(EXIT_DATA_ROOT_LOCKED, 1, "不能和用户错误的 1 混");
    assert_ne!(EXIT_DATA_ROOT_LOCKED, 2, "不能和内部错误的 2 混");

    let platform: PlatformError = error.into();
    assert!(matches!(platform, PlatformError::DataRootLocked { .. }));
    assert_eq!(platform.exit_code(), Some(EXIT_DATA_ROOT_LOCKED));
    assert!(platform.to_string().contains(&root.display().to_string()));

    stop_gracefully(child);
    cleanup(&root);
}

#[test]
fn normal_exit_releases_lock_for_next_process() {
    let root = temp_dir("graceful");
    let mut child = spawn_holder(&root, "graceful");
    wait_ready(&mut child, &root);

    assert!(matches!(
        DataRootLock::try_acquire(&root),
        Err(LockError::Held { .. })
    ));

    stop_gracefully(child);

    let lock = DataRootLock::try_acquire(&root).expect("持锁进程正常退出后，下一个进程必须能拿到");
    assert_eq!(lock.lock_path(), root.join(".lock").as_path());
    drop(lock);
    cleanup(&root);
}

#[test]
fn killed_holder_does_not_leave_lock_stuck() {
    let root = temp_dir("killed");
    let mut child = spawn_holder(&root, "kill");
    wait_ready(&mut child, &root);

    assert!(matches!(
        DataRootLock::try_acquire(&root),
        Err(LockError::Held { .. })
    ));

    child.kill().expect("强杀子进程");
    let status = child.wait().expect("等待子进程");
    assert!(!status.success(), "强杀后不应是成功退出：{status}");

    // 锁文件仍在盘上，但 OS 锁已随进程死亡释放——这就是「不靠 pid 探测」的兜底。
    assert!(root.join(".lock").is_file());
    let lock = DataRootLock::try_acquire(&root).expect("强杀后锁不能永久卡死");
    drop(lock);
    cleanup(&root);
}

#[test]
fn same_process_reentry_is_rejected_as_reentrant() {
    let root = temp_dir("reentrant");
    let first = DataRootLock::try_acquire(&root).expect("第一次获取");

    let error = DataRootLock::try_acquire(&root).expect_err("同进程重入必须被拒绝");
    match &error {
        LockError::Reentrant {
            root: got_root,
            lock_path,
        } => {
            assert_eq!(got_root, &root);
            assert_eq!(lock_path, &root.join(".lock"));
        }
        other => panic!("期望 Reentrant（本进程已持有），实际 {other:?}"),
    }
    assert!(error.is_conflict());
    assert_eq!(error.exit_code(), None, "重入不是可重试的 75");

    drop(first);
    let second = reacquire_after_release(&root);
    drop(second);
    cleanup(&root);
}

#[test]
fn different_roots_do_not_block_each_other() {
    let first_root = temp_dir("root-a");
    let second_root = temp_dir("root-b");
    let first = DataRootLock::try_acquire(&first_root).expect("A 根");
    let second = DataRootLock::try_acquire(&second_root).expect("B 根");
    assert_ne!(first.lock_path(), second.lock_path());
    drop(first);
    drop(second);
    cleanup(&first_root);
    cleanup(&second_root);
}

#[test]
fn lock_file_is_the_layout_anchor_and_survives_release() {
    let root = temp_dir("anchor");
    let expected = LauncherLayout::new(&root).lock_file();
    assert_eq!(expected, root.join(".lock"));

    let lock = DataRootLock::try_acquire(&root).expect("获取锁");
    assert_eq!(lock.root(), root.as_path());
    assert_eq!(lock.lock_path(), expected.as_path());
    assert!(expected.is_file(), "拿到锁时锁文件应存在");
    drop(lock);

    assert!(
        expected.is_file(),
        "释放只放 OS 锁，不删锁文件（删了会让新 inode 绕过互斥）"
    );
    let again = reacquire_after_release(&root);
    drop(again);
    cleanup(&root);
}

#[test]
fn unusable_root_fails_closed_as_io() {
    let root = temp_dir("io");
    let not_a_dir = root.join("not-a-dir");
    std::fs::write(&not_a_dir, b"x").expect("写普通文件");

    let error =
        DataRootLock::try_acquire(&not_a_dir).expect_err("数据根是普通文件时不能假装拿到锁");
    assert!(matches!(error, LockError::Io { .. }), "实际 {error:?}");
    assert!(!error.is_conflict());
    assert_eq!(error.exit_code(), None, "IO 失败交给调用方常规映射");

    cleanup(&root);
}

/// 起一个持锁子进程；`mode` 决定它如何结束。
fn spawn_holder(root: &Path, mode: &str) -> Child {
    let exe = std::env::current_exe().expect("current_exe");
    Command::new(exe)
        .args(["--exact", "lock_cases::holder_child", "--test-threads=1"])
        .env(CHILD_ENV, mode)
        .env(CHILD_ROOT_ENV, root)
        .stdin(Stdio::piped())
        .spawn()
        .expect("启动持锁子进程")
}

/// 等子进程写出 `child-ready`；子进程提前退出或超时都让用例红。
fn wait_ready(child: &mut Child, root: &Path) {
    let marker = root.join(CHILD_READY);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if marker.is_file() {
            return;
        }
        if let Some(status) = child.try_wait().expect("try_wait") {
            panic!("持锁子进程在 READY 前退出：{status}");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("持锁子进程 30s 内没有 READY");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 关掉子进程的 stdin（它读到 EOF）并等它正常退出。
fn stop_gracefully(mut child: Child) {
    drop(child.stdin.take());
    let status = child.wait().expect("等待子进程");
    assert!(status.success(), "持锁子进程应正常退出：{status}");
}

/// 释放后重新获取（2s 内每 25ms 一次）：只给「本进程 `drop` 完、又要立刻再取」的用例。
///
/// 为什么不能立刻断言成功：Linux 上 `DataRootLock` 走 `flock`，而 `fork()` 会复制整个 fd 表。
/// 测试二进制是多线程的，别的用例在锁 fd 打开期间 `spawn` 子进程时，子进程在 `exec` 之前
/// （`O_CLOEXEC` 只在 exec 才生效）继承同一个 open file description；父进程 `drop` 之后它仍
/// 握着 flock ⇒ 立刻重取会看到 [`LockError::Held`]。这不是「锁没释放」，是毫秒级的窗口
/// （M728 在 `crates/cli/tests/support/mod.rs` 里为主进程内反复 `run()` 记过同一条结论）。
///
/// 有界重试吃掉窗口，但不放宽「最终必须取到」：2s 还取不到就 panic，并把最后一次
/// [`LockError`] 与 root / lock_path 打出来——真没释放、或锁被另一个存活进程占着，照样红。
fn reacquire_after_release(root: &Path) -> DataRootLock {
    const RETRY_EVERY: Duration = Duration::from_millis(25);
    const GIVE_UP_AFTER: Duration = Duration::from_secs(2);
    let deadline = Instant::now() + GIVE_UP_AFTER;
    loop {
        match DataRootLock::try_acquire(root) {
            Ok(lock) => return lock,
            Err(error @ LockError::Held { .. }) => {
                if Instant::now() >= deadline {
                    panic!(
                        "释放后 {GIVE_UP_AFTER:?} 内没能重新获取数据根锁（每 {RETRY_EVERY:?} 重试一次）：\
                         最后一次 LockError = {error:?}；root = {}；lock_path = {}",
                        root.display(),
                        root.join(".lock").display()
                    );
                }
                std::thread::sleep(RETRY_EVERY);
            }
            Err(other) => panic!(
                "释放后重新获取数据根锁失败，且不是 Held（重试无意义）：{other:?}；\
                 root = {}；lock_path = {}",
                root.display(),
                root.join(".lock").display()
            ),
        }
    }
}

/// 唯一临时目录（不引 tempfile 依赖）。
fn temp_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let index = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ull-data-lock-{tag}-{}-{index}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("创建临时目录");
    dir
}

fn cleanup(root: &Path) {
    let _ = std::fs::remove_dir_all(root);
}
