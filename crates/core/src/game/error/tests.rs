//! M698：`GameError` 的稳定码与语言中立参数，`Display` 逐字不动。

use std::io;
use std::path::PathBuf;

use super::GameError;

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

fn samples() -> Vec<GameError> {
    vec![
        GameError::Json {
            context: "version_json".to_string(),
            source: serde_json::from_str::<i32>("not json").expect_err("这不是 i32"),
        },
        GameError::MissingVersionId,
        GameError::MissingParent {
            parent: "1.20.1".to_string(),
            required_by: "1.20.1-forge".to_string(),
        },
        GameError::CircularInheritance {
            chain: vec!["a".to_string(), "b".to_string(), "a".to_string()],
        },
        GameError::InvalidCoordinate {
            raw: "bad".to_string(),
            reason: "扩展名为空",
        },
        GameError::InvalidAssetHash {
            hash: "a".to_string(),
        },
        GameError::InvalidInstallPath {
            field: "jar",
            raw: "../x".to_string(),
            reason: "含 `..` 上跳",
        },
        GameError::Io {
            path: PathBuf::from("versions/1.20/1.20.json"),
            source: io::Error::new(io::ErrorKind::NotFound, "denied"),
        },
        GameError::DraftBusy,
        GameError::CustomIsolationWithoutDir {
            instance: "my-instance".to_string(),
        },
    ]
}

#[test]
fn codes_are_stable() {
    let codes: Vec<&str> = samples().iter().map(GameError::code).collect();
    assert_eq!(
        codes,
        vec![
            "game.json",
            "game.missing_version_id",
            "game.missing_parent",
            "game.circular_inheritance",
            "game.invalid_coordinate",
            "game.invalid_asset_hash",
            "game.invalid_install_path",
            "game.io",
            "game.draft_busy",
            "game.custom_isolation_without_dir",
        ]
    );
}

#[test]
fn args_are_language_neutral() {
    for error in samples() {
        assert_neutral(error.code(), &error.args());
    }
    let missing = GameError::MissingParent {
        parent: "1.20.1".to_string(),
        required_by: "1.20.1-forge".to_string(),
    };
    assert_eq!(
        missing.args(),
        vec![
            ("parent", "1.20.1".to_string()),
            ("required_by", "1.20.1-forge".to_string()),
        ]
    );
    let circular = GameError::CircularInheritance {
        chain: vec!["a".to_string(), "b".to_string(), "a".to_string()],
    };
    assert_eq!(circular.args(), vec![("chain", "a -> b -> a".to_string())]);
}

#[test]
fn display_is_unchanged() {
    let source = serde_json::from_str::<i32>("not json").expect_err("这不是 i32");
    let source_text = source.to_string();
    let json = GameError::Json {
        context: "version_json".to_string(),
        source,
    };
    assert_eq!(
        json.to_string(),
        format!("解析 version_json 失败: {source_text}")
    );

    let cases = [
        (GameError::MissingVersionId, "版本 JSON 缺少 id"),
        (
            GameError::MissingParent {
                parent: "1.20.1".to_string(),
                required_by: "1.20.1-forge".to_string(),
            },
            "版本 1.20.1-forge 继承的父版本 1.20.1 不存在（缺失前置版本）",
        ),
        (
            GameError::CircularInheritance {
                chain: vec!["a".to_string(), "b".to_string(), "a".to_string()],
            },
            "版本继承成环: a -> b -> a",
        ),
        (
            GameError::InvalidCoordinate {
                raw: "bad".to_string(),
                reason: "扩展名为空",
            },
            "Maven 坐标不合法（扩展名为空）: bad",
        ),
        (
            GameError::InvalidAssetHash {
                hash: "a".to_string(),
            },
            "资源哈希不合法（短于两个字符）: a",
        ),
        (
            GameError::InvalidInstallPath {
                field: "jar",
                raw: "../x".to_string(),
                reason: "含 `..` 上跳",
            },
            "安装落点不合法（jar：含 `..` 上跳）: \"../x\"",
        ),
        (
            GameError::Io {
                path: PathBuf::from("versions/1.20/1.20.json"),
                source: io::Error::new(io::ErrorKind::NotFound, "denied"),
            },
            "IO 失败 versions/1.20/1.20.json: denied",
        ),
        (GameError::DraftBusy, "已有草稿持有写权（单写者约束）"),
        (
            GameError::CustomIsolationWithoutDir {
                instance: String::new(),
            },
            "隔离档位为 custom，但没有指定自定义运行目录",
        ),
        (
            GameError::CustomIsolationWithoutDir {
                instance: "my-instance".to_string(),
            },
            "实例 my-instance 的隔离档位为 custom，但没有指定自定义运行目录",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}

/// M712：`game.io` 的 `{path}` 清洗后为空 ⇒ 启动链的缺参码（`launch.path_missing`）。
#[test]
fn io_path_missing_switches_the_effective_code_and_cleans_user_data() {
    let empty = GameError::Io {
        path: PathBuf::from("\u{200b}"),
        source: io::Error::new(io::ErrorKind::NotFound, "denied"),
    };
    assert_eq!(empty.code(), "game.io", "语义码不动");
    assert_eq!(empty.effective_code(), GameError::CODE_PATH_MISSING);
    assert!(
        empty.args().iter().all(|(name, _)| *name != "path"),
        "空路径不交参数：{:?}",
        empty.args()
    );

    let cleaned = GameError::Io {
        path: PathBuf::from("versions/1.20\u{200b}/1.20.json"),
        source: io::Error::new(io::ErrorKind::NotFound, "denied"),
    };
    assert_eq!(cleaned.effective_code(), "game.io");
    assert!(
        cleaned
            .args()
            .iter()
            .any(|(name, value)| *name == "path" && value == "versions/1.20/1.20.json"),
        "Cf 被剥掉而不是整条丢弃：{:?}",
        cleaned.args()
    );
}
