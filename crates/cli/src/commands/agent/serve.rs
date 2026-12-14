//! `ull agent serve`：把注册表挂成 MCP server，长驻运行。
//!
//! 装配顺序（每一步都对应 02 文档的一条约束）：
//! 1. 设置 → `McpConfig`（`agent.mcp.*`，命令行可覆盖）；
//! 2. 端口（[`super::ports`]）→ 注册表（`tools::build_v1_registry`）；
//! 3. 只读模式 → `read_only_subset()`（物理上不含写工具，列表/调用天然一致）；
//! 4. 执行器：`JsonlAudit`（落盘 `<data>/agent/audit`）+ fail-closed 闸门 +
//!    **YOLO 的活开关**（[`YoloSwitch::live`]：每次判定现读 `launcher.json` 的 `ai.yolo`，
//!    不是启动期快照；M389）+ `DenyGuidance::External`（没有弹窗可点）；
//! 5. 传输：stdio 或 Streamable HTTP（127.0.0.1）。
//!
//! 第 4 步为什么要现读：`ull agent serve` 是长驻进程，而用户在设置页（或 `ull config set`）
//! 打开/关掉 `ai.yolo` 是**另一条**写路径。启动期读一次的话，用户改了设置还得重启 server，
//! 而拒绝文案却写着「去设置里打开 YOLO 后重试」——那句话就成了空头承诺。

use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use unlucky_agent::audit::{audit_dir, JsonlAudit};
use unlucky_agent::brain::exec::ToolExecutor;
use unlucky_agent::clock::SystemClock;
use unlucky_agent::confirm::{ConfirmPolicy, DenyGuidance, NoUiGate, YoloSwitch};
use unlucky_agent::event::NoopSink;
use unlucky_agent::mcp::{serve_http, serve_stdio, McpConfig, RegistryServer};
use unlucky_agent::tools::build_v1_registry;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

use crate::cli::AgentServeArgs;
use crate::context::Ctx;
use crate::error::CliError;

/// 起一次 server（阻塞直到进程被杀/stdio 对端关闭）。
///
/// # Errors
/// 注册表装配失败、端口被占用、非回环监听等返回用户错误。
pub fn run(ctx: &Ctx, args: &AgentServeArgs) -> Result<i32, CliError> {
    let settings = Settings::load(ctx);
    let config = settings.mcp_config(args);
    let yolo = settings.yolo();
    let read_only = config.read_only;
    if !settings.enabled {
        eprintln!(
            "[unlucky-agent] 提示：设置键 agent.mcp.enabled=false，本次是手动启动（GUI 不会自动起）"
        );
    }

    let ports = super::ports::build(ctx);
    let registry = Arc::new(
        build_v1_registry(&ports)
            .map_err(|error| CliError::internal("agent_registry", error.to_string()))?,
    );
    // 路由注册表始终是完整的那份；「哪些工具真能跑」由执行器持有的注册表决定
    // （只读模式下是 read_only_subset）：硬调写工具会得到可读的 tool-level 错误 + 审计，
    // 而不是 rmcp 的协议级 -32602（客户端只会显示 "internal error"）。
    let exposed = if read_only {
        Arc::new(registry.read_only_subset())
    } else {
        Arc::clone(&registry)
    };

    // M662 r1 P1-2：只读服务的审计按进程命名空间化（`audit-readonly-<pid>-<date>.jsonl`），
    // 这样 `--readonly` 可以继续不取数据根锁、多个只读实例并存，同时审计不丢（也不共写 inode）。
    let dir = audit_dir(&ctx.layout().data());
    let audit = Arc::new(if read_only {
        JsonlAudit::readonly(dir, Arc::new(SystemClock))
    } else {
        JsonlAudit::new(dir, Arc::new(SystemClock))
    });
    let yolo_path = ctx.launcher_config();
    let executor = Arc::new(
        ToolExecutor::new(
            Arc::clone(&exposed),
            audit,
            Arc::new(NoUiGate),
            ConfirmPolicy { yolo },
            Arc::new(SystemClock),
            Arc::new(NoopSink),
        )
        .with_guidance(DenyGuidance::External)
        .with_yolo_switch(YoloSwitch::live(move || read_yolo(&yolo_path))),
    );

    let server = RegistryServer::new(registry, executor, transport_label(args), read_only);
    if args.stdio {
        // stdio：stdout 是协议流，人类提示一律走 stderr。
        eprintln!(
            "[unlucky-agent] MCP server 走 stdio（{} 个工具；写权限：{}；YOLO：{}，\
             每次判定现读设置文件）",
            server.tool_count(),
            write_label(read_only),
            yolo
        );
        return block_on(async move { serve_stdio(server).await })
            .map(|()| crate::error::EXIT_OK)
            .map_err(|error| CliError::user("mcp_stdio", error.to_string()));
    }

    let url = config.url();
    eprintln!(
        "[unlucky-agent] MCP 端点：{url}（写权限：{}）",
        write_label(read_only)
    );
    block_on(async move { serve_http(server, config).await })
        .map(|()| crate::error::EXIT_OK)
        .map_err(|error| CliError::user("mcp_http", error.to_string()))
}

