//! `config/launcher.json` 的键表（全局设置）。键名与默认值对齐 `04-data-and-config.md` §2-§3；
//! AI 可写 + 敏感分级按 `02-ai-agent-design.md` §3.1 落：**密钥类一律 locked**。

use super::catalog::SettingSchema;
use super::schema::{SchemaId, SchemaVersion};
use super::spec::{AiPolicy, SettingSpec};

/// `core.data_mode` 允许值。
pub const DATA_MODES: &[&str] = &["portable", "standard", "custom"];
/// `download.region` 允许值。
pub const REGIONS: &[&str] = &["auto", "cn", "global"];
/// `download.mirror_preference` 允许值。
pub const MIRROR_PREFERENCES: &[&str] = &["auto", "official", "mirror"];
/// `download.proxy_mode` 允许值。
pub const PROXY_MODES: &[&str] = &["none", "system", "manual"];
/// `ai.provider` 允许值。
pub const AI_PROVIDERS: &[&str] = &["openai_compatible", "anthropic", "ollama", "disabled"];
/// `ui.language` 允许值。
pub const LANGUAGES: &[&str] = &["zh_cn", "en_us"];
/// `appearance.theme_mode` 允许值（D17 定案：auto/light/dark）。
pub const THEME_MODES: &[&str] = &["auto", "light", "dark"];
/// `ui.theme` 的旧允许值（该键已废弃，仅读兼容，不再落盘）。
pub const LEGACY_THEMES: &[&str] = &["system", "metro_light", "metro_dark"];
/// 旧 `ui.theme` 值 → 新 `appearance.theme_mode` 值（tower 键冲突裁决的读兼容映射）。
pub const THEME_ALIASES: &[(&str, &str)] = &[
    ("system", "auto"),
    ("metro_light", "light"),
    ("metro_dark", "dark"),
];
/// `log.level` 允许值。
pub const LOG_LEVELS: &[&str] = &["error", "warn", "info", "debug", "trace"];
/// `instances.mode` 允许值（D20 定案：默认隔离，用户可手动切共享）。
pub const INSTANCE_MODES: &[&str] = &["isolated", "shared"];
/// `java.installRoot` 未设置时的哨兵（空串 = 按数据目录模式派生落点）。
pub const JAVA_INSTALL_ROOT_UNSET: &str = "";
/// `java.vendorPriority` 的允许值（D23：四家发行版，顺序即优先级）。与 `game::java::vendor::VENDOR_IDS`
/// 必须同一份集合（setting 层不依赖 game 层），一致性由 `tests/setting/java_install_keys.rs` 守。
pub const JDK_VENDORS: &[&str] = &["temurin", "oracle", "microsoft", "zulu", "termux"];

/// 拆到各自文件的键域：中文字体 CDN（M168）/ 自更新（M161）/ 代理与 gh-proxy（M197）/
/// 下载调优四键（M292）/ 在线内容源凭据（M317 的 CurseForge Key）/ 四个 UI 档位键（M383）/
/// 账户皮肤抓取（M697 的 `account.skin_fetch`）。主表各留一行登记。
///
/// M548（本文件贴着 400 行硬线）把主表剩下的三大段也搬进各自文件：[`base`]（core.* /
/// instances.mode / java.*）、[`ai`]（ai.* / agent.mcp.*）、[`visual`]（appearance.* + 废弃的
/// ui.theme + ui.scale / ui.window.*）。主表只留三行 `.with_all(..)`，键序逐项不变。
pub mod account;
pub mod ai;
pub mod base;
pub mod download;
pub mod font;
pub mod game;
pub mod online;
pub mod proxy;
pub mod ui;
pub mod update;
pub mod visual;

