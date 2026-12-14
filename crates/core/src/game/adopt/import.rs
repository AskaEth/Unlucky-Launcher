//! 显式导入一个外部游戏根里的版本（M717）：根必须可发现，id 由 (根键, 版本) 唯一确定。
//!
//! 与 [`super::adopt`] 的分工：
//! - `adopt` 只认调用方给的**一个** [`GameLayout`]，id 是随机 UUID；
//! - `import` 接收**根表**（[`GameRoot`] 切片，通常来自 [`super::super::roots::all`]），按
//!   `(根键, 版本 id)` 算出 `ext-<fnv64>` 作档案 id，于是与 GUI 的懒创建档案天然同 id，
//!   不会多出一条磁贴。
//!
//! # 幂等（零写入）
//!
//! 同一 `(根, 版本)` 第二次导入：先按 id 查 `profiles.json`，命中且绑定相同 ⇒
//! `created = false` / `already_imported = true`，**在 `plan` 之前返回**（不建目录、不写配置）。
//! 同一个 id 绑定了不同版本或名字 ⇒ [`AdoptError::ImportIdConflict`]，绝不 `upsert` 覆盖。
//!
//! # 只在发现表里
//!
//! 根不在 `roots` 里 ⇒ [`AdoptError::ImportRootNotDiscovered`]。id 必须能反查回根，否则导入成功
//! 之后启动会去配置根找版本，那是「看起来成功、启动到另一个副本」的静默错误。
//!
//! # 写盘面
//!
//! 与 `adopt` 完全一致：只写 `profiles.json` + `config/instances/<id>.json`（+ 缺省运行目录），
//! 外部根的 `versions/` `libraries/` `assets/` 一个字节都不动。复用 `plan::commit`，
//! 显式 id 只是把 `register_with` 换成 `register_with_id`。

use std::path::PathBuf;

use super::super::install::instance::{read_profiles, Isolation};
use super::super::layout::GameLayout;
use super::candidate::AdoptTarget;
use super::error::AdoptError;
use super::plan::{commit, plan, AdoptPlan, AdoptRequest};
use crate::game::instance_id::external_instance_id;
use crate::game::roots::{display_name, key_of, GameRoot, RootSource};
use crate::platform::layout::LauncherLayout;

/// 一次显式导入的请求。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRequest {
    /// 外部游戏根（`versions/` 所在目录）。
    pub game: GameLayout,
    /// 要接进来的版本 id（= `versions/<id>/`）。
    pub version_id: String,
    /// 展示名；缺省：配置根用版本 id，其它根用 `版本 · 根路径`（见 [`display_name`]）。
    pub name: Option<String>,
    /// 隔离档；`None` = 缺省 `InstanceDir`（**不是**全局 `isolated`）。
    pub isolation: Option<Isolation>,
    /// 自定义运行目录（`isolation = custom` 时必须给）。
    pub game_dir: Option<PathBuf>,
    /// 只算计划、不落盘。
    pub dry_run: bool,
    /// 档案创建时间（RFC-3339；core 不碰时钟格式，由调用方给）。
    pub created_at: Option<String>,
}

impl ImportRequest {
    /// 最小请求：缺省名 / 缺省运行目录 / 真写盘。
    #[must_use]
    pub fn new(game: GameLayout, version_id: impl Into<String>) -> Self {
        Self {
            game,
            version_id: version_id.into(),
            name: None,
            isolation: None,
            game_dir: None,
            dry_run: false,
            created_at: None,
        }
    }
}

/// 一次导入的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    /// 实例 id（`ext-<哈希>`）。
    pub instance_id: String,
    /// 展示名。
    pub name: String,
    /// 绑定的版本 id。
    pub version_id: String,
    /// 被导入的根目录。
    pub root: PathBuf,
    /// 根的比较键（id 的哈希输入）。
    pub root_key: String,
    /// 根属于哪一类来源。
    pub source: RootSource,
    /// 实例设置文件路径（`dry_run` 与「设置文件缺失的旧档案」为 `None`）。
    pub config_path: Option<PathBuf>,
    /// 是否新建了档案。
    pub created: bool,
    /// 是否新建了缺省运行目录。
    pub dir_created: bool,
    /// 这次调用之前就已经导入过（零写入）。
    pub already_imported: bool,
    /// 这次调用是否只是预检。
    pub dry_run: bool,
    /// 完整落点计划；`already_imported` 时为 `None`（没有重新跑 `plan`）。
    pub plan: Option<AdoptPlan>,
    /// 人读提示（与 [`AdoptPlan::notes`] 同一份；已导入时只有一条说明）。
    pub notes: Vec<String>,
}

