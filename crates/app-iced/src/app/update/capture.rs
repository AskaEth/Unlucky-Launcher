//! 帧节拍与截图落盘（从 `app/update.rs` 纯搬出，M602：那边正好 400 行）。
//!
//! 两个方法合在一起是「一帧的生命周期」：`on_frame` 推进动效 / presenter 节拍，截图通道
//! 在第 `CAPTURE_AT_FRAME` 帧派发一次 `window::screenshot`；`on_captured` 落盘、打两行取证日志、
//! 退出。
//!
//! ## M604：截哪一扇窗由 `--screenshot-window` 决定
//!
//! 目标从 [`App::shot_window`] 取：`main` 取主窗、`crash` 取崩溃窗，**绝不猜**
//! （M602 之前是 `self.window` 这一个隐式单值）。目标窗不存在 ⇒ 一行 `[shot] window=crash absent`
//! 并让 `lib::run` 以**非零退出**——取证启动拒绝出假图，与 `boot/fallback.rs` 的 `Refuse`
//! 同一条纪律。该 flag 只影响 `window::screenshot` 的目标，不改主题 / 尺寸 / 路由。
//!
//! ## M626：落盘失败也是**拒绝出图**
//!
//! M626 之前 `shot::save` 失败只 `diag!` 一行就 `iced::exit()`：`lib::run` 看到的是 `Ok`，CI 把
//! 「一张图都没写出去」当成成功（假绿）。现在失败先记 `shot::refuse_save()` 再退出，走的是与
//! 「目标窗不存在」**同一条**拒绝路径（进程级一位 ⇒ `RunError::Refused` ⇒ `main` 非零退出），
//! 不新造第二种退出方式。

use std::time::Instant;

use iced::{window, Task};

use crate::app::components::motion;
use crate::app::diag::diag;
use crate::app::message::Message;
use crate::app::state::{App, TICK};
use crate::app::windows::WindowKind;
use crate::app::CAPTURE_AT_FRAME;
use crate::cli::ShotWindow;
use crate::renderer::Kind;
use unlucky_presenter::dto::{InstallProgressView, InstallStage};
use unlucky_presenter::router::Route;

use super::boot_env;

impl App {
    /// 截图的目标窗（**纯判据**，用例直接喂它）。
    ///
    /// `Ok((角色, Id))` = 这一帧截它；`Err(角色)` = 目标窗不存在（要记日志 + 非零退出）。
    pub(super) fn shot_window(&self) -> Result<(ShotWindow, window::Id), ShotWindow> {
        let target = self.options.screenshot_window;
        let kind = match target {
            ShotWindow::Main => WindowKind::Main,
            ShotWindow::Crash => WindowKind::Crash,
        };
        self.windows.id(kind).map(|id| (target, id)).ok_or(target)
    }

    /// 一帧画完：①动效时间轴推进 ②够 33 ms 就推进一拍 presenter ③截图模式在第
    /// [`CAPTURE_AT_FRAME`] 帧出图。
    ///
    /// 时间闸门按**真实流逝时间**判（不是数帧）：掉帧不会把游戏启动进度拖慢，
    /// 也不会在慢机器上把 1.5 s 的下载阶段拉成 4 s。
    pub(super) fn on_frame(&mut self) -> Task<Message> {
        self.frames += 1;

        // M192：动效时间轴。**每帧都调**，帧率上限在帧泵内部（16 ms 一次结算），所以忙碌态的
        // 近千 fps 不会变成近千次重排；动画结束后帧泵自动清空，下一拍订阅表就不再有 `frames()`。
        motion::advance();
        // 出图取证（`ULL_MOTION_FIXTURE`）：前两帧各做一次**真的**状态变化。
        // 没有这步，截图通道每一帧画的都是同一屏，页面切换 / 列表↔详情的入场就没有可拍的相位。
        // `ULL_MOTION_FIXTURE_AT`（真机空闲取证）在的时候**不跑**这一支：两条取证路互斥，
        // 否则第 1 帧就把页面换成目标页，等 `_AT` 的心跳再跳同一个目标 = 标识没变 = 没有动效。
        if self.frames <= 2 && boot_env::env_motion_fixture_at().is_none() {
            self.motion_fixture();
        }
        // 出图取证（`ULL_DL_PROGRESS_FIXTURE`，M663）：落在下载页上的第一帧报两次**真的**安装
        // 进度，让第 3 帧的进度条停在 `ULL_MOTION_AT` 钉住的那一格。与上面那条路由夹具互不相干。
        self.download_progress_fixture();

        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.last_tick);
        if elapsed >= TICK {
            self.last_tick = now;
            self.advance(elapsed);
        }

        // 主题在启动时就已确定（截图模式必有主题，见 cli 模块文档），这里只剩帧数闸门
        if !self.wants_frames() || self.frames < CAPTURE_AT_FRAME {
            return Task::none();
        }

