//! M634：复制实例的**规划层**（从 `duplicate.rs` 拆出守 400 行；M678 失败改 `Reason`）。
//!
//! ## 新 id / 新名 / 新版本 id
//!
//! 三者用**同一个**确定性序号 n：`<id>-copy` / `<原名> (副本)` / `<version_id>-copy`，撞车就
//! `-copy2` / ` (副本2)` / `-copy2`…。n 同时在「档案 id」「档案名」「`versions/` 下已有目录」三处判，
//! 所以同一实例复制两次必定拿到 `-copy` 与 `-copy2`（不随机、可测试）。
//!
//! `version_id` **必须**换：isolated 的运行目录就是 `versions/<version_id>`，共用一个等于「别名」。
//! 复制之后清单里的 `id`、等于自身 id 的 `jar`、以及 jar 文件名一起改名；`inheritsFrom` **不动**
//! （父版本本来就该共用）。

use std::path::PathBuf;

use unlucky_core::game::{GameLayout, InstanceProfile, ProfileId, ProfileList};
use unlucky_core::platform::layout::is_valid_instance_id;

use crate::dto::{InstanceSummary, Reason};

use super::super::gates::gated_new_child;
use super::copy_name;
use super::failure;

/// 新 id / 新名 / 新版本目录的确定性规划（三处撞名检查 + 待建路径过闸）。
pub(super) struct Plan {
    /// 新档案 id（`<原 id>-copy…`）。
    pub(super) id: String,
    /// 新展示名（`<原名> (副本…)`）。
    pub(super) name: String,
    /// 新版本 id（`<原 version_id>-copy…`）。
    pub(super) version_id: String,
}

/// 连续撞名的上限：撞满即放弃（不无限循环）。
const MAX_COPIES: u32 = 999;

/// 找第一个不撞的序号 n，并用 [`gated_new_child`] 把目标路径过闸。
pub(super) fn plan_copy(
    profiles: &ProfileList,
    instance: &InstanceSummary,
    game: &GameLayout,
) -> Result<(Plan, PathBuf), Reason> {
    let versions_dir = game.versions_dir();
    let base_name = if instance.name.is_empty() {
        instance.id.as_str()
    } else {
        instance.name.as_str()
    };
    for n in 1..=MAX_COPIES {
        let id = suffixed(&instance.id, "-copy", n);
        let version_id = suffixed(&instance.version_id, "-copy", n);
        let name = copy_name(base_name, n);
        if !is_valid_instance_id(&id) {
            continue;
        }
        if profiles
            .profiles
            .iter()
            .any(|profile| profile.id.as_str() == id)
        {
            continue;
        }
        if profiles.profiles.iter().any(|profile| profile.name == name) {
            continue;
        }
        if versions_dir.join(&version_id).exists() {
            continue;
        }
        let target = gated_new_child(&versions_dir, &version_id).map_err(|error| error.reason())?;
        return Ok((
            Plan {
                id,
                name,
                version_id,
            },
            target,
        ));
    }
    Err(failure::exhausted(&instance.id, MAX_COPIES))
}

/// 第 n 份副本的后缀：`n == 1` ⇒ 裸后缀，之后带序号。
fn suffixed(base: &str, suffix: &str, n: u32) -> String {
    if n <= 1 {
        format!("{base}{suffix}")
    } else {
        format!("{base}{suffix}{n}")
    }
}

/// 档案的克隆体：换 id / 名字 / 版本 id，清掉「上次游玩」（新实例还没跑过）。
pub(super) fn retarget_profile(
    profile: &InstanceProfile,
    plan: &Plan,
    created_at: &str,
) -> InstanceProfile {
    let mut copy = profile.clone();
    copy.id = ProfileId::new(plan.id.clone());
    copy.name = plan.name.clone();
    copy.version_id = plan.version_id.clone();
    copy.created_at = Some(created_at.to_string());
    copy.last_played_at = None;
    copy
}
