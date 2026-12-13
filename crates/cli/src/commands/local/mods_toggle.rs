//! `ull mods enable|disable <instance> <file> [--dry-run]`：启停一个 mod（M695）。
//!
//! **改名逻辑一行都不在 CLI 里**：实跑调 [`unlucky_core::addon::mods::set_enabled`]，预演调
//! [`unlucky_core::addon::mods::plan_set_enabled`]——两者共用 core 的同一份五条守卫（裸文件名 /
//! `mods/` 不是符号链接 / 目标是普通文件 / 不覆盖同名 / 不做跨盘兜底）。CLI 只做三件事：定位
//! 实例、把 `ModError` 翻成带稳定 id 的 [`CliError`]、两种渲染。
//!
//! # 退出码（M695 塔裁决）
//!
//! | 结果 | 退出码 | `--json` |
//! |---|---|---|
//! | 真的改了名（或 `--dry-run` 预演说会改） | `0` | `changed=true`（预演另带 `dry_run=true`） |
//! | 本来就是这个状态（幂等 no-op） | `0` | `changed=false` |
//! | 找不到文件 | `1` | `error.code=mod_not_found` |
//! | 其它启停失败 | `1` | `error.code=mod_toggle_failed` + `error.detail.reason` |
//!
//! no-op **不借 3**：`3` 在项目里已经钉成 `pack import` 的「部分成功」，脚本按码分支时不能
//! 再把「什么都没发生」混进去。幂等命令退 0 是通行做法，区别看 `changed`。
//!
//! # 不判断游戏是否在跑
//!
//! Windows 上游戏进程会锁住 jar，rename 失败时 core 报 `ModError::Rename`，这里翻成
//! `mod_toggle_failed` + `reason=rename_failed`，hint 提醒「关掉游戏再试」——不在上层猜进程状态。

use serde_json::{json, Value};
use unlucky_core::addon::mods::{self, ModError, ModToggle, ModTogglePlan};

use crate::cli::ModsToggleArgs;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Report;

use super::instance;

/// `ull mods enable|disable <instance> <file> [--dry-run]`。
///
/// # Errors
///
/// 实例不存在；`ModError` 的六种失败（缺文件 / 名字不安全 / `mods/` 不可用 / 不是普通文件 /
/// 同名冲突 / rename 失败）。
pub fn run(ctx: &Ctx, args: &ModsToggleArgs) -> Result<Report, CliError> {
    let target = instance::resolve(ctx, &args.instance)?;
    let dir = mods::mods_dir(&target.run_dir);

    if args.dry_run {
        let plan = mods::plan_set_enabled(&target.run_dir, &args.file, args.enabled)
            .map_err(|error| map_error(error, &args.instance))?;
        let data = plan_data(&target, &dir, args, &plan);
        let human = plan_human(&target, &dir, args, &plan);
        return Ok(Report::new(data, human));
    }

    let toggle = mods::set_enabled(&target.run_dir, &args.file, args.enabled)
        .map_err(|error| map_error(error, &args.instance))?;
    let data = done_data(&target, &dir, args, &toggle);
    let human = done_human(&target, &dir, args, &toggle);
    Ok(Report::new(data, human))
}

fn base_data(target: &instance::Target, dir: &std::path::Path, args: &ModsToggleArgs) -> Value {
    json!({
        "instance": target.profile.id.as_str(),
        "name": target.profile.name,
        "run_dir": target.run_dir.display().to_string(),
        "dir": dir.display().to_string(),
        "file": args.file,
        "enabled": args.enabled,
        "action": action_text(args.enabled),
        "dry_run": args.dry_run,
    })
}

fn plan_data(
    target: &instance::Target,
    dir: &std::path::Path,
    args: &ModsToggleArgs,
    plan: &ModTogglePlan,
) -> Value {
    let mut data = base_data(target, dir, args);
    data["from"] = json!(plan.from);
    data["to"] = json!(plan.to);
    data["enabled"] = json!(plan.enabled);
    data["already"] = json!(plan.already);
    data["would_change"] = json!(!plan.already);
    data["changed"] = json!(false);
    data
}

fn done_data(
    target: &instance::Target,
    dir: &std::path::Path,
    args: &ModsToggleArgs,
    toggle: &ModToggle,
) -> Value {
    let mut data = base_data(target, dir, args);
    data["from"] = json!(toggle.from);
    data["to"] = json!(toggle.to);
    data["enabled"] = json!(toggle.enabled);
    data["already"] = json!(!toggle.renamed);
    data["would_change"] = json!(toggle.renamed);
    data["changed"] = json!(toggle.renamed);
    data
}

