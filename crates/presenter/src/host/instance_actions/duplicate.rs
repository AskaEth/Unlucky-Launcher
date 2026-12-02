//! M634：复制实例（`versions/<version_id>` → 新版本目录，再登记新档案）。
//!
//! ## 复制什么（塔裁决，不重新论证）
//!
//! - **版本目录** `versions/<version_id>`：清单、jar、natives、实例私有库都跟着走。
//! - **isolated 档的运行目录**：`core::game::isolation::derive_game_dir` 里 `Isolated` 的 gameDir
//!   **就是** `versions/<version_id>`，所以 `mods` / `saves` / `config` 本来就在版本目录里——
//!   递归复制一次就都带上了，不存在「第二个复制步骤」（别照字面再拷一遍，那是同一份目录）。
//! - **shared 档只复制版本目录**：运行目录是游戏根，那里面是多个启动器共用的数据，一个字节都不碰
//!   （哨兵用例在 `tests_duplicate.rs`）。
//! - **custom 档按非 isolated 处理**（塔裁决）：`gameDir` 是用户手配的外部目录，复制它等于替用户
//!   做决定；新实例保留原 `gameDir` 指向，只复制版本目录。
//! - `versions/<id>/.ull/` **不复制**：那是启动器私有状态（安装收据 / 会话索引），属于原实例，
//!   带过去会让新实例谎称有同一段历史。
//! - 符号链接**不跟随**（项目一贯政策）：遇到链接条目跳过，不把根外的内容拷进来。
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
//!
//! ## 顺序与回滚（塔裁决：与 M629 的删除相反）
//!
//! 先把副本目录整个落完 → 再写 `config/instances/<id>.json` → 最后写 `profiles.json`。
//! 任一步失败都删掉副本目录（以及已写的设置文件）再报错：`profiles.json` 放最后，所以
//! 「档案在、目录半份」这个状态从未出现；原实例与清单里其它条目一个字节不变。
//!
//! ## 不支持：盘上发现的实例（`ext-` 前缀）
//!
//! 它们的身份是 `(根, 版本)` 的哈希（`host/game/discovered.rs`），新 id 加上后缀就反查不到根，
//! 磁贴会按配置根解析 ⇒ 说「文件缺失」。所以**拒绝**而不是造一条坏档案。

use std::path::{Path, PathBuf};

use unlucky_core::game::install::instance::{
    read_instance_config, write_instance_config, write_profiles, InstanceConfig,
};
use unlucky_core::game::{GameLayout, InstanceProfile, ProfileId, ProfileList};
use unlucky_core::platform::layout::is_valid_instance_id;

use crate::dto::{is_discovered_instance, InstanceSummary};
use crate::toast::ToastKind;

use super::super::env::HostEnv;
use super::gates::{
    find_instance, game_of, gated_new_child, profiles_or_refuse_for, version_dir_in,
};
use super::pretty::display_path;
use super::CoreHost;

/// 复制过程的可注入检查点：每个**文件**落盘之前调用一次；返回 `Err` 即中止。
///
/// 生产路径传 [`no_injection`]；用例借它模拟写盘失败（回滚用例）。
pub(super) type Checkpoint<'a> = &'a mut dyn FnMut(&Path) -> Result<(), String>;

/// 生产检查点：什么都不拦。
pub(super) fn no_injection(_: &Path) -> Result<(), String> {
    Ok(())
}

/// 一次复制的结论（用例断言 id / 名字 / 版本 id 用；Toast 只用 [`Duplicated::name`]）。
#[derive(Debug)]
pub(super) struct Duplicated {
    /// 新档案 id（`<原 id>-copy…`）。
    pub(super) id: String,
    /// 新展示名（`<原名> (副本…)`）。
    pub(super) name: String,
    /// 新版本 id（`<原 version_id>-copy…`）。
    pub(super) version_id: String,
}

/// 连续撞名的上限：撞满即放弃（不无限循环）。
const MAX_COPIES: u32 = 999;

impl CoreHost {
    /// `AppCommand::DuplicateInstance` 的实现体。
    pub(in crate::host) fn duplicate_instance(&mut self, id: &str) {
        // 与删除 / 模组写操作同款判据：Windows 上进程正持有文件，读拷贝会撞共享冲突；
        // 就算读得动，拷到的是写了一半的存档。
        if self.in_flight(id) {
            self.toast(ToastKind::Warn, "游戏正在运行，先退出再复制");
            return;
        }
        let mut checkpoint = no_injection;
        match duplicate(&self.env, id, &mut checkpoint) {
            Ok(copy) => {
                unlucky_core::launch::launcher_log::record(
                    "duplicate",
                    &format!(
                        "复制实例 {id} → {}（版本目录 versions/{}）",
                        copy.id, copy.version_id
                    ),
                );
                self.toast(
                    ToastKind::Success,
                    format!("已复制实例，创建了「{}」", copy.name),
                );
                self.refresh_instances();
            }
            Err(reason) => self.toast(ToastKind::Error, reason),
        }
    }
}

