//! M678：复制失败收据的**稳定码 + 参数**（句子住在 `crates/i18n/src/catalog/toast.rs` 链尾）。
//!
//! presenter 只发 ASCII 码与参数，不拼中文（`packaging/check_cjk_literals.py` 也守这一条）。
//! 码表在 [`crate::dto::INSTANCE_REASON_CODES`]；参数名与目录模板的占位符逐字相同。
//!
//! ## 组合句怎么拆
//!
//! 旧实现的 `复制失败（{原因}）；{回滚结论}` 一类句子把**另一句**塞进参数。`Catalog::render`
//! 不做嵌套渲染，中文塞进 `args` 又会被 app-iced 的诊断参数守卫判红，所以拆成两条收据：
//! 主因（本模块的复制步骤码）与回滚结论（[`rolled_back`] / [`rollback_failed`]）各上一条 Toast。
//! 闸门失败（版本目录 / 待建目录）由 `gates::GateError` 自己的 `code()` / `args()` 透传，不在这里
//! 再包一层中文前缀。
//!
//! ## M730：`{error}` → `{reason}`
//!
//! `io::Error` / `GameError` / `PlatformError` 的 Display 会随系统语言变，全部改走
//! [`super::super::reason`] 的语言中立值；路径先清洗，空 ⇒ `instance.path_missing`，原因空 ⇒
//! `instance.reason_missing`。`serde_json::Error` 的两条（[`manifest_invalid_json`] /
//! [`manifest_serialize_failed`]）是固定英文机器串，保留 `{error}`。

use unlucky_core::game::GameError;
use unlucky_core::platform::error::PlatformError;

use crate::dto::{
    Reason, DUPLICATE_CONFIG_READ_FAILED_CODE, DUPLICATE_COPY_FILE_FAILED_CODE,
    DUPLICATE_DISCOVERED_CODE, DUPLICATE_EXHAUSTED_CODE, DUPLICATE_MANIFEST_INVALID_JSON_CODE,
    DUPLICATE_MANIFEST_MISSING_CODE, DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
    DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE, DUPLICATE_METADATA_FAILED_CODE,
    DUPLICATE_MKDIR_FAILED_CODE, DUPLICATE_NOT_IN_PROFILES_CODE, DUPLICATE_READ_DIR_FAILED_CODE,
    DUPLICATE_READ_MANIFEST_FAILED_CODE, DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
    DUPLICATE_RENAME_JAR_FAILED_CODE, DUPLICATE_ROLLBACK_FAILED_CODE, DUPLICATE_ROLLED_BACK_CODE,
    DUPLICATE_WRITE_CONFIG_FAILED_CODE, DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
    DUPLICATE_WRITE_PROFILES_FAILED_CODE,
};

use super::super::reason;

/// 一段失败三段：码 + 参数，`prose` 落码本身（与 `GateError::reason()` 同一口径，认不出时能 grep）。
fn keyed(code: &'static str, args: Vec<(&'static str, String)>) -> Reason {
    reason::keyed(code, code, args)
}

/// `{path}` + `{reason}` 的步骤失败（路径先清洗；原因走中性化）。
fn path_reason(code: &'static str, path: String, reason: Option<String>) -> Reason {
    let (final_code, args) = reason::path_args(code, reason::path(&path), reason);
    reason::keyed(final_code, code, args)
}

/// 只有 `{reason}` 的步骤失败。
fn reason_only(code: &'static str, value: Option<String>) -> Reason {
    let (final_code, args) = reason::reason_args(code, value);
    reason::keyed(final_code, code, args)
}

/// `{path}` + `{error}`（保留给 serde_json 的两条机器串，同样有空值兜底）。
fn path_error(code: &'static str, path: String, error: Option<String>) -> Reason {
    let (final_code, args) = reason::path_error_args(code, reason::path(&path), error);
    reason::keyed(final_code, code, args)
}

/// 盘上发现的实例拒绝复制（无参数）。
pub(super) fn discovered() -> Reason {
    keyed(DUPLICATE_DISCOVERED_CODE, Vec::new())
}

/// 实例不在档案清单里（`{id}`）。
pub(super) fn not_in_profiles(id: &str) -> Reason {
    keyed(DUPLICATE_NOT_IN_PROFILES_CODE, vec![("id", id.to_string())])
}

/// 版本清单不存在（`{path}`）。
pub(super) fn manifest_missing(path: String) -> Reason {
    keyed(DUPLICATE_MANIFEST_MISSING_CODE, vec![("path", path)])
}

