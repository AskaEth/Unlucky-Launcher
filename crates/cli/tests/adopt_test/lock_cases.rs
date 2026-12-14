//! `instances adopt` 的锁拒绝用例（M662 r2 nit；从 `adopt_test.rs` 拆出守 400 行）。
//!
//! adopt 的锁在命令体内（零写盘 plan 之后）；本用例用真 `ull agent serve --stdio` 持锁，
//! 验证 `adopt` 被判 75 且文案指向「另一个实例」。

use std::path::Path;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use unlucky_core::platform::error::EXIT_DATA_ROOT_LOCKED;

use crate::fixture::foreign_data_root;
use crate::support::{run_cli, TempDir};

/// 另一进程持锁时 `instances adopt` 必须被结构化拒绝（M662 r2 nit）。
///
/// adopt 的锁在命令体内（零写盘 plan 之后）；没有这条用例时，删掉那次 `lock_data_root()`
/// 不会有任何现有断言变红。holder 用真 `ull agent serve --stdio` 拿 `<root>/.ULL/.lock`。
///
/// 抓得住的变异：`commands/instances/adopt.rs` 的 `ctx.lock_data_root()` 删掉 ⇒ 本用例 exit 0 红。
#[test]
fn adopt_is_refused_with_exit_75_while_another_process_holds_the_lock() {
    let dir = TempDir::new("adopt-locked");
    let root = dir.path();
    foreign_data_root(root);

    let mut holder = unlucky_core::platform::child::quiet(env!("CARGO_BIN_EXE_ull"))
        .args([
            "agent",
            "serve",
            "--stdio",
            "--data-dir",
            dir.arg().as_str(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("起持锁子进程");
    wait_for_lock(root, &mut holder);

    let (code, stdout, stderr) = run_cli(&[
        "instances",
        "adopt",
        "1.20.1",
        "--data-dir",
        dir.arg().as_str(),
    ]);
    assert_eq!(
        code, EXIT_DATA_ROOT_LOCKED,
        "另一进程持锁时 adopt 必须 75：stdout={stdout} stderr={stderr}"
    );
    assert!(
        stderr.contains("另一个启动器实例"),
        "文案必须指向另一个实例：{stderr}"
    );

    let _ = holder.kill();
    let _ = holder.wait();
}

/// 等 holder 真正拿到 `<root>/.ULL/.lock`（提前退出 / 超时都让用例红）。
fn wait_for_lock(root: &Path, holder: &mut Child) {
    let marker = root.join(".ULL").join(".lock");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if marker.is_file() {
            return;
        }
        if let Some(status) = holder.try_wait().expect("try_wait") {
            panic!("持锁子进程提前退出：{status}");
        }
        if Instant::now() >= deadline {
            let _ = holder.kill();
            let _ = holder.wait();
            panic!("持锁子进程 30s 内没有取到锁：{}", marker.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
