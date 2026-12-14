//! M671：真进程的「外部强杀 vs 真崩溃」取证（D10），外加 kill 登记表的取走语义。
//!
//! 夹具与 [`crate::pipeline_cases`] 同源（`cmd /C` / `sh -c` 冒充 java）。每条用例都跑一个
//! **真进程**，断言写在 `SessionHandle` 上——判据失效时这里先红，不去等 GUI 复核。
//!
//! ## 覆盖的档位
//!
//! | 用例 | 形态 | 期望 |
//! |---|---|---|
//! | A | 自灭 0（`echo`） | `Normal`；<30s ⇒ `silent_failure`（**不是**「启动成功」） |
//! | B | 外部 `taskkill /F /T`（零输出） | `Killed` + `terminated_externally` + `!launcher_stopped()` |
//! | B2 | 先写一行 stderr 再被 `taskkill` | `ApplicationError`（D10 的已知脆弱面：stderr 噪声即失效） |
//! | B3 | `powershell Stop-Process -Force` | 实测退出码 `-1` ⇒ `ApplicationError`（D10 漏判的取证） |
//! | C | `cmd /C exit -1073741819` | `ApplicationError` + `windows_status` 含 `ACCESS_VIOLATION` |
//! | P | POSIX `kill -9`（`#[cfg(unix)]`） | `SigKill`、`!terminated_externally`、`!launcher_stopped()` |
//!
//! ## 已知脆弱（写死在 B2 的用意）
//!
//! D10 的判据是「Windows 退出码 1 + **零错误输出**」。游戏只要在启动阶段往 stderr 吐过一个字，
//! 外部强杀就会落成 `ApplicationError`——本修（M671）只对命中 D10 的那些场次生效，这类场次
//! 仍会显示崩溃。B2 把这条现状固化成用例：将来若给 D10 换了更强的判据，B2 的期望要跟着改。
//!
//! ## 没在本机验的
//!
//! POSIX 档只在 `cfg(unix)` 下编译（本机 Windows，未运行）；B3 的 `-1` 是本机 `powershell`
//! 实测值，任务管理器亲手点「结束任务」的退出码未在本用例里取到（同走
//! `TerminateProcess(h, 1)`，理论上与 B 同形）。

use std::time::Duration;

use unlucky_core::launch::kill_registry;
use unlucky_core::launch::launch_session::LaunchSession;

use crate::pipeline_cases::{echo_script, long_running_script, shell_request};
use crate::prelude::*;

fn launcher(sessions: &std::path::Path) -> Launcher {
    let mut config = LauncherConfig::new(sessions);
    config.process = ProcessConfig {
        graceful_stop: Duration::from_millis(200),
        // 外部 kill 失败时别等默认的 300 s：20 s 之后看门狗会把这一场判成 GaveUp，
        // 用例快速红掉而不是挂住整个测试二进制。
        startup_timeout: Duration::from_secs(20),
        ..ProcessConfig::default()
    };
    Launcher::new(config)
}

/// 起一个长跑会话（夹具写的脚本自己退出要 ~30 s），返回会话与两个活着的临时目录。
fn spawn_long(tag: &str) -> (LaunchSession, TempLease, TempLease) {
    let sessions = temp_sessions_root(tag);
    let run_dir = temp_dir(&format!("{tag}-run"));
    let launcher = launcher(&sessions);
    let (request, _) = shell_request(&long_running_script(&run_dir), &run_dir);
    let session = launcher.spawn(&request).expect("spawn 应成功");
    (session, sessions, run_dir)
}

