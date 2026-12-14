//! M662：数据根独占锁在 CLI 接线上的回归用例。
//!
//! | 用例 | 钉住什么 |
//! |---|---|
//! | [`second_process_is_refused_with_the_retryable_exit_code`] | 另一个**进程**持锁时写命令退出 75，文案指向「另一个实例」；只读命令照常成功（不取锁） |
//! | [`sequential_write_commands_in_one_process_do_not_reentrant`] | 锁是 `run()` 里的局部句柄，不是进程级单例（M661 复审提醒 2） |
//!
//! 持锁进程由**本测试二进制再起一个自己**完成（与 core 的 `lock_cases` 同款）：子进程跑
//! `runner::lock_tests::holder_child`，用真命令 `agent serve --stdio` 取锁并阻塞在 stdin；
//! 父进程等 `<root>/.ULL/.lock` 出现再尝试。这样不引额外依赖，也不需要把持锁逻辑写进产品。

use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use unlucky_core::platform::error::EXIT_DATA_ROOT_LOCKED;

/// 子进程模式：数据根（值是临时目录）。
const HOLDER_ENV: &str = "ULL_CLI_LOCK_HOLDER_ROOT";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ull-cli-lock-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// 进程内跑一条命令行（与 `tests/support::run_cli` 同义，集成测试夹具不在本 crate 的 src 里）。
fn run(args: &[&str]) -> (i32, String, String) {
    let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let code = crate::run(&owned, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

/// 子进程侧：真命令取锁（`agent serve` 是长驻写者），然后阻塞在 stdin 上等父进程杀掉它。
///
/// 正常 `cargo test` 里环境变量不存在，本函数立即返回（算一条通过的空用例）。
#[test]
fn holder_child() {
    let Some(root) = std::env::var_os(HOLDER_ENV) else {
        return;
    };
    let root = root.to_string_lossy().into_owned();
    let args = vec![
        "agent".to_string(),
        "serve".to_string(),
        "--stdio".to_string(),
        "--data-dir".to_string(),
        root,
    ];
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let code = crate::run(&args, &mut out, &mut err);
    panic!(
        "持锁子进程本应被父进程杀掉，却自行退出（code={code}）：{}",
        String::from_utf8_lossy(&err)
    );
}

/// 起一个持锁子进程（stdin 保持打开，它会一直阻塞）。
///
/// 走 `unlucky_core::platform::child::quiet`：`crates/` 全树禁止裸 `Command::new`
/// （`core/tests/child_quiet_guard.rs`），否则 Windows 上每个子进程会新建一块控制台。
fn spawn_holder(root: &Path) -> Child {
    let mut command =
        unlucky_core::platform::child::quiet(std::env::current_exe().expect("current_exe"));
    command
        .args([
            "--exact",
            "runner::lock_tests::holder_child",
            "--test-threads=1",
        ])
        .env(HOLDER_ENV, root)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("起持锁子进程")
}

/// 等子进程取到锁（`<root>/.ULL/.lock` 出现）。子进程提前退出或超时都让用例红。
fn wait_ready(child: &mut Child, root: &Path) {
    let marker = root.join(".ULL").join(".lock");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if marker.is_file() {
            return;
        }
        if let Some(status) = child.try_wait().expect("try_wait") {
            panic!("持锁子进程在取到锁之前退出：{status}");
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("持锁子进程 30s 内没有取到数据根锁：{}", marker.display());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// 用例①：另一个进程持锁 ⇒ 写命令退出 75 且指向「另一个实例」；只读命令不取锁（用例④）。
#[test]
fn second_process_is_refused_with_the_retryable_exit_code() {
    let root = temp_dir("held");
    let dir = root.to_string_lossy().into_owned();
    let mut child = spawn_holder(&root);
    wait_ready(&mut child, &root);

    let (code, stdout, stderr) =
        run(&["config", "set", "ui.language", "en_us", "--data-dir", &dir]);
    assert_eq!(
        code, EXIT_DATA_ROOT_LOCKED,
        "第二个进程必须被结构化拒绝（75）：stdout={stdout} stderr={stderr}"
    );
    assert_eq!(EXIT_DATA_ROOT_LOCKED, 75, "75 = BSD EX_TEMPFAIL（可重试）");
    assert!(stderr.contains("错误:"), "{stderr}");
    assert!(
        stderr.contains("数据根已被另一个启动器实例占用"),
        "文案必须说清是另一个实例占着：{stderr}"
    );
    assert!(
        stderr.contains("请关闭另一个实例后重试"),
        "文案必须给出可执行的下一步：{stderr}"
    );
    assert!(
        !stderr.contains("本进程已持有"),
        "把「另一个进程占锁」报成同进程重入，用户会去关一个不存在的实例：{stderr}"
    );

    // 用例④的错误面证据：只读命令不取锁，另一个进程持锁时照常成功。
    let (code, stdout, stderr) = run(&["instances", "list", "--json", "--data-dir", &dir]);
    assert_eq!(
        code, 0,
        "只读命令不该取数据根锁：stdout={stdout} stderr={stderr}"
    );

    stop(child);

    // 持锁进程退出后，同一个写命令必须能成功（锁随进程结束释放，不是超时兜底）。
    let mut last = (0, String::new(), String::new());
    for _ in 0..20 {
        last = run(&["config", "set", "ui.language", "en_us", "--data-dir", &dir]);
        if last.0 == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        last.0, 0,
        "持锁进程退出后写命令仍被拒（锁没有释放）：stdout={} stderr={}",
        last.1, last.2
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// 用例②：同一个进程里连续两条写命令都必须成功（M661 复审提醒 2 的回归）。
///
/// 抓得住：把锁做成进程级全局单例（`static` / `OnceLock`）⇒ 第二条拿到 `Reentrant`（内部错误 2）。
/// 抓不住：锁句柄被 `let _ =` 掉（两条都成功，但保护为零）——那条由用例①的跨进程拒绝负责。
#[test]
fn sequential_write_commands_in_one_process_do_not_reentrant() {
    let root = temp_dir("sequential");
    let dir = root.to_string_lossy().into_owned();

    let (code, stdout, stderr) =
        run(&["config", "set", "ui.language", "en_us", "--data-dir", &dir]);
    assert_eq!(code, 0, "第一条写命令：stdout={stdout} stderr={stderr}");

    let (code, stdout, stderr) =
        run(&["config", "set", "ui.language", "zh_cn", "--data-dir", &dir]);
    assert_eq!(
        code, 0,
        "第二条写命令撞上 Reentrant（锁被做成了进程级单例）：stdout={stdout} stderr={stderr}"
    );
    assert!(!stderr.contains("本进程已持有"), "{stderr}");

    let _ = std::fs::remove_dir_all(&root);
}
