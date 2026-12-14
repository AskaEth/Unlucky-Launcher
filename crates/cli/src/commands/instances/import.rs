//! `ull instances import <path>`：把一个**外部游戏根**里的版本登记成实例（M718）。
//!
//! 与 `instances adopt` 的分工：
//! - `adopt` 只认**配置根**里的 `versions/<id>`，档案 id 是随机 UUID；
//! - `import` 接收游戏根（或它的 `versions/<id>`），按 `(根, 版本)` 算 `ext-<哈希>` 作 id
//!   ——与 GUI 的懒创建档案同 id，不会多出一条磁贴。根必须属于发现表（配置根 / 官方根 /
//!   规则②③），否则启动时按 id 反查不回去，会「看起来成功、启动到另一个副本」。
//!
//! 判据、落点与写盘边界全在 [`unlucky_core::game::adopt::import`]；本模块只做「路径 → 根 + 版本」
//! 的推导、参数映射与两条输出。写盘面与 `adopt` 一致：只写数据根的 `profiles.json` +
//! `config/instances/<id>.json`（+ 缺省运行目录），外部根一个字节都不动。
//!
//! # 幂等（零写入）
//!
//! 同一 `(根, 版本)` 第二次 ⇒ 成功、`created:false` / `already_imported:true`。本模块先跑一次
//! `dry_run:true` 的预检（零写盘），已导入就直接返回——连数据根锁都不取（锁会建 `.lock` 锚点），
//! 所以「第二次一个字节都不写」是真的。

use std::path::Path;

use serde_json::{json, Value};
use unlucky_core::game::adopt::{self, ImportOutcome, ImportRequest};
use unlucky_core::game::install::instance::Isolation;
use unlucky_core::game::roots::RootSource;
use unlucky_core::game::{AdoptTarget, GameLayout};
use unlucky_core::launch::time::{format_rfc3339_millis, now};

use crate::cli::model::InstancesImportArgs;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Report;

use super::adopt_shared::{candidate_json, map_error};

/// `ull instances import <path> [--version <id>] [--name N] [--isolation …] [--game-dir DIR] [--dry-run]`。
///
/// # Errors
///
/// 路径推不出根 + 版本（游戏根没给 `--version`）是用法错误；根不在发现表
/// （`adopt_import_root_not_discovered`）、版本不在盘上、候选不合格、id 冲突等由
/// [`unlucky_core::game::adopt::import`] 映射成稳定错误码。
pub fn run(ctx: &Ctx, args: &InstancesImportArgs) -> Result<Report, CliError> {
    let roots = ctx.roots();
    let (game, version_id) = resolve_source(&args.path, args.version_id.as_deref())?;
    // 预检：零写盘。已导入 / `--dry-run` 都在这一拍返回（不取锁 ⇒ 不留 `.lock` 锚点）。
    let preview = adopt::import(
        &ctx.layout(),
        &roots,
        &import_request(&game, &version_id, args, true),
    )
    .map_err(map_error)?;
    if preview.already_imported || args.dry_run {
        return Ok(report(&preview, args.dry_run));
    }
    let _lock = ctx.lock_data_root()?;
    let outcome = adopt::import(
        &ctx.layout(),
        &roots,
        &import_request(&game, &version_id, args, false),
    )
    .map_err(map_error)?;
    Ok(report(&outcome, false))
}

/// `<path>` → （游戏根布局, 版本 id）。
///
/// - `<…>/versions/<id>` ⇒ 根 = `versions` 的父目录，版本 = `<id>`（`--version` 只做核对）；
/// - 其它路径一律当游戏根：**必须**给 `--version`，不猜「哪个版本」。
fn resolve_source(path: &Path, version: Option<&str>) -> Result<(GameLayout, String), CliError> {
    let derived = derived_version(path)?;
    let root = match &derived {
        Some(_) => path
            .parent()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf()),
        None => path.to_path_buf(),
    };
    let version_id = match (version, derived) {
        (Some(explicit), Some(derived)) if explicit != derived => {
            return Err(CliError::usage(format!(
                "--version `{explicit}` 与路径推出的版本 `{derived}` 不一致"
            )))
        }
        (Some(explicit), _) => explicit.to_string(),
        (None, Some(derived)) => derived,
        (None, None) => {
            return Err(CliError::usage(
                "instances import <path>：路径是游戏根时需要用 --version <id> 指定版本",
            )
            .with_hint(
                "也可以直接给 versions/<id> 目录（根与版本会从路径推出来）；\
                 先 `%prog% instances scan` 看不漏掉哪些版本",
            ))
        }
    };
    Ok((GameLayout::new(root), version_id))
}

