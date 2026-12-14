//! 命令分发：命令模型 → 具体实现，并统一挂上环境提示。

pub mod accounts;
pub mod agent;
pub mod config;
pub mod identity;
pub mod install;
pub mod instance_launch;
pub mod instances;
pub mod java;
pub mod java_install;
pub mod java_launch;
pub mod java_vendors;
pub mod launch;
pub mod local;
pub mod meta;
pub mod pack;
pub mod sessions;
pub mod snapshot;
pub mod update;

use crate::cli::{Command, Invocation};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::{Outcome, Report};

/// 一条命令的产物形状。
///
/// 绝大多数命令返回 [`Report`]（统一包成 [`Outcome`] + 环境提示）；`pack import` / `update *`
/// 自带退出码，直接产出 [`Outcome`]。
enum Ran {
    Report(Report),
    Outcome(Outcome),
}

/// 执行一条已解析的命令。
///
/// 取数据根独占锁的**唯一决策点**在这里（M662）：`Command::locks_before_dispatch()` 判一次，
/// 写命令持一个**局部句柄**到命令结束，只读命令不取。别把它拆回「每个 arm 自己判断」——
/// 那样分类会与 `cli/policy.rs` 分家，测试只管得住其中一份。例外是 `instances adopt` /
/// `instances import`（见 [`Command::locks_before_dispatch`]）：它们先做零写盘校验，锁在命令体内取。
///
/// # Errors
///
/// 用法/数据根/目标不存在等用户错误，或序列化失配等内部错误；数据根被另一实例占用时
/// 带结构化退出码 75（见 [`CliError::platform`](crate::error::CliError::platform)）。
pub fn run(invocation: &Invocation) -> Result<Outcome, CliError> {
    // 这三条不需要数据根（`--version` 在不达基线的机器上也要能跑，用于诊断）。
    // `agent serve` 由 `runner::run` 提前分流；这里只兜住「有人直接调 commands::run」。
    match &invocation.command {
        Command::Welcome => return Ok(Outcome::new(meta::welcome())),
        Command::Version => return Ok(Outcome::new(meta::version())),
        Command::Help(topic) => return Ok(Outcome::new(meta::help(topic.as_deref()))),
        Command::AgentServe(_) => {
            return Err(CliError::usage(
                "agent serve 必须在进程入口直接运行（runner 会提前分流）",
            ))
        }
        _ => {}
    }

    let ctx = Ctx::resolve(&invocation.globals)?;
    ctx.ensure_supported()?;
    // 局部句柄：活到本函数返回（= 命令执行完）。**不能**做成进程级单例——CLI 测试夹具在
    // 同一个进程里反复 `run()`，第二条写命令会撞 `LockError::Reentrant`（M661 复审提醒 2）。
    //
    // `locks_before_dispatch` 而不是 `writes_data_root`：`instances adopt` 有一段零写盘校验，
    // 它的锁在命令体内、校验通过之后取（被拒绝的请求不留 `.lock` 锚点，见 `cli/policy.rs`）。
    let _lock = if invocation.command.locks_before_dispatch() {
        Some(ctx.lock_data_root()?)
    } else {
        None
    };

    let ran = match &invocation.command {
        Command::Welcome | Command::Version | Command::Help(_) | Command::AgentServe(_) => {
            unreachable!("元命令与 agent serve 已在取数据根之前分流")
        }
        Command::InstancesList => Ran::Report(instances::list(&ctx)?),
        Command::InstancesLaunchArgs(args) => Ran::Report(instance_launch::run(&ctx, args)?),
        Command::InstancesScan => Ran::Report(instances::scan::run(&ctx)?),
        Command::InstancesAdopt(args) => Ran::Report(instances::adopt::run(&ctx, args)?),
        Command::InstancesImport(args) => Ran::Report(instances::import::run(&ctx, args)?),
        Command::Install(args) => Ran::Report(install::run(&ctx, args)?),
        Command::PackImport(args) => Ran::Outcome(pack::run(&ctx, args)?),
        Command::Launch(args) => Ran::Report(launch::run(&ctx, args)?),
        Command::SessionsList { limit } => Ran::Report(sessions::list(&ctx, *limit)?),
        Command::Logs(args) => Ran::Report(sessions::logs(&ctx, args)?),
        Command::Diag(args) => Ran::Report(sessions::diag(&ctx, args)?),
        Command::ConfigGet(args) => {
            Ran::Report(config::get(&ctx, args.key.as_deref(), args.show_secret)?)
        }
        Command::ConfigSet(args) => Ran::Report(config::set(&ctx, &args.key, &args.value)?),
        Command::JavaList => Ran::Report(java::list(&ctx)?),
        Command::JavaInstall {
            major,
            vendor,
            version,
            dry_run,
        } => Ran::Report(java::install(
            &ctx,
            *major,
            *vendor,
            version.as_deref(),
            *dry_run,
        )?),
        Command::JavaVendors => Ran::Report(java::vendors(&ctx)?),
        Command::UpdateCheck(args) => Ran::Outcome(update::check(&ctx, args)?),
        Command::UpdateApply(args) => Ran::Outcome(update::apply(&ctx, args)?),
        Command::AccountsList => Ran::Report(accounts::list(&ctx)?),
        Command::AccountsAdd(args) => Ran::Report(accounts::add(&ctx, args)?),
        Command::AccountsRemove { name } => Ran::Report(accounts::remove(&ctx, name)?),
        Command::AgentConfig { port } => Ran::Report(agent::config_report(&ctx, *port)?),
        Command::AgentAsk(args) => Ran::Report(agent::ask::run(&ctx, args)?),
        Command::ModsList(args) => Ran::Report(local::mods::run(&ctx, args)?),
        Command::ModsToggle(args) => Ran::Report(local::mods_toggle::run(&ctx, args)?),
        Command::SavesList(args) => Ran::Report(local::saves::run(&ctx, args)?),
        Command::ScreenshotsOpen(args) => Ran::Report(local::screenshots::run(&ctx, args)?),
    };

    let outcome = match ran {
        Ran::Report(report) => Outcome::with_warnings(report, ctx.notes()),
        Ran::Outcome(mut outcome) => {
            outcome.warnings.extend(
                ctx.notes()
                    .into_iter()
                    .map(|line| crate::cli::program::fill(&line)),
            );
            outcome
        }
    };
    Ok(outcome)
}

