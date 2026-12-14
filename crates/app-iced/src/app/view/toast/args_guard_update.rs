//! K6b / M714：自更新失败 17 条码 + 4 个缺参码的 **args 夹具**（`args_guard.rs` 已贴 400 行，照 K6a 单开）。
//!
//! 判据仍在 [`super::args_guard_extra`]：夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净。
//! 这里只有数据。夹具值只放模板真的会用的参数；`{path}` / `{url}` / `{version}` 是用户数据或
//! 用户机器上的路径，用 ASCII 样本——守卫抓的是「夹具与模板」，不是生产运行时的字符串。

use unlucky_core::update::UpdateErrorKind;
use unlucky_presenter::dto::{
    UPDATE_KEY_MISSING_CODE, UPDATE_PATH_MISSING_CODE, UPDATE_URL_MISSING_CODE,
    UPDATE_VERSION_MISSING_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/update_failure.rs` 的声明顺序）。
pub(crate) const UPDATE_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (
        UpdateErrorKind::InvalidVersion.as_str(),
        &[("version", "not-a-version")],
    ),
    (
        UpdateErrorKind::InvalidManifest.as_str(),
        &[("version", "0.2.3")],
    ),
    (
        UpdateErrorKind::ChannelMismatch.as_str(),
        &[("channel", "stable")],
    ),
    (
        UpdateErrorKind::SourceMissing.as_str(),
        &[("url", "https://example.com/stable.json")],
    ),
    (
        UpdateErrorKind::UnsupportedSource.as_str(),
        &[("url", "ftp://example.com/stable.json")],
    ),
    (
        UpdateErrorKind::Network.as_str(),
        &[
            ("url", "https://example.com/stable.json"),
            ("status", "503"),
        ],
    ),
    (
        UpdateErrorKind::Io.as_str(),
        &[("path", "D:/ULL/stage/unlucky-launcher.zip")],
    ),
    (
        UpdateErrorKind::DigestMismatch.as_str(),
        &[("path", "D:/ULL/stage/unlucky-launcher.zip")],
    ),
    (
        UpdateErrorKind::SizeMismatch.as_str(),
        &[("path", "D:/ULL/stage/unlucky-launcher.zip")],
    ),
    (UpdateErrorKind::SignatureMissing.as_str(), &[]),
    (UpdateErrorKind::SignatureMalformed.as_str(), &[]),
    (UpdateErrorKind::KeyringEmpty.as_str(), &[]),
    (
        UpdateErrorKind::SignatureUnknownKey.as_str(),
        &[("key", "key-2026a")],
    ),
    (
        UpdateErrorKind::SignatureInvalid.as_str(),
        &[("key", "key-2026a")],
    ),
    (
        UpdateErrorKind::LauncherMissing.as_str(),
        &[("path", "D:/ULL/stage/unlucky-launcher.zip")],
    ),
    (
        UpdateErrorKind::LauncherNotExecutable.as_str(),
        &[("path", "D:/ULL/stage/unlucky-launcher.zip")],
    ),
    (
        UpdateErrorKind::LauncherSizeMismatch.as_str(),
        &[("path", "D:/ULL/stage/unlucky-launcher.zip")],
    ),
    // M712：缺参码没有参数（模板不含占位符）。
    (UPDATE_PATH_MISSING_CODE, &[]),
    // M714：字段级缺参码同样没有参数（模板不含占位符）。
    (UPDATE_VERSION_MISSING_CODE, &[]),
    (UPDATE_URL_MISSING_CODE, &[]),
    (UPDATE_KEY_MISSING_CODE, &[]),
];
