//! 真进程夹具：用 shell 冒充 java（`pipeline_cases` / `external_kill_cases` 共用）。
//!
//! 这里只有「怎么起一个真进程」，断言留在各自的用例里。`spawn` 返回只代表子进程创建成功，
//! 不代表 shell 已经执行到长跑命令——需要「进程真的跑起来了」的用例用 [`wait_until_ready`]
//! 等 [`READY_MARKER`]，别靠 sleep 猜。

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
/// 用途见 [`wait_until_ready`]。
pub(super) const READY_MARKER: &str = "ready.marker";

pub(super) fn long_running_script(dir: &std::path::Path) -> String {
    #[cfg(windows)]
    let (file, body) = (
        dir.join("linger.bat"),
        "@echo off\r\necho ready>ready.marker\r\nping -n 30 127.0.0.1 >nul\r\n",
    );
    #[cfg(not(windows))]
    let (file, body) = (
        dir.join("linger.sh"),
        "#!/bin/sh\ntouch ready.marker\nsleep 30\n",
    );
    std::fs::write(&file, body).expect("写长跑脚本");
    file.display().to_string()
}

/// 有界轮询等就绪标记（脚本自己写，路径相对工作目录 = `run_dir`）。
///
/// 为什么等：`spawn` 返回只代表子进程创建成功，不代表 shell 已经执行到长跑命令。杀在这段
/// 窗口里时，`taskkill` 可能什么都没送达，`kill_registry` 也就没有登记；进程随后以 1 +
/// 零输出退出，D10 会把它判成「疑似被外部结束」。等标记出现，kill 面对的已经是一个**开始
/// 执行的**进程。
///
/// 抓得住：kill 不再落在「进程还没跑起来」的窗口里。
/// 抓不住：标记之后的失败（例如长跑子命令自己秒退并留下退出码 1）仍需用例自己判；超时
/// 视为夹具失败，不静默继续。
pub(super) fn wait_until_ready(dir: &std::path::Path) {
    let marker = dir.join(READY_MARKER);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !marker.exists() {
        assert!(
            Instant::now() < deadline,
            "长跑子进程 10s 内没写出就绪标记（{}）：夹具没跑起来，不能继续 kill",
            marker.display()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