/// `<path>` 是不是 `versions/<id>`；是就返回 `<id>`。
fn derived_version(path: &Path) -> Result<Option<String>, CliError> {
    let is_under_versions = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "versions");
    if !is_under_versions {
        return Ok(None);
    }
    let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
        return Err(CliError::usage(format!(
            "版本目录名不是合法 UTF-8：{}",
            path.display()
        )));
    };
    Ok(Some(id.to_string()))
}

/// CLI 参数 → core 的 [`ImportRequest`]（隔离档在这里从 [`AdoptTarget`] 翻成 core 的三档）。
///
/// 缺省 `InstanceDir` 传 `(None, None)`——**不是** `Some(Isolation::Custom)`：后者要求 `game_dir`，
/// core 会报 `adopt_target_invalid`；缺省运行目录（ULL 数据区的独立目录）由 core 自己派生。
fn import_request(
    game: &GameLayout,
    version_id: &str,
    args: &InstancesImportArgs,
    dry_run: bool,
) -> ImportRequest {
    let (isolation, game_dir) = match &args.target {
        AdoptTarget::InstanceDir => (None, None),
        AdoptTarget::Shared => (Some(Isolation::Shared), None),
        AdoptTarget::VersionDir => (Some(Isolation::Isolated), None),
        AdoptTarget::Custom(dir) => (Some(Isolation::Custom), Some(dir.clone())),
    };
    ImportRequest {
        game: game.clone(),
        version_id: version_id.to_string(),
        name: args.name.clone(),
        isolation,
        game_dir,
        dry_run,
        created_at: Some(format_rfc3339_millis(now())),
    }
}

/// 一次的导入结果 → 人读 + `--json`（信封与 `instances adopt` 同形，多三个根字段）。
///
/// `dry_run` 取**命令行**那一位（不是 `outcome.dry_run`）：幂等命中是先跑预检发现的，
/// 那时 outcome 带着预检的 `dry_run:true`，而用户这一趟并没有加 `--dry-run`。
fn report(outcome: &ImportOutcome, dry_run: bool) -> Report {
    let plan = outcome.plan.as_ref();
    let instance = json!({
        "id": if dry_run { Value::Null } else { json!(outcome.instance_id) },
        "name": outcome.name,
        "version_id": outcome.version_id,
        "isolation": plan.map(|plan| plan.isolation.as_str()),
        "run_dir": plan.map(|plan| plan.run_dir.display().to_string()),
        "run_dir_source": plan.map(|plan| plan.target.as_str()),
        "config_path": outcome.config_path.as_ref().map(|path| path.display().to_string()),
        "created": outcome.created,
        "dir_created": outcome.dir_created,
    });
    let data = json!({
        "dry_run": dry_run,
        "source_root": outcome.root.display().to_string(),
        "source": source_id(outcome.source),
        "version_id": outcome.version_id,
        "already_imported": outcome.already_imported,
        "candidate": plan.map(|plan| candidate_json(&plan.candidate)),
        "instance": instance,
        "notes": outcome.notes,
    });
    let mut human = if outcome.already_imported {
        vec![format!(
            "已导入过：{}（{}）——没有写任何文件",
            outcome.name, outcome.instance_id
        )]
    } else if dry_run {
        vec![format!(
            "检查通过：{} 里的版本 {} 可导入（--dry-run：没有写任何文件）",
            outcome.root.display(),
            outcome.version_id
        )]
    } else {
        vec![format!(
            "已导入 {}（{}）：只写了本启动器的配置，外部根一个字节都没动",
            outcome.name, outcome.instance_id
        )]
    };
    if let Some(plan) = plan {
        human.push(format!(
            "  隔离档 {}（运行目录来源 {}），运行目录 {}",
            plan.isolation.as_str(),
            plan.target.as_str(),
            plan.run_dir.display()
        ));
    }
    if let Some(path) = &outcome.config_path {
        human.push(format!("  实例设置 {}", path.display()));
    }
    if outcome.dir_created {
        human.push("  已新建该运行目录（空目录；玩家数据由游戏自己往里写）".to_string());
    }
    if outcome.already_imported {
        human.push(format!("  所属根 {}", outcome.root.display()));
    }
    human.extend(outcome.notes.iter().map(|note| format!("  提示：{note}")));
    Report::new(data, human)
}

/// core 的根来源 → 对外的三档 id（与 presenter 的 `InstanceSource` 同一套词）。
fn source_id(source: RootSource) -> &'static str {
    match source {
        RootSource::Configured => "configured",
        RootSource::Official => "official",
        RootSource::Sibling | RootSource::Portable | RootSource::Extra => "extra",
    }
}

#[cfg(test)]
#[path = "tests/import.rs"]
mod tests;
