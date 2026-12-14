//! M686：版本清单 / 加载器版本失败的稳定码 → 目录 `Key`。
//!
//! 码定义在 `unlucky_presenter::dto::versions_reasons`（字符串常量）；这里只负责「这个码用哪条
//! 译文」。段位与 `content::TABLE` / `install::TABLE` / `settings::TABLE` 同形，由父模块
//! [`super::table`] 串成一条序列。
//!
//! 旧的两条 `toast.versions.failed` / `toast.loader_versions.failed` 仍留在父模块的 [`super::TABLE`]
//! ——它们是**兜底**（类别映射不到时用，`{reason}` 收 core 的稳定码）。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    LOADER_VERSIONS_CONTENT_CODE, LOADER_VERSIONS_IO_CODE, LOADER_VERSIONS_NETWORK_CODE,
    LOADER_VERSIONS_NOT_FOUND_CODE, LOADER_VERSIONS_NO_GAME_VERSION_CODE,
    LOADER_VERSIONS_UNSUPPORTED_CODE, VERSION_LIST_CONTENT_CODE, VERSION_LIST_IO_CODE,
    VERSION_LIST_NETWORK_CODE,
};

/// 版本清单 / 加载器版本失败（M686）的接线表。
pub(super) const TABLE: &[(&str, Key)] = &[
    (
        VERSION_LIST_NETWORK_CODE,
        Key::ToastVersionListFailedNetwork,
    ),
    (
        VERSION_LIST_CONTENT_CODE,
        Key::ToastVersionListFailedContent,
    ),
    (VERSION_LIST_IO_CODE, Key::ToastVersionListFailedIo),
    (
        LOADER_VERSIONS_NETWORK_CODE,
        Key::ToastLoaderVersionsFailedNetwork,
    ),
    (
        LOADER_VERSIONS_CONTENT_CODE,
        Key::ToastLoaderVersionsFailedContent,
    ),
    (
        LOADER_VERSIONS_NOT_FOUND_CODE,
        Key::ToastLoaderVersionsFailedNotFound,
    ),
    (LOADER_VERSIONS_IO_CODE, Key::ToastLoaderVersionsFailedIo),
    (
        LOADER_VERSIONS_UNSUPPORTED_CODE,
        Key::ToastLoaderVersionsFailedUnsupported,
    ),
    (
        LOADER_VERSIONS_NO_GAME_VERSION_CODE,
        Key::ToastLoaderVersionsNoGameVersion,
    ),
];
