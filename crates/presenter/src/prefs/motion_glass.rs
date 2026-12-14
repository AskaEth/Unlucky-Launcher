//! M466：**动效与玻璃**的两个用户可见开关（`appearance.bg_blur` / `ui.motion.page_spring`），
//! M603 起同一卷再装一个「背景修饰色块」（`appearance.decor_blobs`）——共三个。
//!
//! ## 为什么单独一卷
//!
//! 两条理由：① `prefs.rs` 贴着 400 行硬线（加这些键之前 382 行，只够放常量与登记行）；
//! ② `prefs/ui_keys.rs` 记的是「四个 UI 档位键」那一族（写在那里会让「改它会不会顺手改磁贴尺寸」
//! 读不出来——与 `AppearanceBase` / `UiKeys` 同一个取舍：**一个类型只装一起读、一起写的那些键**）。
//!
//! ## 键、出厂值与两头
//!
//! | 键 | 出厂值 | 读（启动） | 写（用户拨） |
//! |---|---|---|---|
//! | `appearance.bg_blur` | `DEFAULT_BG_BLUR`（core 的 schema 同源） | [`crate::settings_bridge::SettingsBridge::load_motion_glass`] | [`crate::settings_bridge::SettingsBridge::persist_bg_blur`] |
//! | `ui.motion.page_spring` | `DEFAULT_PAGE_SPRING`（同上） | 同上 | [`crate::settings_bridge::SettingsBridge::persist_page_spring`] |
//! | `appearance.decor_blobs`（M603） | `DEFAULT_DECOR_BLOBS`（同上） | 同上 | [`crate::settings_bridge::SettingsBridge::persist_decor_blobs`] |
//!
//! 出厂值**只有一处真相**：core 的 `DEFAULT_BG_BLUR` / `DEFAULT_PAGE_SPRING` / `DEFAULT_DECOR_BLOBS`
//! 既进 schema 的登记项，也进
//! [`MotionGlass::default`]。两处漂了就是「首帧与 `ull config get` 说的不是一个值」，用例
//! `the_defaults_are_the_schema_defaults` 钉住它。
//!
//! ## 写走 M452 的单键写入器
//!
//! 三个写入口都调 `prefs/ui_keys.rs` 的 `SettingsBridge::persist_ui_key`（**现读 → 只改这一键 →
//! 落盘**，M452 给四个档位键做的那个口子），不另造一套。也不复用 `persist_ui_keys(UiKeys)`：那个
//! 入口写的是四键的合并值，拿出厂快照改一格再写回会把别人写下的 `ui.instances.*` 抹回出厂
//! （M174 两轮复审记的「整份文档覆盖」，缩小到四键）。
//!
//! ## 缺键 = 出厂值，不是「用户选了关」
//!
//! 读侧与 `UiKeys` 同一条纪律：缺键 / 值被手改成非布尔 → 出厂值（老配置不许把新功能锁死）。
//! 与 `ui.ai.collapsed` 那种「首启版面故意不同于 schema 出厂」的键不同的是：这两格的出厂值就是
//! 界面首启该有的样子，所以调用方**不需要**先问 [`crate::settings_bridge::SettingsBridge::ui_key_present`]。

use serde_json::Value;
use unlucky_core::setting::document::SettingDocument;
use unlucky_core::setting::keys::ui::{DEFAULT_BG_BLUR, DEFAULT_PAGE_SPRING};
use unlucky_core::setting::keys::visual::DEFAULT_DECOR_BLOBS;

use super::keys;

/// 三个开关的一起读写快照（**只有布尔**：它们都是开机读一次、用户一拨就写回）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionGlass {
    /// 背景图**预模糊**（`appearance.bg_blur`）：开着时壁纸先用一张糊过的副本画。
    pub bg_blur: bool,
    /// 页面切换的**进场腿**用弹簧（`ui.motion.page_spring`）：关着时是令牌时长 + `Easing`。
    pub page_spring: bool,
    /// 背景修饰色块（`appearance.decor_blobs`）：没设背景图且整窗不透明时，按主题配色铺两层软光斑。
    pub decor_blobs: bool,
}

impl Default for MotionGlass {
    /// 出厂态：三个都开（M466 / M603 的转正结论；理由与实测数字见 core 侧常量的文档）。
    fn default() -> Self {
        Self {
            bg_blur: DEFAULT_BG_BLUR,
            page_spring: DEFAULT_PAGE_SPRING,
            decor_blobs: DEFAULT_DECOR_BLOBS,
        }
    }
}

impl MotionGlass {
    /// 从配置文档读一份快照：缺键 → 出厂值，非布尔 → 出厂值（不报错、不 panic）。
    #[must_use]
    pub fn from_document(doc: &SettingDocument) -> Self {
        let factory = Self::default();
        Self {
            bg_blur: doc.effective_bool(keys::BG_BLUR).unwrap_or(factory.bg_blur),
            page_spring: doc
                .effective_bool(keys::PAGE_SPRING)
                .unwrap_or(factory.page_spring),
            decor_blobs: doc
                .effective_bool(keys::DECOR_BLOBS)
                .unwrap_or(factory.decor_blobs),
        }
    }
}

impl crate::settings_bridge::SettingsBridge {
    /// 三个开关的**唯一读入口**（启动时调一次；内存态桥 → 出厂值）。
    #[must_use]
    pub fn load_motion_glass(&self) -> MotionGlass {
        match &self.store {
            Some(store) => MotionGlass::from_document(store.doc()),
            None => MotionGlass::default(),
        }
    }

    /// 只改 `appearance.bg_blur` 一档（其余键一律不碰）。返回 `true` = 磁盘上真的有新内容。
    pub fn persist_bg_blur(&mut self, on: bool) -> bool {
        self.persist_ui_key(keys::BG_BLUR, Value::from(on))
    }

    /// 只改 `ui.motion.page_spring` 一档（其余键同上）。
    pub fn persist_page_spring(&mut self, on: bool) -> bool {
        self.persist_ui_key(keys::PAGE_SPRING, Value::from(on))
    }

    /// 只改 `appearance.decor_blobs` 一档（M603；其余键同上）。
    pub fn persist_decor_blobs(&mut self, on: bool) -> bool {
        self.persist_ui_key(keys::DECOR_BLOBS, Value::from(on))
    }
}