/// 复制的实现体（`checkpoint` 给用例注入写盘失败）。
pub(super) fn duplicate(
    env: &HostEnv,
    id: &str,
    checkpoint: Checkpoint<'_>,
) -> Result<Duplicated, String> {
    if is_discovered_instance(id) {
        return Err(
            "这是盘上发现的实例（没有自己的档案），复制会丢掉它所属的游戏根，暂不支持".to_string(),
        );
    }
    // M629 的 fail-closed 闸：读不出清单就判不了新 id / 新名是否可用，一个字节都不动。
    let mut profiles =
        profiles_or_refuse_for(env, "复制", "无法判断新实例的 id / 名字是否已被占用")
            .map_err(|error| error.message())?;
    let instance = find_instance(env, id).map_err(|error| error.message())?;
    let Some(profile) = profiles
        .profiles
        .iter()
        .find(|profile| profile.id.as_str() == id)
        .cloned()
    else {
        return Err(format!("实例 {id} 不在档案清单里，暂不支持复制"));
    };
    let game = game_of(env, &instance);
    let source = version_dir_in(&game, &instance.version_id)
        .map_err(|error| format!("版本目录不可用，已取消复制：{}", error.message()))?;
    let manifest = game.version_json(&instance.version_id);
    if !manifest.is_file() {
        return Err(format!(
            "版本清单不存在（{}），已取消复制",
            display_path(&manifest)
        ));
    }
    let source_config = read_instance_config(&env.layout, id)
        .map_err(|error| format!("读实例设置失败，已取消复制：{error}"))?;

    let (plan, target) = plan_copy(&profiles, &instance, &game)?;

    // ① 副本目录整个落完（含清单 / jar 改名）；失败或之后任何一步失败都删掉它。
    if let Err(reason) = copy_version_tree(
        &source,
        &target,
        &instance.version_id,
        &plan.version_id,
        checkpoint,
    ) {
        return Err(format!("复制失败（{reason}）；{}", rollback(&target)));
    }

    // ② 新实例设置：原档原样克隆、只换 id / version_id；没有设置文件就按「跟随全局」建。
    let mut config = source_config
        .unwrap_or_else(|| InstanceConfig::new(plan.id.clone(), plan.version_id.clone()));
    config.id.clone_from(&plan.id);
    config.version_id.clone_from(&plan.version_id);
    // 切换历史属于原实例（探针数的是原目录两侧），新实例从「没切过」开始。
    config.last_mode_change = None;
    let config_path = match write_instance_config(&env.layout, &config) {
        Ok(path) => path,
        Err(error) => return Err(format!("写实例设置失败（{error}）；{}", rollback(&target))),
    };

    // ③ 最后才写档案：写不回去就把副本 + 设置文件一起撤掉，不留半登记状态。
    let created_at =
        unlucky_core::launch::time::format_rfc3339_millis(unlucky_core::launch::time::now());
    let profile = retarget_profile(&profile, &plan, &created_at);
    let new_id = profile.id.as_str().to_string();
    let new_name = profile.name.clone();
    let new_version_id = profile.version_id.clone();
    profiles.upsert(profile);
    if let Err(error) = write_profiles(&env.layout, &profiles) {
        let _ = std::fs::remove_file(&config_path);
        return Err(format!(
            "实例清单写不回去（{error}）；{}",
            rollback(&target)
        ));
    }
    Ok(Duplicated {
        id: new_id,
        name: new_name,
        version_id: new_version_id,
    })
}

/// 新 id / 新名 / 新版本目录的确定性规划（三处撞名检查 + 待建路径过闸）。
struct Plan {
    id: String,
    name: String,
    version_id: String,
}

/// 找第一个不撞的序号 n，并用 [`gated_new_child`] 把目标路径过闸。
fn plan_copy(
    profiles: &ProfileList,
    instance: &InstanceSummary,
    game: &GameLayout,
) -> Result<(Plan, PathBuf), String> {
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
        let target = gated_new_child(&versions_dir, &version_id)
            .map_err(|error| format!("新版本目录不可用：{}", error.message()))?;
        return Ok((
            Plan {
                id,
                name,
                version_id,
            },
            target,
        ));
    }
    Err(format!(
        "实例 {} 的 {MAX_COPIES} 个候选名都撞车，已取消复制",
        instance.id
    ))
}

/// 第 n 份副本的后缀：`n == 1` ⇒ 裸后缀，之后带序号。
fn suffixed(base: &str, suffix: &str, n: u32) -> String {
    if n <= 1 {
        format!("{base}{suffix}")
    } else {
        format!("{base}{suffix}{n}")
    }
}

/// 第 n 份副本的展示名：`原名 (副本)`、`原名 (副本2)`…（序号在括号里，不挂在括号后面）。
fn copy_name(base: &str, n: u32) -> String {
    if n <= 1 {
        format!("{base} (副本)")
    } else {
        format!("{base} (副本{n})")
    }
}

