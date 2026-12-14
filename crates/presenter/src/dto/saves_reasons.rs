//! M690：存档失败视图的**稳定码**（`host/saves.rs` / `host/saves/write.rs`）。
//!
//! ## 为什么需要这一张表
//!
//! `SavesFailureView.reason` 改前是 `Reason::prose(detail)`：中文（或 OS 原文）整句住进 `prose`，
//! 页面红字经 `render_reason` 原样画出来——没有码，英文界面就是中文。这里把两类失败搬进码：
//!
//! | 码 | 参数 | 谁在用 |
//! |---|---|---|
//! | [`SAVES_INSTANCE_UNAVAILABLE_CODE`] | `{id}` | 实例不在快照里（`host/saves.rs::target`） |
//! | [`SAVES_FS_FAILURE_CODE`] | `{path}` `{reason}` | 列目录的系统错误 / 写操作的其它类别（`saves.rs` / `saves/write.rs`） |
//! | [`SAVES_DIR_SYMLINK_CODE`] | `{path}` | 列目录：`saves/` 是符号链接（M707） |
//! | [`SAVES_DIR_NOT_DIR_CODE`] | `{path}` | 列目录：`saves/` 不是目录（M707） |
//! | [`SAVES_WRITE_SYMLINK_CODE`] | `{path}` | 写操作：目标路径是符号链接（M709） |
//! | [`SAVES_WRITE_NOT_FOUND_CODE`] | `{path}` | 写操作：目标已经不在了（M709） |
//! | [`SAVES_WRITE_NOT_DIR_CODE`] | `{path}` | 写操作：目标不是目录（M709） |
//! | [`SAVES_WRITE_BOUNDARY_CODE`] | `{path}` | 写操作：目标越出 `saves/`（M730） |
//! | [`SAVES_WRITE_CONFLICT_CODE`] | `{path}` | 写操作：同名世界 / 备份已存在（M730） |
//! | [`SAVES_WRITE_TOO_LARGE_CODE`] | `{path}` | 写操作：备份超过体积 / 条目上限（M730） |
//! | [`SAVES_WRITE_PATH_MISSING_CODE`] | 无 | 写操作：目标路径清洗后为空（M709 复审） |
//! | [`SAVES_PATH_MISSING_CODE`] | 无 | 读目录：目录路径清洗后为空（M709 复审） |
//!
//! 后两条是 **M707** 从 `list.rs` 的两条中文 `detail` 字面量搬过来的：`saves.symlink` /
//! `saves.not_dir` 各有自己的完整模板（`{path}：<原因>`），不再把中文塞进诊断参数。
//!
//! **M709** 把写路径的三类可达判据也搬进码（`SavesWriteError::effective_code()`，slug 见
//! `SavesWriteKind::slug`）：模板只带用户数据 `{path}`，中文说明留在 core 的 `prose` / `Display`。
//! 复审 P2：路径先清洗（剥 Cc/Cf）再判空；清洗后为空时改用两个**不含 `{path}`** 的缺参码，
//! 避免 `Catalog::render` 把占位符原样漏出来。
//!
//! 「打开文件夹失败」不在这张表：它用 core 的 `OpenError` 码（`dto::host_reasons` 的
//! `OPEN_DIR_*`），与实例页 Toast 共用同一批模板。
//!
//! ## `{reason}` 是诊断位
//!
//! 值来自 core 的 `SavesError.reason` / `SavesWriteError.detail`：`Other` / `Io` 走
//! [`unlucky_core::setting::error::io_reason`] 的 `kind (os error N)`，三类写判据走稳定 slug。
//! 它与 M679 的 `RUN_DIR_*` 同一口径：诊断参数，不再拿 OS 的本地化原文上屏。
//! `prose` 是**认不出码时的兜底**：一般是旧整句；实例不可用那句落语言中立的英文兜底
//! （presenter 源码的 CJK 字面量基线只减不增，见 `packaging/check_cjk_literals.py`）。

use unlucky_core::game::saves::{SavesError, SavesWriteError};

use crate::dto::Reason;

