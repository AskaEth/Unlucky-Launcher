//! 裸 RGBA → `HICON`（32bpp 自顶向下 DIB + 全零掩码 + `CreateIconIndirect`），以及全部 Win32 声明。
//!
//! 做法与 slint 的托盘后端同一条（`i-slint-core` 的 `items/system_tray/windows.rs`）：32bpp 图标靠
//! alpha 通道透明，单色掩码在 `CreateIconIndirect` 这一路里被忽略，但仍要求非空，所以给一张全零
//! 位图；`CreateIconIndirect` **会复制**两张位图，源位图用完就删。
//!
//! 本模块只在 Windows 上编译（父模块的 `#[cfg(target_os = "windows")] mod dib;`）：所以这里的
//! 每条 `cfg` 都省了，`unsafe` 由 `transparency.rs` 的 `#![allow(unsafe_code)]` 覆盖。
//!
//! 位宽：`Get/SetClassLongPtrW` 在头文件里是宏，32 位映射到 `Get/SetClassLongW`，所以按
//! `target_pointer_width` 分档声明（user32 的 32 位导出里没有 `...PtrW`）。

use super::bgra;

/// 裸 RGBA → `HICON`。`size` 与 `rgba.len()` 对不上时返回错误号 `0`（本地校验，不是系统错误号）。
pub(super) fn create_icon(rgba: &[u8], size: u32) -> Result<isize, u32> {
    let pixels = super::pixel_bytes(size);
    if size == 0 || rgba.len() != pixels {
        return Err(0);
    }
    let bgra = bgra(rgba);

    // 自顶向下（`height` 取负）：DIB 的行序本来是自下而上，负高度才是「第一行就是第一行」。
    let header = BitmapInfoHeader {
        size: u32::try_from(std::mem::size_of::<BitmapInfoHeader>()).unwrap_or(40),
        width: size as i32,
        height: -(size as i32),
        planes: 1,
        bit_count: 32,
        compression: BI_RGB,
        size_image: u32::try_from(pixels).unwrap_or(0),
        x_pels_per_meter: 0,
        y_pels_per_meter: 0,
        clr_used: 0,
        clr_important: 0,
    };
    let info = BitmapInfo {
        header,
        colors: [0],
    };

    let hdc = get_dc();
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: `info` 是本栈帧里的 `BITMAPINFO`（布局与 Win32 头文件一致），`bits` 指向本栈帧的
    // 指针变量；`CreateDIBSection` 只在 `*ppvBits` 里写回它自己分配的像素缓冲首地址。
    let color = unsafe { CreateDIBSection(hdc, &info, DIB_RGB_COLORS, &raw mut bits, 0, 0) };
    release_dc(hdc);
    if color == 0 {
        return Err(last_error());
    }
    if bits.is_null() {
        // SAFETY: `color` 是刚建出来、还没交给任何人的位图。
        unsafe { DeleteObject(color) };
        return Err(last_error());
    }
    // SAFETY: `bits` 是 DIB section 的像素缓冲（`pixels` 字节，由 `CreateDIBSection` 分配且不与
    // `bgra` 重叠），`bgra` 的长度恰好等于它。
    unsafe { std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len()) };

    // SAFETY: 全零掩码（`bits` 为 null ⇒ 系统给全 0）；`CreateIconIndirect` 要求它非空。
    let mask = unsafe { CreateBitmap(size as i32, size as i32, 1, 1, std::ptr::null()) };
    if mask == 0 {
        let code = last_error();
        // SAFETY: 同上面那次 `DeleteObject`。
        unsafe { DeleteObject(color) };
        return Err(code);
    }

    let mut icon_info = IconInfo {
        f_icon: 1,
        x_hotspot: 0,
        y_hotspot: 0,
        mask,
        color,
    };
    // SAFETY: `icon_info` 是本栈帧里的 POD；它只按值读两张位图句柄。
    let icon = unsafe { CreateIconIndirect(&raw mut icon_info) };
    // 错误号要在删位图**之前**取：`DeleteObject` 会改写 `GetLastError`。
    let error = (icon == 0).then(last_error);
    // `CreateIconIndirect` 复制了位图 ⇒ 源位图用完就删（成功 / 失败两条路都删）。
    // SAFETY: 两张位图都是本函数建的，删完不再使用。
    unsafe {
        DeleteObject(mask);
        DeleteObject(color);
    }
    match error {
        None => Ok(icon),
        Some(code) => Err(code),
    }
}

/// 造出来了但最终没进类的图标：收掉句柄（唯一会 `DestroyIcon` 的路径）。
pub(super) fn destroy_icon(icon: isize) {
    // SAFETY: 只对 `create_icon` 刚造出来、还没写进任何类的句柄调用。
    unsafe {
        DestroyIcon(icon);
    }
}

