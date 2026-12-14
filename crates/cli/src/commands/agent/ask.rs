//! `ull agent ask "<prompt>" [--allow-write]`：单轮问答（M658 / CLI-1）。
//!
//! 走**现有 agent 工具内核**，不开第二套引擎：注册表 [`build_v1_registry`]（与 MCP server、
//! GUI 同一个）、对话循环 [`Brain`]、审计 [`JsonlAudit`]、确认闸门 [`NoUiGate`]。
//!
//! ## 为什么不用 `brain::session::Session`
//!
//! `Session::open` 固定装**完整**注册表，而 `agent ask` 的缺省是只读（写工具要显式
//! `--allow-write` 才挂）。本命令按同一套零件装配，只多一步
//! `ToolRegistry::read_only_subset`；`Session` 的注释里「装配顺序」在这里逐条照做。
//!
//! ## 安全边界
//!
//! - 缺省只读：模型**看不到** `set_config`（物理上不在注册表里，不是列表过滤）；
//! - `--allow-write` 也**不**打开 YOLO：敏感键照旧走分级确认，而 CLI 没有确认弹窗
//!   （[`NoUiGate`] fail-closed）⇒ 拒绝并留审计。要改敏感项请去 GUI 设置页；
//! - 审计落到 `<数据根>/agent/audit/`，与 `agent serve` 同一份。

use std::sync::Arc;

use serde_json::json;
use unlucky_agent::audit::{audit_dir, JsonlAudit};
use unlucky_agent::brain::provider::{ProviderConfig, ProviderError};
use unlucky_agent::brain::rig::RigProvider;
use unlucky_agent::brain::{
    Brain, BrainConfig, BrainDeps, BrainError, ChatMessage, ProviderFactory, StopReason,
    DEFAULT_MAX_STEPS,
};
use unlucky_agent::clock::SharedClock;
use unlucky_agent::confirm::{NoUiGate, YoloSwitch};
use unlucky_agent::event::NoopSink;
use unlucky_agent::tools::build_v1_registry;

use crate::cli::AgentAskArgs;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Report;

use super::probe::{self, AiSettings, Missing};

/// `ull agent ask`。
///
/// # Errors
///
/// 未配置 provider（缺端点/模型/密钥）、provider 装配/调用失败、注册表非法时返回用户或内部错误。
pub fn run(ctx: &Ctx, args: &AgentAskArgs) -> Result<Report, CliError> {
    run_with(ctx, args, &RigProvider::factory())
}

/// 可注入 provider 的装配入口（单测用假件；生产走 [`run`]）。
///
/// # Errors
///
/// 同 [`run`]。
pub(crate) fn run_with(
    ctx: &Ctx,
    args: &AgentAskArgs,
    factory: &ProviderFactory,
) -> Result<Report, CliError> {
    let settings = AiSettings::load(&ctx.launcher_config());
    let provider_config = settings.to_config().map_err(not_configured)?;
    let provider = factory(&provider_config).map_err(|error| provider_error(&error, &settings))?;

    let ports = super::ports::build(ctx);
    let registry = Arc::new(
        build_v1_registry(&ports)
            .map_err(|error| CliError::internal("agent_registry", error.to_string()))?,
    );
    let registry = if args.allow_write {
        registry
    } else {
        Arc::new(registry.read_only_subset())
    };

    let clock: SharedClock = Arc::new(unlucky_agent::clock::SystemClock);
    let audit = Arc::new(JsonlAudit::new(
        audit_dir(&ctx.layout().data()),
        Arc::clone(&clock),
    ));
    let deps = BrainDeps::new(
        audit,
        Arc::new(NoUiGate),
        YoloSwitch::fixed(false),
        Arc::clone(&clock),
        Arc::new(NoopSink),
    );
    let brain = Brain::new(
        provider,
        Arc::clone(&registry),
        deps,
        BrainConfig::default(),
    );
    let session_id = format!("cli-{}", clock.now_unix_ms());
    let mut history: Vec<ChatMessage> = Vec::new();
    let outcome = unlucky_core::download::blocking::block_on(async {
        brain
            .run_turn(&session_id, &mut history, &args.prompt)
            .await
    })
    .map_err(|error| brain_error(error, &settings))?;

    Ok(report(args, &provider_config, &outcome))
}

