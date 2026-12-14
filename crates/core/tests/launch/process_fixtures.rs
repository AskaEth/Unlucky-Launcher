//! 真进程夹具：用 shell 冒充 java（`pipeline_cases` / `external_kill_cases` 共用）。
//!
//! 这里只有「怎么起一个真进程」，断言留在各自的用例里。`spawn` 返回只代表子进程创建成功，
//! 不代表 shell 已经执行到长跑命令——需要「进程真的跑起来了」的用例用 [`wait_until_ready`]
//! 等 [`READY_MARKER`]，别靠 sleep 猜。

use std::path::Path;
use std::time::{Duration, Instant};

use crate::prelude::*;

/// 用 shell 冒充 java：只为验证管线，不验证 JVM 语义。
pub(super) fn shell_request(
    script: &str,
    run_dir: &std::path::Path,
) -> (LaunchRequest, LaunchRequest) {
    let (mut request, ctx) = legacy_forge_request();
    let _ = ctx;
    #[cfg(windows)]
    {
        request.wrapper = vec!["cmd".to_string(), "/C".to_string(), script.to_string()];
    }
    #[cfg(not(windows))]
    {
        request.wrapper = vec!["/bin/sh".to_string(), "-c".to_string(), script.to_string()];
    }
    request.java = JavaSelection::new("fake-java", 17, 64);
    request.manifest.legacy_arguments = None;
    request.dirs.game_dir = run_dir.to_path_buf();
    // natives 解压是管线第 6 段，会真写盘——指到临时目录，绝不碰 `C:/mc`。
    request.dirs.natives_dir = run_dir.join("natives");
    request.user.jvm = Vec::new();
    request.user.game = Vec::new();
    (request.clone(), request)
}

pub(super) fn echo_script() -> String {
    // 命令里带上 access_token 明文，用来验证“落盘前脱敏”。
    #[cfg(windows)]
    {
        "echo LWJGL Version: 3.3.1 SECRET-TOKEN-123456".to_string()
    }
    #[cfg(not(windows))]
    {
        "echo 'LWJGL Version: 3.3.1 SECRET-TOKEN-123456'".to_string()
    }
}

/// 子进程就绪标记的文件名：`long_running_script` 的脚本执行到第一行之后立刻建它。
///
/// 脚本里写的是 `run_dir/<这个名字>` 的**绝对路径**，`wait_until_ready` 等的是同一个路径，
/// 所以与子进程的 cwd 无关。
pub(super) const READY_MARKER: &str = "ready.marker";

pub(super) fn long_running_script(dir: &std::path::Path) -> String {
    let marker = dir.join(READY_MARKER);
    #[cfg(windows)]
    let (file, body) = (
        dir.join("linger.bat"),
        format!(
            "@echo off\r\necho ready>\"{}\"\r\nping -n 30 127.0.0.1 >nul\r\n",
            marker.display()
        ),
    );
    #[cfg(not(windows))]
    let (file, body) = (
        dir.join("linger.sh"),
        format!("#!/bin/sh\ntouch {}\nsleep 30\n", single_quote(&marker)),
    );
    std::fs::write(&file, body).expect("写长跑脚本");
    // `shell_request` 的 unix 分支是 `sh -c <脚本路径>`：路径本身会被 exec，没有执行位就是
    // `Permission denied`（退出 126），脚本一行都跑不到。Windows 的 `cmd /C <bat>` 不看位。
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(&file)
            .expect("读长跑脚本元数据")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&file, permissions).expect("给长跑脚本加执行位");
    }
    file.display().to_string()
}

/// POSIX 单引号转义（路径里出现 `'` 时也能安全落进脚本）。
#[cfg(not(windows))]
fn single_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', r"'\''"))
}

/// 有界轮询等就绪标记（脚本自己写，绝对路径）。
///
/// 为什么等：`spawn` 返回只代表子进程创建成功，不代表 shell 已经执行到长跑命令。杀在这段
/// 窗口里时，`taskkill` 可能什么都没送达，`kill_registry` 也就没有登记；进程随后以 1 +
/// 零输出退出，D10 会把它判成「疑似被外部结束」。等标记出现，kill 面对的已经是一个**开始
/// 执行的**进程。
///
/// 抓得住：kill 不再落在「进程还没跑起来」的窗口里。
/// 抓不住：标记之后的失败（例如长跑子命令自己秒退并留下退出码 1）仍需用例自己判；超时
/// 视为夹具失败，不静默继续。
///
/// 超时信息带上 `run_dir`、脚本路径与内容、会话日志路径与末 20 行——cwd 不对、没有执行位、
/// shell 根本没起来，都能一眼分开。
pub(super) fn wait_until_ready(run_dir: &Path, script: &Path, log_path: &Path) {
    let marker = run_dir.join(READY_MARKER);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !marker.exists() {
        assert!(
            Instant::now() < deadline,
            "长跑子进程 10s 内没写出就绪标记。\n  run_dir: {}\n  marker: {}\n  脚本: {}\n  --- 脚本内容 ---\n{}\n  --- 子进程日志：{}（末 20 行）---\n{}",
            run_dir.display(),
            marker.display(),
            script.display(),
            read_text(script),
            log_path.display(),
            tail_lines(log_path, 20)
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|err| format!("<读不到：{err}>"))
}

fn tail_lines(path: &Path, limit: usize) -> String {
    let text = read_text(path);
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return "<空或读不到>".to_string();
    }
    lines[lines.len().saturating_sub(limit)..].join("\n")
}