/// 读实例设置失败（`{reason}`）。
pub(super) fn config_read_failed(error: &GameError) -> Reason {
    reason_only(DUPLICATE_CONFIG_READ_FAILED_CODE, reason::game(error))
}

/// 候选名全部撞车（`{id}` / `{count}`）。
pub(super) fn exhausted(id: &str, count: u32) -> Reason {
    keyed(
        DUPLICATE_EXHAUSTED_CODE,
        vec![("id", id.to_string()), ("count", count.to_string())],
    )
}

/// 建目录失败（`{path}` / `{reason}`）。
pub(super) fn mkdir_failed(path: String, error: &std::io::Error) -> Reason {
    path_reason(DUPLICATE_MKDIR_FAILED_CODE, path, reason::io(error))
}

/// 读目录失败（`{path}` / `{reason}`）。
pub(super) fn read_dir_failed(path: String, error: &std::io::Error) -> Reason {
    path_reason(DUPLICATE_READ_DIR_FAILED_CODE, path, reason::io(error))
}

/// 读元数据失败（`{path}` / `{reason}`）。
pub(super) fn metadata_failed(path: String, error: &std::io::Error) -> Reason {
    path_reason(DUPLICATE_METADATA_FAILED_CODE, path, reason::io(error))
}

/// 复制文件失败（`{path}` / `{reason}`）。
pub(super) fn copy_file_failed(path: String, error: &std::io::Error) -> Reason {
    path_reason(DUPLICATE_COPY_FILE_FAILED_CODE, path, reason::io(error))
}

/// 读版本清单失败（`{path}` / `{reason}`）。
pub(super) fn read_manifest_failed(path: String, error: &std::io::Error) -> Reason {
    path_reason(DUPLICATE_READ_MANIFEST_FAILED_CODE, path, reason::io(error))
}

/// 版本清单不是合法 JSON（`{path}` / `{error}`；serde_json 英文机器串）。
pub(super) fn manifest_invalid_json(path: String, error: &serde_json::Error) -> Reason {
    path_error(
        DUPLICATE_MANIFEST_INVALID_JSON_CODE,
        path,
        Some(error.to_string()),
    )
}

/// 版本清单不是 JSON 对象（`{path}`）。
pub(super) fn manifest_not_object(path: String) -> Reason {
    keyed(DUPLICATE_MANIFEST_NOT_OBJECT_CODE, vec![("path", path)])
}

/// 版本清单序列化失败（`{path}` / `{error}`；serde_json 英文机器串）。
pub(super) fn manifest_serialize_failed(path: String, error: &serde_json::Error) -> Reason {
    path_error(
        DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE,
        path,
        Some(error.to_string()),
    )
}

/// 写版本清单失败（`{path}` / `{reason}`）。
pub(super) fn write_manifest_failed(path: String, error: &PlatformError) -> Reason {
    path_reason(
        DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
        path,
        reason::platform(error),
    )
}

/// 删旧版本清单失败（`{path}` / `{reason}`）。
pub(super) fn remove_old_manifest_failed(path: String, error: &std::io::Error) -> Reason {
    path_reason(
        DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
        path,
        reason::io(error),
    )
}

/// 改 jar 文件名失败（`{path}` / `{reason}`）。
pub(super) fn rename_jar_failed(path: String, error: &std::io::Error) -> Reason {
    path_reason(DUPLICATE_RENAME_JAR_FAILED_CODE, path, reason::io(error))
}

/// 写实例设置失败（`{reason}`）。
pub(super) fn write_config_failed(error: &GameError) -> Reason {
    reason_only(DUPLICATE_WRITE_CONFIG_FAILED_CODE, reason::game(error))
}

/// 实例清单写不回去（`{reason}`）。
pub(super) fn write_profiles_failed(error: &GameError) -> Reason {
    reason_only(DUPLICATE_WRITE_PROFILES_FAILED_CODE, reason::game(error))
}

/// 半份副本已回滚（无参数）。
pub(super) fn rolled_back() -> Reason {
    keyed(DUPLICATE_ROLLED_BACK_CODE, Vec::new())
}

/// 半份副本回滚失败（`{reason}` / `{path}`）。
pub(super) fn rollback_failed(error: &std::io::Error, path: String) -> Reason {
    path_reason(DUPLICATE_ROLLBACK_FAILED_CODE, path, reason::io(error))
}
