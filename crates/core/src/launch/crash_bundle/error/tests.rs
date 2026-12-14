//! K6c：五个构造点的 `Display` 逐字、`code()` 稳定、`args()` 语言中立。

use std::io;
use std::path::PathBuf;

use crate::setting::error::io_reason;

use super::BundleError;

fn boom() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "boom")
}

fn zip_reason() -> String {
    zip::result::ZipError::InvalidArchive("bad".into()).to_string()
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

fn assert_no_cjk(error: &BundleError) {
    for (name, value) in error.args() {
        assert!(
            !value.chars().any(is_cjk),
            "`{{{name}}}` 必须语言中立，实际含 CJK：{value:?}（{}）",
            error
        );
    }
}

#[test]
fn dir_display_code_and_args_stay_stable() {
    let error = BundleError::Dir {
        path: PathBuf::from("C:/logs"),
        source: boom(),
    };
    assert_no_cjk(&error);
    assert_eq!(error.to_string(), "建目录 C:/logs 失败：boom");
    assert_eq!(error.code(), "bundle.dir");
    assert_eq!(
        error.args(),
        vec![
            ("path", "C:/logs".to_string()),
            ("reason", "permission denied".to_string())
        ]
    );
}

#[test]
fn pack_display_code_and_args_stay_stable() {
    let error = BundleError::Pack {
        path: PathBuf::from("C:/logs/crash.zip"),
        source: boom(),
    };
    assert_no_cjk(&error);
    assert_eq!(error.to_string(), "建诊断包 C:/logs/crash.zip 失败：boom");
    assert_eq!(error.code(), "bundle.pack");
    assert_eq!(
        error.args(),
        vec![
            ("path", "C:/logs/crash.zip".to_string()),
            ("reason", "permission denied".to_string()),
        ]
    );
}

#[test]
fn finalize_display_code_and_args_stay_stable() {
    let error = BundleError::Finalize {
        reason: zip_reason(),
    };
    assert_eq!(
        error.to_string(),
        "收尾诊断包失败：invalid Zip archive: bad"
    );
    assert_no_cjk(&error);
    assert_eq!(error.code(), "bundle.finalize");
    assert_eq!(
        error.args(),
        vec![("reason", "invalid Zip archive: bad".to_string())]
    );
}

#[test]
fn entry_start_display_code_and_args_stay_stable() {
    let error = BundleError::EntryStart {
        entry: "game/latest.log".to_string(),
        reason: zip_reason(),
    };
    assert_eq!(
        error.to_string(),
        "写入 game/latest.log 失败：invalid Zip archive: bad"
    );
    assert_no_cjk(&error);
    assert_eq!(error.code(), "bundle.entry");
    assert_eq!(
        error.args(),
        vec![
            ("entry", "game/latest.log".to_string()),
            ("reason", "invalid Zip archive: bad".to_string()),
        ]
    );
}

#[test]
fn entry_write_display_code_and_args_stay_stable() {
    let error = BundleError::EntryWrite {
        entry: "manifest.txt".to_string(),
        source: boom(),
    };
    assert_no_cjk(&error);
    assert_eq!(error.to_string(), "写入 manifest.txt 失败：boom");
    assert_eq!(error.code(), "bundle.entry");
    assert_eq!(
        error.args(),
        vec![
            ("entry", "manifest.txt".to_string()),
            ("reason", "permission denied".to_string()),
        ]
    );
}

/// `{reason}` 不许拿 `io::Error` 的界面语言原文：同一条错误，`Display` 打 OS 原话，
/// `args()` 打 `kind`（`io_reason`）。这是英文界面上「一个字中文都没有」的前提。
#[test]
fn io_reason_is_neutral_while_display_keeps_the_os_text() {
    let source = io::Error::new(io::ErrorKind::PermissionDenied, "拒绝访问。 (os error 5)");
    assert_eq!(io_reason(&source), "permission denied");
    let error = BundleError::Dir {
        path: PathBuf::from("C:/logs"),
        source,
    };
    assert_eq!(
        error.args(),
        vec![
            ("path", "C:/logs".to_string()),
            ("reason", "permission denied".to_string()),
        ]
    );
    assert!(error.to_string().contains("拒绝访问。 (os error 5)"));
    assert_no_cjk(&error);
}

/// P2 复审：`ZipError::Io` 的内层 `io::Error` 也必须在 `{reason}` 里中立化。
///
/// `ZipError::Io` 的 `Display` 是 `i/o error: {e}`；直接 `to_string()` 在中文 Windows 上会把
/// 「拒绝访问。 (os error 5)」漏进英文界面。这里用真实的 OS errno 构造，断言 `args()` 等于
/// `io_reason` 且不含 CJK（先查 CJK：变异回 `to_string()` 时第一条就点名）。
#[test]
fn zip_io_error_reason_is_neutral() {
    let zip_error = zip::result::ZipError::Io(io::Error::from_raw_os_error(5));
    let neutral = match &zip_error {
        zip::result::ZipError::Io(source) => io_reason(source),
        _ => unreachable!("构造的是 Io"),
    };
    let error = BundleError::Finalize {
        reason: super::zip_reason(&zip_error),
    };
    assert_no_cjk(&error);
    assert_eq!(error.args(), vec![("reason", neutral)]);
}

/// M712：`{path}` 清洗后为空 ⇒ `bundle.path_missing`；含不可见字符的真实路径先清洗。
#[test]
fn path_missing_switches_the_effective_code_and_cleans_user_data() {
    let empty = BundleError::Dir {
        path: PathBuf::from("\u{202e}"),
        source: boom(),
    };
    assert_eq!(empty.code(), "bundle.dir", "语义码不动");
    assert_eq!(empty.effective_code(), BundleError::CODE_PATH_MISSING);
    assert_eq!(
        empty.args(),
        vec![("reason", "permission denied".to_string())],
        "空路径不交参数"
    );

    let cleaned = BundleError::Pack {
        path: PathBuf::from("C:/logs/a\u{200b}b.zip"),
        source: boom(),
    };
    assert_eq!(cleaned.effective_code(), "bundle.pack");
    assert_eq!(
        cleaned.args(),
        vec![
            ("path", "C:/logs/ab.zip".to_string()),
            ("reason", "permission denied".to_string()),
        ]
    );
}

/// M713：`{entry}` 清洗后为空 ⇒ `bundle.entry_missing`；非空时先清洗再进参数。
///
/// 变异：把 `effective_code()` 的 `EntryStart` / `EntryWrite` 臂删掉 ⇒ 前两条断言红；
/// 去掉 Cf 清洗 ⇒ 含 U+200B 的条目名被整条丢弃，`args` 断言红。
#[test]
fn entry_missing_switches_the_effective_code_and_cleans_user_data() {
    let empty = BundleError::EntryStart {
        entry: "\u{200b}".to_string(),
        reason: "invalid Zip archive: bad".to_string(),
    };
    assert_eq!(empty.code(), "bundle.entry", "语义码不动");
    assert_eq!(empty.effective_code(), BundleError::CODE_ENTRY_MISSING);
    assert_eq!(
        empty.args(),
        vec![("reason", "invalid Zip archive: bad".to_string())],
        "空 entry 不交参数"
    );

    let cleaned = BundleError::EntryWrite {
        entry: "game/la\u{200b}test.log".to_string(),
        source: boom(),
    };
    assert_eq!(cleaned.effective_code(), "bundle.entry");
    assert_eq!(
        cleaned.args(),
        vec![
            ("entry", "game/latest.log".to_string()),
            ("reason", "permission denied".to_string()),
        ]
    );
}