/// `GetLastError` 的 DWORD（Windows 上 `raw_os_error` 就是它）。
fn last_error() -> u32 {
    std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(0)
        .unsigned_abs()
}

fn get_dc() -> isize {
    // SAFETY: `GetDC(0)` 取整个屏幕的 DC，只用作 `CreateDIBSection` 的设备上下文参数，用完即还。
    unsafe { GetDC(0) }
}

fn release_dc(hdc: isize) {
    if hdc == 0 {
        return;
    }
    // SAFETY: `hdc` 是本线程刚 `GetDC` 拿到的，成对还给同一个窗口（0 = 屏幕）。
    unsafe {
        ReleaseDC(0, hdc);
    }
}

/// `BI_RGB`：32bpp 不带压缩（字节序 BGRA）。
const BI_RGB: u32 = 0;
/// `DIB_RGB_COLORS`：颜色表是字面 RGB 值（32bpp 用不到表，但参数必须给这一项）。
const DIB_RGB_COLORS: u32 = 0;

/// 32bpp 自顶向下 DIB 的 `BITMAPINFOHEADER`。字段顺序照 Win32 头文件，`repr(C)` 保证布局。
///
/// 字段全由 Win32 读（Rust 侧只写），所以关掉 `dead_code` —— 它看的是「有没有 Rust 代码读」。
#[repr(C)]
#[allow(dead_code)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pels_per_meter: i32,
    y_pels_per_meter: i32,
    clr_used: u32,
    clr_important: u32,
}

/// `BITMAPINFO`：头 + 一项颜色表（32bpp 不用它，但结构体必须够大，否则 FFI 会越界读）。
#[repr(C)]
#[allow(dead_code)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 1],
}

/// `ICONINFO`（`CreateIconIndirect` 的入参）。`repr(C)` 保证与头文件一致的填充。
#[repr(C)]
#[allow(dead_code)]
struct IconInfo {
    /// `BOOL fIcon`（1 = 图标、0 = 光标）。用 `i32` 而不是 `bool`：Win32 的 `BOOL` 是 4 字节。
    f_icon: i32,
    x_hotspot: u32,
    y_hotspot: u32,
    mask: isize,
    color: isize,
}

#[link(name = "user32")]
extern "system" {
    /// `GetClassLongPtrW`：读类属性（`GCLP_HICON` = `-14`、`GCLP_HICONSM` = `-34`）。
    ///
    /// 头文件里它是宏：64 位映射到 `GetClassLongPtrW`、32 位映射到 `GetClassLongW`
    /// （user32 的 32 位导出里没有 `...PtrW`，所以按 `#[link_name]` 分档，否则 i686 会链接失败）。
    #[cfg(target_pointer_width = "64")]
    pub(super) fn GetClassLongPtrW(hwnd: isize, index: i32) -> isize;
    /// 32 位目标的实际符号（返回 `DWORD`）。
    #[cfg(target_pointer_width = "32")]
    #[link_name = "GetClassLongW"]
    pub(super) fn GetClassLongPtrW(hwnd: isize, index: i32) -> u32;

    /// `SetClassLongPtrW`：写类属性（同上，32 位映射到 `SetClassLongW`）。
    #[cfg(target_pointer_width = "64")]
    pub(super) fn SetClassLongPtrW(hwnd: isize, index: i32, new_value: isize) -> isize;
    /// 32 位目标的实际符号。
    #[cfg(target_pointer_width = "32")]
    #[link_name = "SetClassLongW"]
    pub(super) fn SetClassLongPtrW(hwnd: isize, index: i32, new_value: u32) -> u32;

    /// `CreateIconIndirect`：由 [`IconInfo`] 造一个 `HICON`（**会复制**里面的两张位图）。
    fn CreateIconIndirect(icon_info: *mut IconInfo) -> isize;

    /// `DestroyIcon`：销毁一个图标句柄（只用于没进类的失败路径）。
    fn DestroyIcon(icon: isize) -> i32;

    /// `GetDC`：取整个屏幕的设备上下文（`CreateDIBSection` 要它）。
    fn GetDC(hwnd: isize) -> isize;
    /// `ReleaseDC`：与 [`GetDC`] 成对。
    fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    /// `CreateDIBSection`：建一张带像素指针的 DIB（像素缓冲由它拥有）。
    fn CreateDIBSection(
        hdc: isize,
        info: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut core::ffi::c_void,
        section: isize,
        offset: u32,
    ) -> isize;

    /// `CreateBitmap`：建一张位图（这里只用它造全零的单色掩码）。
    fn CreateBitmap(
        width: i32,
        height: i32,
        planes: u32,
        bit_count: u32,
        bits: *const core::ffi::c_void,
    ) -> isize;

    /// `DeleteObject`：删掉一张 GDI 位图。
    fn DeleteObject(object: isize) -> i32;
}
