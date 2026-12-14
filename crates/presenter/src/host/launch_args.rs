//! 实例启动参数：读（三级回落 + 版本门槛）与写（`launch` 段）。
//!
//! 本模块是 M157 的 host 侧唯一入口：
//! - [`view`] → [`LaunchArgsView`]（详情页「启动参数」区）；
//! - [`apply`] → 写回实例文件（`launch.*`），空输入清成「跟随」；
//! - [`resolved`] → 启动装配用的生效值（[`ResolvedLaunch`]），CLI 的 `snapshot::prepare`
//!   与 GUI 的 `host::launch` 都从这里取，避免两条装配链各算一遍回落。
//!
//! 判据都在 core，本文件只做三件事：读设置文档填 [`GlobalLaunchDefaults`]、读实例文件、
//! 把 core 的结论翻成 DTO。

use std::path::PathBuf;

use unlucky_core::game::install::instance::{
    read_instance_config, write_instance_config, InstanceConfig,
};
use unlucky_core::game::launch_overrides::{
    resolve as resolve_overrides, GlobalLaunchDefaults, GraphicsBackend, LaunchOverrides,
    LaunchOverridesPatch, ResolvedLaunch,
};
use unlucky_core::game::{self, GameLayout, VersionCapabilities, VersionJson};
use unlucky_core::launch::game_args::{graphics_backend_allowed, GRAPHICS_BACKEND_MIN_VERSION};
use unlucky_core::launch::game_version::GameVersion;

use crate::dto::{
    host_reason, launch_args_reason, LaunchArgsPatch, LaunchArgsView, Reason,
    LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE, LAUNCH_ARGS_INSTANCE_FAILED_CODE,
    RUN_DIR_CONFIG_READ_FAILED_CODE,
};

use super::env::HostEnv;

/// 全局层：`java.extra_args` / `java.default_memory_mb` / `java.selected_path`。
///
/// 另外两项（游戏参数、图形后端）本轮没有全局键——回落链照样成立（全局层为 `None`），
/// 理由见 M157 的定案（不为它们单开全局键，免得与实例语义打架）。
pub fn global_defaults(env: &HostEnv) -> GlobalLaunchDefaults {
    let store = env.store();
    let text = |key: &str| -> Option<String> {
        store
            .doc()
            .effective_str(key)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    GlobalLaunchDefaults {
        jvm_args: text("java.extra_args"),
        game_args: None,
        memory_mb: store
            .effective("java.default_memory_mb")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok()),
        java_path: text("java.selected_path").map(PathBuf::from),
        graphics_backend: None,
    }
}

/// 读实例文件的 `launch` 段（文件缺失 / 读失败 = 空段，不让详情页因此打不开）。
fn instance_overrides(env: &HostEnv, instance_id: &str) -> LaunchOverrides {
    if instance_id.is_empty() {
        return LaunchOverrides::default();
    }
    read_instance_config(&env.layout, instance_id)
        .ok()
        .flatten()
        .map(|config| config.launch)
        .unwrap_or_default()
}

/// 三级回落后的生效值（启动装配与详情页共用同一份）。
pub fn resolved(env: &HostEnv, instance_id: &str) -> ResolvedLaunch {
    resolve_overrides(
        Some(&instance_overrides(env, instance_id)),
        &global_defaults(env),
    )
}

/// 实例层**自己**钉的 Java 路径（`config/instances/<id>.json` 的 `launch.javaPath`）。
///
/// 与 [`resolved`] 的区别是**只看这一层**：全局 `java.selected_path` 一个字都不掺进来。
/// 用途只有一处但很关键——「算不算用户显式指定」的判据（M334 / P38）：全局默认是「没别的主意
/// 时用这个」，不是「这一条实例就要这个」，掺进来就会把 D4 那道闸对所有实例关掉。
/// 判据本身在 core（`game::java::select::explicit_java`），本函数只负责把实例层那一份读出来。
pub fn pinned_java(env: &HostEnv, instance_id: &str) -> Option<PathBuf> {
    instance_overrides(env, instance_id).java_path
}

/// 版本能力位（解析继承链之后取库表；读不到版本 JSON = 什么能力都没有）。
///
/// **按实例自己那个根读**（M274）：官方根里的版本清单不在配置根下。
fn capabilities(game_layout: &GameLayout, version_id: &str) -> Option<VersionJson> {
    let text = std::fs::read_to_string(game_layout.version_json(version_id)).ok()?;
    let manifest = VersionJson::from_json_str(&text).ok()?;
    let source = |id: &str| -> Option<VersionJson> {
        std::fs::read_to_string(game_layout.version_json(id))
            .ok()
            .and_then(|text| VersionJson::from_json_str(&text).ok())
    };
    game::resolve(&source, &manifest).ok()
}

