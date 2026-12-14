//! M679：实例运行目录的**唯一**派生入口（mods / saves 共用同一份实现）。
//!
//! ## 为什么从两个文件搬到这里
//!
//! `host/mods.rs` 与 `host/saves.rs` 各有一份**逐字相同**的 `run_dir`：同一个 `game_for`、
//! 同一个 `base_mode`、同一个 `read_instance_config` + `derive_game_dir`。P3 要把这两句失败
//! （`读实例设置失败：…` / `派生运行目录失败：…`）改成稳定码——同一句话立两条模板、两份实现，
//! 下一次改口径必然只改一处。所以先抽成这一份，两个调用方各留一个薄包装（`saves::run_dir`
//! 的 `pub(super)` 路径被 `game` 的用例用着，不能丢）。
//!
//! ## 为什么不复用启动路径的 `launch::run_dir()`
//!
//! 那条顺带把「这次用哪个档位」写进实例设置（`observe_mode`）。列 mod / 存档**不该因为用户点开
//! 详情页就写盘**，所以这里只取派生结果、不落任何设置。
//!
//! ## 失败形状
//!
//! `Result<PathBuf, Reason>`：码 + 参数（句子在 `crates/i18n/src/catalog/toast.rs` 链尾，
//! 码表见 [`crate::dto::HOST_REASON_CODES`]）。`{error}` 是 core / io 的原文，语言中立由调用方负责。

use std::path::PathBuf;

use unlucky_core::game::install::instance::read_instance_config;
use unlucky_core::game::isolation::derive_game_dir;

use crate::dto::{
    host_reason, InstanceSummary, Reason, RUN_DIR_CONFIG_READ_FAILED_CODE,
    RUN_DIR_DERIVE_FAILED_CODE,
};

use super::super::env::HostEnv;
use super::{base_mode, game_for};

/// 派生这个实例的运行目录（D20 覆盖链 + 自动发现的基底档，与启动同一份判据；**不写盘**）。
///
/// # Errors
///
/// 读实例设置失败 / 派生运行目录失败 ⇒ [`Reason`]（码 + `{error}`）。
pub(in crate::host) fn run_dir(
    env: &HostEnv,
    instance: &InstanceSummary,
) -> Result<PathBuf, Reason> {
    // **这个实例自己那个根**（M274）：共用目录的运行目录是这个根的根目录；
    // 拿 `env.game` 去派生，官方根里的实例会读到 ULL 根下的存档 / 模组（用户的原话：串了）。
    let game = game_for(env, &instance.id);
    let base = base_mode(env, &game, &instance.id, &instance.version_id);
    let config = read_instance_config(&env.layout, &instance.id).map_err(|error| {
        host_reason(
            RUN_DIR_CONFIG_READ_FAILED_CODE,
            vec![("error", error.to_string())],
        )
    })?;
    let derivation = derive_game_dir(&game, &instance.version_id, base, config.as_ref(), None)
        .map_err(|error| {
            host_reason(
                RUN_DIR_DERIVE_FAILED_CODE,
                vec![("error", error.to_string())],
            )
        })?;
    Ok(derivation.game_dir)
}
