//! 扫描与逐项检查的私有辅助：读清单、走继承链、构造候选。
//!
//! 从 `inspect.rs` 拆出只为守 400 行硬线：公开入口（[`super::scan`] / [`super::inspect`]）与
//! 逐项检查的主体仍在父模块，这里只放它们共用的读取/判定/构造件。

use std::path::{Path, PathBuf};

use super::super::super::error::GameError;
use super::super::super::inherit;
use super::super::super::layout::GameLayout;
use super::super::super::manifest::VersionJson;
use super::super::super::profiles::ProfileList;
use super::super::candidate::{AdoptCandidate, AdoptProblem, RegisteredInstance};
use super::super::paths::{ensure_inside, validate_version_id};

/// 走 `inheritsFrom` 链，返回 [自身, 父, 祖父, …]；任一层不合格就返回那条问题。
pub(super) fn walk_chain(
    game: &GameLayout,
    root: &Path,
    manifest_path: &Path,
    manifest: VersionJson,
) -> Result<Vec<String>, AdoptProblem> {
    let Some(self_id) = manifest.id.clone() else {
        return Err(AdoptProblem::ManifestMissingId {
            path: manifest_path.to_path_buf(),
        });
    };
    let mut chain = vec![self_id];
    let mut current = manifest;
    while let Some(parent) = current.inherits_from.clone() {
        if chain.iter().any(|id| id == &parent) {
            let mut loop_chain = chain.clone();
            loop_chain.push(parent);
            return Err(AdoptProblem::CircularInheritance { chain: loop_chain });
        }
        validate_version_id(&parent)?;
        let required_by = chain.last().cloned().unwrap_or_default();
        let parent_dir = game.version_dir(&parent);
        let parent_path = game.version_json(&parent);
        // 父版本同样先过边界（越界就不读），再判存在。
        if let Some(problem) = ensure_inside(&parent_dir, root) {
            return Err(problem);
        }
        if !parent_path.is_file() {
            return Err(AdoptProblem::MissingParent {
                parent,
                required_by,
            });
        }
        if let Some(problem) = ensure_inside(&parent_path, root) {
            return Err(problem);
        }
        let parent_manifest = read_manifest(&parent_path)?;
        match parent_manifest.id.as_deref() {
            None => return Err(AdoptProblem::ManifestMissingId { path: parent_path }),
            Some(id) if id != parent => {
                return Err(AdoptProblem::ManifestIdMismatch {
                    path: parent_path,
                    manifest_id: id.to_owned(),
                    directory_id: parent,
                })
            }
            Some(_) => {}
        }
        chain.push(parent);
        current = parent_manifest;
    }
    Ok(chain)
}

/// 用 `core::game::resolve` 判一次继承链（权威结论；失败就如实报，不猜）。
pub(super) fn resolve_verdict(game: &GameLayout, manifest_path: &Path) -> Option<AdoptProblem> {
    let manifest = read_manifest(manifest_path).ok()?;
    let source = |id: &str| -> Option<VersionJson> {
        let bytes = std::fs::read(game.version_json(id)).ok()?;
        VersionJson::from_json_slice(&bytes).ok()
    };
    match inherit::resolve(&source, &manifest) {
        Ok(_) => None,
        Err(error) => Some(AdoptProblem::InheritanceInvalid {
            detail: error.to_string(),
        }),
    }
}

/// 读一份清单（错误带路径与 serde 的行列号）。
pub(super) fn read_manifest(path: &Path) -> Result<VersionJson, AdoptProblem> {
    let bytes = std::fs::read(path).map_err(|error| AdoptProblem::ManifestUnreadable {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    VersionJson::from_json_slice(&bytes).map_err(|error| match error {
        GameError::Json { source, .. } => AdoptProblem::ManifestInvalidJson {
            path: path.to_path_buf(),
            message: source.to_string(),
        },
        other => AdoptProblem::ManifestInvalidJson {
            path: path.to_path_buf(),
            message: other.to_string(),
        },
    })
}

/// 绑定这个版本 id 的全部实例档案。
pub(super) fn registered_for(profiles: &ProfileList, version_id: &str) -> Vec<RegisteredInstance> {
    profiles
        .profiles
        .iter()
        .filter(|profile| profile.version_id == version_id)
        .map(|profile| RegisteredInstance {
            id: profile.id.as_str().to_owned(),
            name: profile.name.clone(),
        })
        .collect()
}

/// 非 UTF-8 目录名：当成一条不可登记的候选（丢掉它就等于「静默少一行」）。
pub(super) fn unreadable_id_candidate(path: &Path, versions_dir: &Path) -> AdoptCandidate {
    let shown = path
        .strip_prefix(versions_dir)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned();
    AdoptCandidate {
        version_id: shown,
        version_dir: path.to_path_buf(),
        manifest_path: path.to_path_buf(),
        jar_present: false,
        manifest_id: None,
        inherits: Vec::new(),
        registered: Vec::new(),
        problems: vec![AdoptProblem::DirectoryUnreadable {
            path: path.to_path_buf(),
            message: "目录名不是合法 UTF-8，不能作为版本 id".to_owned(),
        }],
    }
}

/// 断链符号链接：`versions/` 里有这个条目，但指不到任何东西。
pub(super) fn broken_link_candidate(version_id: &str, path: &Path) -> AdoptCandidate {
    AdoptCandidate {
        version_id: version_id.to_owned(),
        version_dir: path.to_path_buf(),
        manifest_path: path.to_path_buf(),
        jar_present: false,
        manifest_id: None,
        inherits: Vec::new(),
        registered: Vec::new(),
        problems: vec![AdoptProblem::SymlinkUnresolvable {
            path: path.to_path_buf(),
            message: "符号链接的目标不存在（断链）".to_owned(),
        }],
    }
}

/// 沿祖先找**最近的已存在入口**（自身优先；一路到盘根都没有 ⇒ `None`）。
///
/// 用途：`read_dir` 的 `NotFound` 不代表「这个数据根是空的」——断链可能发生在更高的祖先上
/// （迁移联接的目标被搬走时，`versions` 和游戏根都 NotFound，但入口还在）。判据是**存在性**
/// （`symlink_metadata`，不跟随），能不能解析由调用方另行判定。
pub(super) fn nearest_existing_entry(path: &Path) -> Option<PathBuf> {
    let mut probe = path.to_path_buf();
    loop {
        if std::fs::symlink_metadata(&probe).is_ok() {
            return Some(probe);
        }
        if !probe.pop() {
            return None;
        }
    }
}
