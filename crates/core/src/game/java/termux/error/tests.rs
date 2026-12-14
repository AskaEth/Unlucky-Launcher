//! M700：`TermuxError` 的码 / 参数 / `Display`（旧 `String` 逐字）。
//!
//! 变异证明：把 `TermuxError::apt_exit` 里的 `TermuxErrorKind::AptExit` 换成 `Apt`
//! ⇒ 码字面量断言 red；把 `with_arg` 的中立过滤删掉（直接 push）⇒ `args` 含 CJK 的断言 red。

use std::io;
use std::path::Path;

use super::super::TermuxError;
use super::TermuxErrorKind;
use crate::game::java::error::JavaError;
use crate::update::neutral::is_cjk;

fn io_error(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, message)
}

/// `Display` 与旧 `String` 逐字相同（每个构造点一条）。
#[test]
fn display_keeps_the_old_sentences_verbatim() {
    let error = io_error("not found");
    assert_eq!(
        TermuxError::unsupported_major(8).to_string(),
        "Termux 主源没有 Java 8（只有 17 / 21 / 25）"
    );
    assert_eq!(
        TermuxError::not_termux().to_string(),
        "termux 源只在 Termux 里可用"
    );
    assert_eq!(
        TermuxError::workspace(Path::new("/x/tmp"), &error).to_string(),
        "建 Termux 安装临时目录失败（/x/tmp）：not found"
    );
    assert_eq!(
        TermuxError::task("join failed").to_string(),
        "Termux 安装任务没能完成：join failed"
    );
    assert_eq!(
        TermuxError::sources_write(Path::new("/x/sources.list"), &error).to_string(),
        "写 sources.list 失败：not found"
    );
    assert_eq!(
        TermuxError::tmp_dir(Path::new("/x/lists"), &error).to_string(),
        "建临时目录失败：not found"
    );
    assert_eq!(
        TermuxError::apt(Path::new("/x/bin/apt-get"), &error).to_string(),
        "执行 /x/bin/apt-get 失败：not found"
    );
    assert_eq!(
        TermuxError::apt_exit("install", Some(100), "E: broken").to_string(),
        "apt-get install 退出 100：E: broken"
    );
    assert_eq!(
        TermuxError::install(&["a：b".to_string()]).to_string(),
        "Termux 包安装失败（试过 4 个镜像）：a：b"
    );
}

/// 码是稳定字面量；参数只放机器事实。
#[test]
fn codes_are_stable_and_args_are_language_neutral() {
    let error = io_error("not found");
    let cases = [
        (
            TermuxError::unsupported_major(8),
            "termux.unsupported_major",
        ),
        (TermuxError::not_termux(), "termux.not_termux"),
        (
            TermuxError::workspace(Path::new("/x/tmp"), &error),
            "termux.workspace",
        ),
        (TermuxError::task("join failed"), "termux.task"),
        (
            TermuxError::sources_write(Path::new("/x/sources.list"), &error),
            "termux.sources_write",
        ),
        (
            TermuxError::tmp_dir(Path::new("/x/lists"), &error),
            "termux.tmp_dir",
        ),
        (
            TermuxError::apt(Path::new("/x/bin/apt-get"), &error),
            "termux.apt",
        ),
        (
            TermuxError::apt_exit("install", Some(100), "E: broken"),
            "termux.apt_exit",
        ),
        (TermuxError::install(&[]), "termux.install"),
    ];
    for (error, expected) in cases {
        assert_eq!(error.code(), expected);
        assert!(error.code().is_ascii(), "码必须是 ASCII：{}", error.code());
        assert!(
            error
                .args()
                .iter()
                .all(|(_, value)| !value.chars().any(is_cjk)),
            "参数里不许有 CJK：{:?}",
            error.args()
        );
    }

    assert_eq!(
        TermuxError::unsupported_major(8).args(),
        vec![("major", "8".to_string())]
    );
    assert_eq!(
        TermuxError::sources_write(Path::new("/x/sources.list"), &error).args(),
        vec![("path", "/x/sources.list".to_string())]
    );
    assert_eq!(
        TermuxError::tmp_dir(Path::new("/x/lists"), &error).args(),
        vec![("dir", "/x/lists".to_string())]
    );
    assert_eq!(
        TermuxError::apt_exit("install", Some(100), "E: broken").args(),
        vec![("status", "100".to_string())]
    );
}

/// CJK 值进不了参数（`with_arg` 的白名单 + 中立判据）。
#[test]
fn cjk_values_are_dropped_from_args() {
    let error = TermuxError::new(TermuxErrorKind::Apt, "x")
        .with_arg("dir", "/临时目录")
        .with_arg("note", "/x");
    assert!(error.args().is_empty(), "{:?}", error.args());
}

/// 转成 `JavaError` 时原句、提示与参数都保留（`termux_install` 的 `chain.failed` 于是逐字不变）。
#[test]
fn conversion_to_java_error_keeps_sentence_hint_and_args() {
    let termux = TermuxError::apt_exit("install", Some(100), "E: broken");
    let java: JavaError = termux.clone().into();
    assert_eq!(java.to_string(), termux.to_string());
    assert_eq!(java.code(), "java_network");
    assert_eq!(java.args(), vec![("status", "100".to_string())]);

    let unsupported: JavaError = TermuxError::unsupported_major(8).into();
    assert_eq!(unsupported.code(), "java_unsupported");
    assert_eq!(
        unsupported.hint(),
        Some("`pkg search openjdk` 看可用包；其它大版本请用归档发行版")
    );
    assert_eq!(unsupported.args(), vec![("major", "8".to_string())]);
}
