//! `ull screenshots open <instance>`：用系统文件管理器打开实例运行目录下的 `screenshots/`（M695）。
//!
//! # 目录不存在：**先建再开**（不是报错）
//!
//! `saves list` 对 `screenshots/` 缺失的口径是「空结果，不建目录」（M235：被动列表不该改变
//! 磁盘）。`open` 不一样——它是用户**主动**要打开一个文件夹：
//!
//! 1. 新实例还没有截图目录是常态（游戏第一次按 F2 才建）。把 `open` 做成「目录不存在就报错」，
//!    用户会先收到一句「找不到目录」，再去别处找地方建它；
//! 2. 空文件夹正是用户想看的答案（「截图放哪」），不是需要修的错误；
//! 3. 创建 `<run_dir>/screenshots/` 是幂等、无内容、游戏自己也会做的动作，不会让「这实例还没
//!    玩过」这类事实丢失（丢失的是 `saves list` 关心的 `exists` 字段，而 `open` 不报那个）。
//!
//! 守卫：路径已是符号链接 / 不是目录时**拒绝**（与 `mods/`、`saves/` 的「不跟随符号链接」同口径，
//! 避免跟着链接把实例目录外的内容当截图目录打开）；建目录失败报 `screenshots_unusable`。
//!
//! # 平台差异一行都不写
//!
//! 打开动作走 [`unlucky_core::platform::opener::open_dir`]（`explorer` / `open` / `xdg-open` 只在
//! core 的 `platform/opener.rs` 里）。CLI 只判「目录在不在、要不要建」，不 `cfg` 任何平台。

use std::path::Path;

use serde_json::{json, Value};
use unlucky_core::game::saves::screenshots_dir;
use unlucky_core::platform::opener::{self, OpenError};

use crate::cli::ScreenshotsOpenArgs;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Report;

use super::instance;

/// `ull screenshots open <instance>`。
///
/// # Errors
///
/// 实例不存在；`screenshots/` 是符号链接 / 不是目录 / 建不出来；系统打开器拉不起来。
pub fn run(ctx: &Ctx, args: &ScreenshotsOpenArgs) -> Result<Report, CliError> {
    run_with_opener(ctx, args, opener::open_dir)
}

/// 可注入打开器的实现（单测用假打开器，避免测试真的弹出文件管理器）。
pub(super) fn run_with_opener(
    ctx: &Ctx,
    args: &ScreenshotsOpenArgs,
    open: impl FnOnce(&Path) -> Result<(), OpenError>,
) -> Result<Report, CliError> {
    let target = instance::resolve(ctx, &args.instance)?;
    let dir = screenshots_dir(&target.run_dir);
    let created = ensure_dir(&dir)?;
    open(&dir).map_err(open_error)?;
    let data = data(&target, &dir, created);
    let human = human(&target, &dir, created);
    Ok(Report::new(data, human))
}

/// 确保 `screenshots/` 是一个**真实目录**；返回「这次是不是我们建的」。
fn ensure_dir(dir: &Path) -> Result<bool, CliError> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => Err(screenshots_error(
            dir,
            "是符号链接（不跟随：会把实例目录之外的内容当截图目录打开）",
        )),
        Ok(meta) if !meta.is_dir() => Err(screenshots_error(
            dir,
            "不是目录（同名文件挡住了 screenshots/）",
        )),
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(dir)
                .map_err(|error| screenshots_error(dir, &format!("建目录失败：{error}")))?;
            Ok(true)
        }
        Err(error) => Err(screenshots_error(dir, &format!("读元数据失败：{error}"))),
    }
}

fn screenshots_error(dir: &Path, detail: &str) -> CliError {
    CliError::user(
        "screenshots_unusable",
        format!("截图目录不可用（{}）：{detail}", dir.display()),
    )
    .with_hint("`screenshots/` 必须是一个真实目录；符号链接或同名文件请先处理")
    .with_detail(json!({ "path": dir.display().to_string() }))
}

fn open_error(error: OpenError) -> CliError {
    let reason = error.code();
    let args: serde_json::Map<String, Value> = error
        .args()
        .into_iter()
        .map(|(key, value)| (key.to_string(), Value::String(value)))
        .collect();
    CliError::user(
        "screenshots_open_failed",
        format!("打开截图目录失败：{error}"),
    )
    .with_hint("确认系统默认文件管理器可用；路径本身已确认是目录")
    .with_detail(json!({ "reason": reason, "args": args }))
}

fn data(target: &instance::Target, dir: &Path, created: bool) -> Value {
    json!({
        "instance": target.profile.id.as_str(),
        "name": target.profile.name,
        "run_dir": target.run_dir.display().to_string(),
        "dir": dir.display().to_string(),
        "created": created,
        "opened": true,
    })
}

fn human(target: &instance::Target, dir: &Path, created: bool) -> Vec<String> {
    vec![
        format!(
            "实例 {}（{}）· 运行目录 {}",
            target.profile.name,
            target.profile.id.as_str(),
            target.run_dir.display()
        ),
        format!("  screenshots/：{}", dir.display()),
        if created {
            "  （目录不存在，已创建）".to_string()
        } else {
            "  （目录已存在）".to_string()
        },
        "  已交给系统文件管理器打开".to_string(),
    ]
}
