//! M713：`{program}` / `{log_path}` 清洗后为空 ⇒ 各自的缺参码；非空时先清洗再进参数。
//!
//! 变异：把 `effective_code()` 的 `Spawn` / `Watchdog` 臂删掉 ⇒ 前两条断言红；去掉 Cf 清洗
//! ⇒ 含 U+200B 的 program / log_path 被整条丢弃，`args` 断言红。

use std::io;
use std::path::PathBuf;

use crate::launch::error::LaunchError;
use crate::setting::error::io_reason;

fn io_failure(kind: io::ErrorKind, message: &str) -> io::Error {
    io::Error::new(kind, message)
}

#[test]
fn field_missing_switches_spawn_and_watchdog_codes_and_cleans_user_data() {
    let spawn = LaunchError::Spawn {
        program: PathBuf::from("\u{200b}"),
        source: io_failure(io::ErrorKind::NotFound, "denied"),
    };
    assert_eq!(spawn.code(), "launch.spawn", "语义码不动");
    assert_eq!(spawn.effective_code(), LaunchError::CODE_PROGRAM_MISSING);
    assert_eq!(
        spawn.args(),
        vec![(
            "reason",
            io_reason(&io_failure(io::ErrorKind::NotFound, "denied"))
        )],
        "空 program 不交参数"
    );

    let spawn_cleaned = LaunchError::Spawn {
        program: PathBuf::from("C:/Ja\u{200b}va/bin/java.exe"),
        source: io_failure(io::ErrorKind::NotFound, "denied"),
    };
    assert_eq!(spawn_cleaned.effective_code(), "launch.spawn");
    assert_eq!(
        spawn_cleaned.args()[0],
        ("program", "C:/Java/bin/java.exe".to_string()),
        "Cf 被剥掉而不是整条丢弃"
    );

    let watchdog = LaunchError::Watchdog {
        pid: 7,
        reason: "startup_timeout",
        waited_ms: 1,
        limit_ms: 2,
        log_path: PathBuf::from("\u{202e}"),
    };
    assert_eq!(watchdog.code(), "launch.watchdog", "语义码不动");
    assert_eq!(watchdog.effective_code(), LaunchError::CODE_LOG_MISSING);
    assert!(
        watchdog.args().iter().all(|(key, _)| *key != "log_path"),
        "空 log_path 不交参数"
    );

    let watchdog_cleaned = LaunchError::Watchdog {
        pid: 7,
        reason: "startup_timeout",
        waited_ms: 1,
        limit_ms: 2,
        log_path: PathBuf::from("D:/a\u{200b}b/s.log"),
    };
    assert_eq!(watchdog_cleaned.effective_code(), "launch.watchdog");
    assert_eq!(
        watchdog_cleaned.args().last(),
        Some(&("log_path", "D:/ab/s.log".to_string())),
        "Cf 被剥掉而不是整条丢弃"
    );
}
