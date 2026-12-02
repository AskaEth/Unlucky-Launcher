//! 外观与窗口视觉档位（M548 从 `keys.rs` 拆出，那边贴着 400 行硬线）：`appearance.*` 十三键、
//! 已废弃的 `ui.theme`（读兼容映射到 `appearance.theme_mode`）、`ui.scale` 与 `ui.window.*`。
//!
//! 为什么是这一整段：它们在主表里本来就是连续的登记项，且都只登记「取值与范围」，判定与落地都在
//! UI 侧（[`crate::setting::appearance`] 只提供词表与上下界）。顺序逐项不变，主表只留一行
//! `.with_all(visual::specs())`。
//!
//! 与 [`super::ui`] 的分工：那边是四个「只因以前没落盘才没记住」的档位键，这边是纯视觉的外观键。

use crate::setting::appearance::{
    BG_DIM_MAX, BG_DIM_MIN, BG_FILLS, PALETTE_SOURCES, PANEL_ALPHA_MIN, TITLEBAR_MODES,
    WINDOW_ALPHA_MIN, WINDOW_CORNERS,
};
use crate::setting::spec::{AiPolicy, SettingSpec, ValueKind};

use super::{LEGACY_THEMES, THEME_ALIASES, THEME_MODES};

/// `appearance.decor_blobs` 的**出厂值**（M603）：开。
///
/// 这一个常量就是三处（schema 登记项 / `MotionGlass::default()` / 界面首帧）的唯一真相，
/// 与 [`super::ui::DEFAULT_BG_BLUR`] 同一条纪律。为什么出厂是开：它只在「没设背景图、整窗也不透明」
/// 时出现，而那正是出厂状态——关掉等于这个功能默认不存在。
pub const DEFAULT_DECOR_BLOBS: bool = true;

