//! M709：写失败的 `{reason}` 与 `Display` 的语言口径（从 `write/tests.rs` 拆出守 400 行）。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | [`the_three_named_write_failures_expose_stable_slugs`] | 三类可达判据的 `detail` 是 slug，中文只在 `prose` / `Display` |
//! | [`boundary_conflict_and_too_large_have_actionable_codes`] | 三类可操作文案各有独立的 `saves.write.*` 码，且 `Display` 逐字不变 |
//! | [`write_io_reason_is_neutral_while_display_keeps_the_os_text`] | IO 的 `detail` 走 `io_reason`，OS 本地化原文只留在 `prose` |

use std::path::Path;

use crate::game::saves::{SavesError, SavesWriteError, SavesWriteKind};

/// 三类可达判据的 `detail` 是稳定 slug；中文原因只留在 `prose` / `Display`。
///
/// 变异：把 `SavesWriteError::new` 的 `detail` 改回 `prose`（中文）⇒ 本用例每条都红。
#[test]
fn the_three_named_write_failures_expose_stable_slugs() {
    let path = Path::new("D:/ULL/run/saves/x");
    for (kind, code, slug, detail) in [
        (
            SavesWriteKind::SymbolicLink,
            SavesWriteError::CODE_SYMLINK,
            "symlink",
            "是符号链接（不跟随：跟下去就动到实例目录之外的东西了）",
        ),
        (
            SavesWriteKind::NotFound,
            SavesWriteError::CODE_NOT_FOUND,
            "not_found",
            "目录不存在",
        ),
        (
            SavesWriteKind::NotADirectory,
            SavesWriteError::CODE_NOT_DIR,
            "not_dir",
            "不是目录",
        ),
    ] {
        let error = SavesWriteError::new(path, kind, detail);
        assert_eq!(error.code(), code, "{kind:?}");
        assert_eq!(error.detail, slug, "{kind:?}");
        assert_eq!(
            error.args(),
            vec![
                ("path", "D:/ULL/run/saves/x".to_string()),
                ("reason", slug.to_string()),
            ],
            "{kind:?}"
        );
        assert_eq!(error.prose, detail, "prose 仍是人读原文");
        assert!(
            error.to_string().contains(detail),
            "Display 仍用 prose：{error}"
        );
    }
}

/// 三类可操作文案各有自己的码；`Display` 仍是旧句（`prose` 一字未动）。
///
/// 变异：把 `code()` 里任一新臂删回 `_ => CODE_FS` ⇒ 对应断言红。
#[test]
fn boundary_conflict_and_too_large_have_actionable_codes() {
    let path = Path::new("D:/ULL/run/saves/x");
    for (kind, code, slug, prose) in [
        (
            SavesWriteKind::Boundary,
            SavesWriteError::CODE_BOUNDARY,
            "boundary",
            "路径落在 saves/ 之外",
        ),
        (
            SavesWriteKind::Conflict,
            SavesWriteError::CODE_CONFLICT,
            "conflict",
            "同名世界已存在",
        ),
        (
            SavesWriteKind::TooLarge,
            SavesWriteError::CODE_TOO_LARGE,
            "too_large",
            "世界未压缩总量超过上限",
        ),
    ] {
        let error = SavesWriteError::new(path, kind, prose);
        assert_eq!(error.code(), code, "{kind:?}");
        assert_eq!(error.effective_code(), code, "{kind:?}");
        assert_eq!(error.detail, slug, "{kind:?}");
        assert_eq!(
            error.args(),
            vec![
                ("path", "D:/ULL/run/saves/x".to_string()),
                ("reason", slug.to_string()),
            ],
            "{kind:?}"
        );
        assert_eq!(
            error.to_string(),
            format!(
                "D:/ULL/run/saves/x（{}）：{prose}",
                super::super::kind_label(kind)
            ),
            "{kind:?} 的 Display 可见文本不许改"
        );
    }
}

/// 清洗后路径为空 ⇒ 换成缺参码，且 `args()` 不再输出 `path`。
#[test]
fn empty_path_switches_to_the_missing_path_code() {
    let error = SavesWriteError::new(
        Path::new(""),
        SavesWriteKind::Boundary,
        "落点目录需要绝对路径",
    );
    assert_eq!(error.code(), SavesWriteError::CODE_BOUNDARY);
    assert_eq!(error.effective_code(), SavesWriteError::CODE_PATH_MISSING);
    assert_eq!(
        error.args(),
        vec![("reason", "boundary".to_string())],
        "缺参码的模板不含 {{path}}，参数里也不该再输出它"
    );

    let invisible = SavesWriteError::new(
        Path::new("\u{200B}\u{202E}"),
        SavesWriteKind::Conflict,
        "同名冲突",
    );
    assert_eq!(
        invisible.effective_code(),
        SavesWriteError::CODE_PATH_MISSING,
        "只含不可见字符的路径清洗后也是空"
    );
    assert!(invisible.args().iter().all(|(name, _)| *name != "path"));
}

/// Cc / Cf 被剥掉，剩下的路径仍作为 `path` 参数（不整条丢弃）。
#[test]
fn control_characters_are_stripped_but_the_path_survives() {
    let error = SavesWriteError::new(
        Path::new("D:/a\u{200B}b"),
        SavesWriteKind::SymbolicLink,
        "是符号链接",
    );
    assert_eq!(
        error.args(),
        vec![
            ("path", "D:/ab".to_string()),
            ("reason", "symlink".to_string()),
        ],
        "U+200B 剥掉后应保留 D:/ab，且仍是原来的三类码"
    );
    assert_eq!(error.effective_code(), SavesWriteError::CODE_SYMLINK);
}

/// IO 失败的 `{reason}` 是 `io_reason`，OS 的本地化原文只留在 `prose` / `Display`。
#[test]
fn write_io_reason_is_neutral_while_display_keeps_the_os_text() {
    let source = std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "拒绝访问。 (os error 5)",
    );
    let error = SavesWriteError::io(Path::new("D:/ULL/run/saves"), &source);
    assert_eq!(error.code(), SavesError::CODE_FS);
    assert_eq!(error.detail, "permission denied");
    assert!(error.to_string().contains("拒绝访问。"), "Display 用 prose");
    assert!(
        error.args().iter().all(|(_, value)| !value.contains('拒')),
        "参数位不许带中文：{:?}",
        error.args()
    );
}
