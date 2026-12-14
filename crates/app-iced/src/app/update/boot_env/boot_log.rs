//! 启动那一拍的事实入日志（从 `app/update/boot_env.rs` 纯搬出，M602：那个文件 387 行）。
//!
//! 路径只变了「谁在哪」：`super::super::state::App` / `super::super::backend` 改成
//! `crate::app::state::App` / `crate::app::backend`（本文件在 `app::update::boot_env::boot_log`，
//! 原来的两级 `super` 指向的是 `app::update`）。函数体逐句未动。

use crate::app::state::App;

/// 把启动那一拍的**事实**写进启动器自己的日志（M187 / r1 复审 P2-4）。
///
/// ## 为什么这一拍只能「先记、后落」
///
/// `.ULL/logs` 的落点由 `platform::data_dir` 的三模式决定（要读配置、follow `redirect.json`），
/// 那件事只有 presenter 的 `HostEnv` 做过。app 层拿不到它，于是这里只 `record`
/// （core 侧缓冲，最多 200 行）；presenter **构造 `HostEnv` 的那一刻**就调
/// `launcher_log::set_dir`（M188 补上的那一半），缓冲一次刷进 `<.ULL>/logs/launcher.log`。
///
/// 效果正是用户投诉要的那份东西：他「双击 → 启动 → 崩 → 找日志」时，`launcher.log` 里从
/// **启动这一拍**（主题 / 语言 / 路由 / 窗口 / 后端）一直写到退出，而不是只有 launch 那一段。
///
/// M188 之后边界也变了：`boot.rs` / `boot/fallback.rs` / `state/*` 那些 `eprintln!` 改走
/// [`crate::app::diag::emit`]（stderr + 文件双写），同样靠这条缓冲接住——所以「一局都没开就崩」
/// 的进程也会留下 `launcher.log`。
pub(crate) fn record_boot_log(app: &App) {
    use unlucky_core::launch::launcher_log;

    launcher_log::record("boot", "app boot");
    launcher_log::record(
        "boot",
        &format!(
            "theme={} lang={:?} route={:?} window={:.0}x{:.0} screenshot={} instances={}",
            app.ui().name(),
            app.lang(),
            app.state.route(),
            app.width,
            app.height,
            app.has_screenshot(),
            app.state.instances.len(),
        ),
    );
    launcher_log::record("boot", &unlucky_cli::commands::msa_client_id_log_line());
    // 后端这一拍也要在日志里：`[probe]` / `[backend]` 那几行由 `renderer::acceptance` 打到
    // stderr（那个模块不在 M188 的 scope），事故之后翻日志的人至少要看得出「这次用的是哪个后端」。
    launcher_log::record(
        "boot",
        &format!(
            "backend request={} effective={} renderer_fallback={}",
            app.options.backend.name(),
            crate::app::backend::effective_backend(app.options.backend).name(),
            std::env::var(crate::renderer::FALLBACK_ENV).unwrap_or_else(|_| "-".to_string()),
        ),
    );
}
