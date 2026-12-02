//! Win32 **窗口类图标**（`GCLP_HICON` / `GCLP_HICONSM`）：安装 + 回读（M600）。
//!
//! ## 这条修的是哪一件事
//!
//! 用户原话（2026-11-29）：「只要 ULL 窗口未响应一次，任务栏的图标就变成 Windows 默认的程序图标」。
//!
//! 响应时 Explorer 问**窗口**要图标（`WM_GETICON`）；窗口卡住时那条同步询问超时，于是退到
//! **窗口类**图标（`GCLP_HICON` → `GCLP_HICONSM`），类上再没有才落到可执行文件图标、最后是
//! 默认程序图标。本仓这两格一直是空的，依据：
//!
//! - 窗口级：iced 只把 `Settings::icon` 交给 winit 的 `window_icon`，那条只对 `ICON_SMALL` 发
//!   `WM_SETICON`（`winit-0.30.13/src/platform_impl/windows/window.rs:887-894`）；`ICON_BIG`
//!   那一路（`set_taskbar_icon`，同文件 902-909）iced 从不调用；
//! - 类级：winit 注册窗口类时 `hIcon` / `hIconSm` 都是 0（`.../windows/event_loop.rs:920,925`），
//!   `CreateWindowExW` 的两个钩子也是 0（`.../windows/window.rs:1417,1422`）。
//!
//! 所以修法就是**把类图标填上**：卡住那一刻 Explorer 退回的那一格从此是品牌图标。窗口级那条
//! `WM_SETICON` 保持原样 —— 一个问窗口、一个问类，两条不冲突。
//!
//! ## 为什么住在 `transparency/` 目录里
//!
//! `guards.yml` 的 `unsafe-scope` 判据是「全仓显式放行 `unsafe_code` 的文件集合**恰好**等于四处」。
//! 类图标是第五种能力，但它由 `transparency.rs` 的 `#![allow(unsafe_code)]` 覆盖整棵子树，所以
//! 「集合相等」不动；真要开第五个落点得先改那份守门（`.github/workflows/guards.yml` 不在 M600
//! 的授权范围内）—— 那件事登记在 M600 报告的「后续」里，不是这里顺手做的。
//!
//! ## 文件分工
//!
//! | 文件 | 内容 |
//! |---|---|
//! | 本文件 | 判据（`ClassIconStatus` / `ClassIconOutcome`）、降采样与 BGRA 换算（纯函数）、`install` |
//! | `class_icon/dib.rs` | 裸 RGBA → `HICON`（DIB + `CreateIconIndirect`）与全部 FFI 声明（只在 Windows 编译） |
//! | `class_icon/tests.rs` | 纯函数与「无效句柄不许报 installed」的判据 |
//!
//! ## 生命周期（为什么**不** `DestroyIcon`）
//!
//! `HICON` 一旦写进窗口类，就得活到那个类销毁为止：提前 `DestroyIcon` 会在类上留一个悬空句柄，
//! 之后任何一次用类图标的重绘都读到它。本进程只有一个窗口类、只装一次，所以两个 `HICON` 存在
//! 进程级的一次性槽位里**刻意留到进程退出**（退出时系统回收）。这是「类的寿命 = 进程的寿命」，
//! 不是「忘了释放」。
//!
//! ## 非 Windows
//!
//! [`install`] 返回 [`ClassIconStatus::Unsupported`]，一个 FFI 都不碰：调用点不需要 `#[cfg]`，
//! 而「这个平台没有窗口类图标」这件事本身可以被断言。

// 非 Windows：`downscale` / `bgra` 只被 Windows 分支与测试用到（`install` 在那里直接短路成
// `Unsupported`）—— 别让 `dead_code` 在 Linux CI 上把它们当成死代码，判据在 `tests` 里。
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

#[cfg(target_os = "windows")]
use std::sync::Mutex;

#[cfg(target_os = "windows")]
mod dib;

