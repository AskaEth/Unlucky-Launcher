//! K6b：自更新失败的 **17 条码 → 目录 `Key`**（`UpdateErrorKind::as_str` 是唯一真源）。
//!
//! 与 [`super::launch_failure`] 同一做法：单独成表、挂进 [`super::table`] 链尾。认不出的码仍由
//! [`super::render_reason`] 退回 `prose` 并打一行日志。两个页面（提示条 / 设置页）共用这一条
//! 接线路，不各写一份码表。

use unlucky_core::update::UpdateErrorKind;
use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    UPDATE_KEY_MISSING_CODE, UPDATE_PATH_MISSING_CODE, UPDATE_URL_MISSING_CODE,
    UPDATE_VERSION_MISSING_CODE,
};

/// 自更新失败的码 → 目录 key（顺序 = `catalog/update_failure.rs` 的声明顺序）。
pub(super) const TABLE: &[(&str, Key)] = &[
    (
        UpdateErrorKind::InvalidVersion.as_str(),
        Key::UpdateFailureInvalidVersion,
    ),
    (
        UpdateErrorKind::InvalidManifest.as_str(),
        Key::UpdateFailureInvalidManifest,
    ),
    (
        UpdateErrorKind::ChannelMismatch.as_str(),
        Key::UpdateFailureChannelMismatch,
    ),
    (
        UpdateErrorKind::SourceMissing.as_str(),
        Key::UpdateFailureSourceMissing,
    ),
    (
        UpdateErrorKind::UnsupportedSource.as_str(),
        Key::UpdateFailureUnsupportedSource,
    ),
    (UpdateErrorKind::Network.as_str(), Key::UpdateFailureNetwork),
    (UpdateErrorKind::Io.as_str(), Key::UpdateFailureIo),
    (
        UpdateErrorKind::DigestMismatch.as_str(),
        Key::UpdateFailureDigestMismatch,
    ),
    (
        UpdateErrorKind::SizeMismatch.as_str(),
        Key::UpdateFailureSizeMismatch,
    ),
    (
        UpdateErrorKind::SignatureMissing.as_str(),
        Key::UpdateFailureSignatureMissing,
    ),
    (
        UpdateErrorKind::SignatureMalformed.as_str(),
        Key::UpdateFailureSignatureMalformed,
    ),
    (
        UpdateErrorKind::KeyringEmpty.as_str(),
        Key::UpdateFailureKeyringEmpty,
    ),
    (
        UpdateErrorKind::SignatureUnknownKey.as_str(),
        Key::UpdateFailureSignatureUnknownKey,
    ),
    (
        UpdateErrorKind::SignatureInvalid.as_str(),
        Key::UpdateFailureSignatureInvalid,
    ),
    (
        UpdateErrorKind::LauncherMissing.as_str(),
        Key::UpdateFailureLauncherMissing,
    ),
    (
        UpdateErrorKind::LauncherNotExecutable.as_str(),
        Key::UpdateFailureLauncherNotExecutable,
    ),
    (
        UpdateErrorKind::LauncherSizeMismatch.as_str(),
        Key::UpdateFailureLauncherSizeMismatch,
    ),
    // ── 缺参码（M712）：四条带 `{path}` 的模板清洗后为空时共用
    (UPDATE_PATH_MISSING_CODE, Key::UpdatePathMissing),
    // ── 字段级缺参码（M714）：`{version}` / `{url}` / `{key}` 清洗后为空
    (UPDATE_VERSION_MISSING_CODE, Key::UpdateVersionMissing),
    (UPDATE_URL_MISSING_CODE, Key::UpdateUrlMissing),
    (UPDATE_KEY_MISSING_CODE, Key::UpdateKeyMissing),
];
