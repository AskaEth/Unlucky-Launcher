//! M686：`InstallError::code()` / `args()` 的加法（清单失败键化的 core 一侧）。
//!
//! 判据：码是 ASCII 稳定串；`args()` 只给语言中立的机器串；**`Display` 仍是旧中文原句**
//! （这条是本单「加法，不改老通道」的现场）。

use crate::download::{DownloadError, DownloadErrorKind};
use crate::game::install::{InstallError, InstallErrorKind};

#[test]
fn code_is_the_cli_kind_id() {
    let error = InstallError::new(InstallErrorKind::Network, "网络不可用");
    assert_eq!(error.code(), "install_network");
    assert_eq!(error.code(), error.kind().as_str());
}

#[test]
fn args_carry_the_neutral_code_not_the_chinese_display() {
    let error = InstallError::new(InstallErrorKind::Metadata, "版本清单不是 UTF-8");
    assert_eq!(
        error.args(),
        vec![("reason", "install_metadata".to_string())],
        "`{{reason}}` 只收稳定码；中文原话不许进参数位"
    );
    assert!(
        error.args().iter().all(|(_, value)| value.is_ascii()),
        "参数值必须语言中立（ASCII）"
    );
}

#[test]
fn display_stays_the_old_chinese_sentence() {
    let error = InstallError::new(InstallErrorKind::Io, "写缓存失败：磁盘满");
    assert_eq!(error.to_string(), "写缓存失败：磁盘满");
    assert_eq!(error.message(), "写缓存失败：磁盘满");
}

#[test]
fn a_download_failure_keeps_its_kind_in_the_code() {
    let error = InstallError::from(DownloadError::new(
        DownloadErrorKind::Timeout,
        "等响应头超时",
    ));
    assert_eq!(error.code(), "install_network");
    assert_eq!(error.args()[0], ("reason", "install_network".to_string()));
    assert!(
        error.args().contains(&("status", "timeout".to_string())),
        "`{{status}}` 收下载大类的稳定串：{:?}",
        error.args()
    );
}

#[test]
fn version_not_found_carries_the_version_id() {
    let error = InstallError::version_not_found("1.20.1");
    assert_eq!(error.code(), "install_version_not_found");
    assert!(
        error.args().contains(&("version", "1.20.1".to_string())),
        "{:?}",
        error.args()
    );
}

/// M714：`{version}` 被 `with_arg` 拒掉（空 / CJK）⇒ `effective_code()` 换缺参码；
/// `code()` 与 `Display` 一个字不动。
#[test]
fn a_non_neutral_version_switches_to_the_missing_code() {
    for id in ["版本一", ""] {
        let error = InstallError::version_not_found(id);
        assert_eq!(error.code(), "install_version_not_found", "语义码不动");
        assert_eq!(
            error.effective_code(),
            InstallError::CODE_VERSION_MISSING,
            "{id:?} 被拒后模板里的 {{version}} 必须换缺参码"
        );
        assert!(
            !error.args().iter().any(|(name, _)| *name == "version"),
            "{id:?}：{:?}",
            error.args()
        );
        assert!(
            error.to_string().contains(id),
            "Display 仍是带原始 id 的中文句：{error}"
        );
    }

    let named = InstallError::version_not_found("1.21.4");
    assert_eq!(named.effective_code(), "install_version_not_found");
    assert!(
        named.args().contains(&("version", "1.21.4".to_string())),
        "{:?}",
        named.args()
    );
}

/// 其余 `install_*` 模板不带占位符：`effective_code()` 必须仍等于语义码。
#[test]
fn other_install_kinds_keep_their_codes() {
    let io = InstallError::new(InstallErrorKind::Io, "写盘失败")
        .with_arg("path", "D:/游戏/暂存")
        .with_arg("version", "版本一");
    assert_eq!(io.effective_code(), "install_io");
    assert_eq!(io.code(), "install_io");
}

#[test]
fn a_chinese_user_path_is_allowed_but_a_chinese_diagnostic_is_dropped() {
    let error = InstallError::new(InstallErrorKind::Io, "写盘失败")
        .with_arg("path", "D:/游戏/暂存")
        .with_arg("status", "网络不可用")
        .with_arg("version", "");
    let args = error.args();
    assert!(
        args.contains(&("path", "D:/游戏/暂存".to_string())),
        "`path` 是用户数据，允许 CJK：{args:?}"
    );
    assert!(
        !args.iter().any(|(name, _)| *name == "status"),
        "诊断参数含 CJK 必须丢弃：{args:?}"
    );
    assert!(
        !args.iter().any(|(name, _)| *name == "version"),
        "空值必须丢弃：{args:?}"
    );
}