/// `core::auth` 的错误 → CLI 错误（保留稳定机读码；文案已是人话，这里只补「下一步」）。
///
/// 集中一处的原因：账户相关命令（`accounts *`）与 `launch` 的身份解析要为**同一批**
/// 错误给出一致的码与提示——两处各写一份必然会漂。
pub(crate) fn map_auth_error(error: unlucky_core::auth::AuthError) -> CliError {
    use unlucky_core::auth::body;
    use unlucky_core::auth::AuthError;
    let hint = match &error {
        AuthError::Canceled => Some("登录被取消，可以重跑一次".to_string()),
        AuthError::Timeout { .. } => {
            Some("重新执行 `%prog% accounts add msa` 拿新的用户码".to_string())
        }
        AuthError::CredentialExpired => Some("重新登录：%prog% accounts add msa".to_string()),
        // M117：id 缺失是「没配置」，不是「没实现」。hint 里给**能照抄的命令**（两条路：
        // 运行期一次性的、构建期烘进二进制的），别只丢一个变量名让用户自己猜。
        // M149：官方发布构建已把 id 烘进二进制（真值走仓库 Secret，不进 git 文件），所以能走到这个
        // hint 的只可能是自建且没注入 id 的二进制——文案与 `cli/help.rs` 对齐：官方构建已内置。
        AuthError::Unsupported(_) => Some(format!(
            "官方构建已内置微软登录所需的客户端 id，装完即可用；自建构建得自己给：\
运行期 `{env}=<id> %prog% accounts add msa`（优先于内置值）；\
或构建时注入 `{env}=<id> cargo build` 让二进制自带。",
            env = unlucky_core::auth::microsoft::CLIENT_ID_ENV
        )),
        AuthError::Conflict { .. } => Some("用 `%prog% accounts list` 查看已有账户".to_string()),
        AuthError::NotFound { .. } => Some("用 `%prog% accounts list` 查看账户名".to_string()),
        AuthError::Denied { code, .. } if code == "no_profile" || code == "no_license" => {
            Some("去 minecraft.net 检查该账号的 Java 版拥有权与档案".to_string())
        }
        AuthError::Xbox { .. } => {
            Some("去 xbox.com / 家庭组设置里解决该账号的 Xbox 限制".to_string())
        }
        // M38 的两类分流落到 hint 行：拦截页（HTML/纯文本/空体）先查网络，
        // JSON 拒绝按步骤查许可与区域。`code()` 仍是 "denied"（M31 兼容），
        // 细分结论由 `detail_code()` 带在 hint 里，排障脚本照样能机读分流。
        AuthError::Response(detail) if detail.is_interception() => Some(format!(
            "检查网络或代理（关掉/换掉代理后再试，必要时用镜像方案）；诊断码 {}",
            detail.detail_code()
        )),
        AuthError::Response(detail) => Some(format!(
            "{}；诊断码 {}",
            body::advice(&detail.step, detail.kind),
            detail.detail_code()
        )),
        _ => None,
    };
    let cli = CliError::user(error.code(), error.message());
    match hint {
        Some(hint) => cli.with_hint(hint),
        None => cli,
    }
}

