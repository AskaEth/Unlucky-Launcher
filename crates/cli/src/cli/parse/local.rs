//! `mods` / `saves` / `screenshots` 子命令解析（M658 列表；M695 启停与截图目录）。
//!
//! | 命令 | 子命令 | 形态 |
//! |---|---|---|
//! | `mods` | `list` / `enable` / `disable` | `list <instance>`；`enable|disable <instance> <file> [--dry-run]` |
//! | `saves` | `list` | `list <instance>` |
//! | `screenshots` | `open` | `open <instance>` |
//!
//! 仍未实现的子命令只有 `instances import`（依赖「从其他启动器导入登记」，见 12 §6），它的拒绝
//! 在 `parse/instances.rs` 的未知子命令分支里。

use crate::cli::model::{Command, LocalListArgs, ModsToggleArgs, ScreenshotsOpenArgs};
use crate::error::CliError;

use super::parse_flags;

/// `ull mods list|enable|disable …`。
///
/// # Errors
///
/// 缺子命令、未知子命令、缺实例/文件名、多余参数时返回用法错误。
pub fn parse_mods(tail: &[String]) -> Result<Command, CliError> {
    match tail.first().map(String::as_str) {
        Some("list") => parse_list(tail, "mods", Command::ModsList),
        Some("enable") => parse_toggle(tail, true),
        Some("disable") => parse_toggle(tail, false),
        None => Err(CliError::usage("mods 需要子命令 list|enable|disable")
            .with_hint("%prog% mods list <instance> / %prog% mods enable <instance> <file>")),
        Some(other) => Err(CliError::usage(format!(
            "mods 的子命令只有 list|enable|disable，收到 `{other}`"
        ))
        .with_hint("%prog% mods list <instance>")),
    }
}

/// `ull saves list <instance>`。
///
/// # Errors
///
/// 同 [`parse_mods`]（只接受 `list`）。
pub fn parse_saves(tail: &[String]) -> Result<Command, CliError> {
    match tail.first().map(String::as_str) {
        Some("list") => parse_list(tail, "saves", Command::SavesList),
        None => {
            Err(CliError::usage("saves 需要子命令 list").with_hint("%prog% saves list <instance>"))
        }
        Some(other) => Err(
            CliError::usage(format!("saves 的子命令只有 list，收到 `{other}`"))
                .with_hint("%prog% saves list <instance>"),
        ),
    }
}

/// `ull screenshots open <instance>`。
///
/// # Errors
///
/// 缺子命令、非 `open`、缺实例、多余参数时返回用法错误。
pub fn parse_screenshots(tail: &[String]) -> Result<Command, CliError> {
    let Some(sub) = tail.first().map(String::as_str) else {
        return Err(CliError::usage("screenshots 需要子命令 open")
            .with_hint("%prog% screenshots open <instance>"));
    };
    if sub != "open" {
        return Err(
            CliError::usage(format!("screenshots 的子命令只有 open，收到 `{sub}`"))
                .with_hint("%prog% screenshots open <instance>"),
        );
    }
    let parsed = parse_flags(tail.get(1..).unwrap_or_default(), &[], &[])?;
    let instance = single_instance(parsed.positionals.as_slice(), "screenshots open")?;
    Ok(Command::ScreenshotsOpen(ScreenshotsOpenArgs { instance }))
}

/// `list <instance>`（`mods` / `saves` 共用）。
fn parse_list(
    tail: &[String],
    name: &str,
    build: fn(LocalListArgs) -> Command,
) -> Result<Command, CliError> {
    let parsed = parse_flags(tail.get(1..).unwrap_or_default(), &[], &[])?;
    let instance = single_instance(parsed.positionals.as_slice(), &format!("{name} list"))?;
    Ok(build(LocalListArgs { instance }))
}