/// 该实例版本能不能下发 `--graphicsBackend`，以及判定所依据的游戏版本。
///
/// 判据是 core 的两件套（库表能力位 + 版本门槛），**UI 不复制**：
/// `graphics_backend_allowed(GameVersion, has_vulkan_backend)`。
pub fn backend_gate(game_layout: &GameLayout, version_id: &str) -> (bool, String) {
    let mc_version = super::game::describe_version(game_layout, version_id).0;
    let has_vulkan = capabilities(game_layout, version_id)
        .map(|json| VersionCapabilities::from_json(&json).has_vulkan_backend)
        .unwrap_or(false);
    let allowed = graphics_backend_allowed(&GameVersion::parse(&mc_version), has_vulkan);
    (allowed, mc_version)
}

/// 详情页「启动参数」区的读取视图。
pub fn view(
    env: &HostEnv,
    game_layout: &GameLayout,
    instance_id: &str,
    version_id: &str,
) -> LaunchArgsView {
    let instance = instance_overrides(env, instance_id);
    let effective = resolved(env, instance_id);
    let (allowed, mc_version) = backend_gate(game_layout, version_id);
    LaunchArgsView {
        instance_id: instance_id.to_string(),
        jvm_args: instance.jvm_args.unwrap_or_default(),
        game_args: instance.game_args.unwrap_or_default(),
        memory_mb: instance.memory_mb,
        memory_effective_mb: effective.memory_mb,
        java_path: instance
            .java_path
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        java_effective: effective
            .java_path
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        graphics_backend: instance
            .graphics_backend
            .unwrap_or_default()
            .as_str()
            .to_string(),
        graphics_backend_effective: effective.graphics_backend.as_str().to_string(),
        graphics_backend_allowed: allowed,
        mc_version,
        graphics_backend_min_version: GRAPHICS_BACKEND_MIN_VERSION.to_string(),
        graphics_backend_options: GraphicsBackend::IDS
            .iter()
            .map(|id| (*id).to_string())
            .collect(),
    }
}

/// 写回实例启动参数（`None` = 不改；`Some("")` = 清空回「跟随」）。
///
/// 校验（内存整数/范围、后端词表）在 core 的 [`LaunchOverridesPatch`] 里做一次，
/// GUI 与 CLI 拿同一条错误文案。
///
/// # Errors
///
/// 实例不存在、值非法（内存越界 / 未知图形后端）、读写实例文件失败时返回 [`Reason`]
/// （码 + 参数；句子在 `catalog/toast_m690.rs`，`prose` 兜底旧原文）。
pub fn apply(
    env: &HostEnv,
    instance_id: &str,
    version_id: &str,
    patch: &LaunchArgsPatch,
) -> Result<(), Reason> {
    let core_patch = LaunchOverridesPatch {
        jvm_args: patch.jvm_args.clone(),
        game_args: patch.game_args.clone(),
        memory_mb: patch.memory_mb.clone(),
        java_path: patch.java_path.clone(),
        graphics_backend: patch.graphics_backend.clone(),
    };
    let overrides = instance_overrides(env, instance_id)
        .patched(&core_patch)
        .map_err(|error| Reason::from(&error))?;

    let mut config = read_instance_config(&env.layout, instance_id)
        .map_err(|error| {
            host_reason(
                RUN_DIR_CONFIG_READ_FAILED_CODE,
                vec![("error", error.to_string())],
            )
        })?
        .unwrap_or_else(|| InstanceConfig::new(instance_id, version_id));
    config.launch = overrides;
    write_instance_config(&env.layout, &config)
        .map(|_| ())
        .map_err(|error| {
            launch_args_reason(
                LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
                vec![("error", error.to_string())],
            )
        })
}

impl super::CoreHost {
    /// 写实例启动参数（先按 id 找档案拿 `versionId`，再落盘）。
    ///
    /// 外部实例（盘上有版本、还没有档案）**第一次**写启动参数时才懒创建档案并落盘
    /// （`game::ensure_profile`）——在那之前，浏览列表不会在用户的盘上多出任何文件。
    pub(super) fn apply_launch_args(
        &mut self,
        id: &str,
        patch: &LaunchArgsPatch,
    ) -> Result<(), Reason> {
        let profile = super::game::ensure_profile(&self.env, id).map_err(|error| {
            launch_args_reason(LAUNCH_ARGS_INSTANCE_FAILED_CODE, vec![("error", error)])
        })?;
        apply(&self.env, id, &profile.version_id, patch)
    }
}

#[cfg(test)]
mod tests;
