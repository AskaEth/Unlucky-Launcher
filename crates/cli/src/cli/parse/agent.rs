//! `agent` 子命令解析（`serve` / `config`）。
//!
//! 与 `parse::accounts` 同样的拆分理由：`parse.rs` 挨着 400 行硬上限，
//! 而且「MCP server 的参数」本来就是一撮独立的东西，混在主解析器里迟早长成一片。

use crate::cli::model::{AgentAskArgs, AgentServeArgs, Command};
use crate::cli::parse::ParsedArgs;
use crate::error::CliError;

use super::{ensure_no_positionals, parse_flags, require_single_positional};

/// 解析 `ull agent <sub>`。
///
/// # Errors
/// 缺子命令、未知子命令、未知选项、端口不是 1~65535 时返回用法错误。
pub fn parse_agent(tail: &[String]) -> Result<Command, CliError> {
    let Some(sub) = tail.first().map(String::as_str) else {
        return Err(
            CliError::usage("agent 需要子命令 serve|config|ask").with_hint(
                "%prog% agent serve / %prog% agent config / %prog% agent ask \"<prompt>\"",
            ),
        );
    };
    let rest = tail.get(1..).unwrap_or_default();
    match sub {
        "serve" => parse_serve(rest),
        "config" => parse_config(rest),
        "ask" => parse_ask(rest),
        other => Err(CliError::usage(format!(
            "agent 的子命令只有 serve|config|ask，收到 `{other}`"
        ))),
    }
}

/// `agent ask "<prompt>" [--allow-write]`（M658）。
fn parse_ask(rest: &[String]) -> Result<Command, CliError> {
    let parsed = parse_flags(rest, &[], &["allow-write"])?;
    let prompt = require_single_positional(&parsed, "agent ask \"<prompt>\"")?;
    Ok(Command::AgentAsk(AgentAskArgs {
        prompt,
        allow_write: parsed.has("allow-write"),
    }))
}

fn parse_serve(rest: &[String]) -> Result<Command, CliError> {
    let parsed = parse_flags(
        rest,
        &["port", "host"],
        &["stdio", "allow-write", "readonly"],
    )?;
    ensure_no_positionals(&parsed, "agent serve")?;
    if parsed.has("allow-write") && parsed.has("readonly") {
        return Err(CliError::usage(
            "--allow-write 与 --readonly 不能同时给（二选一）",
        ));
    }
    Ok(Command::AgentServe(AgentServeArgs {
        stdio: parsed.has("stdio"),
        port: optional_port(&parsed)?,
        host: parsed.value("host"),
        allow_write: parsed.has("allow-write"),
        readonly: parsed.has("readonly"),
    }))
}

fn parse_config(rest: &[String]) -> Result<Command, CliError> {
    let parsed = parse_flags(rest, &["port"], &[])?;
    ensure_no_positionals(&parsed, "agent config")?;
    Ok(Command::AgentConfig {
        port: optional_port(&parsed)?,
    })
}

fn optional_port(parsed: &ParsedArgs) -> Result<Option<u16>, CliError> {
    match parsed.value("port") {
        Some(raw) => Ok(Some(raw.parse::<u16>().map_err(|_| {
            CliError::usage(format!("--port 需要 1~65535，收到 `{raw}`"))
        })?)),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    /// M616 / CLI-01：`--readonly` 解析出来必须**进结构体**（此前解析器认这个 flag，模型里却没有
    /// 这个字段 ⇒ 设置里的 `allow_write` 永远压过它）。
    #[test]
    fn the_readonly_flag_lands_in_the_model() {
        let Command::AgentServe(args) =
            parse_agent(&owned(&["serve", "--readonly"])).expect("能解析")
        else {
            panic!("应为 agent serve");
        };
        assert!(args.readonly, "--readonly 必须落进 AgentServeArgs");
        assert!(!args.allow_write);
        assert!(!args.stdio, "没给 --stdio 时仍是 HTTP 形态");
    }

    /// M658：`agent ask` 的 prompt 进结构体，写权限缺省关、`--allow-write` 才开。
    #[test]
    fn ask_takes_one_prompt_and_defaults_to_read_only() {
        let Command::AgentAsk(args) =
            parse_agent(&owned(&["ask", "看看最近的崩溃"])).expect("应能解析")
        else {
            panic!("应为 agent ask");
        };
        assert_eq!(args.prompt, "看看最近的崩溃");
        assert!(!args.allow_write, "写工具必须显式打开");

        let Command::AgentAsk(args) =
            parse_agent(&owned(&["ask", "改配置", "--allow-write"])).expect("应能解析")
        else {
            panic!("应为 agent ask");
        };
        assert!(args.allow_write);

        let error = parse_agent(&owned(&["ask"])).expect_err("缺 prompt");
        assert_eq!(error.code(), "usage");
    }

    /// 互斥校验保留：两个 flag 同时给是用法错误（显式只读 vs 显式放开写，意思相反）。
    #[test]
    fn allow_write_and_readonly_stay_mutually_exclusive() {
        let error = parse_agent(&owned(&["serve", "--allow-write", "--readonly"]))
            .expect_err("两个 flag 互斥");
        assert_eq!(error.code(), "usage");
        assert!(
            error.message().contains("二选一"),
            "错误要指明怎么改：{}",
            error.message()
        );
    }
}
