//! # unlucky-app-iced · iced 版桌面壳（P4 / D26）
//!
//! 本 crate 是「UI 从头写」的第一步：**只做骨架**（能开窗、颜色/字体对、层级在），
//! 业务页面、组件库、i18n 全文案、玻璃 shader 都是后续 mission。
//!
//! | 模块 | 职责 | 不负责 |
//! |---|---|---|
//! | [`theme`] | 令牌（`unlucky-design`）→ iced 类型：`Color` / `Font` / `Radius` / `Theme` | 发明令牌值 |
//! | `cli` | `--renderer` / `--software-renderer` / `--theme` / `--screenshot*` 参数 | 业务开关 |
//! | `probe` | 渲染后端探测（D27）+ 写 `ICED_BACKEND`，失败自动降级 CPU | 绘制 |
//! | `fonts` | 字体栈求值（D28 前半）：平台族名 → 系统字体库校验 → 启动日志 | 中文字体下载 |
//! | `renderer` | **渲染后端判据表**（M97）+ wgpu 预检 + `log` 桥：什么条件选 wgpu / 什么时候降级 CPU / 日志该长什么样 | 实际绘帧 |
//! | `app` / `shell` | Elm 三件套 + 自绘标题栏 / 导航轨 / 内容骨架 | 业务逻辑 |
//! | `shot` | `window::screenshot` → PNG（验收通道） | 图像比对 |
//! | `icons` | 令牌里的 SVG path → iced `svg` 控件 | 画新图标 |
//! | `ui` | 界面语言的入口层（M106）：`LangState` = 用户档位 + 探测结论，目录由它选 | 翻译（那是 `unlucky-i18n`） |
//! | `platform` | 平台窗口能力（D36）：整窗 α 的纯判据 + win32 FFI（补分层样式 + 下发 α）；落点清单以 `guards.yml` 的 `unsafe-scope` 的 `EXPECTED` 为准 | 窗口创建 / 业务开关 |
//!
//! ## 消费纪律
//!
//! **组件层零硬编码色值/字号/半径/间距**：一律走 [`theme::Ui`]。守门测试在
//! `tests/no_hardcoded_tokens.rs`（扫 `src/**`，出现 `#RRGGBB` / `Color::from_rgb(` 即红）。
//!
//! ## 与 Slint 版的关系
//!
//! 并存期：`crates/app` 仍出 `unlucky-launcher`，本 crate 出 `unlucky-launcher-iced`。
//! 等价验收后翻牌（bin 改名 + 旧 crate 降级），步骤写在
//! `DevDocs/SubAgentsTalk/app-iced-骨架与翻牌.md`。

pub mod pages;
pub mod platform;
pub mod renderer;
pub mod shot;
pub mod theme;

mod app;
mod cli;
mod fonts;
mod icons;
mod probe;
mod shell;
mod ui;

pub use cli::{Backend, Options};
pub use probe::Probe;