        match self.shot_window() {
            Ok((target, id)) => {
                window::screenshot(id).map(move |screenshot| Message::Captured(target, screenshot))
            }
            // 目标窗不存在：**拒绝出图**（不静默换一扇窗，也不出空白 PNG）。
            Err(target) => {
                diag!(
                    "[shot] window={} absent（本次 --screenshot-window 指定的窗本进程没有开出来）",
                    target.name()
                );
                crate::shot::refuse_target();
                iced::exit()
            }
        }
    }

    /// `ULL_DL_PROGRESS_FIXTURE=<from>,<to>` 的消费点（M663，见 [`boot_env::env_download_progress_fixture`]）。
    ///
    /// 第 1 条**落在下载页上的**帧把两次真读数各报一次（`from` = 认条，`to` = 起一腿 200ms 的追值）；
    /// 若那一拍 `from` 已经报过、`to` 还没到（导航晚了一帧），下一帧补上。两次都只写
    /// `state.install` 再 `refresh_view()`——与后端 `InstallProgress` 事件落进同一个字段、同一条
    /// `Download::from_snapshot` 转换，所以采样到的值是泵算的，不是夹具塞的。
    ///
    /// **不按帧号判进度**：实测（dark 主题那一跑）第 1 帧可能早于 `on_boot` 里的 `ULL_START_ROUTE`
    /// 导航，路由还是 `Instances`——按帧号会把 `from` 吃掉，收束那张就永远拍不到（脉冲没了）。
    ///
    /// 路由不对时**不擅自导航**（夹具纪律：不改主题 / 尺寸 / 路由）：只打一行提示，什么也不做。
    fn download_progress_fixture(&mut self) {
        if !self.has_screenshot() {
            return;
        }
        let Some((from, to)) = boot_env::env_download_progress_fixture() else {
            return;
        };
        let route = self.state.route();
        if route != &Route::Download {
            if self.frames == 1 {
                diag!(
                    "[shot] ULL_DL_PROGRESS_FIXTURE 要配 ULL_START_ROUTE=download（当前 {route:?}）"
                );
            }
            return;
        }
        match self.state.install.as_ref().map(|view| view.ratio()) {
            None => {
                self.apply_download_progress(from);
                self.apply_download_progress(to);
            }
            Some(ratio) if (ratio - from).abs() < 1.0e-4 => self.apply_download_progress(to),
            _ => {}
        }
    }

    /// 写一次安装进度并重建视图模型（`download_progress_fixture` 的落点；用例直接喂它）。
    fn apply_download_progress(&mut self, ratio: f32) {
        let total: u64 = 500;
        let done = (f64::from(ratio) * total as f64).round() as u64;
        self.state.install = Some(InstallProgressView {
            version: "1.21.9".to_string(),
            instance: "1.21.9".to_string(),
            loader: "Vanilla".to_string(),
            stage: InstallStage::Downloading,
            files_done: done,
            files_total: total,
            bytes_done: 0,
            bytes_total: 0,
            speed_bps: 1_258_291,
            eta_secs: 75,
            message: String::new(),
            message_reasons: Vec::new(),
            failure_kind: None,
            retry: Vec::new(),
        });
        diag!(
            "[shot] ULL_DL_PROGRESS_FIXTURE frame={} ratio={ratio:.3}",
            self.frames
        );
        self.view_dirty = true;
        self.refresh_view();
    }

    /// 截图回来了：落盘 + 打一行取证日志，然后退出。
    pub(super) fn on_captured(
        &mut self,
        target: ShotWindow,
        screenshot: &window::Screenshot,
    ) -> Task<Message> {
        let Some(path) = self.options.screenshot.clone() else {
            return Task::none();
        };
        match crate::shot::save(screenshot, &path) {
            Ok(summary) => {
                diag!("{}", summary.describe());
                // M97：打**实际**后端名（`wgpu`/`tiny-skia`），不是请求值——`renderer=auto` 曾经出现在每张验收图的日志里。
                // M604：`window=` 是目标那一扇（取证图要能自证截的是哪一窗）。
                diag!(
                    "[shot] window={} screen={} theme={} renderer={} route={:?}",
                    target.name(),
                    self.options.screen.name(),
                    crate::shot::flavor_slug(&self.ui),
                    crate::app::backend::effective_kind().map_or("?", Kind::name),
                    self.state.route()
                );
            }
            // M626：落盘失败**不是**「打一行日志就退」——CI 曾在这里假绿（图没写出去，进程 exit 0）。
            // 与「目标窗不存在」同一条拒绝路径：置位 + `iced::exit()` ⇒ `lib::run` 读回 ⇒ 非零退出。
            Err(error) => {
                diag!("[shot] 失败：{error}");
                crate::shot::refuse_save();
            }
        }

        iced::exit()
    }
}

#[cfg(test)]
mod tests {
    //! M604：`--screenshot-window` 的目标判决（**不许猜**「有哪个窗就截哪个」）。
    //!
    //! 抓不住：真的 `window::screenshot` 与拒绝退出的进程码（那要真开窗，由报告里
    //! 「`--screenshot-window=crash` 且崩溃窗不存在」那次真跑覆盖）。
    //!
    //! M626 补上落盘失败的拒绝路径：用例把 `--screenshot` 指到**不可写**路径，走完
    //! `on_captured` 的失败分支，断言拒绝位被置成 `SaveFailed`（→ `lib::run` 返回
    //! `Err(RunError::Refused)` → `main` 的 `Err` 一律 `ExitCode::FAILURE`）。真进程退出码
    //! 仍要真开窗才能观测，那条边界写进报告，不用「看着对」冒充已验证。

