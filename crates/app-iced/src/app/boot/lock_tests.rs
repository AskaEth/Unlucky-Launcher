//! M662：GUI 侧数据根锁接线的回归用例（单独成文件，`boot/tests.rs` 贴着 400 行）。
//!
//! 真开窗 / 真起 wgpu 才能验的部分（锁在 iced 生命周期里一直开着）不在这里；这里钉五条
//! **可纯函数化 / 可注入**的不变量：
//!
//! 1. `Respawn` 分支必须先放锁——`respawn` 是 `-> !`，进程级槽不会自己释放；
//! 2. 「立即重启」在 spawn **之前**放锁（`release_then_spawn` 的顺序），第二个进程能拿到锁；
//! 3. spawn 失败必须重新取锁；重取失败（另一实例已抢到）⇒ `MustExit`，不留无锁 GUI
//!    （M662 r2 P2-1）；
//! 4. `--screenshot` 与交互启动用同一套解析，锁的是解析出来的 `<launcher_home>`；
//! 5. 数据根解析失败时锁 `SettingsBridge` 实际会写的便携回退根 `<exe>/.ULL`；连 exe 目录
//!    都没有则 fail closed（M662 r1 P2-2）。

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use unlucky_core::platform::data_lock::{DataRootLock, LockError};
use unlucky_core::platform::error::PlatformError;

use super::data_lock::{
    acquire, install, release_before_respawn, release_for_restart, release_then_spawn,
    resolved_launcher_home_in, restart_process, RestartDecision,
};
use crate::cli::Options;

/// 子进程模式：只尝试取锁，拿到 exit 0，拿不到 exit 3。
const RESTART_CHILD_ENV: &str = "ULL_APP_ICED_RESTART_CHILD_ROOT";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ull-m662-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// 进程级槽是共享状态：碰它的用例必须串行，否则会互相拿走对方的锁。
fn serial() -> MutexGuard<'static, ()> {
    super::data_lock::TEST_SERIAL
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// 子进程侧：给定数据根，能拿到锁就 exit 0（拿不到 exit 3）。
///
/// 正常 `cargo test` 里环境变量不存在，本函数立即返回。
#[test]
fn restart_lock_child() {
    let Some(root) = std::env::var_os(RESTART_CHILD_ENV) else {
        return;
    };
    match DataRootLock::try_acquire(PathBuf::from(root)) {
        Ok(_lock) => std::process::exit(0),
        Err(_) => std::process::exit(3),
    }
}

/// 模拟 `run()` 的 `GraphicsCreationFailed → Respawn` 分支：**先放锁，再让子进程取**。
///
/// 抓得住：`release_before_respawn` 被改成不放锁 ⇒ 这里红；
/// 抓不住：`run()` 里忘了调它（那要真让 GPU 创建失败才走得到，见模块文档）。
#[test]
fn respawn_releases_the_data_root_lock() {
    let _serial = serial();
    let root = temp_dir("respawn");
    install(DataRootLock::try_acquire(&root).expect("父进程先拿锁"));
    assert!(
        DataRootLock::try_acquire(&root).is_err(),
        "父进程还持锁时，第二次获取必须被拒——这正是「不显式放锁就 respawn」的形状"
    );

    // `run()` 的 Respawn 分支调的就是这一句。
    release_before_respawn();

    let child = DataRootLock::try_acquire(&root).expect("降级重开的子进程必须能拿到锁");
    drop(child);
    let _ = std::fs::remove_dir_all(&root);
}

/// M662 r1 P2-1：「立即重启」的顺序是**先释放、再 spawn**。
///
/// 抓得住：`release_then_spawn` 里把 release 放到闭包之后 ⇒ 闭包里的 `try_acquire` 命中
/// Reentrant，红。
#[test]
fn release_then_spawn_releases_before_the_spawn_closure_runs() {
    let _serial = serial();
    let root = temp_dir("restart-order");
    install(DataRootLock::try_acquire(&root).expect("先持锁"));

    let acquired = release_then_spawn(|| DataRootLock::try_acquire(&root).is_ok());
    assert!(acquired, "spawn 闭包运行时锁必须已经释放");
    let _ = std::fs::remove_dir_all(&root);
}

