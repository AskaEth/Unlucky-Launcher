//! 一次登记的失败形状（CLI 据此给稳定错误码 + 结构化 details）。
//!
//! 与 [`AdoptProblem`] 的分工：`AdoptProblem` 是「这个版本为什么不能登记」（可以多条、逐条列出），
//! [`AdoptError`] 是「这次调用为什么没成功」（一条，喂给 `--json` 的 `error.code`）。
//! 候选不合格是后者的一个变体，但问题清单原样带出来——不许把原因折叠成一句「导入失败」。

use std::fmt;
use std::path::PathBuf;

use super::candidate::AdoptProblem;
use crate::game::error::GameError;

/// `AdoptError` 的稳定码清单：同一份变体清单同时生成 [`AdoptError::ALL_CODES`] 与穷尽的
/// `code()` match。
///
/// `Game` 是唯一的元组变体，固定在最前（`adopt_io`）；其余全是结构体变体。往枚举里加变体却
/// 忘了在这里接线时，生成的 `code()` match 立刻非穷尽 ⇒ **编译失败**。
macro_rules! adopt_error_codes {
    ($($variant:ident { .. } => $code:literal),+ $(,)?) => {
        impl AdoptError {
            /// 模板里的用户数据参数清洗后为空时的缺参码（模板**不含**占位符）。
            pub const CODE_PATH_MISSING: &'static str = "adopt.failure.path_missing";

            /// 全部失败码（顺序 = 声明顺序，缺参码追加在末尾；args 守卫与接线表用它做集合相等）。
            pub const ALL_CODES: &[&str] = &["adopt_io", $($code),+, Self::CODE_PATH_MISSING];

            /// 稳定机读码（`--json` 的 `error.code`）。
            #[must_use]
            pub const fn code(&self) -> &'static str {
                match self {
                    Self::Game(_) => "adopt_io",
                    $(Self::$variant { .. } => $code,)+
                }
            }
        }
    };
}

/// 一次登记失败（CLI 据此给稳定错误码 + 结构化 details）。
#[derive(Debug)]
pub enum AdoptError {
    /// `core::game` 的解析/路径/IO 失败。
    Game(GameError),
    /// 版本 id 在盘上不存在（没有 `versions/<id>/`）。
    UnknownVersion {
        /// 请求的版本 id。
        version_id: String,
        /// 期望的目录。
        version_dir: PathBuf,
    },
    /// 候选不合格（`problems` 就是全部原因，一条都不吞）。
    NotAdoptable {
        /// 版本 id。
        version_id: String,
        /// 全部原因。
        problems: Vec<AdoptProblem>,
    },
    /// 展示名已被别的实例占用（**显式报错**，不静默复用一条别的版本）。
    DuplicateName {
        /// 冲突的展示名。
        name: String,
        /// 占用它的实例 id。
        instance_id: String,
    },
    /// 这个版本已经以同名实例登记过了（重复执行 = 无副作用失败）。
    AlreadyRegistered {
        /// 版本 id。
        version_id: String,
        /// 已存在的实例名。
        name: String,
        /// 已存在的实例 id。
        instance_id: String,
    },
    /// 缺省运行目录已存在且非空（不猜「合并进已有实例」，也不覆盖）。
    TargetNotEmpty {
        /// 那个目录。
        path: PathBuf,
    },
    /// 运行目录选择本身不成立（`custom` 缺目录 / 相对路径）。
    ///
    /// 可达性：GUI 的 `AdoptTargetView::ALL` 只有 `InstanceDir` / `Shared` / `VersionDir`，
    /// `Custom` 档 **CLI-only**；GUI 仅在数据区被越权篡改（数据区联接跑出数据根）时命中。
    TargetInvalid {
        /// 人读原因。
        detail: String,
    },
    /// 缺省运行目录的后缀全被占用（`-2` … `-33` 都撞上了）——不无限顺延，直接报错。
    ///
    /// 可达性：技术可达但属**极端构造**——需要 33 个已有认领（`MAX_SUFFIX = 32`），GUI 只能靠
    /// 「同 slug 不同大小写 33 次」凑出。
    NoFreeRunDir {
        /// 派生用的基准目录。
        base: PathBuf,
    },
    /// 配置写面（`config/`、`config/instances/`、`profiles.json`）的真实落点不可信：
    /// 跑出 `<.ULL>` 或落进游戏根（符号链接 / 目录联接）。
    ConfigSurfaceUnsafe {
        /// 出问题的目标路径（`config/`、`config/instances/` 或 `profiles.json`）。
        path: PathBuf,
        /// 人读原因（含解析后的真实位置）。
        detail: String,
    },
    /// 默认写盘面（`.ULL`/`data`/配置/缺省运行目录）解析后落在**受保护游戏树**之内（r2 R2.2）。
    ///
    /// 与 [`Self::ConfigSurfaceUnsafe`] 的分工：那条管「配置跑出 `.ULL`」，这条管「写盘面与游戏树重叠」。
    WriteSurfaceInGameTree {
        /// 出问题的写盘面（`.ULL`、`data/`、配置目录、缺省运行目录…）。
        path: PathBuf,
        /// 人读原因（含解析后的真实位置与「请换不重叠的数据目录」的指引）。
        detail: String,
    },
    /// `versions` 入口存在但读不出来（断链的符号链接/目录联接、目标被移走、祖先断链）。
    ///
    /// 与「`versions` 真不存在」严格区分：后者才是空结果，前者必须具名报错。
    VersionsDirUnreadable {
        /// 出问题的路径（`versions/` 或游戏根）。
        path: PathBuf,
        /// 人读原因。
        detail: String,
    },
    /// 显式导入的目标 id 已被别的实例绑定（版本或展示名不同）——**不**静默覆盖。
    ImportIdConflict {
        /// 目标实例 id（`ext-<哈希>`）。
        id: String,
        /// 已存在档案绑定的版本 id。
        existing_version_id: String,
        /// 已存在档案的展示名。
        existing_name: String,
    },
    /// 要导入的游戏根不在发现表里（配置根 / 官方根 / 规则②③都没命中它）。
    ///
    /// 根必须可发现，id 才能反查回去；否则「导入成功」之后启动会去配置根找版本。
    ImportRootNotDiscovered {
        /// 被拒的根目录。
        root: PathBuf,
    },
}