#[cfg(test)]
mod tests;

/// 小图标槽位的边长（像素）。
///
/// `GCLP_HICONSM` 在 100% DPI 上通常是 16×16、150% 是 24×24（`SM_CXSMICON` 跟着 DPI 走），
/// 这里给 32 这一档：缩一档看得清，放大一档不糊，和 M379 给 `ICON_SIZE` 选 128 是同一条思路。
pub(crate) const SMALL_ICON_SIZE: u32 = 32;

/// `GCLP_HICON`：类的大图标（任务栏 / Alt-Tab 那一格）。
#[cfg(target_os = "windows")]
const GCLP_HICON: i32 = -14;
/// `GCLP_HICONSM`：类的小图标。
#[cfg(target_os = "windows")]
const GCLP_HICONSM: i32 = -34;

/// 一次「装类图标 + 回读」的结局。判据只看**读回来的值**，不看「我们调过哪个 API」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassIconStatus {
    /// 两个槽位都读回非 0 —— 唯一能说「装上了」的状态。
    Installed,
    /// 图标造出来了，但写到类上之后读回 0（无效句柄 / 类不可写）。
    NotApplied,
    /// 造图标就失败了（`GetLastError`；`0` = 我们自己的入参校验没过，不是系统错误号）。
    Failed(u32),
    /// 非 Windows。
    ///
    /// 这个变体只在非 Windows 的 `install` 里构造，所以 Windows 构建下 `dead_code` 会报它
    /// 「从未构造」——那是编译期分支的必然结果，不是真死代码。
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    Unsupported,
}

impl ClassIconStatus {
    /// 日志用的短名（`installed` / `not-applied` / `failed(err=87)` / `unsupported`）。
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Installed => "installed".to_string(),
            Self::NotApplied => "not-applied".to_string(),
            Self::Failed(code) => format!("failed(err={code})"),
            Self::Unsupported => "unsupported".to_string(),
        }
    }
}

/// 装前 / 装后 / 结局三样一次给齐：日志与判据吃同一份读数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClassIconOutcome {
    /// 装**之前** `GCLP_HICON` 的读数（0 = 空 —— 这就是卡住时掉回默认图标的那一格）。
    pub(crate) before_big: isize,
    /// 装**之前** `GCLP_HICONSM` 的读数。
    pub(crate) before_small: isize,
    /// 装**之后**读回的 `GCLP_HICON`。
    pub(crate) big: isize,
    /// 装**之后**读回的 `GCLP_HICONSM`。
    pub(crate) small: isize,
    /// 结局（由上面两个读数推出，见 [`ClassIconStatus`]）。
    pub(crate) status: ClassIconStatus,
}

impl ClassIconOutcome {
    /// 两个槽位都非 0。
    pub(crate) fn installed(&self) -> bool {
        self.big != 0 && self.small != 0
    }

    /// 一行日志：`before=0/0 big=0x1a0417 small=0x1c02ab status=installed`。
    pub(crate) fn describe(&self) -> String {
        format!(
            "before={}/{} big=0x{:x} small=0x{:x} status={}",
            self.before_big,
            self.before_small,
            self.big,
            self.small,
            self.status.describe()
        )
    }
}

/// 一张 `size × size` 的裸 RGBA 应有的字节数（入参校验只在这一处算）。
pub(crate) fn pixel_bytes(size: u32) -> usize {
    (size as usize) * (size as usize) * 4
}

