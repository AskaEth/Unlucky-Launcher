//! `ull mods list <instance>`：列运行目录 `mods/` 里的文件（只读，M658）。
//!
//! 扫盘走 [`unlucky_core::addon::mods::scan`]（GUI 的 `presenter::host::mods` 同一个入口）：
//! 收哪些条目、跳过的具名原因、`mods/` 不存在算空列表而不是错误——三条都与 GUI 同一口径。
//! 启停在同目录的 [`super::mods_toggle`]（只改名，不写配置）；本命令**不启停、不删改**。

use serde_json::{json, Value};
use unlucky_core::addon::mods::{self, ModScan, SkipReason};

use crate::cli::LocalListArgs;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Report;

use super::instance;

/// `ull mods list <instance>`。
///
/// # Errors
///
/// 实例不存在、实例设置读不了、`mods/` 存在但不可用时返回用户错误。
pub fn run(ctx: &Ctx, args: &LocalListArgs) -> Result<Report, CliError> {
    let target = instance::resolve(ctx, &args.instance)?;
    let scan = mods::scan(&target.run_dir).map_err(|error| {
        CliError::user("mods_dir_unusable", format!("列 mods 失败：{error}"))
            .with_hint("`mods/` 若是符号链接或读不了，先修好目录；不存在不算错误")
    })?;
    let data = data(&target, &scan);
    let human = human(&target, &scan);
    Ok(Report::new(data, human))
}

fn data(target: &instance::Target, scan: &ModScan) -> Value {
    let entries: Vec<Value> = scan
        .entries
        .iter()
        .map(|entry| {
            json!({
                "file": entry.file,
                "name": entry.name,
                "enabled": entry.enabled,
                "bytes": entry.bytes,
                "old": entry.variant.is_old(),
            })
        })
        .collect();
    let skipped: Vec<Value> = scan
        .skipped
        .iter()
        .map(|skip| {
            json!({
                "file": skip.file,
                "reason": skip_id(skip.reason),
            })
        })
        .collect();
    json!({
        "instance": target.profile.id.as_str(),
        "name": target.profile.name,
        "run_dir": target.run_dir.display().to_string(),
        "dir": scan.dir.display().to_string(),
        "exists": scan.exists,
        "enabled": scan.enabled_count(),
        "disabled": scan.disabled_count(),
        "entries": entries,
        "skipped": skipped,
    })
}

fn human(target: &instance::Target, scan: &ModScan) -> Vec<String> {
    let mut lines = vec![
        format!(
            "实例 {}（{}）· 运行目录 {}",
            target.profile.name,
            target.profile.id.as_str(),
            target.run_dir.display()
        ),
        format!("  mods/：{}", scan.dir.display()),
    ];
    if !scan.exists {
        lines.push("  （mods/ 不存在：这个实例还没装过 mod）".to_string());
    }
    for entry in &scan.entries {
        lines.push(format!(
            "  [{}] {}  {} B{}",
            if entry.enabled { "启用" } else { "禁用" },
            entry.file,
            entry.bytes,
            if entry.variant.is_old() {
                "  （旧版本残留）"
            } else {
                ""
            }
        ));
    }
    for skip in &scan.skipped {
        lines.push(format!("  跳过 {}：{}", skip.file, skip_text(skip.reason)));
    }
    lines.push(format!(
        "  共 {} 个（启用 {} / 禁用 {}）",
        scan.entries.len(),
        scan.enabled_count(),
        scan.disabled_count()
    ));
    lines
}

/// 跳过原因的稳定 id（`--json` 用；与 `presenter` 的 `ModSkipKind` 是同一组事实）。
const fn skip_id(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::SymbolicLink => "symbolic_link",
        SkipReason::NotAFile => "not_a_file",
        SkipReason::UnsafeName => "unsafe_name",
        SkipReason::Unreadable => "unreadable",
    }
}

/// 跳过原因的人读一句（CLI 整段人读本来就是中文；`--json` 给稳定 id）。
const fn skip_text(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::SymbolicLink => "符号链接（不跟随）",
        SkipReason::NotAFile => "不是普通文件",
        SkipReason::UnsafeName => "名字过不了路径规则",
        SkipReason::Unreadable => "读不出元数据",
    }
}