    use super::*;
    use crate::cli::Options;
    use crate::theme::Families;
    use unlucky_presenter::mock::MockBackend;
    use unlucky_presenter::settings_bridge::SettingsBridge;

    const FAMILIES: Families = Families {
        text: "Segoe UI",
        display: "Segoe UI",
        mono: "Consolas",
    };

    fn headless() -> App {
        App::with_presenter(
            Options::default(),
            FAMILIES,
            unlucky_design::color::SchemeFlavor::Light,
            Box::new(MockBackend::new()),
            SettingsBridge::memory_only(),
        )
    }

    #[test]
    fn the_shot_target_never_guesses() {
        let mut app = headless();
        let main = window::Id::unique();
        app.set_main_window(main);

        // 默认 main：拿得到主窗。
        assert_eq!(app.options.screenshot_window, ShotWindow::Main);
        assert_eq!(app.shot_window(), Ok((ShotWindow::Main, main)));

        // 目标是 crash 但崩溃窗没开 ⇒ **报缺席**，不退回主窗。
        app.options.screenshot_window = ShotWindow::Crash;
        assert_eq!(app.shot_window(), Err(ShotWindow::Crash));

        // 崩溃窗开了 ⇒ 截它。
        let crash = window::Id::unique();
        app.windows.set_id(WindowKind::Crash, Some(crash));
        assert_eq!(app.shot_window(), Ok((ShotWindow::Crash, crash)));

        // 目标回到 main 时也不受崩溃窗影响。
        app.options.screenshot_window = ShotWindow::Main;
        assert_eq!(app.shot_window(), Ok((ShotWindow::Main, main)));
    }

    /// M626：**不可写路径 ⇒ 非零退出**（走的是与「目标窗不存在」同一条拒绝路径）。
    #[test]
    fn an_unwritable_path_refuses_so_the_run_cannot_exit_zero() {
        // 不可写 = 父「目录」其实是个普通文件 ⇒ `create_dir_all` 当场失败（Windows / Unix 同形）。
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "ull-m626-save-refused-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"not a directory").expect("写阻挡文件");
        let target = blocker.join("frame.png");

        let mut app = headless();
        app.options.screenshot = Some(target.clone());
        // 1×1 RGBA 帧：尺寸对账先过，这次失败只可能来自落盘。
        let screenshot = window::Screenshot::new(vec![0u8; 4], iced::Size::new(1, 1), 1.0);
        let _ = app.on_captured(ShotWindow::Main, &screenshot);

        assert!(!target.exists(), "不可写路径不该凭空出图");
        assert_eq!(
            crate::shot::take_refusal(),
            Some(crate::shot::Refusal::SaveFailed),
            "落盘失败必须走「拒绝出图」（→ run 返回 Err → 非零退出），不能只打一行日志就 exit 0"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// M663：取值只认「两个 0..=1 的有序小数」，其余一律当没设。
    #[test]
    fn the_progress_fixture_parses_only_two_ordered_ratios() {
        use super::boot_env::parse_download_progress_fixture as parse;
        assert_eq!(parse("0.2,0.6"), Some((0.2, 0.6)));
        assert_eq!(parse(" 0.6 , 1 "), Some((0.6, 1.0)));
        assert_eq!(parse("0.2"), None);
        assert_eq!(parse("0.6,0.2"), None, "反过来不是一条追值轨道");
        assert_eq!(parse("0.2,0.2"), None, "两端相同没有可拍的中间态");
        assert_eq!(parse("0.2,1.2"), None);
        assert_eq!(parse("nan,0.6"), None);
    }

    /// M663：夹具的落点真的接上了进度插值——两次真读数后泵里有一条轨道，采样停在中段。
    ///
    /// 抓得住：夹具绕过 `Download::from_snapshot`（只写 `state.install` 不 `refresh_view`）时，
    /// 泵里没有轨道，`frame` 会回目标值 0.600 ⇒ 这条断言红。
    /// 抓不住：像素（出图 + `DevDocs/artifacts/m663/probe.py`）。
    #[test]
    fn the_progress_fixture_feeds_the_pump_through_the_product_conversion() {
        use crate::app::components::motion;

        motion::configure_for_test(unlucky_design::motion::MotionScale::STANDARD, Some(100.0));
        let mut app = headless();
        app.state.navigate(Route::Download);

        app.apply_download_progress(0.20);
        app.apply_download_progress(0.60);

        let done = app.state.install.as_ref().map(|view| view.files_done);
        assert_eq!(done, Some(300), "第二次读数是 300/500");
        let sample = motion::progress::frame("1.21.9", 0.60);
        assert!(
            (0.54..0.56).contains(&sample.value),
            "pin=100 必须画 Standard(0.5) ≈ 0.5511，实测 {sample:?}"
        );
        motion::reset();
    }
}
