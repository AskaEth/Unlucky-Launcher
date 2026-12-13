//! M116：窗口圆角的下发落点（`impl App::apply_window_corner`）。
//!
//! ## 为什么单独成文件
//!
//! 圆角与整窗 α 是**两条独立的管线**，只是都必须拿到 HWND、都在同一个时点下发：
//!
//! | 管线 | 判据 | 落点 | 键 |
//! |---|---|---|---|
//! | 整窗 α（D36） | `platform::effective_window_alpha` | `SetLayeredWindowAttributes` | `appearance.window_opacity` |
//! | 圆角（M116） | `platform::plan_corner` | `DwmSetWindowAttribute` | `appearance.window_corner` |
//!
//! 合在一个函数里会让「α 变了要不要重设圆角」这种问题变成实现细节；分开之后两个判据各自可测。
//!
//! ## 日志为什么是**一行、六栏**
//!
//! `corner=policy=… source=dwm|square os=… excluded_reason=… radius=system pref=… readback=… frame=… layered=…`
//!
//! 用户报的现象是「别的窗口都有圆角，只有我们的没有」。没有这一行，事后无法区分
//! 「没生效」「生效了但看不见」「这台系统根本没有这个能力」；`frame` / `layered` 两栏则是
//! 「圆角为什么不生效」的两个现场读数：`frame=`（窗口形状）与 `layered=`（整窗 α 引入的分层位）。
//!
//! ⚠️ **产品窗口不是 `WS_POPUP`**（M116 r4 复审订正）：winit 在 `decorations = false` 下给的是
//! `WS_CAPTION|WS_BORDER|WS_CLIPSIBLINGS|WS_SYSMENU`（可缩放时再加 `WS_THICKFRAME` 与 min/max 键），
//! `WS_POPUP` 只在**带 owner** 的弹出窗才加；无边框观感来自 `WM_NCCALCSIZE` 把客户区铺满。
//! 所以真进程日志里 `frame=` 应是 `overlapped`（关掉 min/max 则 `other`），**永远不会是 `popup`**。
//! 真正让系统忽略圆角请求的是**整窗 α 补的 `WS_EX_LAYERED`**（`layered=on`）。
//!
//! `radius=system` 是刻意的：系统不暴露 DWM 的圆角半径，我们也不自己定一个数字
//! （M116 取消了 8/12/16 固定档）。

use crate::app::diag::diag;
use crate::platform;
use crate::platform::win32::corner::{self, CornerApplied};
use crate::platform::win32::transparency::{apply_corner, style_summary, CornerOutcome};

use crate::pages::appearance::Change;

use super::super::state::App;

