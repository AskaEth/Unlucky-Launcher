//! 启动编排：**探测 → 字体 → 打印诊断 → 起 iced**（四步，别把它撑回一坨）。
//!
//! ## 程序模型（M602：`application` → `daemon`；M604：崩溃时开第二扇窗）
//!
//! 起的是 `iced::daemon`，**默认只有主窗**；崩溃类结局时再开一扇崩溃报告窗（M604，判据与
//! 去重在 `app/crash_window.rs`）。三个签名事实决定了 [`launch`] 的形状：
//! ①daemon 的 boot 是 `Fn() -> impl IntoBoot`，**拿不到 `window::Id`**；②`window::open(settings)`
//! 返回 `(Id, Task<Id>)`；③所有窗口的 `Id` 只能由我们自己开窗时拿到。所以主窗在 boot 闭包里开、
//! `Id` 当场写进 `App` 状态，原来的启动任务（`Message::Boot` + 屏幕收缩）链在「开完窗」之后。
//! 退出也是显式的：daemon 不会因空窗退出，**主窗 `Closed` ⇒ `iced::exit()`**（崩溃窗开着也一样），
//! 崩溃窗关闭只关它自己（`app/update/window.rs::on_window_closed`）。
//!
//! ## 三条纪律（每条都对应一次返工）
//!
//! 1. **后端起不来时的两条路策略不同**（判据表第 8/9 行）：交互启动换进程重开、取证启动
//!    （`--screenshot`）拒绝出图 —— 实现与测试都在 [`fallback`]。
//! 2. **窗口设置只有一个产地**（[`diagnostics::window_settings`]），`[window]` / `[caps]` 两行日志
//!    从**同一个** `&window::Settings` 取字段。M98 r1 p2-1 的教训：把 `decorations=false` 写进
//!    格式化串，等于让日志与真实行为可以各走各的（踩坑记录 U1）。
//! 3. **没测过的就写 `skipped`**，不许拿 `0ms` 冒充实测（[`diagnostics::report_font`] 的 `probe`）。
//! 4. **屏幕收缩（M362）只能排在开窗之后**：iced 0.14 拿显示器尺寸的唯一入口是
//!    `window::monitor_size(id)`，没有窗口就没有 `Id`；winit 的事件循环又是进程级一次性的
//!    （自己开一个会让 iced 的 `.expect("Create event loop")` panic）。取舍与源码依据在
//!    [`window_fit`] 的模块文档。
//!
//! 为什么重开必须是**换进程**：Windows 实测本进程里再 `run()` 一次直接 panic
//! （`iced_winit-0.14.1/src/lib.rs:81` → `Create event loop: RecreationAttempt`）。

use crate::app::diag::diag;
use std::time::{Duration, Instant};

use iced::{window, Task};

use unlucky_design::color::SchemeFlavor;

use crate::cli::Options;
use crate::fonts;
use crate::probe;
use crate::renderer::{self, acceptance, Decision};
use crate::theme::Families;
use crate::RunError;

use super::message::Message;
use super::state::{App, STARTED};
use super::{MIN_SIZE, WINDOW_SIZE};

// M600：窗口类图标（`GCLP_HICON` / `GCLP_HICONSM`）+ `ULL_FREEZE_MS` 的取证冻结
mod class_icon;
// M662：数据根独占锁（取锁点在 probe/降级决策之后；见该模块文档）。
// `pub(super)`：更新动作的「立即重启」也要能调 `release_then_spawn`（同一个进程级槽）。
pub(super) mod data_lock;
mod diagnostics;
mod fallback;
// M741：GUI 单实例激活门（取数据根锁之前判定；命中已有实例 ⇒ exit 0 转交窗口激活）。
pub(super) mod single_instance;
mod termux_gpu;
mod termux_window;
mod window_fit;

use fallback::{on_failure, respawn, OnFailure};

// M604：崩溃窗的窗口设置与主窗同源（`boot/diagnostics.rs::crash_window_settings`）
pub(in crate::app) use diagnostics::crash_window_settings;