fn report(
    args: &AgentAskArgs,
    config: &ProviderConfig,
    outcome: &unlucky_agent::brain::TurnOutcome,
) -> Report {
    let stopped = match outcome.stopped_reason {
        StopReason::Completed => "completed",
        StopReason::StepLimit => "step_limit",
    };
    let data = json!({
        "answer": outcome.text.clone(),
        "provider": config.kind.setting_value(),
        "model": config.model.clone(),
        "read_only": !args.allow_write,
        "steps": outcome.steps,
        "tool_calls": outcome.tool_calls,
        "stopped_reason": stopped,
    });

    let mut human: Vec<String> = if outcome.text.trim().is_empty() {
        vec!["（模型没有给出文本回答）".to_string()]
    } else {
        outcome.text.lines().map(str::to_string).collect()
    };
    if outcome.stopped_reason == StopReason::StepLimit {
        human.push(format!(
            "（已达到工具调用上限 {DEFAULT_MAX_STEPS} 步，回答可能不完整）"
        ));
    }
    Report::new(data, human)
}

/// 「还没配置」：说清缺哪一项（机器可读 `detail.missing`），并给出两条下一步。
fn not_configured(missing: Missing) -> CliError {
    let what = match missing {
        Missing::Disabled => "AI 已禁用（ai.enabled=false 或 ai.provider=disabled）",
        Missing::Provider => "ai.provider 不是已知取值（openai_compatible / anthropic / ollama）",
        Missing::BaseUrl => "ai.base_url 为空（OpenAI 兼容形态必须显式填端点）",
        Missing::Model => "ai.model 为空",
        Missing::ApiKey => "ai.api_key 为空（Anthropic 形态需要密钥）",
    };
    CliError::user("ai_not_configured", format!("AI 未配置：{what}"))
        .with_hint(
            "在设置 → AI 里填好端点/模型/密钥；或 `%prog% config set ai.base_url <url>`、\
             `%prog% config set ai.model <name>`（`%prog% config get ai.provider` 看当前提供方）",
        )
        .with_detail(json!({ "missing": missing.as_str() }))
}

/// provider 装配失败（配置通过 `validate` 但端点构造不出来）。
fn provider_error(error: &ProviderError, settings: &AiSettings) -> CliError {
    CliError::user(
        "ai_provider_unavailable",
        format!("LLM provider 装配失败：{}", scrub(error, settings)),
    )
    .with_hint(
        "检查 ai.provider / ai.base_url / ai.model / ai.api_key（`%prog% config get ai.provider`）",
    )
}

/// 对话期失败：分档给结论，provider 原文先脱敏。
fn brain_error(error: BrainError, settings: &AiSettings) -> CliError {
    match error {
        BrainError::Disabled => CliError::user(
            "ai_disabled",
            "AI 已禁用：请在设置 → AI 中配置端点（规则引擎诊断不受影响）",
        ),
        BrainError::Provider(error) => CliError::user(
            "ai_provider_failed",
            format!("LLM 调用失败：{}", scrub(&error, settings)),
        )
        .with_hint(
            "端点可达吗？模型名对不对？`%prog% config get ai.model` / `ai.base_url` 看当前值",
        ),
        BrainError::Timeout { secs } => {
            CliError::user("ai_timeout", format!("请求超时：{secs} 秒没有收到任何响应"))
                .with_hint("本地模型先确认服务在跑；远端端点检查网络/代理后重试")
        }
        BrainError::Cancelled => CliError::user(
            "ai_cancelled",
            "本轮已被取消（CLI 没有取消入口，可能是调用方中断）",
        ),
    }
}

/// 错误文本脱敏（本次密钥原文换成掩码）；密钥字段从不进 JSON/日志。
fn scrub(error: &ProviderError, settings: &AiSettings) -> String {
    let secret = settings
        .api_key
        .as_deref()
        .filter(|key| !key.trim().is_empty());
    probe::scrub(&error.to_string(), secret)
}

#[cfg(test)]
#[path = "ask/tests.rs"]
mod tests;
