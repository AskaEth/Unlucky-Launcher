//! M698：`AssemblyError` / `LaunchError` 的稳定码与语言中立参数，以及 `Display` 一字不改。
//!
//! 第三列是**改前 `Display` 的原句**（从 base 版本逐字抄来），不是从实现导出的：中文被顺手
//! 改一个字、`: ` 写成 `：` 之类都会当场红。
//!
//! 会话侧的 `error_code` 与 [`AssemblyError::code`] 共用同一份词表：这里直接拿
//! `session_payload::assembly_failed` 的输出对短 slug，两边漂移就红。

use std::io;
use std::path::PathBuf;

use crate::launch::error::{AssemblyError, LaunchError, MissingComponent};
use crate::launch::session_payload;
use crate::setting::error::io_reason;

fn io_failure(kind: io::ErrorKind, message: &str) -> io::Error {
    io::Error::new(kind, message)
}

/// CJK：汉字 / 假名 / 全角标点（与 `packaging/check_cjk_literals.py` 同一段）。
fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

/// 通用断言：键与值都必须是 ASCII，值里不得有 CJK。
fn assert_neutral(code: &str, args: &[(&'static str, String)]) {
    for (name, value) in args {
        assert!(name.is_ascii(), "{code} 的键 {name} 不是 ASCII 占位符名");
        assert!(!has_cjk(value), "{code} 的 {{{name}}} 里还有 CJK：{value}");
    }
}

fn assembly_samples() -> Vec<AssemblyError> {
    vec![
        AssemblyError::MissingMainClass,
        AssemblyError::EmptyClasspath,
        AssemblyError::EmptyJavaPath,
        AssemblyError::MissingComponents(vec![
            MissingComponent::named("org.lwjgl:lwjgl:3.3.1"),
            MissingComponent::at_path("net.minecraft:client", "libraries/client.jar"),
        ]),
        AssemblyError::MalformedArgument {
            entry: "--foo=".to_string(),
            reason: "entry is empty",
        },
        AssemblyError::NativesExtraction {
            message: "jar is not a zip".to_string(),
        },
    ]
}

fn launch_samples() -> Vec<LaunchError> {
    vec![
        LaunchError::Assembly(AssemblyError::MissingMainClass),
        LaunchError::Io {
            op: "read_argfile",
            path: PathBuf::from("sessions/a.jsonl"),
            source: io_failure(io::ErrorKind::NotFound, "denied"),
        },
        LaunchError::Spawn {
            program: PathBuf::from("java"),
            source: io_failure(io::ErrorKind::NotFound, "no java"),
        },
        LaunchError::Session {
            path: PathBuf::from("sessions/a.jsonl"),
            reason: "expected value".to_string(),
        },
        LaunchError::Kill {
            pid: 4242,
            source: io_failure(io::ErrorKind::Other, "still running"),
        },
        LaunchError::Watchdog {
            pid: 4242,
            reason: "startup_timeout",
            waited_ms: 5000,
            limit_ms: 12000,
            log_path: PathBuf::from("sessions/a.jsonl"),
        },
        LaunchError::Watchdog {
            pid: 7,
            reason: "shutdown_timeout",
            waited_ms: 3000,
            limit_ms: 3000,
            log_path: PathBuf::from("sessions/b.jsonl"),
        },
    ]
}

#[test]
fn assembly_codes_are_stable() {
    let codes: Vec<&str> = assembly_samples().iter().map(AssemblyError::code).collect();
    assert_eq!(
        codes,
        vec![
            "launch.assembly.missing_main_class",
            "launch.assembly.empty_classpath",
            "launch.assembly.empty_java_path",
            "launch.assembly.missing_components",
            "launch.assembly.malformed_argument",
            "launch.assembly.natives_extraction",
        ]
    );
}

#[test]
fn assembly_args_are_language_neutral() {
    for error in assembly_samples() {
        assert_neutral(error.code(), &error.args());
    }
    let missing = AssemblyError::MissingComponents(vec![
        MissingComponent::named("org.lwjgl:lwjgl:3.3.1"),
        MissingComponent::named("net.minecraft:client"),
    ]);
    assert_eq!(
        missing.args(),
        vec![
            ("count", "2".to_string()),
            (
                "components",
                "org.lwjgl:lwjgl:3.3.1; net.minecraft:client".to_string()
            ),
        ]
    );
}

#[test]
fn assembly_display_is_unchanged() {
    let cases = [
        (
            AssemblyError::MissingMainClass,
            "版本清单缺少主类（mainClass）",
        ),
        (
            AssemblyError::EmptyClasspath,
            "classpath 为空：没有任何库或主 jar",
        ),
        (AssemblyError::EmptyJavaPath, "Java 可执行文件路径为空"),
        (
            AssemblyError::MissingComponents(vec![
                MissingComponent::named("org.lwjgl:lwjgl:3.3.1"),
                MissingComponent::at_path("net.minecraft:client", "libraries/client.jar"),
            ]),
            "组件缺失 2 项; org.lwjgl:lwjgl:3.3.1; net.minecraft:client",
        ),
        (
            AssemblyError::MalformedArgument {
                entry: "--foo=".to_string(),
                reason: "entry is empty",
            },
            "参数畸形（entry is empty）：--foo=",
        ),
        (
            AssemblyError::NativesExtraction {
                message: "jar is not a zip".to_string(),
            },
            "natives 解压失败：jar is not a zip",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}

/// 非组装失败折进 `MalformedArgument` 的那条：`Display` 原样保留，`args()` 两边都不交
/// （`entry` 是 `LaunchError` 的中文 `Display`，`reason` 是中文说明）。
#[test]
fn wrapped_assembly_error_keeps_display_but_gives_no_cjk_args() {
    let error = AssemblyError::MalformedArgument {
        entry: "启动进程失败（java）：no java".to_string(),
        reason: "非组装类失败",
    };
    assert_eq!(
        error.to_string(),
        "参数畸形（非组装类失败）：启动进程失败（java）：no java"
    );
    assert!(
        error.args().is_empty(),
        "包装路径不能把中文 Display 当参数：{:?}",
        error.args()
    );
}

#[test]
fn launch_codes_are_stable() {
    let codes: Vec<&str> = launch_samples().iter().map(LaunchError::code).collect();
    assert_eq!(
        codes,
        vec![
            "launch.assembly.missing_main_class",
            "launch.io",
            "launch.spawn",
            "launch.session",
            "launch.kill",
            "launch.watchdog",
            "launch.watchdog",
        ]
    );
}

#[test]
fn launch_args_are_language_neutral() {
    for error in launch_samples() {
        assert_neutral(error.code(), &error.args());
    }
}

#[test]
fn watchdog_args_carry_the_whole_scene() {
    let error = LaunchError::Watchdog {
        pid: 4242,
        reason: "startup_timeout",
        waited_ms: 5000,
        limit_ms: 12000,
        log_path: PathBuf::from("sessions/a.jsonl"),
    };
    assert_eq!(
        error.args(),
        vec![
            ("pid", "4242".to_string()),
            ("reason", "startup_timeout".to_string()),
            ("waited_ms", "5000".to_string()),
            ("limit_ms", "12000".to_string()),
            ("log_path", "sessions/a.jsonl".to_string()),
        ]
    );
}

#[test]
fn launch_display_is_unchanged() {
    let cases = [
        (
            LaunchError::Assembly(AssemblyError::MissingMainClass),
            "命令行组装失败：版本清单缺少主类（mainClass）",
        ),
        (
            LaunchError::Io {
                op: "read_argfile",
                path: PathBuf::from("sessions/a.jsonl"),
                source: io_failure(io::ErrorKind::NotFound, "denied"),
            },
            "read_argfile 失败（sessions/a.jsonl）：denied",
        ),
        (
            LaunchError::Spawn {
                program: PathBuf::from("java"),
                source: io_failure(io::ErrorKind::NotFound, "no java"),
            },
            "启动进程失败（java）：no java",
        ),
        (
            LaunchError::Session {
                path: PathBuf::from("sessions/a.jsonl"),
                reason: "expected value".to_string(),
            },
            "会话事件流错误（sessions/a.jsonl）：expected value",
        ),
        (
            LaunchError::Kill {
                pid: 4242,
                source: io_failure(io::ErrorKind::Other, "still running"),
            },
            "结束进程树失败（pid 4242）：still running",
        ),
        (
            LaunchError::Watchdog {
                pid: 4242,
                reason: "startup_timeout",
                waited_ms: 5000,
                limit_ms: 12000,
                log_path: PathBuf::from("sessions/a.jsonl"),
            },
            "启动后一直没有任何日志、也没出现游戏窗口：等了 5s（上限 12s）就停止等待了。进程 4242 仍在运行、没有被结束（可能只是加载得慢，也可能真卡住了）；事件流见 sessions/a.jsonl。放宽上限：设环境变量 ULL_LAUNCH_STARTUP_TIMEOUT_SECS / ULL_LAUNCH_SHUTDOWN_GRACE_SECS（秒，0 = 不限）",
        ),
        (
            LaunchError::Watchdog {
                pid: 7,
                reason: "shutdown_timeout",
                waited_ms: 3000,
                limit_ms: 3000,
                log_path: PathBuf::from("sessions/b.jsonl"),
            },
            "游戏已开始关闭但一直没退出：等了 3s（上限 3s）就停止等待了。进程 7 仍在运行、没有被结束（可能只是加载得慢，也可能真卡住了）；事件流见 sessions/b.jsonl。放宽上限：设环境变量 ULL_LAUNCH_STARTUP_TIMEOUT_SECS / ULL_LAUNCH_SHUTDOWN_GRACE_SECS（秒，0 = 不限）",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}

#[test]
fn session_payload_slugs_match_code_tails() {
    let expected = [
        "missing_main_class",
        "empty_classpath",
        "empty_java_path",
        "missing_components",
        "malformed_argument",
        "natives_extraction",
    ];
    for (error, slug) in assembly_samples().iter().zip(expected) {
        let payload = session_payload::assembly_failed(error);
        assert_eq!(payload["error_code"].as_str(), Some(slug));
        assert_eq!(
            error.code().rsplit_once('.').map(|(_, tail)| tail),
            Some(slug)
        );
    }
}

/// M712：`{path}` 清洗后为空 ⇒ `effective_code()` 换缺参码；含不可见字符的真实路径先清洗再进参数。
///
/// 变异：把 `effective_code()` 改回 `code()` ⇒ 前两条断言红；去掉 Cf 清洗 ⇒ 含 U+200B 的路径
/// 整条被丢，`args` 断言红。
#[test]
fn path_missing_switches_the_effective_code_and_cleans_user_data() {
    let empty = LaunchError::Io {
        op: "create_session",
        path: PathBuf::from("\u{202e}"),
        source: io_failure(io::ErrorKind::NotFound, "denied"),
    };
    assert_eq!(empty.code(), "launch.io", "语义码不动");
    assert_eq!(empty.effective_code(), LaunchError::CODE_PATH_MISSING);
    assert_eq!(
        empty.args(),
        vec![
            ("op", "create_session".to_string()),
            (
                "reason",
                io_reason(&io_failure(io::ErrorKind::NotFound, "denied"))
            ),
        ],
        "空路径不交参数（模板不留占位符）"
    );

    let cleaned = LaunchError::Session {
        path: PathBuf::from("D:/a\u{200b}b/s.log"),
        reason: "expected value".to_string(),
    };
    assert_eq!(cleaned.effective_code(), "launch.session");
    assert_eq!(
        cleaned.args(),
        vec![
            ("path", "D:/ab/s.log".to_string()),
            ("reason", "expected value".to_string()),
        ],
        "Cf 被剥掉而不是整条丢弃"
    );
}

// M713：字段级缺参（`{program}` / `{log_path}`）单开一文件（本文件已贴 400 行）。
#[path = "tests/field_missing.rs"]
mod field_missing;