/// `enable|disable <instance> <file> [--dry-run]`。
fn parse_toggle(tail: &[String], enabled: bool) -> Result<Command, CliError> {
    let name = if enabled { "enable" } else { "disable" };
    let usage = format!("mods {name} <instance> <file>");
    let parsed = parse_flags(tail.get(1..).unwrap_or_default(), &[], &["dry-run"])?;
    let (instance, file) = match parsed.positionals.as_slice() {
        [instance, file] => (instance.clone(), file.clone()),
        [] => {
            return Err(CliError::usage(format!(
                "mods {name} 需要实例与文件名：%prog% {usage}"
            )))
        }
        [_] => {
            return Err(CliError::usage(format!(
                "mods {name} 缺少文件名：%prog% {usage}"
            )))
        }
        _ => {
            return Err(CliError::usage(format!(
                "mods {name} 只接受一个实例与一个文件名，收到 {} 个参数",
                parsed.positionals.len()
            ))
            .with_hint(format!("%prog% {usage}")))
        }
    };
    Ok(Command::ModsToggle(ModsToggleArgs {
        instance,
        file,
        enabled,
        dry_run: parsed.has("dry-run"),
    }))
}

fn single_instance(positionals: &[String], usage: &str) -> Result<String, CliError> {
    match positionals {
        [only] => Ok(only.clone()),
        [] => Err(CliError::usage(format!(
            "缺少实例：%prog% {usage} <instance>"
        ))),
        _ => Err(CliError::usage(format!(
            "{usage} 只接受一个实例，收到 {} 个",
            positionals.len()
        ))
        .with_hint(format!("%prog% {usage} <instance>"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn mods_list_takes_one_instance() {
        let Command::ModsList(args) = parse_mods(&owned(&["list", "生存"])).expect("应能解析")
        else {
            panic!("应为 mods list");
        };
        assert_eq!(args.instance, "生存");
    }

    #[test]
    fn mods_enable_and_disable_parse_both_directions_and_dry_run() {
        let Command::ModsToggle(args) =
            parse_mods(&owned(&["enable", "生存", "sodium.jar"])).expect("应能解析")
        else {
            panic!("应为 mods enable");
        };
        assert_eq!(args.instance, "生存");
        assert_eq!(args.file, "sodium.jar");
        assert!(args.enabled);
        assert!(!args.dry_run);

        let Command::ModsToggle(args) =
            parse_mods(&owned(&["disable", "--dry-run", "生存", "sodium.jar"])).expect("应能解析")
        else {
            panic!("应为 mods disable");
        };
        assert!(!args.enabled);
        assert!(args.dry_run);

        // `--dry-run` 放在末尾同样成立（与其它子命令的解析口径一致）。
        let Command::ModsToggle(args) =
            parse_mods(&owned(&["enable", "生存", "x.jar", "--dry-run"])).expect("应能解析")
        else {
            panic!("应为 mods enable");
        };
        assert!(args.dry_run);
    }

    #[test]
    fn saves_list_takes_one_instance() {
        let Command::SavesList(args) = parse_saves(&owned(&["list", "3f2a1c"])).expect("应能解析")
        else {
            panic!("应为 saves list");
        };
        assert_eq!(args.instance, "3f2a1c");
    }

    #[test]
    fn screenshots_open_takes_one_instance() {
        let Command::ScreenshotsOpen(args) =
            parse_screenshots(&owned(&["open", "生存"])).expect("应能解析")
        else {
            panic!("应为 screenshots open");
        };
        assert_eq!(args.instance, "生存");
    }

    #[test]
    fn unknown_subcommands_and_missing_instances_are_usage_errors() {
        for args in [
            vec!["unknown", "x"],
            vec!["list"],
            vec!["list", "a", "b"],
            // enable/disable 缺文件名仍是用法错误（不是命令期失败）。
            vec!["enable", "x"],
            vec!["disable"],
        ] {
            let error = parse_mods(&owned(&args)).expect_err("应拒绝");
            assert_eq!(error.code(), "usage", "{args:?}");
        }
        for args in [vec!["list"], vec!["open"], vec!["open", "a", "b"]] {
            let error = parse_screenshots(&owned(&args)).expect_err("应拒绝");
            assert_eq!(error.code(), "usage", "{args:?}");
        }
        let error = parse_saves(&[]).expect_err("缺子命令");
        assert!(error.message().contains("list"), "{}", error.message());
        let error = parse_saves(&owned(&["open", "x"])).expect_err("saves 没有 open");
        assert_eq!(error.code(), "usage");
    }
}
