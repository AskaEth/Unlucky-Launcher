//! `pages::appearance::State::log_line` 的**新家**（M466 纯搬移）。
//!
//! ## 为什么搬
//!
//! M466 要往 `State` 加两个开关（预模糊 / 页面弹簧，见 `State::bg_blur` / `State::page_spring` ——
//! 原本打算单开一个 `state_flags` 模块，最后两个开关直接落成了 `state.rs` 的字段，那个模块**没有**
//! 建过；写成 `[`super::state_flags`]` 就是一条链不到的死链，M471 实测），而 `state.rs`
//! 当时 398 行、硬线 400——加不下一行。搬的是一整块 `impl State { pub fn log_line }`，语句逐字
//! 未动（改前 / 改后的输出由 `app::tests` 与 `appearance` 的既有断言钉住：它们比的就是这一行的
//! 前缀与栏位）。
//!
//! ## 这一行是什么
//!
//! `[appearance] <ctx> window_alpha=… panel_alpha=… (requested …) byte=… corner=… backend=…
//! bg=… fill=… dim=… palette=… accent=… group=… blur=… spring=…`：**数值而不是观感**。RDP / 虚拟
//! 显示适配器上「看上去多透明」不可信，所以取证只认这一行（RDP 下的截图矩阵见 `DevDocs/artifacts/m116`）。
//!
//! `blur` / `spring` 是 M466 加的两栏：转正的两个开关**每一行都能看出当时的档位**，不用去翻配置文件。

use super::State;

impl State {
    /// 取证日志（**一行**，数值而不是观感）：`[appearance] window_alpha=… panel_alpha=… byte=…`。
    #[must_use]
    pub fn log_line(&self, context: &str) -> String {
        let byte = self
            .window_alpha_byte()
            .map_or_else(|| "none".to_owned(), |byte| byte.to_string());
        format!(
            "[appearance] {context} window_alpha={:.3} panel_alpha={:.3} (requested {:.3}) \
             byte={byte} corner={} backend={} bg={} fill={} dim={:.2} palette={} accent={} group={}              blur={} spring={}",
            self.window_opacity,
            self.effective_panel_alpha(),
            self.panel_alpha,
            self.window_corner.as_str(),
            self.backend.name(),
            if self.background_active() {
                self.bg_path.as_str()
            } else {
                "none"
            },
            self.bg_fill.as_str(),
            self.bg_dim,
            self.palette_level(),
            self.accent.log_token(),
            self.selected_group,
            self.bg_blur,
            self.page_spring
        )
    }
}
