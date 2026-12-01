//! AI 与 MCP 两段（`ai.*` 六键 + `agent.mcp.*` 四键，M548 从 `keys.rs` 拆出，那边贴着 400 行硬线）。
//!
//! 两段在拆分前就是相邻的连续登记项，这里整段搬来、顺序逐项不变；主表只留一行
//! `.with_all(ai::specs())`。三个 MCP 开关为什么默认「关 / 只读」（02 §1）随代码一起搬。

use crate::setting::spec::{AiPolicy, SettingSpec, ValueKind};

use super::AI_PROVIDERS;

/// AI 与 MCP 两段的全部登记项（主表一行 `.with_all(ai::specs())`）。
#[must_use]
pub fn specs() -> Vec<SettingSpec> {
    vec![
        SettingSpec::bool(
            "ai.enabled",
            true,
            AiPolicy::silent(),
            "启用内置 AI agent（关闭后规则引擎诊断仍可用）",
        ),
        SettingSpec::enumeration(
            "ai.provider",
            "openai_compatible",
            AI_PROVIDERS,
            AiPolicy::sensitive(),
            "LLM 提供方：openai_compatible（含本地 llama.cpp/DeepSeek/Qwen）/ anthropic / ollama / disabled",
        ),
        SettingSpec::text(
            "ai.base_url",
            "",
            512,
            AiPolicy::sensitive(),
            "LLM 端点 base_url（OpenAI 兼容形态）",
        )
        // M640：端点地址的凭据在 userinfo 里（`https://user:token@relay/v1`）。备份里只打掉口令，
        // 没 userinfo 的普通地址逐字不变——它要能回滚。
        .secret_url(),
        SettingSpec::text(
            "ai.model",
            "",
            128,
            AiPolicy::audited(),
            "模型名（如 gpt-4o-mini / deepseek-chat）",
        ),
        SettingSpec::bool(
            "ai.yolo",
            false,
            AiPolicy::sensitive(),
            "自动批准全部工具调用（审计照记，白名单不变）",
        ),
        SettingSpec::bool(
            "ai.crash_auto_analyze",
            true,
            AiPolicy::audited(),
            "崩溃时自动展开助手分析本次日志（AI 已配置且规则引擎没有确定结论时）",
        ),
        SettingSpec::new(
            "ai.api_key",
            ValueKind::Text { max_len: 4096 },
            serde_json::Value::Null,
            AiPolicy::locked(),
            "LLM API 密钥——AI 永不读写的凭据（D9）",
        )
        // M640：凭据键。备份里这个值换成占位符——一份带明文的备份没有任何回滚价值。
        .secret(),
        // M39（P3 MCP server，02 §0「传输定论」）：对外 agent 工具服务。
        // 三个开关默认「关 / 只读」——外部客户端拿到的是与内置客户端**同一注册表**的工具，
        // 但写权限必须用户显式打开（02 §1「同一注册表、同一安全策略、同一审计日志」）。
        SettingSpec::bool(
            "agent.mcp.enabled",
            false,
            AiPolicy::sensitive(),
            "对外 MCP server 总开关（127.0.0.1 上的 Streamable HTTP；stdio 形态按需显式启动）",
        ),
        SettingSpec::int(
            "agent.mcp.port",
            47823,
            (1024, 65535),
            AiPolicy::sensitive(),
            "MCP server 的 Streamable HTTP 端口（只绑 127.0.0.1）",
        ),
        SettingSpec::bool(
            "agent.mcp.allow_write",
            false,
            AiPolicy::sensitive(),
            "允许外部 MCP 客户端调用写工具（默认只读；敏感键仍受分级确认与 YOLO 规则约束）",
        ),
        SettingSpec::text(
            "agent.mcp.token",
            "",
            256,
            AiPolicy::locked(),
            "MCP server 本地访问令牌（Authorization: Bearer；空 = 不校验，仅绑 127.0.0.1）",
        )
        // M640：与 `ai.api_key` 同一类凭据（Bearer 令牌），备份里同样换成占位符。
        .secret(),
    ]
}