/// 实例不在快照里（参数 `{id}`）。
pub const SAVES_INSTANCE_UNAVAILABLE_CODE: &str = "saves.failure.instance_unavailable";
/// 目录 / 写操作的底层失败（参数 `{path}` `{reason}`）。
pub const SAVES_FS_FAILURE_CODE: &str = SavesError::CODE_FS;
/// M707：存档目录是符号链接（参数 `{path}`）。
pub const SAVES_DIR_SYMLINK_CODE: &str = SavesError::CODE_SYMLINK;
/// M707：存档目录不是目录（参数 `{path}`）。
pub const SAVES_DIR_NOT_DIR_CODE: &str = SavesError::CODE_NOT_DIR;

/// 全部 M690 存档码（app-iced 的守卫按它做夹具集合对照）。
pub const SAVES_REASON_CODES: &[&str] = &[SAVES_INSTANCE_UNAVAILABLE_CODE, SAVES_FS_FAILURE_CODE];

/// M707：两条可达中文原因（符号链接 / 不是目录）+ M709 的读路径缺参码。
///
/// 单列一张表是为了让 M707 的渲染守卫按集合遍历，而不去动 M690 的逐字夹具集合。
pub const SAVES_DIR_REASON_CODES: &[&str] = &[
    SAVES_DIR_SYMLINK_CODE,
    SAVES_DIR_NOT_DIR_CODE,
    SAVES_PATH_MISSING_CODE,
];

/// M709：读路径 / 写路径在**清洗后路径为空**时的缺参码（模板不含 `{path}`）。
pub const SAVES_PATH_MISSING_CODE: &str = SavesError::CODE_PATH_MISSING;

/// M709：写路径的符号链接（参数 `{path}`）。
pub const SAVES_WRITE_SYMLINK_CODE: &str = SavesWriteError::CODE_SYMLINK;
/// M709：写路径的目标已经不在了（参数 `{path}`）。
pub const SAVES_WRITE_NOT_FOUND_CODE: &str = SavesWriteError::CODE_NOT_FOUND;
/// M709：写路径的目标不是目录（参数 `{path}`）。
pub const SAVES_WRITE_NOT_DIR_CODE: &str = SavesWriteError::CODE_NOT_DIR;
/// M730：写路径越出 `saves/`（参数 `{path}`）。
pub const SAVES_WRITE_BOUNDARY_CODE: &str = SavesWriteError::CODE_BOUNDARY;
/// M730：同名世界 / 同名备份已存在（参数 `{path}`）。
pub const SAVES_WRITE_CONFLICT_CODE: &str = SavesWriteError::CODE_CONFLICT;
/// M730：备份超过体积 / 条目上限（参数 `{path}`）。
pub const SAVES_WRITE_TOO_LARGE_CODE: &str = SavesWriteError::CODE_TOO_LARGE;
/// M709：写路径清洗后为空（模板不含 `{path}`）。
pub const SAVES_WRITE_PATH_MISSING_CODE: &str = SavesWriteError::CODE_PATH_MISSING;

/// M709 / M730：写路径的六类可达判据 + 缺参码（码的产地是 core 的
/// `SavesWriteError::effective_code()`）。
pub const SAVES_WRITE_REASON_CODES: &[&str] = &[
    SAVES_WRITE_SYMLINK_CODE,
    SAVES_WRITE_NOT_FOUND_CODE,
    SAVES_WRITE_NOT_DIR_CODE,
    SAVES_WRITE_BOUNDARY_CODE,
    SAVES_WRITE_CONFLICT_CODE,
    SAVES_WRITE_TOO_LARGE_CODE,
    SAVES_WRITE_PATH_MISSING_CODE,
];

