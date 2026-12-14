//! M686：版本清单 / 加载器版本失败的 args 夹具（9 条码）。
//!
//! 判据仍在 [`super::args_guard_extra`]（夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净）；
//! 这里只有数据。`{kind}` 是品牌名（ASCII），`{version}` 是原版版本号（用户数据白名单里的第 7 条，
//! 这里仍写 ASCII 以证明它不靠开白才绿）。
//!
//! 两条**兜底码**（`toast.versions.failed` / `toast.loader_versions.failed`）的夹具仍住在
//! [`super::args_guard`]：它们的 `{reason}` 是「中文塞 args」的老现场，反例见
//! `args_guard_extra::a_chinese_reason_is_a_violation`。

use unlucky_presenter::dto::{
    LOADER_VERSIONS_CONTENT_CODE, LOADER_VERSIONS_IO_CODE, LOADER_VERSIONS_NETWORK_CODE,
    LOADER_VERSIONS_NOT_FOUND_CODE, LOADER_VERSIONS_NO_GAME_VERSION_CODE,
    LOADER_VERSIONS_UNSUPPORTED_CODE, VERSION_LIST_CONTENT_CODE, VERSION_LIST_IO_CODE,
    VERSION_LIST_NETWORK_CODE,
};

pub(super) const VERSIONS_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (VERSION_LIST_NETWORK_CODE, &[]),
    (VERSION_LIST_CONTENT_CODE, &[]),
    (VERSION_LIST_IO_CODE, &[]),
    (LOADER_VERSIONS_NETWORK_CODE, &[("kind", "Fabric")]),
    (LOADER_VERSIONS_CONTENT_CODE, &[("kind", "NeoForge")]),
    (
        LOADER_VERSIONS_NOT_FOUND_CODE,
        &[("kind", "LiteLoader"), ("version", "1.21.9")],
    ),
    (LOADER_VERSIONS_IO_CODE, &[("kind", "Forge")]),
    (LOADER_VERSIONS_UNSUPPORTED_CODE, &[("kind", "Quilt")]),
    (LOADER_VERSIONS_NO_GAME_VERSION_CODE, &[]),
];