/// launcher.json 当前 schema 版本。
///
/// `1.1.0` 登记 D20 实例隔离键（`instances.mode` 等）。
/// `1.2.0` 登记 D23 的 JDK 落点与发行版优先级键（`java.installRoot` / `java.vendorPriority`）：
/// 同样只推 minor、不强制迁移——[`super::document`] 的「默认值不落盘」让老文件缺键即取默认，
/// 迁移链（按 major 走）不需要新步骤；`1.1.0 → 1.2.0` 的差异只体现在文件里出现新键之后。
/// `1.3.0` 登记 D17 的「外观（高级）」P1 键（`appearance.bg_image*` / `panel_alpha` / `glass` /
/// `accent_color`）：同一套纯增量语义——出厂全默认（高级特性全关）即等于老文件缺键。
/// `1.4.0` 登记 P4 的外观下层三键（`window_opacity` / `titlebar_mode` / `palette_source`，M91）：
/// 仍然只推 minor、不加迁移步骤——三者的出厂值正是「老文件没有这些键」时的等价物。
/// `1.5.0` 登记 M116 的窗口圆角策略（`appearance.window_corner`，出厂 `system`）：纯增量。
/// `1.6.0` 登记 M161 的「自更新」两键（见 [`update`]）：纯增量但带一步数据迁移
/// （此前住在 `cache/update/prefs.json`，迁移见 [`super::update_prefs`]）。
/// `1.7.0` 登记 M168 的中文字体下载地址覆盖键（`ui.font_cdn`，见 [`font`]）：纯增量、无迁移。
/// `1.8.0` 登记 M197 的 gh-proxy 前缀覆盖键（`download.gh_proxy`）：同样纯增量——出厂值是空串，
/// 语义正是「老文件没有这个键」时的行为（跟随内置镜像表的默认前缀）。
/// `1.9.0` 登记 M292 的三个下载超时/阈值键（`download.throughput_floor_kib` /
/// `stall_timeout_secs` / `response_timeout_secs`，见 [`download`]）：纯增量，且**默认值与 M289 的
/// 硬编码逐值相等**——老文件缺这三键时的行为就是 M292 之前的行为。
/// `1.10.0` 登记 M317 的 CurseForge 用户自带 Key（`online.curseforge.api_key`，见 [`online`]）：
/// 纯增量、无迁移——出厂是「没配」，正是老文件没有这个键时的行为（CF 源与 CF 包里的 `files[]`
/// 条目如实报缺，不猜 URL、也不算失败）。照样推 minor：旧构建读到含这个新键的文件必须被判
/// `ReadOnlyPreserveSchema`（否则它会照读写，把看不懂的键连同一份「读得懂」的配置一起落盘）。
///
/// `1.11.0` 登记 M697 的两个启动联网开关（`account.skin_fetch`，见 [`account`]；
/// `download.prefetch_versions`，见 [`download`]）：纯增量、无迁移——两者的出厂值都是 `true`，
/// 正是老文件没有这两个键时的行为。推 minor 的理由同上：旧构建读到含新键的文件会整份只读。
///
/// `1.12.0` 登记 M737 的额外游戏根（`game.extra_roots`，见 [`game`]）：纯增量、无迁移——出厂是
/// 空数组，正是老文件没有这个键时的行为。推 minor 的理由同上：旧构建读到新键会整份只读，
/// 而不是照旧保存时把用户手写的额外根悄悄抹掉。
///
/// `1.13.0` 登记 M740 的关闭动作档位（`ui.window.close`，见 [`ui`]）与启动页两键
/// （`ui.startup.remember_last` / `ui.startup.page`）：纯增量、无迁移——出厂 `exit` 与
/// `remember_last=false` + `page=instances` 正是老文件没有这些键时的行为（升级不改变任何动作）。
/// 推 minor 的理由同上：关闭行为影响会话存活，老构建读到含新键的文件必须整份只读，而不是照读写。
///
/// **M383 不推 minor**（四个 `ui.*` 档位键，见 [`ui`]）：沿用 M300 登记 `ui.nav.collapsed` 的处置
/// ——纯视觉偏好，老文件缺键即出厂值、无迁移（与「新键推 minor」的张力见 M383 报告）。
///
/// **旧读新（方向相反，措辞必须精确）**：1.4.0 的客户端读 1.5.0 的文件时，
/// [`super::schema::SchemaCompat::check_url`] 走 `found.minor > expected.minor` →
/// `ReadOnlyPreserveSchema` → [`super::schema::SchemaCompat::access`] → `FileAccess::ReadOnly`。
/// 也就是说**整份配置对它只读**（值照读、`store.set` 一律 `SettingError::ReadOnly`、`save` 跳过），
/// 不是「只是少一档」。这是 minor 提升的既定代价——也正是新键必须推 minor 而不是偷偷塞进旧版本的
/// 原因：回退到旧版本会出现「设置改不动」，而原因只在 `$schema` 那一行里，不看版本号无从排查。
#[must_use]
pub fn launcher_version() -> SchemaVersion {
    SchemaVersion::new(1, 13, 0)
}

/// `config/launcher.json` 的 schema。
#[must_use]
pub fn launcher_schema() -> SettingSchema {
    SettingSchema::new(SchemaId::LAUNCHER, launcher_version())
        // M548：三个基础域搬到 [`base`]，中间两批（download / proxy）按原位拼接。
        .with_all(base::specs())
        // M548：ai.* / agent.mcp.* 十个键搬到 [`ai`]。
        .with_all(ai::specs())
        .with(SettingSpec::enumeration(
            "ui.language",
            "zh_cn",
            LANGUAGES,
            AiPolicy::audited(),
            "界面语言",
        ))
        // M300（NAVCOLLAPSE）：左侧导航轨折叠成图标条。纯视觉、一键可复原（切回 `false` 即展开），
        // 没有安全面 ⇒ 分级与 `ui.language` 同族取 audited（AI 改过要留痕，但不要确认框）。
        // 键名与 `unlucky_presenter::prefs::keys::NAV_COLLAPSED` 逐字相同（两侧各有一份常量，
        // 相不相同由 `presenter/src/prefs/tests.rs` 与 `settings_bridge` 的往返用例一起钉住）。
        .with(SettingSpec::bool(
            "ui.nav.collapsed",
            false,
            AiPolicy::audited(),
            "左侧导航轨折叠成图标条（false = 展开，带文字标签）",
        ))
        // M383（GAPS P4）：AI 栏折叠 / 磁贴尺寸 / 实例页视图 / 下载分类四键搬到 [`ui`]（取值来源
        // 见那个模块的表格）。它们此前**根本不在 schema 里**（只在 presenter 的内存态），所以
        // 「折叠 AI 栏」「选下载分类」重启就丢。
        .with_all(ui::specs())
        // M548：appearance.* 十二键 + 废弃的 ui.theme + ui.scale / ui.window.* 搬到 [`visual`]。
        .with_all(visual::specs())
        .with(SettingSpec::enumeration(
            "log.level",
            "info",
            LOG_LEVELS,
            AiPolicy::audited(),
            "启动器日志级别",
        ))
        .with_all(update::specs())
        .with_all(online::specs())
        // M737：额外游戏根（用户手动添加的其它启动器目录）。
        .with_all(game::specs())
        .with(font::cdn_spec())
        // M697：账户皮肤抓取开关（主表一行登记；读取在 presenter 的 `accounts/refresh.rs`）。
        .with_all(account::specs())
}