/// 启动 iced（阻塞到退出）。`--diff` 不走这里，见 `main.rs`。
pub(crate) fn run(options: Options) -> Result<(), RunError> {
    let _ = STARTED.set(Instant::now());
    let boot_started = Instant::now();

    // M741：单实例判定必须在取数据根锁之前、也在探测/字体之前（第二个实例要尽快以 0 退出）。
    // 命中已有实例时 `transfer_to_existing` 已通知它恢复/置前窗口；本进程直接 Ok(()) ⇒ exit 0。
    if single_instance::transfer_to_existing(&options) {
        return Ok(());
    }

    // ① 探测（判据取在哪、日志在 `report_boot` 里统一打）
    // Termux + glibc 构建：装了我们自编的 turnip ICD 就先生效，auto 也能选到 GPU。
    termux_gpu::enable();
    let boot = boot_probe(&options);
    let decision = boot.decision;
    diagnostics::report_boot(&options, &boot.probe, &decision);

    // ② 字体（`fonts` 自己打两行既有日志；新加的那行在 `report_font` 里）
    let font_started = Instant::now();
    let resolved = fonts::resolve();
    let font_ms = font_started.elapsed();
    diag!("[font] 求值耗时 {:.0} ms", font_ms.as_secs_f64() * 1000.0);
    diag!("{}", resolved.describe());
    if resolved.has_synthetic() {
        diag!(
            "[font] 警告：有字重落在「合成加粗」档（观感降级），D28 后半（CDN 字体/按档换字族）要处理"
        );
    }
    let families = resolved.families();

    // ③ 打印（主题来源 + 字体回退链 + 启动耗时）
    // 截图模式：`--screenshot-theme` > `--theme` > **Light**（唯一取值口 `Options::capture_flavor`）。
    // **不再有**「等系统主题到达」的闸门——CI 的 xvfb 没有主题会话，等它就是挂死（见 cli 文档）。
    if options.screenshot.is_some() && options.shot_flavor().is_none() {
        diag!("[shot] 未指定主题，按 Light 出图（D30 可复现；CI 冒烟依赖这条默认值）");
    }
    let flavor = options.capture_flavor().unwrap_or(SchemeFlavor::Light);
    diagnostics::report_theme(&options, flavor);
    diagnostics::report_font(
        resolved.platform,
        boot.probe_ms,
        font_ms,
        boot_started.elapsed(),
    );

    // ④ 起 iced（失败按判据表第 8/9 行分流；具名原因在分流之前就打到同一个 stderr 上了）
    //
    // M662：数据根独占锁**在这里取**，不在 `main()` 顶部（M661 复审提醒 1）：下面的
    // `GraphicsCreationFailed` 交互路径会 respawn 一个新进程并等它退出，父进程此时仍活着——
    // 先取锁会让子进程拿到 `Held`，降级整条路失败。句柄活到 iced 退出；`Respawn` 分支先显式
    // 放锁（`respawn` 是 `-> !`，局部句柄的 `Drop` 不会执行）。
    let lock = data_lock::acquire(&options).map_err(RunError::DataRootLocked)?;
    data_lock::install(lock);
    let launch_started = Instant::now();
    let result = match launch(&options, families, flavor, decision.primary) {
        Err(iced::Error::GraphicsCreationFailed(error)) => {
            renderer::report_failure(decision.primary, &error);
            match on_failure(decision, options.screenshot.as_ref()) {
                Some(OnFailure::Respawn(fallback)) => {
                    data_lock::release_before_respawn();
                    respawn(decision.primary, fallback, &error.to_string())
                }
                Some(OnFailure::Refuse) => {
                    // 取证启动：**拒绝降级出图**（换了后端出的图会让报告撒谎）。
                    diag!(
                        "[gpu] 拒绝降级出图：本次是取证启动（--screenshot {}），换后端出的图会撒谎。",
                        options
                            .screenshot
                            .as_ref()
                            .map_or_else(String::new, |path| path.display().to_string())
                    );
                    diag!(
                        "[gpu] 想用 CPU 出图请显式加 --renderer=cpu / --software-renderer（CI 就是这么跑的）。"
                    );
                    Err(iced::Error::GraphicsCreationFailed(error))
                }
                None => Err(iced::Error::GraphicsCreationFailed(error)),
            }
        }
        other => other,
    };
    let launch_elapsed = launch_started.elapsed();

    diagnostics::report_outcome(
        &decision,
        result.as_ref().err().map(|error| {
            renderer::named_graphics_error(error).unwrap_or_else(|| error.to_string())
        }),
        acceptance::failure_via(decision.fallback.is_some(), options.screenshot.is_some()),
        if options.screenshot.is_some() {
            "screenshot"
        } else {
            "interactive"
        },
        launch_elapsed,
    );

    result.map_err(RunError::Iced)
}