/// 导入一个外部根里的版本（幂等；`dry_run` 零写入）。
///
/// # Errors
///
/// - [`AdoptError::ImportRootNotDiscovered`]：`request.game` 不在 `roots` 里；
/// - [`AdoptError::ImportIdConflict`]：目标 id 已绑定别的版本或名字；
/// - 其余同 [`fn@super::plan`] / [`fn@super::adopt`]。
pub fn import(
    launcher: &LauncherLayout,
    roots: &[GameRoot],
    request: &ImportRequest,
) -> Result<ImportOutcome, AdoptError> {
    let root_key = key_of(request.game.root());
    let Some(root) = roots.iter().find(|root| root.key() == root_key) else {
        return Err(AdoptError::ImportRootNotDiscovered {
            root: request.game.root().to_path_buf(),
        });
    };
    let game = root.game().clone();
    let version_id = request.version_id.clone();
    let name = requested_name(request, root, &version_id);
    let instance_id = external_instance_id(root.key(), &version_id);

    // 幂等判据只看 id：命中且绑定一致 ⇒ 立刻返回，连 `plan` 都不跑（零写入）。
    let profiles = read_profiles(launcher)?;
    if let Some(existing) = profiles
        .profiles
        .iter()
        .find(|profile| profile.id.as_str() == instance_id)
    {
        if existing.version_id == version_id && existing.name == name {
            return Ok(ImportOutcome {
                instance_id,
                name: existing.name.clone(),
                version_id,
                root: root.path().to_path_buf(),
                root_key: root.key().to_owned(),
                source: root.source(),
                config_path: existing_config_path(launcher, existing.id.as_str()),
                created: false,
                dir_created: false,
                already_imported: true,
                dry_run: request.dry_run,
                plan: None,
                notes: vec!["Already imported; no files were written.".to_owned()],
            });
        }
        return Err(AdoptError::ImportIdConflict {
            id: instance_id,
            existing_version_id: existing.version_id.clone(),
            existing_name: existing.name.clone(),
        });
    }

    let adopt_request = AdoptRequest {
        version_id: version_id.clone(),
        name: Some(name.clone()),
        target: target_of(request)?,
        created_at: request.created_at.clone(),
    };
    let plan = plan(&game, launcher, &adopt_request)?;
    if request.dry_run {
        return Ok(ImportOutcome {
            instance_id,
            name,
            version_id,
            root: root.path().to_path_buf(),
            root_key: root.key().to_owned(),
            source: root.source(),
            config_path: None,
            created: false,
            dir_created: false,
            already_imported: false,
            dry_run: true,
            notes: plan.notes.clone(),
            plan: Some(plan),
        });
    }
    let outcome = commit(
        &game,
        launcher,
        &plan,
        request.created_at.as_deref(),
        Some(&instance_id),
    )?;
    Ok(ImportOutcome {
        instance_id: outcome.instance_id,
        name: outcome.name,
        version_id: outcome.version_id,
        root: root.path().to_path_buf(),
        root_key: root.key().to_owned(),
        source: root.source(),
        config_path: Some(outcome.config_path),
        created: outcome.created,
        dir_created: outcome.dir_created,
        already_imported: false,
        dry_run: false,
        notes: outcome.notes,
        plan: Some(plan),
    })
}

/// 请求的展示名：显式名去空格；空串或缺省 ⇒ [`display_name`]（非配置根带根路径）。
fn requested_name(request: &ImportRequest, root: &GameRoot, version_id: &str) -> String {
    request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| display_name(root, version_id))
}

/// 隔离档 + 运行目录 → [`AdoptTarget`]（与 CLI 的词表同一套映射）。
fn target_of(request: &ImportRequest) -> Result<AdoptTarget, AdoptError> {
    match (request.isolation, &request.game_dir) {
        (None, None) => Ok(AdoptTarget::InstanceDir),
        (None, Some(dir)) => Ok(AdoptTarget::Custom(dir.clone())),
        (Some(Isolation::Custom), Some(dir)) => Ok(AdoptTarget::Custom(dir.clone())),
        (Some(Isolation::Isolated), None) => Ok(AdoptTarget::VersionDir),
        (Some(Isolation::Shared), None) => Ok(AdoptTarget::Shared),
        (Some(Isolation::Custom), None) => Err(AdoptError::TargetInvalid {
            detail: "isolation=custom requires game_dir".to_owned(),
        }),
        (Some(Isolation::Isolated | Isolation::Shared), Some(_)) => {
            Err(AdoptError::TargetInvalid {
                detail: "game_dir is only valid with isolation=custom".to_owned(),
            })
        }
    }
}

/// 已有实例的设置文件路径（只返回**真的存在**的那个；缺失就是 `None`，不补写）。
fn existing_config_path(launcher: &LauncherLayout, id: &str) -> Option<PathBuf> {
    launcher
        .instance_config(id)
        .ok()
        .filter(|path| path.is_file())
}

#[cfg(test)]
mod tests;