impl App {
    /// 把当前圆角策略下发到**每一扇开着的窗**，并打一行可分辨的日志（M604：按窗一份指纹）。
    ///
    /// ## 去重（M116 r1 复审 P2-4）
    ///
    /// 设置页的滑条（整窗 α / 面板 α / 暗化）每动一下都会走一次外观变更，而<b>圆角与那些键无关</b>。
    /// 判定完全没变时这里**直接跳过那一扇窗**：不动窗口、不打日志。判据是
    /// [`corner::needs_redispatch`]（纯函数，有「同一策略 N 次只记 1 行」的测试），
    /// 指纹只含「策略 / 来源 / 原因码 / 有没有句柄」，不含只有真下发才拿得到的读数。
    ///
    /// 没有句柄时**也打日志**（`window=… hwnd=none` 那一档的 `NoWindow`）：不能让「没生效」
    /// 只体现为屏幕上没变化。句柄从无到有会让指纹变化 ⇒ 首次拿到 HWND 时必然重下一次。
    /// 只遍历**开着的窗**：崩溃窗一开，它的那份指纹从这里第一次下发。
    pub(crate) fn apply_window_corner(&mut self, context: &str) {
        let policy = self.appearance.window_corner();
        let plan = platform::plan_corner(
            policy,
            platform::current_windows_version(),
            self.appearance.backend,
        );
        // 整窗 α < 1 ⇒ `window_alpha::dispatch` 会给窗口补 `WS_EX_LAYERED`；系统因此忽略圆角请求
        // （tower 裁定 A / D47）。这里只记**事实**：α 是否把我们自己的分层位打开了。
        let alpha_layered = self.appearance.window_opacity < 1.0;
        let suppressed_by = alpha_layered.then_some("window_alpha");
        for kind in super::super::windows::WindowKind::ALL {
            if self.windows.id(kind).is_none() {
                continue;
            }
            let hwnd = self.windows.hwnd(kind);
            let next = CornerApplied::new(policy, &plan, hwnd.is_some(), alpha_layered);
            if !corner::needs_redispatch(self.windows.corner(kind), &next) {
                continue;
            }
            self.windows.set_corner(kind, Some(next));

            // 行的形状只有一处（`corner::format_line`），因为那里能在没有窗口的环境里被单测钉住。
            // 关键的三栏必须在同一行：`pref=`（请求发出去了）、`layered=`（分层位在不在，来自
            // 整窗 α）、`frame=`（窗口形状 = `overlapped`，不是 `popup`）——否则以后只能猜是哪一条。
            let (outcome, style) = match hwnd {
                Some(hwnd) => (apply_corner(hwnd, &plan).describe(), style_summary(hwnd)),
                None => (
                    CornerOutcome::NoWindow.describe(),
                    "frame=? layered=?".to_owned(),
                ),
            };
            let context = format!("{context} window={}", kind.name());
            diag!(
                "{}",
                corner::format_line(&context, &plan, policy, &outcome, &style, suppressed_by)
            );
        }
    }

    /// 设置页拨了 M466 的**两个转正开关**之一（预模糊 / 页面弹簧）。返回 `true` = 已经处理完。
    ///
    /// ## 为什么不并进 `App::on_appearance`（那个文件在 `app/appearance.rs`，本 mission 的 scope 外）
    ///
    /// 那条路的尾巴是 `persist_appearance` → `SettingsBridge::persist(&AppearancePrefs)`，而这两个键
    /// **不在** `AppearancePrefs` 里：那个结构体由 `settings_bridge::persist` 逐字段覆写（同样在 scope
    /// 外，加字段就得改它）。它们各有自己的落盘键与**单键写入器**（`persist_bg_blur` /
    /// `persist_page_spring`，M452 的口子）——「一个键只有一个写者」照旧成立。
    ///
    /// 两处都不碰窗口：预模糊换的是背景层的**图源**（下一帧重画即可，配色仍读解码出来的真图），
    /// 弹簧换的是「进场位移由谁采样」（`motion_sync` 每拍按设置重新下发）。所以这里不调
    /// `apply_window_alpha`、也不 `rebuild_ui`。
    pub(super) fn on_appearance_switch(&mut self, change: Change) -> bool {
        // M483：切走 MCP 组 ⇒ 丢掉那一份「只显示一次」的令牌明文。**只做这一件事**（这个文件是热文件，
        // 不长 MCP 业务逻辑）：判据、状态、画法全在 `pages/settings/mcp/`，这里只调它的清场函数。
        // 返回 `false` 表示「这不是我要处理的外观变更」，原样交回 `App::on_appearance`。
        if let Change::SelectGroup(index) = &change {
            if !crate::pages::settings::mcp::is_mcp_group(*index)
                && self.settings.mcp.clear_one_time()
            {
                self.view_dirty = true;
            }
            return false;
        }
        let (blur, on) = match &change {
            Change::BgBlur(on) => (true, *on),
            Change::PageSpring(on) => (false, *on),
            _ => return false,
        };
        let key = if blur {
            unlucky_presenter::prefs::keys::BG_BLUR
        } else {
            unlucky_presenter::prefs::keys::PAGE_SPRING
        };
        self.appearance.apply(change);
        let saved = if blur {
            self.bridge.persist_bg_blur(on)
        } else {
            self.bridge.persist_page_spring(on)
        };
        // 一行诊断：值 + 有没有真的落盘（`false` 的两种可能：值没变 / 内存态桥）。
        diag!("[appearance] {key}={on} saved={saved}");
        self.view_dirty = true;
        self.log_appearance("change", None);
        true
    }
}