/// 稳定码 + 原文 + 参数 → [`Reason`]。`prose` 是**兜底句**（认不出码时画它），不是第二份译文。
#[must_use]
pub fn keyed(
    code: &'static str,
    prose: impl Into<String>,
    args: Vec<(&'static str, String)>,
) -> Reason {
    Reason::keyed(
        code,
        prose,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fs_failure_keeps_code_prose_and_ascii_args() {
        let reason = keyed(
            SAVES_FS_FAILURE_CODE,
            "D:/ULL/saves：设备未就绪",
            vec![
                ("path", "D:/ULL/saves".to_string()),
                ("reason", "device not ready".to_string()),
            ],
        );
        assert_eq!(reason.code.as_deref(), Some(SAVES_FS_FAILURE_CODE));
        assert!(reason.prose.starts_with("D:/ULL/saves："));
        assert_eq!(
            reason.args[1],
            ("reason".to_string(), "device not ready".to_string())
        );
    }

    #[test]
    fn every_code_is_ascii_and_unique() {
        for code in SAVES_REASON_CODES.iter().chain(SAVES_DIR_REASON_CODES) {
            assert!(code.is_ascii() && code.starts_with("saves."), "{code}");
        }
        let mut sorted = SAVES_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(count, 2, "新增 / 删除码时必须同步更新这张表、接线表与夹具");

        let mut dirs = SAVES_DIR_REASON_CODES.to_vec();
        dirs.sort_unstable();
        dirs.dedup();
        assert_eq!(
            dirs.len(),
            SAVES_DIR_REASON_CODES.len(),
            "M707 码表有重复项"
        );
        assert_eq!(dirs.len(), 3, "M707 两条可达原因 + M709 缺参码");

        let mut writes = SAVES_WRITE_REASON_CODES.to_vec();
        writes.sort_unstable();
        writes.dedup();
        assert_eq!(
            writes.len(),
            SAVES_WRITE_REASON_CODES.len(),
            "M709 码表有重复项"
        );
        assert_eq!(
            writes.len(),
            7,
            "M709 三类写失败 + M730 三类可操作失败 + 写路径缺参码"
        );
        for code in SAVES_WRITE_REASON_CODES {
            assert!(
                code.is_ascii() && code.starts_with("saves.write."),
                "{code}"
            );
        }
    }

    /// M707：两条目录原因的码与 core 的 `SavesError::code()` 逐条相等。
    #[test]
    fn dir_reason_codes_match_the_core_error() {
        use std::path::PathBuf;

        use unlucky_core::game::saves::SavesDirProblem;

        let error = |problem, detail: &str| SavesError {
            dir: PathBuf::from("s"),
            detail: detail.to_string(),
            reason: String::new(),
            problem,
        };
        assert_eq!(
            error(SavesDirProblem::SymbolicLink, "link").code(),
            SAVES_DIR_SYMLINK_CODE
        );
        assert_eq!(
            error(SavesDirProblem::NotADirectory, "dir").code(),
            SAVES_DIR_NOT_DIR_CODE
        );
        assert_eq!(
            error(SavesDirProblem::Other, "denied").code(),
            SAVES_FS_FAILURE_CODE
        );
        assert_eq!(
            SavesError::CODE_PATH_MISSING,
            SAVES_PATH_MISSING_CODE,
            "读目录缺参码与 core 常量逐条相等"
        );
    }

    /// M709：三类写失败的码与 core 的 `SavesWriteError::code()` 逐条相等。
    #[test]
    fn write_reason_codes_match_the_core_error() {
        use std::path::PathBuf;

        use unlucky_core::game::saves::SavesWriteKind;

        let error = |kind| SavesWriteError {
            path: PathBuf::from("s"),
            kind,
            detail: kind.slug().to_string(),
            prose: "原文".to_string(),
        };
        assert_eq!(
            error(SavesWriteKind::SymbolicLink).code(),
            SAVES_WRITE_SYMLINK_CODE
        );
        assert_eq!(
            error(SavesWriteKind::NotFound).code(),
            SAVES_WRITE_NOT_FOUND_CODE
        );
        assert_eq!(
            error(SavesWriteKind::NotADirectory).code(),
            SAVES_WRITE_NOT_DIR_CODE
        );
        assert_eq!(
            error(SavesWriteKind::Boundary).code(),
            SAVES_WRITE_BOUNDARY_CODE
        );
        assert_eq!(
            error(SavesWriteKind::Conflict).code(),
            SAVES_WRITE_CONFLICT_CODE
        );
        assert_eq!(
            error(SavesWriteKind::TooLarge).code(),
            SAVES_WRITE_TOO_LARGE_CODE
        );
        assert_eq!(
            error(SavesWriteKind::Io).code(),
            SAVES_FS_FAILURE_CODE,
            "其它类别仍走通用诊断模板"
        );
        assert_eq!(
            SavesWriteError::CODE_PATH_MISSING,
            SAVES_WRITE_PATH_MISSING_CODE
        );
    }
}
