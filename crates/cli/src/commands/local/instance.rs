//! 实例定位 + 运行目录派生（`mods list` / `saves list` 共用，只读）。

use std::path::PathBuf;

use unlucky_core::game::install::instance::{read_instance_config, InstanceConfig, Isolation};
use unlucky_core::game::isolation::{derive_game_dir, IsolationMode};
use unlucky_core::game::InstanceProfile;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

use crate::context::Ctx;
use crate::error::CliError;

/// 找到的实例：档案 + 这次要读的运行目录。
pub(super) struct Target {
    /// 档案（id / 展示名 / 版本 id）。
    pub(super) profile: InstanceProfile,
    /// 运行目录（`<run_dir>`，`mods list` 再取 `mods/`，`saves list` 再取 `saves/`）。
    pub(super) run_dir: PathBuf,
}

/// 按 id 或展示名找实例，并派生运行目录。
///
/// 名字判定与 `ull launch` / `instances launch-args` 同一口径（id 优先、名字兜底、精确匹配）。
///
/// # Errors
///
/// 实例不存在、实例文件读不了、隔离档派生不出目录时返回用户错误。
pub(super) fn resolve(ctx: &Ctx, key: &str) -> Result<Target, CliError> {
    let profiles = crate::commands::instances::read_profiles(ctx)?;
    let profile = profiles
        .profiles
        .iter()
        .find(|profile| profile.id.as_str() == key || profile.name == key)
        .cloned()
        .ok_or_else(|| {
            CliError::user("not_found", format!("找不到实例 `{key}`"))
                .with_hint("用 `%prog% instances list` 看已登记的实例")
        })?;
    let run_dir = run_dir(ctx, &profile)?;
    Ok(Target { profile, run_dir })
}

/// 派生运行目录（覆盖链：实例 `isolation` > 全局 `instances.mode`）。
///
/// 与 `commands/launch_isolation.rs` 同一条链，但**不写盘**：启动路径会补建基线实例文件并
/// 记录切换提示，列表命令只读派生结果。M27 之前「`profiles.json` 里写 `game_dir`」的遗留语义
/// 照旧映射成 `custom`（在内存里，不落盘），否则老实例会在列表里突然指向共享根。
fn run_dir(ctx: &Ctx, profile: &InstanceProfile) -> Result<PathBuf, CliError> {
    let mut config = read_instance_config(&ctx.layout(), profile.id.as_str()).map_err(|error| {
        CliError::user(
            "instance_config",
            format!("读实例设置 {} 失败：{error}", profile.id.as_str()),
        )
    })?;
    if let Some(config) = config.as_mut() {
        apply_legacy_game_dir(config, profile);
    }
    derive_game_dir(
        &ctx.game_for(profile.id.as_str(), &profile.version_id),
        &profile.version_id,
        global_mode(ctx),
        config.as_ref(),
        None,
    )
    .map(|derivation| derivation.game_dir)
    .map_err(|error| CliError::user("isolation", error.to_string()))
}

/// `profiles.json` 的遗留 `game_dir` → `custom`（只在实例文件没写档位时生效，仅内存）。
fn apply_legacy_game_dir(config: &mut InstanceConfig, profile: &InstanceProfile) {
    if config.isolation.is_some() {
        return;
    }
    if let Some(dir) = profile
        .game_dir
        .clone()
        .filter(|dir| !dir.as_os_str().is_empty())
    {
        config.isolation = Some(Isolation::Custom);
        config.game_dir = Some(dir);
    }
}

/// 全局默认隔离模式（缺键/坏值按 D20 默认 `isolated`）。
///
/// 与 `commands/launch_isolation.rs::global_mode` 同一条读法；两处都只读设置，不落盘。
fn global_mode(ctx: &Ctx) -> IsolationMode {
    SettingStore::load(ctx.launcher_config(), launcher_schema())
        .doc()
        .effective_str("instances.mode")
        .and_then(IsolationMode::parse)
        .unwrap_or_default()
}