/// 档案的克隆体：换 id / 名字 / 版本 id，清掉「上次游玩」（新实例还没跑过）。
fn retarget_profile(profile: &InstanceProfile, plan: &Plan, created_at: &str) -> InstanceProfile {
    let mut copy = profile.clone();
    copy.id = ProfileId::new(plan.id.clone());
    copy.name = plan.name.clone();
    copy.version_id = plan.version_id.clone();
    copy.created_at = Some(created_at.to_string());
    copy.last_played_at = None;
    copy
}

/// 复制 + 改名：整棵树落进 `target`，再把清单 / jar 从旧 id 名改成新 id 名。
fn copy_version_tree(
    source: &Path,
    target: &Path,
    old_version_id: &str,
    new_version_id: &str,
    checkpoint: Checkpoint<'_>,
) -> Result<(), String> {
    copy_dir(source, target, true, checkpoint)?;
    retarget_manifest(target, old_version_id, new_version_id)
}

/// 递归复制目录（符号链接跳过；版本目录根的 `.ull/` 跳过，见模块文档）。
fn copy_dir(
    source: &Path,
    target: &Path,
    root: bool,
    checkpoint: Checkpoint<'_>,
) -> Result<(), String> {
    std::fs::create_dir_all(target)
        .map_err(|error| format!("建目录失败（{}）：{error}", display_path(target)))?;
    let entries = std::fs::read_dir(source)
        .map_err(|error| format!("读目录失败（{}）：{error}", display_path(source)))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("读目录失败（{}）：{error}", display_path(source)))?;
        let name = entry.file_name();
        if root && name.to_str() == Some(".ull") {
            continue;
        }
        let path = entry.path();
        let copied = target.join(&name);
        let file_type = entry
            .file_type()
            .map_err(|error| format!("读元数据失败（{}）：{error}", display_path(&path)))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            // `&mut *checkpoint` 每轮重新借用：`&mut dyn FnMut` 本身不 Copy，直接传会在第二轮被移走。
            copy_dir(&path, &copied, false, &mut *checkpoint)?;
        } else if file_type.is_file() {
            checkpoint(&path)?;
            std::fs::copy(&path, &copied)
                .map_err(|error| format!("复制失败（{}）：{error}", display_path(&path)))?;
        }
    }
    Ok(())
}

/// 把副本里的清单 / jar 从旧版本 id 名改成新版本 id 名（`id` 字段、等于自身 id 的 `jar`、文件名）。
fn retarget_manifest(dir: &Path, old_id: &str, new_id: &str) -> Result<(), String> {
    let source = dir.join(format!("{old_id}.json"));
    let text = std::fs::read_to_string(&source)
        .map_err(|error| format!("读版本清单失败（{}）：{error}", display_path(&source)))?;
    let mut value: serde_json::Value = serde_json::from_str(&text).map_err(|error| {
        format!(
            "版本清单不是合法 JSON（{}）：{error}",
            display_path(&source)
        )
    })?;
    let Some(object) = value.as_object_mut() else {
        return Err(format!(
            "版本清单不是 JSON 对象（{}）",
            display_path(&source)
        ));
    };
    object.insert(
        "id".to_string(),
        serde_json::Value::String(new_id.to_string()),
    );
    if object.get("jar").and_then(serde_json::Value::as_str) == Some(old_id) {
        object.insert(
            "jar".to_string(),
            serde_json::Value::String(new_id.to_string()),
        );
    }
    let retargeted = serde_json::to_string_pretty(&value)
        .map_err(|error| format!("版本清单序列化失败（{}）：{error}", display_path(&source)))?;
    let destination = dir.join(format!("{new_id}.json"));
    unlucky_core::platform::atomic::write_atomic(&destination, retargeted.as_bytes())
        .map_err(|error| format!("写版本清单失败（{}）：{error}", display_path(&destination)))?;
    std::fs::remove_file(&source)
        .map_err(|error| format!("删旧版本清单失败（{}）：{error}", display_path(&source)))?;
    let jar = dir.join(format!("{old_id}.jar"));
    if jar.is_file() {
        let copied_jar = dir.join(format!("{new_id}.jar"));
        std::fs::rename(&jar, &copied_jar)
            .map_err(|error| format!("改 jar 文件名失败（{}）：{error}", display_path(&jar)))?;
    }
    Ok(())
}

/// 删掉半份副本；返回一句人读结论（失败时如实说「回滚失败」，不谎称已回滚）。
fn rollback(target: &Path) -> String {
    match std::fs::remove_dir_all(target) {
        Ok(()) => "副本已回滚".to_string(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => "副本已回滚".to_string(),
        Err(error) => format!(
            "副本回滚失败（{error}），请手动删除 {}",
            display_path(target)
        ),
    }
}
