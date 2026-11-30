//! 外观的**取证开关**（`ULL_APPEARANCE_*`）：M603 从 `state.rs` 纯搬移到这里。
//!
//! 为什么拆：`state.rs` 当时 395 行、贴 400 行硬线，而 M603 要给它加一个字段。搬的是「环境变量
//! 那一整块」——一族常量 + 一个入口 + 一个解析小函数，剪下来不牵动任何状态机；`State::apply_env`
//! 仍是 `State` 的固有方法（方法体搬走、路径不变），`app/update.rs` 与截图 harness 一字未改。
//!
//! 语义（M435 起的老口径，逐条不变）：**只影响这次进程、不落盘**。它们存在只为两件事：①D30 要求
//! 同一个二进制能只靠环境变量出两种图；②量代价时两种状态必须出自同一个可执行文件。产品默认全不设。

use unlucky_presenter::prefs::{BgFill, PaletteSource};

use super::State;

/// 整窗 α。
pub const ENV_WINDOW_ALPHA: &str = "ULL_APPEARANCE_WINDOW_ALPHA";
/// 面板 α。
pub const ENV_PANEL_ALPHA: &str = "ULL_APPEARANCE_PANEL_ALPHA";
/// 背景图路径。
pub const ENV_BG_IMAGE: &str = "ULL_APPEARANCE_BG_IMAGE";
/// 填充档（`cover` / `contain` / `tile`）。
pub const ENV_BG_FILL: &str = "ULL_APPEARANCE_BG_FILL";
/// 暗化强度。
pub const ENV_BG_DIM: &str = "ULL_APPEARANCE_BG_DIM";
/// 配色来源档（`background-image` / `wallpaper` / `preset`）。
pub const ENV_PALETTE: &str = "ULL_APPEARANCE_PALETTE";

impl State {
    /// 截图/真机取证用：把 `ULL_APPEARANCE_*` 灌进来（不设 = 不动）。为什么用环境变量而不是 CLI
    /// 参数：`crates/app-iced/src/cli.rs` 不在本 mission 的 scope。语义与既有取证开关（`ULL_TICK_TRACE`）
    /// 一致：**只影响这次进程**，不落盘。
    pub fn apply_env(&mut self) {
        if let Some(value) = env_f32(ENV_WINDOW_ALPHA) {
            self.window_opacity = value;
        }
        if let Some(value) = env_f32(ENV_PANEL_ALPHA) {
            self.panel_alpha = value;
        }
        if let Some(value) = std::env::var_os(ENV_BG_IMAGE) {
            let path = value.to_string_lossy().to_string();
            self.bg_enabled = !path.trim().is_empty();
            self.bg_path = path;
        }
        if let Some(value) = std::env::var_os(ENV_BG_FILL) {
            self.bg_fill = BgFill::from_key_value(&value.to_string_lossy());
        }
        if let Some(value) = env_f32(ENV_BG_DIM) {
            self.bg_dim = value;
        }
        if let Some(value) = std::env::var_os(ENV_PALETTE) {
            self.palette_source = PaletteSource::from_key_value(&value.to_string_lossy());
        }
        // 强调色的两档开关（`ULL_APPEARANCE_ACCENT` / `…_COMMIT`）收在 `accent` 自己的模块里：
        // 与 `Accent` 的状态机是一件事（见 `Accent::apply_env`）。
        self.accent.apply_env();
        self.refresh_background();
        self.refresh_palette();
    }
}

fn env_f32(key: &str) -> Option<f32> {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse::<f32>().ok())
        .filter(|value| value.is_finite())
}
