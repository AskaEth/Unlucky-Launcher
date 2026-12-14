//! 实例登记：把「用户点了一下导入/安装」变成 `profiles.json` + `config/instances/<id>.json`。
//!
//! 从 `install/instance.rs` 搬出来只为守 400 行硬线（M221 的 `register_with` 让那边到 430 行）；
//! 搬动是纯挪，唯一新增的是 [`InstanceSettings`] 与 [`register_with`]（登记时一并定隔离档/运行目录）。
//!
//! # 幂等
//!
//! 同一 `version_id` + 同一展示名重复登记：复用已有档案（`created = false`），不产生第二个实例、
//! 不改已有实例的 id（id 一旦写进档案就是稳定的）。
//!
//! # 写盘顺序（M221）
//!
//! **先写实例设置、后写档案**。中断时留下的是「没有档案的孤立设置文件」——不可见、下次登记同一 id
//! 会覆盖；反过来（先档案后设置）会留下一个按全局档启动的实例，而全局缺省是 `isolated`，
//! 那会把 `mods/saves/config` 造进 `versions/<versionId>/`（登记别人的版本时那正是别人的目录）。

use std::fmt;
use std::path::PathBuf;

use crate::game::error::GameError;
use crate::game::profiles::{InstanceProfile, ProfileId};
use crate::platform::layout::LauncherLayout;

use super::{
    instance_config_path, read_profiles, write_instance_config, write_profiles, InstanceConfig,
    Isolation,
};

/// 一次登记的结果。
#[derive(Debug, Clone)]
pub struct Registration {
    /// 档案（新建或复用）。
    pub profile: InstanceProfile,
    /// 每实例设置文件路径。
    pub config_path: PathBuf,
    /// 是否新建（`false` = 已有同版本同名的实例，直接复用）。
    pub created: bool,
}

/// 登记时一并落进 `config/instances/<id>.json` 的初始设置。
///
/// 为什么要有它：登记与「运行目录怎么定」原本是两件事，于是调用方只能先 `register` 再补写设置
/// ——中间那段时间实例是 `inherit`（跟随全局 `isolated`）。把选择前移到登记这一步，就没有那个窗口。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstanceSettings {
    /// 隔离档；`None` = 跟随全局（不落盘）。
    pub isolation: Option<Isolation>,
    /// 自定义运行目录（仅 `custom` 档需要）。
    pub game_dir: Option<PathBuf>,
}

impl InstanceSettings {
    /// 跟随全局（= 未引入 [`InstanceSettings`] 前的历史行为，不落任何设置键）。
    #[must_use]
    pub fn inherit() -> Self {
        Self::default()
    }

    /// 是否什么都没选。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.isolation.is_none() && self.game_dir.is_none()
    }
}

/// 显式 id 登记的失败：底层 IO/解析失败，或这个 id 已经绑定了别的 (版本, 名字)。
///
/// 为什么单独一个错误类型：`GameError` 是「解析/路径/IO」这一层，而 id 冲突是「这条档案已经
/// 属于另一个实例」的业务判据；混进 `GameError` 会让所有现存 `match` 多出一批只在导入路径上
/// 有意义的变体。`register_with` 仍返回 [`GameError`]（它不可能走到冲突分支）。
#[derive(Debug)]
pub enum RegisterError {
    /// 读/写 `profiles.json`、实例 id 不合法、原子写失败。
    Game(GameError),
    /// 目标 id 已存在，但绑定的是另一个版本或另一个展示名。
    IdConflict {
        /// 冲突的实例 id。
        id: String,
        /// 已有档案绑定的版本 id。
        existing_version_id: String,
        /// 已有档案的展示名。
        existing_name: String,
    },
}

impl fmt::Display for RegisterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Game(error) => write!(f, "{error}"),
            Self::IdConflict {
                id,
                existing_version_id,
                existing_name,
            } => write!(
                f,
                "Instance id {id} is already bound to version {existing_version_id} as `{existing_name}`"
            ),
        }
    }
}

impl std::error::Error for RegisterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Game(error) => Some(error),
            Self::IdConflict { .. } => None,
        }
    }
}

impl From<GameError> for RegisterError {
    fn from(error: GameError) -> Self {
        Self::Game(error)
    }
}

impl RegisterError {
    fn into_game_error(self) -> GameError {
        match self {
            Self::Game(error) => error,
            // `register_with` 只走 `id = None`，结构上到不了这里；不 panic，给一条可诊断的 IO 错误。
            Self::IdConflict { id, .. } => GameError::io(
                PathBuf::from(&id),
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "instance id is already bound to another version or name",
                ),
            ),
        }
    }
}