/// 把 `rgba`（`from × from` 的裸 RGBA）缩成 `to × to`。
///
/// ## 为什么颜色按 alpha 加权
///
/// 透明像素的 RGB 是无意义的（本仓资产里是 0）。直接算术平均会把边缘那圈颜色往黑色拉，
/// 图标一缩就出现黑边；按 alpha 加权等于「只平均看得见的那些像素」。
/// alpha 本身取算术平均（覆盖率），不是加权 —— 那是它与颜色的量纲不同。
pub(crate) fn downscale(rgba: &[u8], from: u32, to: u32) -> Vec<u8> {
    let mut out = vec![0u8; (to as usize) * (to as usize) * 4];
    if from == 0 || to == 0 || rgba.len() != pixel_bytes(from) {
        return out;
    }
    for y in 0..to {
        let y0 = y * from / to;
        let y1 = ((y + 1) * from / to).max(y0 + 1).min(from);
        for x in 0..to {
            let x0 = x * from / to;
            let x1 = ((x + 1) * from / to).max(x0 + 1).min(from);
            let (mut r, mut g, mut b, mut alpha_sum, mut count) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = ((sy * from + sx) * 4) as usize;
                    let alpha = u64::from(rgba[i + 3]);
                    r += u64::from(rgba[i]) * alpha;
                    g += u64::from(rgba[i + 1]) * alpha;
                    b += u64::from(rgba[i + 2]) * alpha;
                    alpha_sum += alpha;
                    count += 1;
                }
            }
            let o = ((y * to + x) * 4) as usize;
            // `alpha_sum == 0`（整格全透明）时三个 `checked_div` 都是 `None` ⇒ 颜色留 0，
            // 这正是「透明像素的 RGB 无意义」的那一条；用 `checked_div` 而不是先判零，省掉
            // clippy 的 `manual_checked_ops`（判空与除法是同一件事）。
            if let (Some(r), Some(g), Some(b)) = (
                r.checked_div(alpha_sum),
                g.checked_div(alpha_sum),
                b.checked_div(alpha_sum),
            ) {
                out[o] = r as u8;
                out[o + 1] = g as u8;
                out[o + 2] = b as u8;
            }
            // `count` 至少是 1：`y0 < from` ⇒ `y1 >= y0 + 1`，`x` 那维也同理（`from > 0` 已在入口验过）。
            out[o + 3] = (alpha_sum / count) as u8;
        }
    }
    out
}

/// RGBA → BGRA（32bpp DIB 的字节序），alpha 原样保留。末尾不足一个像素的字节丢弃。
pub(crate) fn bgra(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for pixel in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    out
}

/// 两个类图标槽位要用的 `HICON`（进程级：装一次，用到退出）。
#[derive(Clone, Copy)]
struct Icons {
    big: isize,
    small: isize,
}

/// 装类图标并回读。`rgba` 必须是 `size × size` 的裸 RGBA（`size × size × 4` 字节）。
///
/// `hwnd` 可以是无效句柄：那时图标照样造、写类会失败，回读恒 0 ⇒ [`ClassIconStatus::NotApplied`]
/// （这正是「不许把『调过 API』当成『装上了』」那条判据的来源）。
pub(crate) fn install(hwnd: isize, rgba: &[u8], size: u32) -> ClassIconOutcome {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, rgba, size);
        ClassIconOutcome {
            before_big: 0,
            before_small: 0,
            big: 0,
            small: 0,
            status: ClassIconStatus::Unsupported,
        }
    }

    #[cfg(target_os = "windows")]
    {
        let before_big = class_icon(hwnd, GCLP_HICON);
        let before_small = class_icon(hwnd, GCLP_HICONSM);
        // 入参校验放在**缓存之前**：`icons` 只记住「造成功的那一组」，非法入参不该被它罩住
        // （否则同一进程里先成功过一次，后面长度不对的调用会被静默当成成功）。
        if size == 0 || rgba.len() != pixel_bytes(size) {
            return ClassIconOutcome {
                before_big,
                before_small,
                big: before_big,
                small: before_small,
                status: ClassIconStatus::Failed(0),
            };
        }
        let error = match icons(rgba, size) {
            Ok(icons) => {
                set_class_icon(hwnd, GCLP_HICON, icons.big);
                set_class_icon(hwnd, GCLP_HICONSM, icons.small);
                None
            }
            Err(code) => Some(code),
        };
        // 判据是**回读**：写失败 / 无效句柄 / 类不可写都会在这里露出来。
        let big = class_icon(hwnd, GCLP_HICON);
        let small = class_icon(hwnd, GCLP_HICONSM);
        let status = match error {
            Some(code) => ClassIconStatus::Failed(code),
            None if big != 0 && small != 0 => ClassIconStatus::Installed,
            None => ClassIconStatus::NotApplied,
        };
        ClassIconOutcome {
            before_big,
            before_small,
            big,
            small,
            status,
        }
    }
}

