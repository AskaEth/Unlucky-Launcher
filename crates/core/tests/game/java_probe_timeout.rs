//! M615：`java -version` **主路径**上的探测预算。
//!
//! 以前只有 `manual` / `staged` 两条扫描路径走 `proc::run_with_timeout`；发现源（托管目录 /
//! `JAVA_HOME` / `PATH` / 标准安装位置）走的是 [`probe::probe`]，也就是「等到底」的 `Command::output()`。
//! 一个挂死的 `java.exe`（网络盘、假死 JVM）因此能让「点启动」永久卡在探测上。
//!
//! 这组用例用**可控的假子进程**（`.cmd` / `sh` 脚本），不碰真 java：
//!
//! | 用例 | 判据 |
//! | --- | --- |
//! | [`a_slow_java_is_cut_off_by_the_probe_budget`] | 慢子进程（约 11 秒）在 `PROBE_TIMEOUT`（8 秒）后被杀，结论是「版本未知」而不是等它自己答话 |
//!
//! 为什么先跑一个**立刻答话**的假 java：`.cmd` 能不能被 `Command` 直接起起来是平台/工具链事实，
//! 起不来时 `probe` 也会返回「版本未知」——不先证明假子进程真的会跑，下面那条会**空跑也绿**。
//!
//! 变异证明（①）：把 [`probe::probe`] 改回 `quiet(binary).arg("-version").output()` ⇒ 慢子进程答完话才
//! 返回（约 11 秒）⇒ 红在 `assert!(runtime.major.is_none())`（它变成了 `Some(21)`），
//! 紧接着 `elapsed < 10s` 那条也红。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use unlucky_core::game::java::probe::{self, JavaOrigin};
use unlucky_core::game::java::proc::PROBE_TIMEOUT;

use crate::helpers::TempDir;

/// 假子进程睡多久：**必须**明显长于生产预算（`PROBE_TIMEOUT` = 8 秒），这样「等到底」会超时、
/// 「有预算」会在 8 秒处返回；两边都留出足够余量，不靠调度速度卡线。
const HANG_SECONDS: u32 = 11;

/// 一个「过一会儿才答话」的假 java：先睡 `HANG_SECONDS`，再把版本行打到 stderr。
///
/// stderr 是照 `java -version` 的真实形态选的：真实 JVM 把版本行打在 stderr 上。
fn slow_java(dir: &Path) -> PathBuf {
    #[cfg(windows)]
    let (file, body) = (
        dir.join("slow-java.cmd"),
        format!(
            "@echo off\r\nping -n {} 127.0.0.1 >nul\r\necho openjdk version \"21.0.13\" 2026-01-20 1>&2\r\n",
            // ping 每两跳之间隔 1 秒：`-n N` 约睡 N-1 秒。
            HANG_SECONDS + 1
        ),
    );
    #[cfg(not(windows))]
    let (file, body) = (
        dir.join("slow-java"),
        format!(
            "#!/bin/sh\nsleep {HANG_SECONDS}\necho 'openjdk version \"21.0.13\" 2026-01-20' >&2\n"
        ),
    );
    write_executable(&file, body.as_str());
    file
}

/// 一个立刻答话的假 java（只用于证明「假子进程在这台机器上真的跑得起来」）。
fn quick_java(dir: &Path) -> PathBuf {
    #[cfg(windows)]
    let (file, body) = (
        dir.join("quick-java.cmd"),
        "@echo off\r\necho openjdk version \"21.0.13\" 2026-01-20 1>&2\r\n",
    );
    #[cfg(not(windows))]
    let (file, body) = (
        dir.join("quick-java"),
        "#!/bin/sh\necho 'openjdk version \"21.0.13\" 2026-01-20' >&2\n",
    );
    write_executable(&file, body);
    file
}

fn write_executable(path: &Path, body: &str) {
    std::fs::write(path, body).expect("写假子进程脚本");
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .expect("chmod 假子进程");
    }
}

#[test]
fn a_slow_java_is_cut_off_by_the_probe_budget() {
    let dir = TempDir::new("java-probe-budget");

    // ① 假子进程真的跑得起来（否则下面全是空跑：spawn 失败时 probe 同样返回「版本未知」）。
    let quick = probe::probe(&quick_java(dir.path()), JavaOrigin::System);
    assert_eq!(
        quick.major,
        Some(21),
        "假 java 没被 `probe` 跑起来：本机不能直接起这个脚本，用例的结论不成立"
    );

    // ② 慢子进程：有预算 ⇒ 到点杀掉、结论是「版本未知」；没有预算 ⇒ 它会答完话（约 11 秒）。
    let binary = slow_java(dir.path());
    let started = Instant::now();
    let runtime = probe::probe(&binary, JavaOrigin::System);
    let elapsed = started.elapsed();

    assert!(
        runtime.major.is_none(),
        "预算耗尽时不能拿子进程晚到的输出当结论：major = {:?}",
        runtime.major
    );
    assert!(
        runtime.version.is_none(),
        "预算耗尽的探测不该留下版本行：{:?}",
        runtime.version
    );
    assert!(
        elapsed < Duration::from_secs(10),
        "挂死的子进程必须被预算截断（预算 {} 秒，实际等了 {elapsed:?}）",
        PROBE_TIMEOUT.as_secs()
    );
}
