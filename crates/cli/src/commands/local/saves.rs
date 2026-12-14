//! `ull saves list <instance>`：列运行目录 `saves/` 的世界与 `screenshots/` 的截图（只读，M658）。
//!
//! 扫盘走 [`unlucky_core::game::saves::scan`]（GUI 的 `presenter::host::saves` 同一个入口）：
//! 两个目录一次读回，目录不存在 = 空结果（新实例的常态，不是错误），坏条目逐条进 `skipped`。
//! 本命令不做重命名 / 删除 / 备份——那三个写操作只在 GUI 里，CLI 这版不提供。

use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};
use unlucky_core::game::saves::{self, Area, SavesScan, SkipKind};

use crate::cli::LocalListArgs;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Report;

use super::instance;

/// `ull saves list <instance>`。
///
/// # Errors
///
/// 实例不存在、实例设置读不了、`saves/` / `screenshots/` 存在但不可用时返回用户错误。
pub fn run(ctx: &Ctx, args: &LocalListArgs) -> Result<Report, CliError> {
    let target = instance::resolve(ctx, &args.instance)?;
    let scan = saves::scan(&target.run_dir).map_err(|error| {
        CliError::user("saves_dir_unusable", format!("列存档失败：{error}")).with_hint(
            "`saves/` 或 `screenshots/` 若是符号链接或读不了，先修好目录；不存在不算错误",
        )
    })?;
    let data = data(&target, &scan);
    let human = human(&target, &scan);
    Ok(Report::new(data, human))
}

fn data(target: &instance::Target, scan: &SavesScan) -> Value {
    let worlds: Vec<Value> = scan
        .worlds
        .iter()
        .map(|world| {
            json!({
                "dir": world.dir,
                "icon": world.icon,
                "modified_ms": world.modified_ms,
            })
        })
        .collect();
    let screenshots: Vec<Value> = scan
        .screenshots
        .iter()
        .map(|shot| {
            json!({
                "file": shot.file,
                "bytes": shot.bytes,
                "modified_ms": shot.modified_ms,
            })
        })
        .collect();
    let skipped: Vec<Value> = scan
        .skipped
        .iter()
        .map(|skip| {
            json!({
                "area": area_id(skip.area),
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
        "worlds": worlds,
        "screenshots_dir": scan.screenshots_dir.display().to_string(),
        "screenshots_exists": scan.screenshots_exists,
        "screenshots": screenshots,
        "skipped": skipped,
        "counts": {
            "worlds": scan.worlds.len(),
            "screenshots": scan.screenshots.len(),
            "skipped": scan.skipped.len(),
        },
    })
}

fn human(target: &instance::Target, scan: &SavesScan) -> Vec<String> {
    let mut lines = vec![
        format!(
            "实例 {}（{}）· 运行目录 {}",
            target.profile.name,
            target.profile.id.as_str(),
            target.run_dir.display()
        ),
        format!(
            "  世界 {} 个（saves/：{}）",
            scan.worlds.len(),
            scan.dir.display()
        ),
    ];
    if scan.worlds.is_empty() {
        lines.push(if scan.exists {
            "  （还没有世界）".to_string()
        } else {
            "  （saves/ 不存在：这个实例还没存过档）".to_string()
        });
    }
    for world in &scan.worlds {
        lines.push(format!(
            "  {}  {}{}",
            world.dir,
            iso(world.modified_ms),
            if world.icon { "  [有图标]" } else { "" }
        ));
    }
    lines.push(format!(
        "  截图 {} 张（screenshots/：{}）",
        scan.screenshots.len(),
        scan.screenshots_dir.display()
    ));
    if scan.screenshots.is_empty() {
        lines.push(if scan.screenshots_exists {
            "  （还没有截图）".to_string()
        } else {
            "  （screenshots/ 不存在）".to_string()
        });
    }
    for shot in &scan.screenshots {
        lines.push(format!(
            "  {}  {} B  {}",
            shot.file,
            shot.bytes,
            iso(shot.modified_ms)
        ));
    }
    for skip in &scan.skipped {
        lines.push(format!(
            "  跳过 {}/{}：{}",
            area_id(skip.area),
            skip.file,
            skip_text(skip.reason)
        ));
    }
    lines
}

/// UTC 毫秒 → RFC-3339；取不到时直说「时间未知」，不拿 1970 或「刚刚」冒充。
fn iso(ms: Option<u64>) -> String {
    ms.map_or_else(
        || "时间未知".to_string(),
        |ms| {
            unlucky_core::launch::time::format_rfc3339_millis(
                UNIX_EPOCH + Duration::from_millis(ms),
            )
        },
    )
}

/// 条目来自哪个目录（`--json` 用）。
const fn area_id(area: Area) -> &'static str {
    match area {
        Area::Saves => "saves",
        Area::Screenshots => "screenshots",
    }
}

/// 跳过原因的稳定 id（与 `presenter` 的 `SavesSkipKind` 是同一组事实）。
const fn skip_id(reason: SkipKind) -> &'static str {
    match reason {
        SkipKind::SymbolicLink => "symbolic_link",
        SkipKind::NotADirectoryExpected => "not_a_directory",
        SkipKind::NotAFile => "not_a_file",
        SkipKind::UnsafeName => "unsafe_name",
        SkipKind::Unreadable => "unreadable",
        SkipKind::NotAnImage => "not_an_image",
    }
}

/// 跳过原因的人读一句。
const fn skip_text(reason: SkipKind) -> &'static str {
    match reason {
        SkipKind::SymbolicLink => "符号链接（不跟随）",
        SkipKind::NotADirectoryExpected => "不是目录",
        SkipKind::NotAFile => "不是普通文件",
        SkipKind::UnsafeName => "名字过不了路径规则",
        SkipKind::Unreadable => "读不出元数据",
        SkipKind::NotAnImage => "不是认得的图片",
    }
}