fn plan_human(
    target: &instance::Target,
    dir: &std::path::Path,
    args: &ModsToggleArgs,
    plan: &ModTogglePlan,
) -> Vec<String> {
    let mut lines = header(target, dir);
    if plan.already {
        lines.push(format!(
            "  {} 已是{}状态，未改动（--dry-run）",
            plan.from,
            state_text(plan.enabled)
        ));
    } else {
        lines.push(format!(
            "  将{}：{} → {}（--dry-run：未改动）",
            action_text(args.enabled),
            plan.from,
            plan.to
        ));
    }
    lines
}

fn done_human(
    target: &instance::Target,
    dir: &std::path::Path,
    args: &ModsToggleArgs,
    toggle: &ModToggle,
) -> Vec<String> {
    let mut lines = header(target, dir);
    if toggle.renamed {
        lines.push(format!(
            "  已{}：{} → {}",
            action_text(args.enabled),
            toggle.from,
            toggle.to
        ));
    } else {
        lines.push(format!(
            "  {} 已是{}状态，未改动",
            toggle.from,
            state_text(toggle.enabled)
        ));
    }
    lines
}

fn header(target: &instance::Target, dir: &std::path::Path) -> Vec<String> {
    vec![
        format!(
            "实例 {}（{}）· 运行目录 {}",
            target.profile.name,
            target.profile.id.as_str(),
            target.run_dir.display()
        ),
        format!("  mods/：{}", dir.display()),
    ]
}

const fn action_text(enabled: bool) -> &'static str {
    if enabled {
        "启用"
    } else {
        "禁用"
    }
}

const fn state_text(enabled: bool) -> &'static str {
    if enabled {
        "启用"
    } else {
        "禁用"
    }
}

/// `ModError` → 带稳定 id 的 CLI 错误。
///
/// 只有「找不到文件」自成一个码（脚本最常见的分支是「名字打错了」）；其余失败统一
/// `mod_toggle_failed`，具体原因进 `error.detail.reason`。
fn map_error(error: ModError, instance: &str) -> CliError {
    let reason = reason_id(&error);
    let file = error_file(&error);
    let (code, hint) = match &error {
        ModError::NotFound { .. } => (
            "mod_not_found",
            "用 `%prog% mods list <instance>` 看 mods/ 里的实际文件名（含 `.disabled` 后缀）",
        ),
        ModError::UnsafeName { .. } => (
            "mod_toggle_failed",
            "只接受 `mods/` 下的裸文件名（如 `sodium.jar`），不要带路径分隔符",
        ),
        ModError::ModsDirUnusable { .. } => (
            "mod_toggle_failed",
            "`mods/` 不存在时要先装 mod；是符号链接或读不了时先修好目录",
        ),
        ModError::NotARegularFile { .. } => (
            "mod_toggle_failed",
            "目标是目录或符号链接，不是「可以启停的 mod」",
        ),
        ModError::Collision { .. } => (
            "mod_toggle_failed",
            "同名文件已存在（可能是另一个 mod）——本命令不覆盖，请先处理它",
        ),
        ModError::Rename { .. } => (
            "mod_toggle_failed",
            "文件可能正被游戏占用（Windows 会锁住 jar），关掉游戏再试",
        ),
    };
    CliError::user(code, error.to_string())
        .with_hint(hint)
        .with_detail(json!({
            "reason": reason,
            "instance": instance,
            "file": file,
        }))
}

/// 稳定原因 id（`--json` 的 `error.detail.reason`）。
const fn reason_id(error: &ModError) -> &'static str {
    match error {
        ModError::UnsafeName { .. } => "unsafe_name",
        ModError::ModsDirUnusable { .. } => "mods_dir_unusable",
        ModError::NotFound { .. } => "not_found",
        ModError::NotARegularFile { .. } => "not_a_regular_file",
        ModError::Collision { .. } => "collision",
        ModError::Rename { .. } => "rename_failed",
    }
}

/// 错误里带的文件名（detail 用；没有文件名时给空串）。
fn error_file(error: &ModError) -> &str {
    match error {
        ModError::UnsafeName { file, .. }
        | ModError::NotFound { file, .. }
        | ModError::NotARegularFile { file, .. }
        | ModError::Collision { file, .. }
        | ModError::Rename { file, .. } => file,
        ModError::ModsDirUnusable { .. } => "",
    }
}
