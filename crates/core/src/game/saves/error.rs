//! 「目录存在但不可用」的失败形状（带 OS 原文）。
//!
//! 只有**一层**：`<run_dir>/saves` 或 `<run_dir>/screenshots` 本身不可用。项目级的问题
//! （某个世界目录读不出元数据、某个文件不是图片）不是错误，逐条进 `skipped`——列表宁可短，
//! 也不能因为一个坏文件整份读不出来。
//!
//! 为什么不折叠成 `io::Error`：调用方要分得清「这个实例没有存档目录」与「有但读不了」，
//! 前者是空列表加一句说明，后者是带重试按钮的红字。`dir` 字段是这两者的唯一区分依据。

use std::fmt;
use std::path::{Path, PathBuf};

use crate::setting::error::io_reason;
use crate::update::neutral::{clean_user_data_arg_value, is_neutral_arg_value};

/// 目录为什么不可用（决定失败句用哪条稳定码）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavesDirProblem {
    /// 是符号链接（不跟随）。
    SymbolicLink,
    /// 不是目录。
    NotADirectory,
    /// 其它系统错误（权限 / 读不了），`detail` 是 OS 原文。
    Other,
}

/// 一次列举失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavesError {
    /// 出问题的那个目录（`<run_dir>/saves` 或 `<run_dir>/screenshots`）。
    pub dir: PathBuf,
    /// 人读原因（OS 原文或"是符号链接"这类判据），只进 [`fmt::Display`] / 日志。
    pub detail: String,
    /// 模板参数 `{reason}` 的语言中立原因（`io_reason` 的 `kind (os error N)`；其余变体为空）。
    pub reason: String,
    /// 归类（默认 `Other`；`symlink` / `not_a_directory` 构造时填上）。
    pub problem: SavesDirProblem,
}

impl SavesError {
    /// 存档目录是符号链接（不跟随）。
    pub const CODE_SYMLINK: &'static str = "saves.symlink";
    /// 存档目录不是目录。
    pub const CODE_NOT_DIR: &'static str = "saves.not_dir";
    /// 其它系统错误（`{path}` + `{reason}` 的诊断模板）。
    pub const CODE_FS: &'static str = "saves.failure.fs";
    /// 目录路径清洗后为空（模板不含 `{path}`）。
    pub const CODE_PATH_MISSING: &'static str = "saves.path_missing";

    /// 建一条系统错误（内部用；`dir` 一律是**被列的那个目录**，不是它的父目录）。
    ///
    /// `detail` 留 OS 原文给 `Display`；`{reason}` 只取 [`io_reason`] 的语言中立串
    /// （中文 Windows 上 `to_string()` 是「拒绝访问。 (os error 5)」）。
    pub(super) fn unusable(dir: &Path, error: &std::io::Error) -> Self {
        Self {
            dir: dir.to_path_buf(),
            detail: error.to_string(),
            reason: io_reason(error),
            problem: SavesDirProblem::Other,
        }
    }

    /// 目录是符号链接（不跟随；`detail` 仍是 `list` 里那句人读原因）。
    pub(super) fn symlink(dir: &Path, detail: impl Into<String>) -> Self {
        Self {
            dir: dir.to_path_buf(),
            detail: detail.into(),
            reason: String::new(),
            problem: SavesDirProblem::SymbolicLink,
        }
    }

    /// 路径存在但不是目录（`detail` 仍是 `list` 里那句人读原因）。
    pub(super) fn not_a_directory(dir: &Path, detail: impl Into<String>) -> Self {
        Self {
            dir: dir.to_path_buf(),
            detail: detail.into(),
            reason: String::new(),
            problem: SavesDirProblem::NotADirectory,
        }
    }

    /// 稳定码：符号链接 / 非目录各一条，其余系统错误走通用诊断模板。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self.problem {
            SavesDirProblem::SymbolicLink => Self::CODE_SYMLINK,
            SavesDirProblem::NotADirectory => Self::CODE_NOT_DIR,
            SavesDirProblem::Other => Self::CODE_FS,
        }
    }

    /// 清洗后的目录路径（用户数据位；Cc / Cf / Zl / Zp 已剥掉）。
    fn cleaned_path(&self) -> String {
        clean_user_data_arg_value(&self.dir.display().to_string())
    }

    /// **实际使用的码**：路径清洗后为空时换成 [`Self::CODE_PATH_MISSING`]。
    ///
    /// 三个目录模板都带 `{path}`；路径丢掉时 `Catalog::render` 会留下占位符。生产上的
    /// `dir` 由 `<run_dir>/saves` 拼成，清洗后至少保留 `saves`；这条兜底是给手工构造 /
    /// 未来派生路径变空的情形。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        if self.cleaned_path().is_empty() {
            Self::CODE_PATH_MISSING
        } else {
            self.code()
        }
    }

    /// 模板参数。`path` 是用户数据（允许 CJK，先清洗再判空）；`reason` 是语言中立诊断串。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let path = self.cleaned_path();
        let mut args = Vec::new();
        if !path.is_empty() {
            args.push(("path", path));
        }
        if self.problem == SavesDirProblem::Other && is_neutral_arg_value(&self.reason) {
            args.push(("reason", self.reason.clone()));
        }
        args
    }
}