adopt_error_codes!(
    UnknownVersion { .. } => "adopt_version_not_found",
    NotAdoptable { .. } => "adopt_not_adoptable",
    DuplicateName { .. } => "adopt_duplicate_name",
    AlreadyRegistered { .. } => "adopt_already_registered",
    TargetNotEmpty { .. } => "adopt_target_not_empty",
    TargetInvalid { .. } => "adopt_target_invalid",
    NoFreeRunDir { .. } => "adopt_no_free_run_dir",
    ConfigSurfaceUnsafe { .. } => "adopt_config_surface_unsafe",
    WriteSurfaceInGameTree { .. } => "adopt_write_surface_in_game_tree",
    VersionsDirUnreadable { .. } => "adopt_versions_unreadable",
    ImportIdConflict { .. } => "adopt_import_id_conflict",
    ImportRootNotDiscovered { .. } => "adopt_import_root_not_discovered",
);

impl AdoptError {
    /// **实际使用的码**：本变体的模板占位符对应的用户数据清洗后为空时，换成
    /// [`Self::CODE_PATH_MISSING`]（那条模板不含占位符）。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        if self.has_empty_user_data() {
            Self::CODE_PATH_MISSING
        } else {
            self.code()
        }
    }

    /// 模板里的用户数据位有没有一个清洗后为空。
    fn has_empty_user_data(&self) -> bool {
        match self {
            Self::Game(_)
            | Self::TargetInvalid { .. }
            | Self::ImportIdConflict { .. }
            | Self::ImportRootNotDiscovered { .. } => false,
            Self::UnknownVersion {
                version_id,
                version_dir,
            } => {
                super::user_data_arg_missing(version_id)
                    || super::user_data_path_missing(version_dir)
            }
            Self::NotAdoptable { version_id, .. } => super::user_data_arg_missing(version_id),
            Self::DuplicateName { name, .. } => super::user_data_arg_missing(name),
            Self::AlreadyRegistered {
                version_id, name, ..
            } => super::user_data_arg_missing(version_id) || super::user_data_arg_missing(name),
            Self::TargetNotEmpty { path }
            | Self::ConfigSurfaceUnsafe { path, .. }
            | Self::WriteSurfaceInGameTree { path, .. }
            | Self::VersionsDirUnreadable { path, .. } => super::user_data_path_missing(path),
            Self::NoFreeRunDir { base } => super::user_data_path_missing(base),
        }
    }

    /// 语言中立的模板参数。
    ///
    /// `path` / `dir` / `version` / `name` 是用户数据（用户机器上的路径与用户起的版本 id /
    /// 展示名可以是中文）；`count` 是诊断参数，只收语言中立值。`TargetInvalid.detail`、
    /// `ConfigSurfaceUnsafe.detail` 一类中文散文只留在 `message` 里。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let mut args = Vec::new();
        match self {
            Self::Game(_)
            | Self::TargetInvalid { .. }
            | Self::ImportIdConflict { .. }
            | Self::ImportRootNotDiscovered { .. } => {}
            Self::UnknownVersion {
                version_id,
                version_dir,
            } => {
                super::push_arg(&mut args, "version", version_id, true);
                super::push_arg(&mut args, "dir", version_dir.display().to_string(), true);
            }
            Self::NotAdoptable {
                version_id,
                problems,
            } => {
                super::push_arg(&mut args, "version", version_id, true);
                super::push_arg(&mut args, "count", problems.len().to_string(), false);
            }
            Self::DuplicateName { name, .. } => {
                super::push_arg(&mut args, "name", name, true);
            }
            Self::AlreadyRegistered {
                version_id, name, ..
            } => {
                super::push_arg(&mut args, "version", version_id, true);
                super::push_arg(&mut args, "name", name, true);
            }
            Self::TargetNotEmpty { path }
            | Self::ConfigSurfaceUnsafe { path, .. }
            | Self::WriteSurfaceInGameTree { path, .. }
            | Self::VersionsDirUnreadable { path, .. } => {
                super::push_arg(&mut args, "path", path.display().to_string(), true);
            }
            Self::NoFreeRunDir { base } => {
                super::push_arg(&mut args, "dir", base.display().to_string(), true);
            }
        }
        args
    }

    /// 候选不合格时的问题清单（其它错误为空）。
    #[must_use]
    pub fn problems(&self) -> &[AdoptProblem] {
        match self {
            Self::NotAdoptable { problems, .. } => problems,
            _ => &[],
        }
    }
}

