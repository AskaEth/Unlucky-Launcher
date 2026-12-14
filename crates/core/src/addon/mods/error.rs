//! 本地 Mod 读写的失败形状（CLI/UI 据此给具名原因，不折叠成一句「失败」）。

use std::fmt;
use std::path::{Path, PathBuf};

use crate::update::neutral::clean_user_data_arg_value;

/// 一次列目录 / 启停失败。
#[derive(Debug)]
pub enum ModError {
    /// 文件名不是**裸文件名**（含分隔符 / `..` / 盘符 / NUL）。
    ///
    /// 判据直接复用整合包侧的七条路径规则（[`crate::addon::pack::path::normalize_file`]），
    /// 再要求结果里没有 `/`：启停只接受 `mods/` 下**直接**的一个文件，
    /// 不收相对路径——那等于让 UI 决定落到哪个子目录。
    UnsafeName {
        /// 调用方给的名字。
        file: String,
        /// 人读原因。
        detail: String,
    },
    /// `mods` 目录本身不可用：是符号链接 / 不是目录 / 读不了。
    ///
    /// 符号链接**不跟随**：`<run>/mods` 指到别处时，改名会落到实例目录之外。
    ModsDirUnusable {
        /// 那个目录。
        dir: PathBuf,
        /// 人读原因。
        detail: String,
    },
    /// 要启停的文件不在 `mods/` 里。
    NotFound {
        /// 文件名。
        file: String,
        /// 找过的目录。
        dir: PathBuf,
    },
    /// 目标存在但不是普通文件（目录 / 符号链接 / 设备）。
    NotARegularFile {
        /// 文件名。
        file: String,
        /// 人读原因。
        detail: String,
    },
    /// 目标名字已被占用（**不覆盖**：那可能是另一个 mod）。
    Collision {
        /// 原名字。
        file: String,
        /// 想要的（已存在的）目标名。
        target: String,
        /// 目录。
        dir: PathBuf,
    },
    /// 改名本身失败（占用 / 权限 / 磁盘异常）。
    Rename {
        /// 原名字。
        file: String,
        /// 目标名。
        target: String,
        /// 底层原因。
        detail: String,
    },
}

impl ModError {
    /// 文件名不可用于启停。
    pub const CODE_UNSAFE_NAME: &'static str = "mods.unsafe_name";
    /// `mods/` 目录不可用。
    pub const CODE_DIR_UNUSABLE: &'static str = "mods.dir_unusable";
    /// 文件不在 `mods/` 里。
    pub const CODE_NOT_FOUND: &'static str = "mods.not_found";
    /// 目标不是普通文件。
    pub const CODE_NOT_A_REGULAR_FILE: &'static str = "mods.not_a_regular_file";
    /// 目标名字已被占用。
    pub const CODE_COLLISION: &'static str = "mods.collision";
    /// 改名失败。
    pub const CODE_RENAME: &'static str = "mods.rename";
    /// 文件名清洗后为空（模板不含 `{file}`）。
    pub const CODE_FILE_MISSING: &'static str = "mods.file_missing";
    /// 目录 / 路径清洗后为空（模板不含 `{dir}` / `{path}`）。
    pub const CODE_DIR_MISSING: &'static str = "mods.dir_missing";