/// 登记一个实例（幂等，跟随全局隔离档）。
///
/// # Errors
///
/// 读/写 `profiles.json`、实例 id 不合法、原子写失败。
pub fn register(
    layout: &LauncherLayout,
    name: &str,
    version_id: &str,
    created_at: Option<&str>,
) -> Result<Registration, GameError> {
    register_with(
        layout,
        name,
        version_id,
        created_at,
        &InstanceSettings::inherit(),
    )
}

/// 同 [`register`]，但把隔离档与运行目录**一并**写进新建实例的设置文件。
///
/// 复用已有档案（同版本 + 同名）时 `settings` 只在「设置文件缺失、需要补建」时生效——
/// 已有设置文件绝不改写（那是用户的显式选择，登记不该覆盖它）。
///
/// # Errors
///
/// 同 [`register`]。
pub fn register_with(
    layout: &LauncherLayout,
    name: &str,
    version_id: &str,
    created_at: Option<&str>,
    settings: &InstanceSettings,
) -> Result<Registration, GameError> {
    register_inner(layout, None, name, version_id, created_at, settings)
        .map_err(RegisterError::into_game_error)
}

/// 同 [`register_with`]，但**显式指定实例 id**（外部实例导入用：id = `ext-<根‖版本>`）。
///
/// 与 [`register_with`] 的差别只有两处：
/// 1. 幂等键是 **id**，不是 `(version_id, name)`：同一个 id 已绑定别的版本或名字 ⇒
///    [`RegisterError::IdConflict`]，**不**走 `ProfileList::upsert`
///    静默覆盖；
/// 2. 新档案的 id 用给定值（仍先过 `config/instances/<id>.json` 的白名单校验）。
///
/// 写盘顺序与 [`register_with`] **完全一致**：先写实例设置、后写档案；档案写失败就撤掉刚写的
/// 设置文件（见模块文档「写盘顺序」）。
///
/// # Errors
///
/// 同 [`register_with`]（包在 [`RegisterError::Game`] 里），外加 id 已被别的绑定占用。
pub fn register_with_id(
    layout: &LauncherLayout,
    id: &str,
    name: &str,
    version_id: &str,
    created_at: Option<&str>,
    settings: &InstanceSettings,
) -> Result<Registration, RegisterError> {
    register_inner(layout, Some(id), name, version_id, created_at, settings)
}

fn register_inner(
    layout: &LauncherLayout,
    id: Option<&str>,
    name: &str,
    version_id: &str,
    created_at: Option<&str>,
    settings: &InstanceSettings,
) -> Result<Registration, RegisterError> {
    if let Some(id) = id {
        // 白名单校验放在最前：非法 id 连 `profiles.json` 都不该读，更不该写。
        instance_config_path(layout, id)?;
    }
    let mut profiles = read_profiles(layout)?;
    let existing = match id {
        Some(id) => profiles
            .profiles
            .iter()
            .find(|profile| profile.id.as_str() == id)
            .cloned(),
        None => profiles
            .profiles
            .iter()
            .find(|profile| profile.version_id == version_id && profile.name == name)
            .cloned(),
    };

    if let Some(profile) = existing {
        if let Some(id) = id {
            if profile.version_id != version_id || profile.name != name {
                return Err(RegisterError::IdConflict {
                    id: id.to_owned(),
                    existing_version_id: profile.version_id,
                    existing_name: profile.name,
                });
            }
        }
        let config_path = instance_config_path(layout, profile.id.as_str())?;
        // 老档案可能还没有设置文件（早期 CLI 只写 profiles.json），这里补齐。
        if !config_path.is_file() {
            let mut config = InstanceConfig::new(profile.id.as_str(), version_id);
            apply_settings(&mut config, settings);
            write_instance_config(layout, &config)?;
        }
        return Ok(Registration {
            profile,
            config_path,
            created: false,
        });
    }

    let mut profile = InstanceProfile::new(name, version_id);
    if let Some(id) = id {
        profile.id = ProfileId::new(id);
    }
    profile.created_at = created_at.map(str::to_string);
    let id = profile.id.as_str().to_string();
    let mut config = InstanceConfig::new(id, version_id);
    apply_settings(&mut config, settings);
    let config_path = write_instance_config(layout, &config)?;

    profiles.upsert(profile.clone());
    if let Err(error) = write_profiles(layout, &profiles) {
        // 档案没落盘 ⇒ 撤掉刚写的设置文件，不留半登记状态。
        let _ = std::fs::remove_file(&config_path);
        return Err(RegisterError::Game(error));
    }
    Ok(Registration {
        profile,
        config_path,
        created: true,
    })
}

/// 把登记时的初始设置贴到实例设置上（只动这两个键，其余保持稀疏缺省）。
fn apply_settings(config: &mut InstanceConfig, settings: &InstanceSettings) {
    if let Some(isolation) = settings.isolation {
        config.isolation = Some(isolation);
    }
    if settings.game_dir.is_some() {
        config.game_dir = settings.game_dir.clone();
    }
}