impl fmt::Display for AdoptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Game(error) => write!(f, "{error}"),
            Self::UnknownVersion {
                version_id,
                version_dir,
            } => write!(
                f,
                "版本 {version_id} 不在盘上（没有 {}）",
                version_dir.display()
            ),
            Self::NotAdoptable {
                version_id,
                problems,
            } => {
                write!(f, "版本 {version_id} 不能登记：")?;
                for (index, problem) in problems.iter().enumerate() {
                    if index > 0 {
                        f.write_str("；")?;
                    }
                    write!(f, "{problem}")?;
                }
                Ok(())
            }
            Self::DuplicateName { name, instance_id } => write!(
                f,
                "已有同名实例 `{name}`（id {instance_id}）：导入时请用 --name 换一个展示名"
            ),
            Self::AlreadyRegistered {
                version_id,
                name,
                instance_id,
            } => write!(
                f,
                "版本 {version_id} 已经登记过（实例 `{name}`，id {instance_id}）：没有改动任何文件"
            ),
            Self::TargetNotEmpty { path } => {
                write!(f, "运行目录已存在且非空，不覆盖：{}", path.display())
            }
            Self::TargetInvalid { detail } => write!(f, "运行目录选择不成立：{detail}"),
            Self::NoFreeRunDir { base } => write!(
                f,
                "为这个实例派生独立运行目录失败：{} 及其 -2…-33 后缀都被别的实例占着",
                base.display()
            ),
            Self::ConfigSurfaceUnsafe { path, detail } => {
                write!(f, "配置写面不可信：{} {detail}", path.display())
            }
            Self::WriteSurfaceInGameTree { path, detail } => {
                write!(f, "写盘面与游戏树重叠：{} {detail}", path.display())
            }
            Self::VersionsDirUnreadable { path, detail } => write!(
                f,
                "versions 入口存在但读不出来 {}：{detail}",
                path.display()
            ),
            Self::ImportIdConflict {
                id,
                existing_version_id,
                existing_name,
            } => write!(
                f,
                "Instance id {id} is already bound to version {existing_version_id} (`{existing_name}`); remove that instance or import with another id"
            ),
            Self::ImportRootNotDiscovered { root } => write!(
                f,
                "Game root {} is not one of the discovered roots; put it next to the configured .minecraft (or set core.game_home) and retry",
                root.display()
            ),
        }
    }
}

impl std::error::Error for AdoptError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Game(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GameError> for AdoptError {
    fn from(error: GameError) -> Self {
        Self::Game(error)
    }
}