/// 按一次后端启动 iced。`backend` 决定这次写进 `ICED_BACKEND` 的唯一一项。
fn launch(
    options: &Options,
    families: Families,
    flavor: SchemeFlavor,
    backend: renderer::Kind,
) -> iced::Result {
    std::env::set_var("ICED_BACKEND", backend.env_value());

    let boot_options = options.clone();

    // M98：`ULL_WINDOW_SIZE=1520x900` 覆盖尺寸（矩阵的「最小 / 宽屏」两档靠它，且必须走**真外壳**
    // ——`pages_demo` example 的标题栏是留白带，出不了「三键位置」那张图）。
    // Termux：没有环境覆盖时，默认尺寸按 X 屏幕等比自适应（横屏优先），
    // 失败就退回 1180×760 的验收尺寸。
    let (default_size, default_source) = termux_window::default_size(
        (WINDOW_SIZE.width, WINDOW_SIZE.height),
        (MIN_SIZE.width, MIN_SIZE.height),
    )
    .unwrap_or(((WINDOW_SIZE.width, WINDOW_SIZE.height), "default"));
    let (size, size_source) =
        acceptance::window_size(default_size, (MIN_SIZE.width, MIN_SIZE.height));
    let size_source = if size_source == "default" {
        default_source
    } else {
        size_source
    };
    let settings = diagnostics::window_settings(size);
    // 两行日志与开窗用的是**同一个** settings（见模块文档纪律 2）
    diagnostics::report_window(&settings, options.scale_factor, size_source);

    // M362：屏幕收缩排进 iced 的启动 Chain —— iced 只能「有了窗口的 Id 才问得到显示器尺寸」
    // （纪律 4 / `window_fit` 的模块文档），所以这一步一定在开窗之后。
    let capture = options.screenshot.is_some();
    let min = (MIN_SIZE.width, MIN_SIZE.height);

    // M602：`application` → `daemon`。两处签名差异决定了整段结构：
    //
    // 1. daemon 的 boot 是 `Fn() -> impl IntoBoot<State, Message>`（`iced-0.14.0/src/application.rs:535-573`），
    //    **拿不到 `window::Id`**；而 `window::open(settings) -> (Id, Task<Id>)`
    //    （`iced_runtime-0.14.0/src/window.rs:272-281`）。所以主窗在这里开，`Id` 当场写进状态，
    //    「开完窗」的 `Task` 再链上原来的启动任务（Boot + 屏幕收缩）——顺序与 application 模式下
    //    `iced_winit-0.14.1/src/lib.rs:108-118` 替我们做的那一段逐字等价。
    // 2. `view` / `title` / `theme` 改成带 `Id` 的回调（`daemon.rs:369-447`）；本体留在
    //    `App::view` / `title` / `theme`，适配层在 `app/view/daemon.rs`。
    let daemon = iced::daemon(
        move || {
            let mut app = App::new(boot_options.clone(), families, flavor);
            let (main, open) = window::open(settings.clone());
            // 主窗身份只有这一处生产落点（`App::window` 字段），不是全局 `static`。
            app.set_main_window(main);
            // 回调是 `FnMut`，捕获的 `Task` 不能按值消费；所以在回调里现建（参数全是 `Copy`）。
            (
                app,
                open.then(move |_| {
                    Task::batch([
                        Task::done(Message::Boot),
                        window_fit::task(Some(main), size, min, size_source, capture),
                        // M600：窗口类图标（开窗之后才有句柄）+ 取证冻结（`ULL_FREEZE_MS`，默认零行为）。
                        // M602：显式主窗 Id（`main`），不再问 `window::latest()`；与上一行同排在本
                        // `open.then` 链里 ⇒ 一定在 `window::open` 之后。
                        class_icon::task_for(main),
                    ])
                }),
            )
        },
        App::update,
        App::view_timed_for,
    )
    .title(App::title_for)
    .theme(App::theme_for)
    .subscription(App::subscription)
    .default_font(default_font(families));

    match options.scale_factor {
        Some(scale) => daemon.scale_factor(move |_, _| scale).run(),
        None => daemon.run(),
    }
}