/// M662 r1 P2-1：真的起一个**第二个进程**，它也拿得到锁（不是只在本进程里看表）。
///
/// 抓得住：`restart_now` 走了不释放的 spawn（或 release 排在 spawn 之后）⇒ 子进程拿到
/// Held、exit 3、`success()` 为假，红。
#[test]
fn restart_releases_the_lock_for_a_second_process() {
    let _serial = serial();
    let root = temp_dir("restart-child");
    install(DataRootLock::try_acquire(&root).expect("先持锁"));

    let status = release_then_spawn(|| {
        unlucky_core::platform::child::quiet(std::env::current_exe().expect("current_exe"))
            .args([
                "--exact",
                "app::boot::lock_tests::restart_lock_child",
                "--test-threads=1",
            ])
            .env(RESTART_CHILD_ENV, &root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("起第二个进程")
    });
    assert!(
        status.success(),
        "释放后起的第二个进程必须能拿到数据根锁：{status}"
    );
    drop(DataRootLock::try_acquire(&root).expect("子进程退出后本进程也能重新获取"));
    let _ = std::fs::remove_dir_all(&root);
}

/// 持锁子进程模式：拿到 `<root>/.ULL` 的锁后写 marker，然后等父进程经 stdin 放行。
const RESTART_HOLDER_ENV: &str = "ULL_APP_ICED_RESTART_HOLDER_ROOT";

/// 子进程侧：持有数据根锁直到 stdin EOF（父进程 kill/关管道）。
#[test]
fn restart_holder_child() {
    let Some(root) = std::env::var_os(RESTART_HOLDER_ENV) else {
        return;
    };
    let home = PathBuf::from(root).join(".ULL");
    let _lock = DataRootLock::try_acquire(&home).expect("holder 必须拿到锁");
    std::fs::write(home.join("holder-ready"), b"1").expect("写 holder-ready");
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
}

fn spawn_restart_holder(root: &Path) -> Child {
    unlucky_core::platform::child::quiet(std::env::current_exe().expect("current_exe"))
        .args([
            "--exact",
            "app::boot::lock_tests::restart_holder_child",
            "--test-threads=1",
        ])
        .env(RESTART_HOLDER_ENV, root)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("起持锁子进程")
}

fn wait_restart_holder(child: &mut Child, root: &Path) {
    let marker = root.join(".ULL").join("holder-ready");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if marker.is_file() {
            return;
        }
        if let Some(status) = child.try_wait().expect("try_wait") {
            panic!("持锁子进程提前退出：{status}");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("持锁子进程 30s 内没有就绪：{}", marker.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// M662 r2 P2-1：spawn 失败但锁还能拿回来 ⇒ 锁被重新持有（GUI 可继续跑）。
///
/// 抓得住的变异：`restart_process` 的 Err 分支不 `reacquire`（只返回 Recovered）⇒ 本用例的
/// 进程内 `try_acquire` 会成功，红。
#[test]
fn failed_spawn_reacquires_the_lock() {
    let _serial = serial();
    let root = temp_dir("restart-recover");
    let options =
        Options::parse(vec!["--data-dir".to_string(), root.display().to_string()]).expect("参数");
    install(acquire(&options).expect("先持锁"));

    let decision = restart_process(&options, || Err(io::Error::other("spawn boom")));
    assert!(
        matches!(decision, RestartDecision::Recovered(_)),
        "spawn 失败且锁未被抢时必须回到 Recovered：{decision:?}"
    );
    assert!(
        matches!(
            DataRootLock::try_acquire(root.join(".ULL")),
            Err(LockError::Reentrant { .. })
        ),
        "spawn 失败后数据根锁必须被重新持有"
    );

    let _ = release_for_restart();
    let _ = std::fs::remove_dir_all(&root);
}

/// M662 r2 P2-1：spawn 失败且锁已被另一实例抢走 ⇒ `MustExit`（拒绝无锁 GUI）。
///
/// 抓得住的变异：重取失败也返回 Recovered / 调用方不退出 ⇒ 本用例红。
#[test]
fn failed_spawn_that_cannot_reacquire_must_exit() {
    let _serial = serial();
    let root = temp_dir("restart-must-exit");
    let options =
        Options::parse(vec!["--data-dir".to_string(), root.display().to_string()]).expect("参数");
    install(acquire(&options).expect("先持锁"));

    let holder_slot: RefCell<Option<Child>> = RefCell::new(None);
    let decision = restart_process(&options, || {
        let mut holder = spawn_restart_holder(&root);
        wait_restart_holder(&mut holder, &root);
        *holder_slot.borrow_mut() = Some(holder);
        Err(io::Error::other("spawn boom"))
    });
    assert!(
        matches!(decision, RestartDecision::MustExit { .. }),
        "锁被别的实例抢到后重取失败，必须 MustExit：{decision:?}"
    );

    if let Some(mut holder) = holder_slot.into_inner() {
        let _ = holder.kill();
        let _ = holder.wait();
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// spawn 成功 ⇒ 锁保持释放（新进程要能取到）。
#[test]
fn successful_spawn_keeps_the_lock_released() {
    let _serial = serial();
    let root = temp_dir("restart-spawned");
    let options =
        Options::parse(vec!["--data-dir".to_string(), root.display().to_string()]).expect("参数");
    install(acquire(&options).expect("先持锁"));

    let decision = restart_process(&options, || Ok(7));
    assert!(
        matches!(decision, RestartDecision::Spawned(7)),
        "成功 spawn 应回 Spawned：{decision:?}"
    );
    drop(DataRootLock::try_acquire(root.join(".ULL")).expect("成功换进程后锁应已释放"));
    let _ = std::fs::remove_dir_all(&root);
}

/// `--screenshot` 是完整 GUI 启动（写日志 / 设置迁移），与交互启动走**同一条**取锁路径。
#[test]
fn screenshot_startup_takes_the_lock_on_the_resolved_launcher_home() {
    let root = temp_dir("shot-lock");
    let options = Options::parse(vec![
        "--data-dir".to_string(),
        root.display().to_string(),
        "--screenshot".to_string(),
        root.join("out.png").display().to_string(),
    ])
    .expect("参数应能解析");

    let lock = acquire(&options).expect("钉根时数据根一定解析得出来");
    assert_eq!(lock.root(), root.join(".ULL"));
    assert_eq!(lock.lock_path(), root.join(".ULL").join(".lock"));
    drop(lock);
    let _ = std::fs::remove_dir_all(&root);
}

/// M662 r1 P2-2：便携配置坏了（custom + 相对根）⇒ `resolve_for` 返回 None，但
/// `SettingsBridge::open` 会回退写 `<exe>/.ULL`；锁必须落在**同一个**回退根上。
#[test]
fn unresolvable_data_root_locks_the_presenter_fallback_root() {
    let exe = temp_dir("fallback-exe");
    let config = exe.join(".ULL").join("config").join("launcher.json");
    std::fs::create_dir_all(config.parent().expect("config 目录")).expect("建 config 目录");
    std::fs::write(
        &config,
        br#"{"core":{"data_mode":"custom","data_custom_root":"relative/path"}}"#,
    )
    .expect("写坏配置");

    let options = Options::default();
    let root = resolved_launcher_home_in(&options, Some(&exe))
        .expect("解析失败也要给出 SettingsBridge 实际会写的回退根");
    assert_eq!(
        root,
        exe.join(".ULL"),
        "回退根必须来自 presenter 的同一处逻辑"
    );

    let lock = super::data_lock::acquire_in(&options, Some(&exe)).expect("回退根可加锁");
    assert_eq!(lock.root(), exe.join(".ULL"));
    drop(lock);
    let _ = std::fs::remove_dir_all(&exe);
}

/// 连 exe 目录都没有、也没钉根 ⇒ 没有「桥会写的树」可锁：结构化拒绝，不静默跳过。
#[test]
fn missing_exe_dir_fails_closed() {
    let error = resolved_launcher_home_in(&Options::default(), None)
        .expect_err("没有 exe 目录时不得静默不取锁");
    assert!(matches!(error, PlatformError::NoExecutableDir), "{error:?}");
}
