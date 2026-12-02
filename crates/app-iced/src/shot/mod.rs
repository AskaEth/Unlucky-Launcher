//! 截图通道（D30 验收用）：`iced::window::screenshot` 的真窗口出图 → PNG，以及两图逐像素对比。
//!
//! ## 为什么用真窗口而不是 `iced_test::Emulator`
//!
//! 任务书首选路径①：真开窗截图覆盖了标题栏/DPI/窗口管理的真实行为，离屏通道不覆盖
//! （M60 §Q6 的边界说明）。本机与 Windows CI 都有交互会话，所以走路径①。
//!
//! ## 关键事实（M60 踩坑 Q3）
//!
//! `Screenshot` 的字节字段在 0.14 叫 **`rgba`**（0.13 是 `bytes`），`size` 是**物理像素**，
//! 另带 `scale_factor`（换算逻辑坐标用）。落盘用 `image::save_buffer` + `ExtendedColorType::Rgba8`。
//!
//! ## 为什么自己带一个 diff
//!
//! D30 的硬项是「GPU 档与 CPU 档**几何逐像素一致**，只有颜色/材质不同」。CI 里不该假设有
//! Python/PIL/ImageMagick，所以把「读两张 PNG → 数差异像素 → 给最大/平均通道差」做进本程序
//! （`--diff a.png b.png`），复用同一个二进制。

use std::path::{Path, PathBuf};

use iced::window;

use crate::theme;

/// 把一帧截图写到 `path`（自动建父目录）。
///
/// # Errors
/// 目录建不出来、PNG 编码失败、字节数与尺寸对不上时返回人话（截图通道要能一眼看出哪一步断）。
pub fn save(screenshot: &window::Screenshot, path: &Path) -> Result<Summary, String> {
    let width = screenshot.size.width;
    let height = screenshot.size.height;
    let bytes = screenshot.rgba.as_ref();

    let expected = width as usize * height as usize * 4;
    if bytes.len() != expected {
        return Err(format!(
            "截图字节数对不上：{width}x{height} 应该 {expected} B，实际 {} B",
            bytes.len()
        ));
    }

    write_rgba(bytes, width, height, path)?;

    Ok(Summary {
        width,
        height,
        scale_factor: screenshot.scale_factor,
        path: path.to_path_buf(),
    })
}

fn write_rgba(bytes: &[u8], width: u32, height: u32, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("建目录 {} 失败：{error}", parent.display()))?;
        }
    }

    image::save_buffer(path, bytes, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|error| format!("写 PNG {} 失败：{error}", path.display()))
}

/// 一次截图的结果摘要（打日志与报告用）。
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    /// 物理宽（px）。
    pub width: u32,
    /// 物理高（px）。
    pub height: u32,
    /// 窗口缩放因子（100% DPI = 1.0）。
    pub scale_factor: f32,
    /// 落盘路径。
    pub path: PathBuf,
}

impl Summary {
    /// 一行日志。
    pub fn describe(&self) -> String {
        format!(
            "[shot] {}x{} scale={} -> {}",
            self.width,
            self.height,
            self.scale_factor,
            self.path.display()
        )
    }
}

mod diff;

#[cfg(test)]
mod tempdir;

pub use diff::{compare, diff_files, diff_files_with_scan, shift_scan, Diff, Image};

/// 取证启动「拒绝出图」的**原因**（M604 目标窗不存在；M626 截图落盘失败）。
///
/// 两种原因走**同一条**拒绝路径：置位 → `iced::exit()` → `lib::run` 读回 ⇒ [`RunError::Refused`]
/// ⇒ `main` 非零退出。分成两种只为让退出文案说清「为什么没有图」——**不新造第二种退出方式**。
///
/// [`RunError::Refused`]: crate::RunError::Refused
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// `--screenshot-window` 指定的那扇窗本进程没有开出来。
    WindowAbsent,
    /// 截图截到了，但 PNG 没写出去（目录不可写 / 磁盘满 / 编码失败）。
    SaveFailed,
}

impl Refusal {
    /// 退出文案里那句原因（`RunError` 的 `Display` 用它，日志与退出码说同一件事）。
    pub fn describe(self) -> &'static str {
        match self {
            Refusal::WindowAbsent => "目标窗本进程没开出来",
            Refusal::SaveFailed => "截图截到了但没写出去",
        }
    }

    /// 进程级拒绝位上的取值（`0` 留给「没有拒绝」）。
    fn slot(self) -> u8 {
        match self {
            Refusal::WindowAbsent => 1,
            Refusal::SaveFailed => 2,
        }
    }

    fn from_slot(value: u8) -> Option<Self> {
        match value {
            1 => Some(Refusal::WindowAbsent),
            2 => Some(Refusal::SaveFailed),
            _ => None,
        }
    }
}

/// 取证启动「拒绝出图」的那一位（M604：目标窗不存在；M626：截图落盘失败）。
///
/// ## 为什么是进程级一位，而不是窗口身份
///
/// 它记的是**退出原因**，不是窗口 id（PlanDoc/15 §6.2 禁止的是后者）。`on_frame` 判出目标窗
/// 不存在、`on_captured` 判出落盘失败时把这位置真并 `iced::exit()`；`lib::run` 在
/// `daemon.run()` 返回之后读它，把一次「Ok 的 iced 退出」翻成 `RunError::Refused` ⇒ 进程非零退出。
/// 链路与 `app/boot/fallback.rs` 的 `Refuse` 同一条纪律：**取证启动宁可红着退出，也不出假图**。
///
/// M626 之前落盘失败只打一行 `diag!` 就 `iced::exit()`：`run` 看到的是 `Ok`，CI 把「一张图都没写出去」
/// 当成了成功（假绿）。现在它和「目标窗不存在」共用这一位。
static REFUSAL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// 记下「目标窗不存在，拒绝出图」。
pub fn refuse_target() {
    REFUSAL.store(
        Refusal::WindowAbsent.slot(),
        std::sync::atomic::Ordering::SeqCst,
    );
}

/// 记下「截图落盘失败，拒绝出图」。
pub fn refuse_save() {
    REFUSAL.store(
        Refusal::SaveFailed.slot(),
        std::sync::atomic::Ordering::SeqCst,
    );
}

/// 取走拒绝原因（读后清零：一个进程只有一次截图）。
pub fn take_refusal() -> Option<Refusal> {
    Refusal::from_slot(REFUSAL.swap(0, std::sync::atomic::Ordering::SeqCst))
}

/// 主题名 → 归档文件名片段（`visual-acceptance-protocol.md` §7 的命名）。
pub fn flavor_slug(ui: &theme::Ui) -> &'static str {
    match ui.flavor() {
        unlucky_design::color::SchemeFlavor::Light => "light",
        unlucky_design::color::SchemeFlavor::Dark => "dark",
    }
}