/// [`boot_probe`] 的产物：判据 + 探测到的适配器 + **探测耗时（没测就是 `None`）**。
///
/// 为什么把 `Probe` 带出来：`[env]` 的 `gpu=` / `hardware=` 必须是**这一次真枚举到的**结果
/// （再枚举一遍多花 0.65~1.2 s，还可能给出不同状态）。判据与诊断看同一份数据。
struct Boot {
    decision: Decision,
    probe: probe::Probe,
    probe_ms: Option<Duration>,
}

/// 渲染后端探测 + 写 `ICED_BACKEND`，返回判据产物（供 `run` 决定要不要换进程重开）。
fn boot_probe(options: &Options) -> Boot {
    // 「上一步失败后重开」的那一次：别再探（会得到同一个结论，然后无限重开）。兜底必须是 None
    // ——由 `decision::fallback_round` 单点保证。
    if let Some(kind) = renderer::forced_fallback() {
        let decision = renderer::fallback_round(kind);
        std::env::set_var("ICED_BACKEND", kind.env_value());
        diag!(
            "[probe] 本次是降级重开（{}={}）：跳过探测 -> ICED_BACKEND={}",
            renderer::FALLBACK_ENV,
            kind.env_value(),
            kind.env_value()
        );
        diag!("[probe] {}", decision.describe());
        // 验收要 `[env]` 里的真实适配器：这一轮**也枚举一次，并如实计时**（没计时就 `None`
        // ⇒ 日志写 `probe=skipped`，不写 0ms）。
        let (probe, probe_ms) = if acceptance::enabled() {
            let started = Instant::now();
            let probe = probe::Probe::run();
            (probe, Some(started.elapsed()))
        } else {
            (probe::Probe::default(), None)
        };
        return Boot {
            decision,
            probe,
            probe_ms,
        };
    }

    // 只有 `auto` 需要探测（`cpu`/`gpu` 的决策与硬件无关，枚举 13 个适配器本机要 0.65~1.2 s）。
    // 验收模式例外：`[env]` 那行要 GPU 名，不管请求是哪个后端。
    let needs_probe = options.backend == crate::Backend::Auto || acceptance::enabled();
    let probe_started = Instant::now();
    let probe = if needs_probe {
        probe::Probe::run()
    } else {
        probe::Probe::default()
    };
    let probe_ms = needs_probe.then(|| probe_started.elapsed());

    // `ULL_PREFLIGHT=1` 时先自己验一遍 wgpu（判据表第 7 行）；默认不跑，见 preflight 模块文档。
    let preflight = renderer::preflight::run_if_requested();
    let decision = probe::apply_with_preflight(options.backend, &probe, preflight.as_ref());

    if cfg!(feature = "gpu") {
        match probe_ms {
            Some(elapsed) => diag!(
                "[probe] 探测耗时 {:.0} ms（wgpu 实例 + 全后端适配器枚举）",
                elapsed.as_secs_f64() * 1000.0
            ),
            None => diag!(
                "[probe] 探测耗时 跳过（--renderer={} 与硬件无关，未枚举）",
                options.backend.name()
            ),
        }
    }
    Boot {
        decision,
        probe,
        probe_ms,
    }
}

/// 默认字体（正文档解析出来的族）。
fn default_font(families: Families) -> iced::Font {
    iced::Font {
        family: iced::font::Family::Name(families.text),
        ..iced::Font::DEFAULT
    }
}

#[cfg(test)]
#[path = "boot/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "boot/lock_tests.rs"]
mod lock_tests;
