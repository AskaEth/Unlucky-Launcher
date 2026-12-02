//! 构造后的**字段播种**（从 `app/state/construct.rs` 纯搬出，M602：那个文件 399 行）。
//!
//! 两段：`seed_fields` 是 `with_presenter` 的尾巴（主题档 / 左轨档位 / 四个 UI 档位键 / 首屏刷新 /
//! 取证夹具），`adopt_ui_prefs` 是其中「盘上档位 → 首屏字段」那一条。搬移时唯一的变化是
//! `app.` 前缀变成 `self.`（同一个接收者）。

use crate::pages;

use super::super::App;

impl App {
    /// 构造完成后的第一批读回与首屏刷新（原 `with_presenter` 的尾巴，逐句搬来）。
    ///
    /// 顺序本身是判据：主题档要在 `rebuild_ui` 之前、UI 档位要在首屏 `refresh_view` 之前、
    /// `hydrate_*` 要在日志那两行之前。别在这里重排语句。
    pub(super) fn seed_fields(&mut self) {
        // M229：设置页「主题」行的选中态来自设置组自有状态（`language_appearance::State::theme`），
        // 唯一写者是 `App::set_theme_mode`；这里把启动时读到的档位灌进去，首帧才不会画错档。
        self.settings.language_appearance.theme = self.theme_mode;
        // M300：导航轨的折叠档（`ui.nav.collapsed`）。**截图通道不读用户配置**（D30：同一份代码
        // 在两台机器上要出同一张图）：出图一律展开态，折叠态那两张图由 `ULL_NAV_COLLAPSED` 显式灌。
        self.state.prefs.nav_collapsed = if self.options.screenshot.is_some() {
            crate::app::update::boot_env::env_nav_collapsed()
        } else {
            self.bridge.load_nav_collapsed()
        };
        // M466 / M603：三个**转正**开关的启动读回（`bg_blur` / `decor_blobs` / `page_spring`）。
        // 截图通道不读用户配置（D30，同上一条口径）：它们的取证入口是环境变量——
        // `ULL_APPEARANCE_BG_BLUR` 由 `pages::appearance::picture` 解析（σ 级覆盖，优先级最高），
        // `ULL_MOTION_SPRING` 由 `boot_env::page_spring` 解析。所以出图时这几个设置位停在出厂值也不会
        // 影响取证结果（色块本来就是出厂开，出图正是它）。
        if self.options.screenshot.is_none() {
            let glass = self.bridge.load_motion_glass();
            self.appearance.bg_blur = glass.bg_blur;
            self.appearance.decor_blobs = glass.decor_blobs;
            self.appearance.page_spring = glass.page_spring;
        }
        // M452：另外四个 UI 档位键的启动读回（AI 栏折叠档 / 磁贴尺寸 / 实例页视图 / 下载分类）。
        // 截图通道同样不读用户配置（D30，与上面那条同一口径）。
        if self.options.screenshot.is_none() {
            self.adopt_ui_prefs();
        } else {
            // M455：出图通道的两个档位由环境变量钉住（`ULL_INSTANCE_VIEW` / `ULL_INSTANCE_TILE`），
            // 词表与落盘一致；没给就是出厂（`tiles` / `medium`）。这一句同时打一行身份日志——
            // 每张图配一行「这一屏是哪个组合」的证据就在它后面。
            self.state.prefs.instance_view = crate::app::update::boot_env::env_instance_view();
            self.state.prefs.tile_size = crate::app::update::boot_env::env_tile_size();
            // M457：这一行还带上搜索关键词——四张交付图（列表 / 磁贴 × 有结果 / 空结果）
            // 靠它证明「这张图是哪个组合」，不用去猜图里那个药丸写的是什么。
            crate::app::diag::diag!(
                "[shot] instances view={} tile={} columns={} query={:?}",
                self.state.prefs.instance_view.as_str(),
                self.state.prefs.tile_size.as_str(),
                self.state.prefs.tile_size.columns(),
                self.instance_query
            );
        }
        // 配色来源档可能已经指向一张背景图：那时 `Ui` 必须由解析出的方案构造，而不是色板。
        self.rebuild_ui();
        // M174：助手配置的首屏值（真值来自 `config/launcher.json`；截图通道走 `ULL_AI_STATE`）。
        self.hydrate_ai_settings();
        // M175：Java 分组的首屏值 + **首屏自动扫一次盘**（截图通道走 `ULL_JAVA_STATE`）。
        // M223: adopt wizard screenshot seed (evidence channel only; `ULL_ADOPT_STATE`).
        self.hydrate_adopt_state();
        self.hydrate_java_settings();
        // 两行日志：①档位 + 探测结论 + 生效语言 ②中文策略（D28 缺字体不许静默）。
        // 下一个人据此分得清「探测错了」还是「探测对了但没用上」。
        self.lang.log();
        self.lang.log_cjk();
        // M298：出图取证用的 Toast 夹具（`ULL_TOAST_FIXTURE`；产品路径读不到这个变量）。
        crate::app::state::toast_shot::seed(self);
        // M331：出图取证用的「Java 不符 · 拦下」夹具（`ULL_JAVA_GUARD_SHOT`；同上，只影响这一次进程）。
        crate::app::dialog::shot::seed(self);
        // M580：`ULL_PERF_LOG` 打开时先自报口径（关着时这一句什么都不做）。
        crate::app::perf::announce();
    }

    /// 把盘上的四个 UI 档位键灌进首屏（M452；只被 [`App::seed_fields`] 的产品路径调）。
    ///
    /// 三件事分开做，因为它们对「**缺键**」的处置不一样：
    ///
    /// | 落点 | 缺键时 | 为什么 |
    /// |---|---|---|
    /// | presenter 的 `UiPrefs` 四格 | 照抄 `UiKeys` 的出厂值 | 它的出厂值与 schema 逐项相同，没有歧义 |
    /// | AI 右栏档位 | **不动**（保持 `AgentUi::new` 的折叠） | schema 出厂 `false` = 展开，而首启版面要折叠 |
    /// | 下载页 chip | **不动**（保持 `Category::All`） | schema 出厂 `release` 是个会过滤的选中值，「没选过」不是它 |
    ///
    /// 所以后两格先问 [`unlucky_presenter::settings_bridge::SettingsBridge::ui_key_present`]：
    /// 「键真的出现过」才盖界面。缺键不报错、旧配置（只有 `appearance.*` 那种）也走同一条路。
    pub(in crate::app) fn adopt_ui_prefs(&mut self) {
        use unlucky_presenter::prefs::keys;

        let ui = self.bridge.load_ui_keys();
        self.state.prefs.adopt_ui_keys(ui);
        if self.bridge.ui_key_present(keys::AI_COLLAPSED) {
            self.agent.boot_rail(ui.ai_collapsed);
        }
        if self.bridge.ui_key_present(keys::DOWNLOAD_CATEGORY) {
            // `modpack` / `mod` 在侧栏没有 chip：那两档按「全部」画（不编第五个 chip）。
            if let Some(category) = pages::Category::from_version_category(ui.download_category) {
                self.view.download.category = category;
            }
        }
    }
}