#[cfg(windows)]
fn taskkill_force_tree(pid: u32) {
    let output = std::process::Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .output()
        .expect("taskkill 应可执行");
    assert!(
        output.status.success(),
        "taskkill 失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// 先写一行 stderr、再长跑的脚本（B2 专用）。
#[cfg(windows)]
fn noisy_long_script(dir: &std::path::Path) -> String {
    let file = dir.join("noisy.bat");
    let body = "@echo off\r\necho noisy-stderr 1>&2\r\nping -n 30 127.0.0.1 >nul\r\n";
    std::fs::write(&file, body).expect("写带 stderr 的长跑脚本");
    file.display().to_string()
}

// ---------------------------------------------------------------- A：自灭 0

/// 自灭 0（进程自己退出，没人碰它）。
///
/// `<30 s` 的场次会带 `silent_failure`（M588 的「秒退」判据），所以这里**不**断言「启动成功」；
/// 要钉的是退出分析类型仍是 `Normal`，外部结束/启动器停止两位都是 false。
#[test]
fn a_self_exit_zero_is_normal_not_externally_terminated() {
    let sessions = temp_sessions_root("ext-a");
    let run_dir = temp_dir("ext-a-run");
    let launcher = launcher(&sessions);
    let (request, _) = shell_request(&echo_script(), &run_dir);

    let handle = launcher.launch(&request).expect("启动应成功");

    assert_eq!(handle.exit.code, 0);
    assert_eq!(handle.exit.exit_type, ExitType::Normal);
    assert!(
        handle.exit.silent_failure.is_some(),
        "<30s 的场次按 M588 落 silent_failure：{}",
        handle.exit.summary()
    );
    assert!(!handle.exit.terminated_externally);
    assert!(!handle.exit.launcher_stopped());
}

// ---------------------------------------------------------------- B：外部 taskkill

/// 外部 `taskkill /F /T` 一个零输出的长跑进程：Windows 退出码 1、无错误行 ⇒ D10 命中。
///
/// 先断言实际退出码（判据的事实基础），再断言语义：`Killed` + `terminated_externally`，
/// 且 `launcher_stopped()` 必须是 false（这不是用户点停止）。
#[cfg(windows)]
#[test]
fn an_external_taskkill_is_terminated_externally_not_launcher_stopped() {
    let (session, _sessions, _run_dir) = spawn_long("ext-b");
    let pid = session.pid();
    taskkill_force_tree(pid);

    let handle = session.finish().expect("收尾应成功");

    assert_eq!(
        handle.exit.code,
        1,
        "TerminateProcess(h, 1) 的痕迹：{}",
        handle.exit.summary()
    );
    assert_eq!(
        handle.exit.exit_type,
        ExitType::Killed,
        "零错误输出的 exit 1 应走 D10：{}",
        handle.exit.summary()
    );
    assert!(
        handle.exit.terminated_externally,
        "外部强杀必须标出来：{}",
        handle.exit.summary()
    );
    assert!(
        !handle.exit.launcher_stopped(),
        "外部强杀不是用户点停止：{}",
        handle.exit.summary()
    );
}

/// B2：被外部强杀前先往 stderr 写过一行 ⇒ D10 的「零错误输出」不成立，落 `ApplicationError`。
///
/// **已知脆弱**：这一条固化的是现状，不是理想行为。stderr 里任何一行噪声都会让外部强杀显示成
/// 崩溃；M671 的展示修只覆盖 D10 命中的场次。
#[cfg(windows)]
#[test]
fn a_kill_after_stderr_noise_falls_back_to_application_error() {
    let sessions = temp_sessions_root("ext-b2");
    let run_dir = temp_dir("ext-b2-run");
    let launcher = launcher(&sessions);
    let (request, _) = shell_request(&noisy_long_script(&run_dir), &run_dir);

    let session = launcher.spawn(&request).expect("spawn 应成功");
    // 给泵一点时间把 stderr 那行读进环形缓冲（判据吃的是 `signals.lines`）。
    std::thread::sleep(Duration::from_millis(300));
    taskkill_force_tree(session.pid());
    std::thread::sleep(Duration::from_millis(200));
    // 泵继续把剩下的行读出来；`finish` 会等它。
    let handle = session.finish().expect("收尾应成功");

    assert_eq!(handle.exit.code, 1, "{}", handle.exit.summary());
    assert!(
        handle.exit.error_lines > 0,
        "前提：stderr 那一行必须被采到：{}",
        handle.exit.summary()
    );
    assert_eq!(
        handle.exit.exit_type,
        ExitType::ApplicationError,
        "有了 stderr 噪声，D10 不命中：{}",
        handle.exit.summary()
    );
    assert!(!handle.exit.terminated_externally);
    assert!(!handle.exit.launcher_stopped());
}

/// B3：`powershell Stop-Process -Force` 的实测退出码是 `-1`（不是 `1`）⇒ D10 判不出，
/// 落 `ApplicationError`。
///
/// 这条用例的作用是**取证 D10 的漏判面**：任务管理器之外还有别的强杀方式给出别的退出码。
/// 期望值跟着本机实测走；换平台/换 PowerShell 后先看实际退出码再改期望。
#[cfg(windows)]
#[test]
fn powershell_stop_process_uses_a_code_d10_does_not_recognize() {
    let (session, _sessions, _run_dir) = spawn_long("ext-b3");
    let pid = session.pid();
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("Stop-Process -Id {pid} -Force"),
        ])
        .output()
        .expect("powershell 应可执行");
    assert!(
        output.status.success(),
        "Stop-Process 失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let handle = session.finish().expect("收尾应成功");

    assert_eq!(
        handle.exit.code,
        -1,
        "本机实测 Stop-Process 给 -1：{}",
        handle.exit.summary()
    );
    assert_eq!(
        handle.exit.exit_type,
        ExitType::ApplicationError,
        "D10 只认退出码 1：{}",
        handle.exit.summary()
    );
    assert!(!handle.exit.terminated_externally);
    assert!(!handle.exit.launcher_stopped());
}

// ---------------------------------------------------------------- C：真崩模拟

/// 真崩模拟：`cmd /C exit -1073741819`（NTSTATUS `0xC0000005`）。
#[cfg(windows)]
#[test]
fn a_real_access_violation_is_application_error_not_external() {
    let sessions = temp_sessions_root("ext-c");
    let run_dir = temp_dir("ext-c-run");
    let launcher = launcher(&sessions);
    let (request, _) = shell_request("exit -1073741819", &run_dir);

    let handle = launcher.launch(&request).expect("启动应成功");

    assert_eq!(handle.exit.code, -1_073_741_819);
    assert_eq!(handle.exit.exit_type, ExitType::ApplicationError);
    let status = handle.exit.windows_status.as_deref().unwrap_or_default();
    assert!(
        status.contains("ACCESS_VIOLATION"),
        "NTSTATUS 解释应含 ACCESS_VIOLATION：{status:?}"
    );
    assert!(!handle.exit.terminated_externally);
}

// ---------------------------------------------------------------- P：POSIX 真 kill

/// POSIX `kill -9`：退出码 137 ⇒ `SigKill`。**本机（Windows）未运行**，只在 unix 上编译。
///
/// `SigKill` 是「外部信号」但**不是** D10 的 `terminated_externally`（那条判据只认 Windows
/// 的 exit 1 + 零输出），也**不是**启动器自己停的。
#[cfg(unix)]
#[test]
fn a_posix_sigkill_is_sigkill_not_externally_terminated() {
    let sessions = temp_sessions_root("ext-p");
    let run_dir = temp_dir("ext-p-run");
    let launcher = launcher(&sessions);
    // `exec` 让 sh 自己变成 sleep：kill 一个 pid 就是杀掉整个进程，没有孤儿子进程占着管道。
    let (request, _) = shell_request("exec sleep 30", &run_dir);

    let session = launcher.spawn(&request).expect("spawn 应成功");
    let pid = session.pid();
    let output = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .output()
        .expect("kill 应可执行");
    assert!(output.status.success(), "kill -9 失败");

    let handle = session.finish().expect("收尾应成功");

    assert_eq!(handle.exit.code, 137, "{}", handle.exit.summary());
    assert_eq!(handle.exit.exit_type, ExitType::SigKill);
    assert!(!handle.exit.terminated_externally);
    assert!(!handle.exit.launcher_stopped());
}

// ---------------------------------------------------------------- kill 登记表

/// `stop()` 之后登记必须已被取走：旧实现 `self.killed || take(pid)` 在 `self.killed == true` 时
/// 短路，`take` 永不执行——pid 被复用后，下一场会被误判成「我们杀的」。
///
/// 变异证明：把 `launch_session.rs` 的两行改回 `self.killed || kill_registry::take(self.pid)`
/// ⇒ 本用例红（`take` 仍返回 true）。
#[test]
fn a_user_stop_leaves_no_stale_kill_registration() {
    let (mut session, _sessions, _run_dir) = spawn_long("ext-registry-stop");
    let pid = session.pid();

    session.stop().expect("停止应成功");
    let handle = session.finish().expect("收尾应成功");
    assert_eq!(handle.exit.exit_type, ExitType::Killed);

    assert!(
        !kill_registry::take(pid),
        "stop() 的登记必须在收尾时取走（pid 复用会误判后来的局）"
    );
}

/// 登记了、但进程自己先退：收尾时同样要取走，表里不留陈旧条目。
#[test]
fn a_registration_is_consumed_even_when_the_process_exits_by_itself() {
    let sessions = temp_sessions_root("ext-registry-self");
    let run_dir = temp_dir("ext-registry-self-run");
    let launcher = launcher(&sessions);
    let (request, _) = shell_request(&echo_script(), &run_dir);

    let session = launcher.spawn(&request).expect("spawn 应成功");
    let pid = session.pid();
    kill_registry::note(pid);

    let _handle = session.finish().expect("收尾应成功");
    assert!(!kill_registry::take(pid), "进程自己先退时，登记也不能残留");
}