/// 外观与窗口视觉的全部登记项（主表一行 `.with_all(visual::specs())`）。
#[must_use]
pub fn specs() -> Vec<SettingSpec> {
    vec![
        SettingSpec::enumeration(
            "appearance.theme_mode",
            "auto",
            THEME_MODES,
            AiPolicy::silent(),
            "主题模式：auto（跟随系统）/ light（Metro 浅色）/ dark（Metro 深色）",
        ),
        // D17「外观（高级）」P1 四件（09 §101-104 / §111）：**默认全部关闭**（出厂 Metro 纯色）。
        // 分级一律 audited（Medium）：全部是纯视觉、可一键复原的键，没有安全面（不碰凭据/网络/
        // 数据根），谈不上 High 级确认；但 AI 改过什么要留审计痕迹，故不用 silent。
        SettingSpec::bool(
            "appearance.bg_image_enabled",
            false,
            AiPolicy::audited(),
            "自定义窗口背景图开关（默认关；开启时设置页给出对比度提示）",
        ),
        // M603：没设背景图时的背景修饰色块。它不与背景图叠加（开了背景图就让位），所以紧挨着
        // 背景图开关登记——读键表时「这两格互斥」一眼可见。
        SettingSpec::bool(
            "appearance.decor_blobs",
            DEFAULT_DECOR_BLOBS,
            AiPolicy::audited(),
            "未设背景图 / 整窗不透明时的背景修饰色块：按当前主题的 primary 与 tertiary 在左上 / 右上铺两层软光斑（任一前提不满足就自动让位）",
        ),
        SettingSpec::text(
            "appearance.bg_image",
            "",
            512,
            AiPolicy::audited(),
            "背景图路径（PNG；空 = 未设置。Slint 默认解码器只带 PNG）",
        ),
        SettingSpec::enumeration(
            "appearance.bg_fill",
            "cover",
            BG_FILLS,
            AiPolicy::audited(),
            "背景图填充模式：cover（铺满裁切）/ contain（完整留底色）/ tile（平铺）",
        ),
        SettingSpec::float(
            "appearance.bg_dim",
            0.35,
            (
                BG_DIM_MIN,
                BG_DIM_MAX,
            ),
            AiPolicy::audited(),
            "背景图叠加暗化层强度（越大前景越清晰；09 §101 的对比度保底手法）",
        ),
        SettingSpec::float(
            "appearance.panel_alpha",
            1.0,
            (PANEL_ALPHA_MIN, 1.0),
            AiPolicy::audited(),
            "全局面板半透明度（卡片/导航/AI 栏统一透明度；1.0 = 出厂不透明）",
        ),
        SettingSpec::bool(
            "appearance.glass",
            false,
            AiPolicy::audited(),
            "玻璃拟态卡片（背景图预生成模糊层作卡片底；Slint 无 backdrop-filter 的替代）",
        ),
        SettingSpec::text(
            "appearance.accent_color",
            "",
            9,
            AiPolicy::audited(),
            "自定义强调色 #RRGGBB（空 = 出厂品牌板；非空时只换 primary/secondary/tertiary 三族，中性表面与 error 保持基线；非法值不写盘，设置页给错行）",
        ),
        // M91（P4 / D36·D37·D38）：「外观下层」三键——只登记取值与范围，判定与落地都在 UI 侧。
        // 分级同 D17 那批（audited/Medium）：纯视觉、可一键复原，但要留审计痕迹。
        SettingSpec::float(
            "appearance.window_opacity",
            1.0,
            (WINDOW_ALPHA_MIN, 1.0),
            AiPolicy::audited(),
            "整窗透明度 0.08~1.0（1.0 = 完全不透明；下限 0.08 是为了不把窗口写到穿透，D36）",
        ),
        SettingSpec::enumeration(
            "appearance.titlebar_mode",
            "auto",
            TITLEBAR_MODES,
            AiPolicy::audited(),
            "标题栏三态：auto（按合成器判定）/ always（总是自绘）/ never（合成器已装饰），默认 auto（D37）",
        ),
        SettingSpec::enumeration(
            "appearance.palette_source",
            "preset",
            PALETTE_SOURCES,
            AiPolicy::audited(),
            "配色来源档（D38 三级）：background-image（背景图取色）/ wallpaper（桌面壁纸取色）/ preset（内置色卡，默认）",
        ),
        // M116：窗口外框圆角策略。只有两档（system / square）——系统不暴露圆角半径，
        // 「固定 8/12/16」只能是自绘圆角，而自绘圆角在无边框 + 整窗 α 上要裁内容层，
        // 会连标题栏三键与缩放热区一起裁掉（用户定案 2026-11-03）。
        SettingSpec::enumeration(
            "appearance.window_corner",
            "system",
            WINDOW_CORNERS,
            AiPolicy::audited(),
            "窗口圆角：system（跟随系统：Win11/Server 2025 走 DWM，Win10 保持直角）/ square（总是直角），默认 system",
        ),
        // 已废弃：D17 定案 appearance.theme_mode 为准（旧值读兼容映射，写永远走新键）。
        SettingSpec::new(
            "ui.theme",
            ValueKind::Enum(LEGACY_THEMES),
            serde_json::Value::Null,
            AiPolicy::retired(),
            "【已废弃】改用 appearance.theme_mode；旧值读兼容：system→auto / metro_light→light / metro_dark→dark",
        )
        .deprecated("appearance.theme_mode", THEME_ALIASES),
        SettingSpec::float(
            "ui.scale",
            1.0,
            (0.75, 2.0),
            AiPolicy::silent(),
            "界面缩放系数",
        ),
        SettingSpec::int(
            "ui.window.width",
            1280,
            (320, 16384),
            AiPolicy::silent(),
            "主窗口宽度（逻辑像素）",
        ),
        SettingSpec::int(
            "ui.window.height",
            800,
            (200, 16384),
            AiPolicy::silent(),
            "主窗口高度（逻辑像素）",
        ),
    ]
}