/// 「写权限」的横幅文案（两种传输同一条）。
fn write_label(read_only: bool) -> &'static str {
    if read_only {
        "关（只读）"
    } else {
        "开"
    }
}

fn transport_label(args: &AgentServeArgs) -> &'static str {
    if args.stdio {
        "mcp-stdio"
    } else {
        "mcp-http"
    }
}

/// 在独立线程里跑一个 tokio 运行时（stdio 形态要独占 stdin/stdout，不能被主线程抢）。
fn block_on<F, T>(future: F) -> Result<T, unlucky_agent::mcp::McpServeError>
where
    F: std::future::Future<Output = Result<T, unlucky_agent::mcp::McpServeError>> + Send + 'static,
    T: Send + 'static,
{
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| unlucky_agent::mcp::McpServeError::Io(error.to_string()))?;
    runtime.block_on(future)
}

/// 从 `launcher.json` 读 MCP 相关设置（坏文件退化成默认值，不阻断启动）。
struct Settings {
    enabled: bool,
    port: u16,
    allow_write: bool,
    token: Option<String>,
    yolo: bool,
}

impl Settings {
    fn load(ctx: &Ctx) -> Self {
        let store = SettingStore::load(ctx.launcher_config(), launcher_schema());
        let doc = store.doc();
        let port = doc
            .effective("agent.mcp.port")
            .and_then(Value::as_u64)
            .and_then(|value| u16::try_from(value).ok())
            .unwrap_or(47823);
        Self {
            enabled: doc
                .effective("agent.mcp.enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            port,
            allow_write: doc
                .effective("agent.mcp.allow_write")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            token: doc
                .effective_str("agent.mcp.token")
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string),
            yolo: read_yolo(&ctx.launcher_config()),
        }
    }

    fn mcp_config(&self, args: &AgentServeArgs) -> McpConfig {
        McpConfig {
            host: args.host.clone().unwrap_or_else(|| "127.0.0.1".to_string()),
            port: args.port.unwrap_or(self.port),
            token: self.token.clone(),
            // 写权限的三档（M616 收的是第三档）：
            // - 显式 `--readonly` **优先**：设置里 `agent.mcp.allow_write=true` 也压不过命令行
            //   明说的只读（旧写法 `!(self.allow_write || args.allow_write)` 让设置反向压过命令行，
            //   于是「我这次只想让它看」的沙箱承诺失效，破坏性写工具仍暴露）；
            // - 否则设置键 `agent.mcp.allow_write=true` 或 `--allow-write` 之一放开；
            // - 都没有 ⇒ 只读（默认关）。
            read_only: args.readonly || !(self.allow_write || args.allow_write),
        }
    }

    fn yolo(&self) -> bool {
        self.yolo
    }
}