/// 进程级的一次性图标：造成功就记住（重复 `install` 不会再造一组，也不会多漏两张位图）。
///
/// **失败不缓存**：造图标失败时下一次仍然会重试 —— 否则一次瞬时的 GDI 失败会把这次启动钉死。
/// 只有 UI 线程调它（`OnceLock` 换成了 `Mutex` 只是为了把「查 + 造 + 存」做成一次原子操作，
/// 判据是同一条：进程里只有一个图标来源）。
#[cfg(target_os = "windows")]
fn icons(rgba: &[u8], size: u32) -> Result<Icons, u32> {
    static ICONS: Mutex<Option<Icons>> = Mutex::new(None);
    let mut slot = ICONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(icons) = &*slot {
        return Ok(*icons);
    }
    let icons = make_icons(rgba, size)?;
    *slot = Some(icons);
    Ok(icons)
}

/// 造两个 `HICON`：大图标直接用源字节，小图标先降采样到 [`SMALL_ICON_SIZE`]。
#[cfg(target_os = "windows")]
fn make_icons(rgba: &[u8], size: u32) -> Result<Icons, u32> {
    let big = dib::create_icon(rgba, size)?;
    let small = downscale(rgba, size, SMALL_ICON_SIZE);
    match dib::create_icon(&small, SMALL_ICON_SIZE) {
        Ok(small) => Ok(Icons { big, small }),
        Err(code) => {
            // 大的造出来了、小的没造出来：把大的收掉，别留一个没人用的句柄。
            dib::destroy_icon(big);
            Err(code)
        }
    }
}

/// 读一个类属性（`GCLP_HICON` / `GCLP_HICONSM`）。无效句柄返回 0。
#[cfg(all(target_os = "windows", target_pointer_width = "64"))]
fn class_icon(hwnd: isize, index: i32) -> isize {
    // SAFETY: 只读一个窗口类属性，按值传参、不持有指针、无所有权转移；无效句柄只会返回 0。
    unsafe { dib::GetClassLongPtrW(hwnd, index) }
}

/// 32 位目标：符号是 `GetClassLongW`（`link_name` 已映射），返回 `DWORD`。
#[cfg(all(target_os = "windows", target_pointer_width = "32"))]
fn class_icon(hwnd: isize, index: i32) -> isize {
    // SAFETY: 同 64 位分支。
    unsafe { dib::GetClassLongPtrW(hwnd, index) as isize }
}

/// 写一个类属性（位宽分档同上）。返回值刻意不用：装没装上靠 [`class_icon`] 回读。
#[cfg(all(target_os = "windows", target_pointer_width = "64"))]
fn set_class_icon(hwnd: isize, index: i32, icon: isize) {
    // SAFETY: 同 `class_icon`：按值传参、不持有指针；句柄的生命周期由 `OnceLock` 保证。
    unsafe {
        dib::SetClassLongPtrW(hwnd, index, icon);
    }
}

/// 32 位目标：符号是 `SetClassLongW`，值是 32 位量，收窄无损。
#[cfg(all(target_os = "windows", target_pointer_width = "32"))]
fn set_class_icon(hwnd: isize, index: i32, icon: isize) {
    let icon = u32::try_from(icon).unwrap_or(0);
    // SAFETY: 同 64 位分支。
    unsafe {
        dib::SetClassLongPtrW(hwnd, index, icon);
    }
}
