//! 修饰色块的**贴图缓存**（M603 从 `blobs.rs` 纯搬移：那边加了 dp 尺寸之后贴 400 行硬线）。
//!
//! 口径一个字没改：单槽缓存（只留最近一条）、键 = 贴图尺寸 × 两个角色色的位模式 × 深浅档；
//! [`texture`] 是这一帧的取图入口。为什么是单槽、为什么按位模式取指纹、每帧的开销是多少，
//! 见 [`super`] 的模块文档「缓存与开销」一节。

use std::sync::Mutex;

use iced::widget::image;

use unlucky_design::color::{Role, SchemeFlavor};

use crate::theme::Ui;

use crate::pages::appearance::state::State;

use super::{compose, layout, should_paint};

/// 贴图缓存键：**贴图尺寸 + 右侧栏 inset + 右边界 + 两个角色色的位模式 + 深浅档**。
///
/// 取颜色位模式而不是「主题名」：自定义强调色 / 背景图取色 / 深浅切换都会换掉 primary/tertiary，
/// 而那些正是贴图的全部输入。f32 的位模式当整数比，NaN 也不会破坏相等性。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureKey {
    /// 贴图宽。
    pub width: u32,
    /// 贴图高。
    pub height: u32,
    /// `primary` 的 RGBA 位模式。
    pub primary: [u32; 4],
    /// `tertiary` 的 RGBA 位模式。
    pub tertiary: [u32; 4],
    /// 是否深色档（α 系数的唯一输入）。
    pub dark: bool,
    /// 右侧栏 inset（**已分桶的 dp**，0 = 未占用）。侧栏拖拽时靠它把重烤次数从「每帧」压到「每档」。
    pub rail: u32,
    /// 遮罩的**右边界**（dp，= 真实视口宽 − rail）。它和 `rail` 不是同一个量：贴图宽按 64 dp 分桶，
    /// 两个窗口宽可以落进同一个贴图尺寸，却有不同的右边界——只按 `rail` 判会错误命中。
    pub right: u32,
}

impl TextureKey {
    /// 由贴图几何 + 两个角色色 + 深浅档组装（调用方只走这一条，别手写字面量）。
    #[must_use]
    pub fn new(
        layout: &super::Layout,
        primary: iced::Color,
        tertiary: iced::Color,
        dark: bool,
    ) -> Self {
        Self {
            width: layout.width,
            height: layout.height,
            primary: bits(primary),
            tertiary: bits(tertiary),
            dark,
            rail: layout.rail as u32,
            right: layout.right as u32,
        }
    }
}

fn bits(color: iced::Color) -> [u32; 4] {
    [
        color.r.to_bits(),
        color.g.to_bits(),
        color.b.to_bits(),
        color.a.to_bits(),
    ]
}

/// 单槽缓存（**有界**的全部实现：一条记录）。
///
/// `builds` 只在测试里存在：它是「同一主题连续 60 帧只生成 1 次」这条判据的观察窗，
/// 生产路径不需要它（也不需要为它付代价）。
pub struct Cache {
    entry: Option<(TextureKey, image::Handle)>,
    #[cfg(test)]
    builds: u64,
}

impl Default for Cache {
    fn default() -> Self {
        Self::new()
    }
}

impl Cache {
    /// 空缓存。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entry: None,
            #[cfg(test)]
            builds: 0,
        }
    }

    /// 命中就交句柄；没命中就用 `produce` 烘一张再存下（**只留最近一条**）。
    pub fn handle<F>(&mut self, key: TextureKey, produce: F) -> image::Handle
    where
        F: FnOnce() -> Vec<u8>,
    {
        if let Some((cached, handle)) = &self.entry {
            if *cached == key {
                return handle.clone();
            }
        }
        let handle = image::Handle::from_rgba(key.width, key.height, produce());
        #[cfg(test)]
        {
            self.builds += 1;
        }
        self.entry = Some((key, handle.clone()));
        handle
    }

    /// 已经烘过几张（**测试专用观察窗**：生产路径没有这一位）。
    #[cfg(test)]
    #[must_use]
    pub fn builds(&self) -> u64 {
        self.builds
    }
}

/// 进程内唯一的那条缓存。`view` 只读状态 ⇒ 只能是模块级全局；`Mutex` 只为满足 `static` 的
/// 线程安全要求（锁中毒时退回「无缓存」，不 panic）。
static CACHE: Mutex<Cache> = Mutex::new(Cache::new());

/// 这一帧要用的贴图句柄（走缓存）。返回 `(句柄, 贴图宽, 贴图高)`。
#[must_use]
/// `rail` = 右侧栏当前占用宽度（dp，0 = 未占用）；进几何 + 缓存键（按 [`super::RAIL_BUCKET`] 分桶）。
pub fn texture(
    ui: &Ui,
    state: &State,
    viewport: (f32, f32),
    rail: f32,
) -> Option<(image::Handle, u32, u32)> {
    if !should_paint(state) {
        return None;
    }
    let geometry = layout(viewport, super::origin(ui), rail);
    let colors = [ui.color(Role::Primary), ui.color(Role::Tertiary)];
    let dark = ui.flavor() == SchemeFlavor::Dark;
    let key = TextureKey::new(&geometry, colors[0], colors[1], dark);

    let produced = || compose(&geometry, colors, dark);
    let handle = match CACHE.lock() {
        Ok(mut cache) => cache.handle(key, produced),
        // 锁中毒：照样画（每帧重烘一次），不把界面卡死。
        Err(_) => image::Handle::from_rgba(
            geometry.width,
            geometry.height,
            compose(&geometry, colors, dark),
        ),
    };
    Some((handle, geometry.width, geometry.height))
}
