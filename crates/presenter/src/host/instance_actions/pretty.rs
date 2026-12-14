//! M637：**给用户看的**路径文本（去掉 Windows 的 verbatim 前缀）。
//!
//! `canonicalize` 在 Windows 上返回 `\\?\C:\…`（UNC 形态是 `\\?\UNC\server\share`）。那份路径必须
//! **原样**用于文件操作，本模块只管「Toast / 回执里怎么写」：调用方手里始终是规范化后的 [`Path`]，
//! 只在拼文案时把渲染结果交给 [`display_path`]。展示与操作是两份值，不互换。
//!
//! 平台判据是**入参** `windows` 而不是 `#[cfg(windows)]` 分叉：三条用例（带前缀 / UNC / 非 Windows
//! 原样）因此都能在任意一台机器上跑。非 Windows 上**一个字符都不替换**——`\\?\` 在 Linux 上可以是
//! 合法文件名的一部分。

use std::path::Path;

/// 生产入口：按当前平台写路径（`cfg!(windows)` 是本模块唯一一处平台判定）。
pub(super) fn display_path(path: &Path) -> String {
    pretty_path(path, cfg!(windows))
}

/// 展示用路径文本；`windows == false` 时**原样返回**（`\\?\` 开头也不动）。
pub(super) fn pretty_path(path: &Path, windows: bool) -> String {
    let text = path.display().to_string();
    if windows {
        strip_verbatim_prefix(&text)
    } else {
        text
    }
}

/// 抹掉 Windows 的两类设备前缀：`\\?\UNC\server\share` → `\\server\share`，其余 `\\?\X` → `X`。
///
/// 只认**开头**（路径中间的子串不动）；光一个 `\\?\` 原样返回，不美化出一个空字符串。
fn strip_verbatim_prefix(text: &str) -> String {
    let Some(rest) = text.strip_prefix(r"\\?\") else {
        return text.to_string();
    };
    if rest.is_empty() {
        return text.to_string();
    }
    let is_unc = rest
        .get(..4)
        .is_some_and(|head| head.eq_ignore_ascii_case(r"UNC\"));
    if is_unc && rest.len() > 4 {
        return format!(r"\\{}", &rest[4..]);
    }
    rest.to_string()
}