impl fmt::Display for SavesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "目录不可用（{}）：{}", self.dir.display(), self.detail)
    }
}

impl std::error::Error for SavesError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两条可达中文原因各有自己的稳定码；其余系统错误走通用模板。
    #[test]
    fn the_two_reachable_reasons_have_their_own_codes() {
        let symlink = SavesError::symlink(
            Path::new("D:/ULL/run/saves"),
            "是符号链接（不跟随：会把实例目录之外的内容算成存档）",
        );
        assert_eq!(symlink.code(), SavesError::CODE_SYMLINK);
        assert_eq!(symlink.problem, SavesDirProblem::SymbolicLink);
        assert_eq!(
            symlink.args(),
            vec![("path", "D:/ULL/run/saves".to_string())]
        );

        let not_dir = SavesError::not_a_directory(Path::new("D:/ULL/run/saves"), "不是目录");
        assert_eq!(not_dir.code(), SavesError::CODE_NOT_DIR);
        assert_eq!(
            not_dir.args(),
            vec![("path", "D:/ULL/run/saves".to_string())]
        );

        let os = SavesError::unusable(
            Path::new("D:/ULL/run/saves"),
            &std::io::Error::new(std::io::ErrorKind::PermissionDenied, "permission denied"),
        );
        assert_eq!(os.code(), SavesError::CODE_FS);
        assert_eq!(
            os.args(),
            vec![
                ("path", "D:/ULL/run/saves".to_string()),
                ("reason", "permission denied".to_string()),
            ]
        );
    }

    /// `Other` 的 `{reason}` 是语言中立串，OS 的本地化原文只留在 `Display`。
    ///
    /// 变异：把 [`SavesError::unusable`] 的 `reason` 换回 `error.to_string()` ⇒ 第二条断言红
    /// （`io::Error::new` 保留的自定义 Display 是中文，`io_reason` 只看 `kind`）。
    #[test]
    fn other_reason_is_neutral_while_display_keeps_the_os_text() {
        let source = std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "拒绝访问。 (os error 5)",
        );
        let error = SavesError::unusable(Path::new("D:/ULL/run/saves"), &source);
        assert_eq!(
            error.to_string(),
            "目录不可用（D:/ULL/run/saves）：拒绝访问。 (os error 5)",
            "Display 逐字不动"
        );
        assert_eq!(
            error.args(),
            vec![
                ("path", "D:/ULL/run/saves".to_string()),
                ("reason", "permission denied".to_string()),
            ]
        );
        assert!(
            error
                .args()
                .iter()
                .all(|(_, value)| !value.chars().any(|c| {
                    let code = u32::from(c);
                    matches!(code, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
                })),
            "参数位不许带中文：{:?}",
            error.args()
        );
    }

    /// `Display` 逐字不动（中文原因仍在这里，只作认不出码时的兜底）。
    #[test]
    fn display_is_still_the_exact_old_sentence() {
        let symlink = SavesError::symlink(
            Path::new("D:/ULL/run/saves"),
            "是符号链接（不跟随：会把实例目录之外的内容算成存档）",
        );
        assert_eq!(
            symlink.to_string(),
            "目录不可用（D:/ULL/run/saves）：是符号链接（不跟随：会把实例目录之外的内容算成存档）"
        );
        let not_dir = SavesError::not_a_directory(Path::new("D:/ULL/run/saves"), "不是目录");
        assert_eq!(
            not_dir.to_string(),
            "目录不可用（D:/ULL/run/saves）：不是目录"
        );
    }

    /// 路径是用户数据：中文目录允许进参数，控制字符先剥掉而不是整条丢弃。
    #[test]
    fn path_args_allow_chinese_and_clean_invisible_characters() {
        let error = SavesError::not_a_directory(Path::new("D:/游戏/存档"), "不是目录");
        assert_eq!(error.args(), vec![("path", "D:/游戏/存档".to_string())]);

        // RLO 被剥掉，剩下的路径仍是可用参数（旧行为是整条丢弃 ⇒ 模板漏 `{path}`）。
        let cleaned = SavesError::symlink(Path::new("D:/bad\u{202e}"), "是符号链接");
        assert_eq!(cleaned.args(), vec![("path", "D:/bad".to_string())]);
        assert_eq!(cleaned.effective_code(), SavesError::CODE_SYMLINK);

        // 只有不可见字符 ⇒ 清洗后为空 ⇒ 换缺参码且不输出 `path`。
        let empty = SavesError::symlink(Path::new("\u{202e}"), "是符号链接");
        assert!(empty.args().is_empty());
        assert_eq!(empty.effective_code(), SavesError::CODE_PATH_MISSING);
    }
}
