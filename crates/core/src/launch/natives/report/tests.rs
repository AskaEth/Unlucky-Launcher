//! M698：`NativesError` 的稳定码与语言中立参数，`Display` 逐字不动。

use std::io;
use std::path::PathBuf;

use super::NativesError;

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

fn assert_neutral(code: &str, args: &[(&'static str, String)]) {
    for (name, value) in args {
        assert!(name.is_ascii(), "{code} 的键 {name} 不是 ASCII 占位符名");
        assert!(!has_cjk(value), "{code} 的 {{{name}}} 里还有 CJK：{value}");
    }
}

fn samples() -> Vec<NativesError> {
    vec![
        NativesError::NoDir,
        NativesError::Io {
            op: "create_natives_dir",
            path: PathBuf::from("run/natives"),
            source: io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
        },
        NativesError::Zip {
            path: PathBuf::from("libraries/lwjgl.jar"),
            reason: "invalid Zip archive: Could not find EOCD".to_string(),
        },
    ]
}

#[test]
fn codes_are_stable() {
    let codes: Vec<&str> = samples().iter().map(NativesError::code).collect();
    assert_eq!(codes, vec!["natives.no_dir", "natives.io", "natives.zip"]);
}

#[test]
fn args_are_language_neutral() {
    for error in samples() {
        assert_neutral(error.code(), &error.args());
    }
    assert_eq!(
        NativesError::Zip {
            path: PathBuf::from("libraries/lwjgl.jar"),
            reason: "not a zip".to_string(),
        }
        .args(),
        vec![
            ("path", "libraries/lwjgl.jar".to_string()),
            ("reason", "not a zip".to_string()),
        ]
    );
}

#[test]
fn display_is_unchanged() {
    let cases = [
        (
            NativesError::NoDir,
            "natives 目录未配置（natives_dir 为空）",
        ),
        (
            NativesError::Io {
                op: "create_natives_dir",
                path: PathBuf::from("run/natives"),
                source: io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
            },
            "create_natives_dir 失败（run/natives）：denied",
        ),
        (
            NativesError::Zip {
                path: PathBuf::from("libraries/lwjgl.jar"),
                reason: "not a zip".to_string(),
            },
            "natives jar 无法作为 zip 打开（libraries/lwjgl.jar）：not a zip",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}

/// M712：`{path}` 清洗后为空 ⇒ 与启动链共用 `launch.path_missing`；真实路径先清洗再进参数。
#[test]
fn path_missing_switches_the_effective_code_and_cleans_user_data() {
    let empty = NativesError::Zip {
        path: PathBuf::from("\u{202e}"),
        reason: "bad zip".to_string(),
    };
    assert_eq!(empty.code(), "natives.zip", "语义码不动");
    assert_eq!(empty.effective_code(), NativesError::CODE_PATH_MISSING);
    assert_eq!(
        empty.args(),
        vec![("reason", "bad zip".to_string())],
        "空路径不交参数"
    );

    let cleaned = NativesError::Io {
        op: "extract",
        path: PathBuf::from("natives/a\u{200b}b.jar"),
        source: io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
    };
    assert_eq!(cleaned.effective_code(), "natives.io");
    assert!(
        cleaned
            .args()
            .iter()
            .any(|(name, value)| *name == "path" && value == "natives/ab.jar"),
        "Cf 被剥掉而不是整条丢弃：{:?}",
        cleaned.args()
    );
}