/// 启动 UI 失败的三类原因（M604：第二类是「取证启动拒绝出图」；M662：第三类是数据根锁）。
///
/// `iced::Error` 表达不了「iced 跑完了，但这一次取证启动不许出图」——那条路是**我们**主动
/// `iced::exit()` 的；数据根锁则在这一步之前就失败（`boot::run` 取锁）。三类并列，
/// `main` 统一交给 [`RunError::exit_code`] 决定退出码（其余非零）。
#[derive(Debug)]
pub enum RunError {
    /// iced 自己的启动 / 运行错误（图形上下文、窗口、执行器）。
    Iced(iced::Error),
    /// 取证启动显式拒绝：`--screenshot-window` 的目标窗没开出来（M604），或截图落盘失败（M626）。
    Refused {
        /// 拒绝原因（两种原因共用这一条退出路径）。
        reason: shot::Refusal,
        /// `--screenshot-window` 的目标（`main` / `crash`），日志里要能说清是哪一扇窗。
        window: &'static str,
    },
    /// 数据根独占锁拿不到（M662）：另一实例占着时退出码 [`EXIT_DATA_ROOT_LOCKED`]。
    ///
    /// [`EXIT_DATA_ROOT_LOCKED`]: unlucky_core::platform::error::EXIT_DATA_ROOT_LOCKED
    DataRootLocked(unlucky_core::platform::error::PlatformError),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Iced(error) => write!(formatter, "{error}"),
            RunError::Refused { reason, window } => write!(
                formatter,
                "[shot] window={window} {}：拒绝出假图（本次截图不落盘）",
                reason.describe()
            ),
            RunError::DataRootLocked(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for RunError {}

impl RunError {
    /// 结构化退出码（M662）；`None` = `main` 按普通运行错误处理（1）。
    ///
    /// 只有「另一个实例占着数据根」给 75；同进程重复获取（接线 bug）与锁文件 IO 失败都
    /// 返回 `None`——`PlatformError::exit_code()` 是这条判据的唯一来源。
    #[must_use]
    pub fn exit_code(&self) -> Option<i32> {
        match self {
            Self::DataRootLocked(error) => error.exit_code(),
            Self::Iced(_) | Self::Refused { .. } => None,
        }
    }
}

/// 启动 UI（阻塞到窗口关闭）。渲染后端由 `probe` 在 `run()` 之前写进 `ICED_BACKEND`。
///
/// # Errors
///
/// iced 的启动错误，或取证启动的显式拒绝（[`RunError::Refused`]：目标截图窗不存在 / 截图落盘失败 ⇒ 非零退出）。
pub fn run(options: Options) -> Result<(), RunError> {
    let target = options.screenshot_window;
    let result = app::run(options);
    // M604：取证启动拒绝出图时 iced 的退出是 Ok——这一位把它翻成非零。
    finish(result, shot::take_refusal(), target)
}

/// iced 返回之后的收口：**拒绝出图一律非零**（M626 起截图落盘失败也走这里）。
///
/// 纯判据，参数是 iced 的结果 + 拒绝位 + 目标窗，用例可以直接喂（真开窗才能验的那部分见
/// `capture.rs` 用例的边界说明）。`main` 把 `Err` 按 [`RunError::exit_code`] 映射：数据根被
/// 另一实例占用是 75，其余是普通运行错误。
fn finish(
    result: Result<(), RunError>,
    refusal: Option<shot::Refusal>,
    target: crate::cli::ShotWindow,
) -> Result<(), RunError> {
    match refusal {
        Some(reason) => Err(RunError::Refused {
            reason,
            window: target.name(),
        }),
        None => result,
    }
}

/// 与 [`run`] 同义，但把命令行做成最终结论：`Options::from_env()` + 启动日志。
///
/// 二进制入口用 [`Options::from_env`] + [`run`] 自己拼（要额外处理 `--diff`），这个函数留给
/// 集成测试与将来的 CLI 复用。
///
/// # Errors
/// 参数不合法时返回人话（不 panic、不 `exit`）。
pub fn run_from_env() -> Result<Result<(), RunError>, String> {
    let options = Options::from_env()?;
    Ok(run(options))
}

#[cfg(test)]
mod tests {
    //! `finish` 的拒绝收口（M626）：截图落盘失败与目标窗不存在**同一条**退出路径。

    use super::*;
    use crate::cli::ShotWindow;
    use crate::shot::Refusal;

    /// 落盘失败 ⇒ `run` 返回 `Err`（`main` 对 `Err` 取 `RunError::exit_code`，没有结构化码时
    /// 按普通运行错误 1：不再有 exit 0 的假绿）。
    #[test]
    fn a_save_failure_goes_down_the_refusal_path() {
        let Err(error) = finish(Ok(()), Some(Refusal::SaveFailed), ShotWindow::Main) else {
            panic!("落盘失败必须走拒绝路径（Ok 会让进程 exit 0）");
        };
        assert!(
            matches!(
                error,
                RunError::Refused {
                    reason: Refusal::SaveFailed,
                    window: "main"
                }
            ),
            "拒绝原因 / 窗口不对：{error:?}"
        );
        // 目标窗不存在仍走同一条路（彼此不互相顶替：原因进日志文案）。
        assert!(matches!(
            finish(Ok(()), Some(Refusal::WindowAbsent), ShotWindow::Crash),
            Err(RunError::Refused {
                reason: Refusal::WindowAbsent,
                window: "crash"
            })
        ));
        // 没有拒绝位时 iced 的「正常退出」仍是 Ok。
        assert!(finish(Ok(()), None, ShotWindow::Main).is_ok());
    }

    /// M662：数据根被另一个实例占用 ⇒ 退出码 75；同进程重入 ⇒ 普通运行错误（不给可重试码）。
    ///
    /// 抓得住：`main` 把锁冲突也压成 1（脚本会把「稍后重试」当用户错误）、`reentrant` 套上
    /// 「另一个实例」的文案（用户去关一个不存在的实例）。
    #[test]
    fn data_root_lock_keeps_its_retryable_exit_code() {
        use unlucky_core::platform::error::{PlatformError, EXIT_DATA_ROOT_LOCKED};

        let held = RunError::DataRootLocked(PlatformError::DataRootLocked {
            root: "C:/tmp/ull/.ULL".into(),
            lock_path: "C:/tmp/ull/.ULL/.lock".into(),
            reentrant: false,
        });
        assert_eq!(held.exit_code(), Some(EXIT_DATA_ROOT_LOCKED));
        assert_eq!(held.exit_code(), Some(75), "75 = BSD EX_TEMPFAIL");
        assert!(held.to_string().contains("另一个启动器实例"), "{held}");

        let reentrant = RunError::DataRootLocked(PlatformError::DataRootLocked {
            root: "C:/tmp/ull/.ULL".into(),
            lock_path: "C:/tmp/ull/.ULL/.lock".into(),
            reentrant: true,
        });
        assert_eq!(
            reentrant.exit_code(),
            None,
            "同进程重入是接线 bug，不能给「关掉另一个实例再重试」的码"
        );
        assert!(
            !reentrant.to_string().contains("另一个启动器实例"),
            "{reentrant}"
        );
        assert!(
            reentrant.to_string().contains("本进程已持有"),
            "{reentrant}"
        );
    }
}
