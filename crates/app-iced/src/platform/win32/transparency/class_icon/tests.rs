//! 类图标的判据：纯函数（降采样 / 字节序）、日志格式、以及「无效句柄不许报 installed」。
//!
//! **抓不住**：真窗口上 `GCLP_HICON` / `GCLP_HICONSM` 是否真的非 0 —— 那要一个真 `HWND`，
//! 由启动日志那一行（`[icon] 窗口类图标 hwnd=… big=… small=…`）与外部探针给证据，见 M600 报告。

use super::{bgra, downscale, install, ClassIconOutcome, ClassIconStatus, SMALL_ICON_SIZE};

/// 一张 `size × size` 的纯色图（`rgba` 是每像素四个字节）。
fn solid(size: u32, rgba: [u8; 4]) -> Vec<u8> {
    rgba.repeat((size as usize) * (size as usize))
}

/// 降采样的两个硬要求：颜色不变、alpha 是覆盖率；透明像素的 RGB **不许**把颜色拉黑。
///
/// 抓得住：①把颜色也做算术平均（透明像素 RGB=0 ⇒ 边缘发黑，本用例的「4×4 红块」那格会红）；
/// ②输入长度与 `from` 不自洽就 panic（本用例最后一格要求它安静地返回全 0）。
#[test]
fn downscale_keeps_colour_and_turns_alpha_into_coverage() {
    let source = solid(128, [10, 20, 30, 255]);
    let small = downscale(&source, 128, SMALL_ICON_SIZE);
    assert_eq!(
        small.len(),
        (SMALL_ICON_SIZE * SMALL_ICON_SIZE * 4) as usize
    );
    assert_eq!(&small[..4], &[10, 20, 30, 255], "纯色缩完还是同一个颜色");

    // 左上角 4×4 一块不透明红，其余全透明：缩 32 倍源（128→32，每格 4×4）⇒ 那格是红 + 全不透明。
    let mut block = vec![0u8; 128 * 128 * 4];
    for y in 0..4 {
        for x in 0..4 {
            let i = ((y * 128 + x) * 4) as usize;
            block[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
    }
    let small = downscale(&block, 128, 32);
    assert_eq!(&small[..4], &[255, 0, 0, 255], "4×4 红块缩成一个红像素");
    assert_eq!(&small[4..8], &[0, 0, 0, 0], "旁边那格仍全透明");

    // 一整个像素格全是半透（alpha=128）：颜色不许被拉向黑色，alpha 是 128。
    let half = solid(128, [200, 100, 50, 128]);
    let small = downscale(&half, 128, 8);
    assert_eq!(&small[..4], &[200, 100, 50, 128], "{:?}", &small[..4]);

    // 输入长度与 `from` 不自洽：返回全 0，不 panic（调用点在启动路径上）。
    assert_eq!(downscale(&[1, 2, 3], 128, 4), vec![0u8; 4 * 4 * 4]);
}

/// RGBA → BGRA：R 与 B 对调、G 与 A 不动（写反了图标会是蓝橙互换，肉眼才看得出来）。
#[test]
fn bgra_swaps_red_and_blue_only() {
    assert_eq!(bgra(&[1, 2, 3, 4]), vec![3, 2, 1, 4]);
    assert_eq!(
        bgra(&[1, 2, 3, 4, 5, 6, 7, 8]),
        vec![3, 2, 1, 4, 7, 6, 5, 8]
    );
    assert_eq!(bgra(&[1, 2, 3]), Vec::<u8>::new(), "不足一个像素的尾巴丢弃");
}

/// 日志格式：装前 / 装后两个槽位都得在，`installed()` 要求**两个**都非 0。
///
/// 抓得住：只报 big（任务栏用大图标，小图标那格写错也看不出来）—— 本条会红。
#[test]
fn the_log_line_carries_both_slots_and_status() {
    let outcome = ClassIconOutcome {
        before_big: 0,
        before_small: 0,
        big: 0x1a04,
        small: 0x1c02,
        status: ClassIconStatus::Installed,
    };
    assert!(outcome.installed());
    let line = outcome.describe();
    assert!(line.contains("before=0/0"), "{line}");
    assert!(line.contains("big=0x1a04"), "{line}");
    assert!(line.contains("small=0x1c02"), "{line}");
    assert!(line.contains("status=installed"), "{line}");

    let half = ClassIconOutcome {
        small: 0,
        status: ClassIconStatus::NotApplied,
        ..outcome
    };
    assert!(!half.installed(), "只有一个槽位装上了不算装上");
    assert!(half.describe().contains("status=not-applied"));
}

/// 无效句柄：图标造得出来、写不进类 ⇒ 回读恒 0 ⇒ `NotApplied`（**不许**报 `Installed`）。
///
/// 这是「调过 API ≠ 装上了」那条判据在真 FFI 上的落点：`SetClassLongPtrW(1, …)` 返回 0，
/// 而我们把判据放在回读上。
/// 抓得住：把 `status` 写成「只要没报错就是 `Installed`」—— 本条在 Windows 上当场红。
/// 非 Windows：空实现 ⇒ `Unsupported`，一个 FFI 都不碰。
#[test]
fn an_invalid_handle_never_reports_installed() {
    let outcome = install(1, &solid(16, [9, 9, 9, 255]), 16);
    assert_eq!(outcome.big, 0, "无效句柄上读不回类图标");
    assert_eq!(outcome.small, 0);
    assert!(!outcome.installed());
    #[cfg(target_os = "windows")]
    assert_eq!(
        outcome.status,
        ClassIconStatus::NotApplied,
        "{}",
        outcome.describe()
    );
    #[cfg(not(target_os = "windows"))]
    assert_eq!(outcome.status, ClassIconStatus::Unsupported);
}

/// 入参不自洽（长度与边长对不上）⇒ 造图标的第一步就失败，错误号 0（本地校验，不是系统错误号）。
/// 抓不住：真实 DIB / `CreateIconIndirect` 的失败路径（没有故障注入）。
#[cfg(target_os = "windows")]
#[test]
fn a_length_mismatch_fails_before_touching_the_system() {
    let outcome = install(1, &[0, 0, 0, 255], 128);
    assert_eq!(outcome.status, ClassIconStatus::Failed(0));
    assert!(!outcome.installed());
}