    /// 稳定错误码（ASCII、点分；UI 按它找目录句）。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnsafeName { .. } => Self::CODE_UNSAFE_NAME,
            Self::ModsDirUnusable { .. } => Self::CODE_DIR_UNUSABLE,
            Self::NotFound { .. } => Self::CODE_NOT_FOUND,
            Self::NotARegularFile { .. } => Self::CODE_NOT_A_REGULAR_FILE,
            Self::Collision { .. } => Self::CODE_COLLISION,
            Self::Rename { .. } => Self::CODE_RENAME,
        }
    }

    /// **实际使用的码**：模板里的用户数据清洗后为空时换成 [`Self::CODE_FILE_MISSING`] /
    /// [`Self::CODE_DIR_MISSING`]（两条模板都不含占位符）。
    ///
    /// `{file}` 与 `{dir}` / `{path}` 分开：两者缺了以后用户要重选的东西不同；同时出现时
    /// 文件名优先（`NotFound` / `Collision` 的目录通常由运行目录派生，文件名才是用户输入）。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        match self {
            Self::UnsafeName { file, .. }
            | Self::NotARegularFile { file, .. }
            | Self::Rename { file, .. } => {
                if is_missing(file) {
                    Self::CODE_FILE_MISSING
                } else {
                    self.code()
                }
            }
            Self::ModsDirUnusable { dir, .. } => {
                if path_is_missing(dir) {
                    Self::CODE_DIR_MISSING
                } else {
                    self.code()
                }
            }
            Self::NotFound { file, dir } => {
                if is_missing(file) {
                    Self::CODE_FILE_MISSING
                } else if path_is_missing(dir) {
                    Self::CODE_DIR_MISSING
                } else {
                    self.code()
                }
            }
            Self::Collision { file, dir, target } => {
                if is_missing(file) {
                    Self::CODE_FILE_MISSING
                } else if path_is_missing(&dir.join(target)) {
                    Self::CODE_DIR_MISSING
                } else {
                    self.code()
                }
            }
        }
    }

    /// 语言中立的模板参数：`file` / `dir` / `path`。
    ///
    /// 文件名与路径是**用户数据**（`D:/游戏/模组.jar` 这类真实字符串，允许 CJK），
    /// 先剥掉控制字符 / 不可见格式字符，清洗后为空才丢弃。
    /// 人读原因（`detail`）不进参数：它是诊断原文，只留在 `Display` / 日志里。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let mut args = Vec::new();
        match self {
            Self::UnsafeName { file, .. } | Self::NotARegularFile { file, .. } => {
                push_user_data(&mut args, "file", file);
            }
            Self::ModsDirUnusable { dir, .. } => push_path(&mut args, "dir", dir),
            Self::NotFound { file, dir } => {
                push_user_data(&mut args, "file", file);
                push_path(&mut args, "dir", dir);
            }
            Self::Collision { file, dir, target } => {
                push_user_data(&mut args, "file", file);
                push_path(&mut args, "path", &dir.join(target));
            }
            Self::Rename { file, .. } => push_user_data(&mut args, "file", file),
        }
        args
    }
}

/// 用户数据清洗后是否为空。
fn is_missing(value: &str) -> bool {
    clean_user_data_arg_value(value).is_empty()
}

/// 路径形式的用户数据清洗后是否为空。
fn path_is_missing(path: &Path) -> bool {
    is_missing(&path.display().to_string())
}

/// 收一个用户数据参数（先剥掉控制字符 / 不可见格式字符；清洗后为空才丢弃）。
fn push_user_data(args: &mut Vec<(&'static str, String)>, key: &'static str, value: &str) {
    let cleaned = clean_user_data_arg_value(value);
    if !cleaned.is_empty() {
        args.push((key, cleaned));
    }
}

/// 路径形式的用户数据参数。
fn push_path(args: &mut Vec<(&'static str, String)>, key: &'static str, path: &Path) {
    push_user_data(args, key, &path.display().to_string());
}

impl fmt::Display for ModError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsafeName { file, detail } => {
                write!(f, "文件名不可用于启停（{file:?}）：{detail}")
            }
            Self::ModsDirUnusable { dir, detail } => {
                write!(f, "mods 目录不可用（{}）：{detail}", dir.display())
            }
            Self::NotFound { file, dir } => {
                write!(f, "mods 目录里没有 {file}（{}）", dir.display())
            }
            Self::NotARegularFile { file, detail } => {
                write!(f, "{file} 不是普通文件：{detail}")
            }
            Self::Collision { file, target, dir } => write!(
                f,
                "{file} 改不成 {target}：同名文件已存在（{}）——不覆盖，请先处理那个文件",
                dir.join(target).display()
            ),
            Self::Rename {
                file,
                target,
                detail,
            } => write!(f, "{file} → {target} 改名失败：{detail}"),
        }
    }
}

impl std::error::Error for ModError {}

#[cfg(test)]
#[path = "error/tests.rs"]
mod tests;