/// 现读一次 `ai.yolo`（执行器的活开关每判定一次就调它）。
///
/// **fail-closed**：文件读不到/坏掉/缺这一项 ⇒ `false`（会走确认或拒绝），
/// 绝不返回一个「上次是 true」的记忆——那正是 M389 要根治的「开关说假话」。
fn read_yolo(config_path: &Path) -> bool {
    let store = SettingStore::load(config_path, launcher_schema());
    matches!(store.doc().effective_bool("ai.yolo"), Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> AgentServeArgs {
        AgentServeArgs::default()
    }

    #[test]
    fn settings_default_to_read_only_on_47823() {
        // Settings 需要 Ctx（要真实数据根），这里只测「无设置时的合成规则」：
        // 用 Default 的字段逐项对照，避免为此造一个假 Ctx。
        let defaults = Settings {
            enabled: false,
            port: 47823,
            allow_write: false,
            token: None,
            yolo: false,
        };
        let config = defaults.mcp_config(&args());
        assert_eq!(config.port, 47823);
        assert!(config.read_only);
        assert_eq!(config.host, "127.0.0.1");
    }

    #[test]
    fn cli_flags_override_port_and_write_switch() {
        let settings = Settings {
            enabled: true,
            port: 47823,
            allow_write: true,
            token: Some("t".to_string()),
            yolo: true,
        };
        let overridden = settings.mcp_config(&AgentServeArgs {
            port: Some(50000),
            allow_write: false,
            ..AgentServeArgs::default()
        });
        assert_eq!(overridden.port, 50000);
        assert!(!overridden.read_only, "设置里允许写时命令行不必再开");
        assert_eq!(overridden.token.as_deref(), Some("t"));
        assert!(settings.yolo());
        // `enabled` 只是 GUI 的自动启动开关：命令行显式 `agent serve` 不看它
        // （所以这里 enabled=true 既不影响 mcp_config，也不影响能不能起服务）。
        assert!(settings.enabled);
    }

    /// M616 / CLI-01 的判据（纯函数这一跳；真进程那条在 `tests/agent_readonly_test.rs`）：
    /// 设置里 `allow_write=true` + 命令行 `--readonly` ⇒ **只读**。
    ///
    /// 变异证明：把 `read_only` 改回 `!(self.allow_write || args.allow_write)` ⇒ 本句红。
    #[test]
    fn explicit_readonly_beats_the_settings_write_permission() {
        let settings = Settings {
            enabled: true,
            port: 47823,
            allow_write: true,
            token: None,
            yolo: true,
        };
        let config = settings.mcp_config(&AgentServeArgs {
            readonly: true,
            ..AgentServeArgs::default()
        });
        assert!(
            config.read_only,
            "显式 --readonly 是用户的明确意思表示，设置里的 allow_write 压不过它"
        );
    }

    /// 防回归：设置没开写、命令行也没给 ⇒ 仍只读（默认关）。
    #[test]
    fn without_the_flag_nothing_writable_stays_read_only() {
        let settings = Settings {
            enabled: false,
            port: 47823,
            allow_write: false,
            token: None,
            yolo: false,
        };
        assert!(settings.mcp_config(&args()).read_only);
    }

    #[test]
    fn yolo_is_re_read_from_the_file_each_time_and_fails_closed() {
        // M389：`ull agent serve` 是长驻进程，开关必须现读——否则用户在设置页改动之后
        // 还得重启 server，而拒绝文案却写着「去设置里打开 YOLO 后重试」。
        let dir = std::env::temp_dir().join(format!("ull-serve-yolo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let path = dir.join("launcher.json");

        std::fs::write(&path, br#"{"ai":{"yolo":true}}"#).expect("写设置");
        assert!(read_yolo(&path), "文件里写着 true");

        std::fs::write(&path, br#"{"ai":{"yolo":false}}"#).expect("改设置");
        assert!(!read_yolo(&path), "同一进程里改完，下一次现读就是 false");

        std::fs::write(&path, b"{ this is not json").expect("改坏");
        assert!(!read_yolo(&path), "坏文件必须读成关（fail-closed）");

        std::fs::remove_file(&path).expect("删掉文件");
        assert!(!read_yolo(&path), "文件不存在也必须读成关");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
