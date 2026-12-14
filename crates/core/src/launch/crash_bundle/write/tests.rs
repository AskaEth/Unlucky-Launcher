//! `write_entry` 的失败路径：`start_file` 的 `ZipError::Io` 必须中立化后进 `{reason}`。
//!
//! 为什么用只读文件：`ZipWriter<File>` 的签名不做泛型注入，而只读句柄上的 `write` 会稳定给出
//! 一条真实的 `io::Error`（Windows 是 access denied，Unix 是 bad fd），正好走到
//! `BundleError::EntryStart { reason: zip_reason(..) }`。

use std::io::Write;
use std::path::PathBuf;

use crate::setting::error::io_reason;

use super::write_entry;

fn temp_file() -> PathBuf {
    let path = std::env::temp_dir().join(format!("ull-m701-write-{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    std::fs::write(&path, b"x").expect("写夹具");
    path
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

#[test]
fn start_file_io_error_reason_is_neutral() {
    let path = temp_file();
    let original = std::fs::metadata(&path).expect("元数据").permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&path, readonly).expect("设只读");

    let mut probe = std::fs::File::open(&path).expect("只读句柄");
    let expected = match probe.write_all(b"x") {
        Err(error) => io_reason(&error),
        Ok(_) => panic!("只读文件上的写入必须失败"),
    };

    let file = std::fs::File::open(&path).expect("只读句柄");
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let error = write_entry(&mut zip, "manifest.txt", b"x", options)
        .expect_err("只读文件上的 start_file 必须失败");

    assert_eq!(error.code(), "bundle.entry");
    for (name, value) in error.args() {
        assert!(
            !value.chars().any(is_cjk),
            "`{{{name}}}` 必须语言中立，实际含 CJK：{value:?}（{error}）"
        );
    }
    assert_eq!(
        error.args(),
        vec![("entry", "manifest.txt".to_string()), ("reason", expected),]
    );

    std::fs::set_permissions(&path, original).expect("恢复权限");
    let _ = std::fs::remove_file(&path);
}