/// GUI / CLI 共用的**启动日志一行**：`[auth] msa client_id=configured|missing source=env|build|none`。
///
/// M117：判据（配没配 + 从哪来）在 `core::auth::microsoft::client_id_status()`，这里只做出面——
/// `app-iced` 不直接依赖 `unlucky-core`，而 `unlucky-cli` 已经是它的依赖（同一个二进制既跑
/// GUI 也跑 `ull` 子命令）。所以「谁打印」不在 UI 侧重算一遍判据，免得两份口径漂。
///
/// 用途：日后看启动日志能一眼分辨「没配置」与「配了但登录失败」，不用再猜。
#[must_use]
pub fn msa_client_id_log_line() -> String {
    unlucky_core::auth::microsoft::client_id_status().log_line()
}

#[cfg(test)]
mod tests {
    use super::map_auth_error;
    use unlucky_core::auth::{AuthError, BodyKind, ResponseDetail};

    fn response(step: &str, kind: BodyKind) -> AuthError {
        AuthError::Response(Box::new(ResponseDetail {
            step: step.to_string(),
            what: "Minecraft 登录被拒".to_string(),
            status: 403,
            content_type: None,
            kind,
            server_message: None,
            digest: String::new(),
        }))
    }

    #[test]
    fn response_hints_split_network_from_license_and_carry_detail_code() {
        let blocked = map_auth_error(response("login_with_xbox", BodyKind::Html));
        assert_eq!(blocked.code(), "denied", "code() 仍是 M31 的 denied");
        let hint = blocked.hint().expect("拦截页要有 hint").to_string();
        assert!(hint.contains("代理"), "{hint}");
        assert!(hint.contains("login_with_xbox_non_json"), "{hint}");

        let denied = map_auth_error(response("login_with_xbox", BodyKind::Json));
        let hint = denied.hint().expect("JSON 拒绝要有 hint").to_string();
        assert!(hint.contains("许可"), "{hint}");
        assert!(!hint.contains("代理"), "{hint}");
        assert!(hint.contains("login_with_xbox_403"), "{hint}");
    }

    #[test]
    fn startup_log_line_is_one_machine_readable_line() {
        // M117：这行是「没配置 vs 配了但登录失败」的唯一机读判据，形状不能漂。
        let line = super::msa_client_id_log_line();
        assert!(line.starts_with("[auth] msa client_id="), "{line}");
        assert!(line.contains(" source="), "{line}");
        assert!(!line.contains('\n'), "必须正好一行：{line}");
        let source = line.rsplit("source=").next().unwrap_or_default();
        assert!(matches!(source, "env" | "build" | "none"), "{line}");
    }

    #[test]
    fn missing_client_id_hint_carries_a_runnable_command() {
        // M117：用户实跑看到的「本期未支持」是错的表述，而且 hint 只丢了变量名。
        // 判据：文案说「未配置」、不说「未支持/未实现」，并给出能照抄的命令（含变量名）。
        let cli = map_auth_error(AuthError::Unsupported(
            unlucky_core::auth::microsoft::MISSING_CLIENT_ID_MESSAGE.to_string(),
        ));
        let message = cli.message();
        assert_eq!(cli.code(), "unsupported", "机读码保持兼容");
        assert!(message.contains("客户端 id"), "{message}");
        assert!(!message.contains("未支持"), "{message}");
        assert!(!message.contains("未实现"), "{message}");

        let hint = cli.hint().expect("缺配置要有 hint").to_string();
        assert!(hint.contains("ULL_MSA_CLIENT_ID=<id>"), "{hint}");
        assert!(hint.contains("cargo build"), "{hint}");
        assert!(hint.contains("accounts add msa"), "{hint}");
    }
}
