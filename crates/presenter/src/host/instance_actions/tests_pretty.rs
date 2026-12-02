//! M637：展示层去 verbatim 前缀的判据（纯函数 + 显式 `windows` 入参，三条都能在本机跑）。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | `a_windows_verbatim_local_path_is_shown_without_the_prefix` | `\\?\C:\…` ⇒ 展示文本不带前缀 |
//! | `a_windows_verbatim_unc_share_becomes_a_plain_unc_path` | `\\?\UNC\server\share` ⇒ `\\server\share`（最容易写漏的一条） |
//! | `a_non_windows_path_is_shown_verbatim` | 非 Windows 一个字符都不替换（`\\?\` 可以是合法文件名） |
//! | `ordinary_and_degenerate_windows_paths_are_left_alone` | 不误删：普通盘符路径 / 光一个 `\\?\` |

use std::path::Path;

use super::pretty::pretty_path;

/// ① Windows 本机路径：展示文本抹掉 `\\?\`，其余一字不差。
#[test]
fn a_windows_verbatim_local_path_is_shown_without_the_prefix() {
    let shown = pretty_path(Path::new(r"\\?\C:\Users\me\AppData\Roaming"), true);
    assert_eq!(
        shown, r"C:\Users\me\AppData\Roaming",
        "展示文本不能带 verbatim 前缀"
    );
}

/// ② UNC 形态：`\\?\UNC\server\share` 要还原成普通的 `\\server\share`（不是只剩 `server\share`）。
#[test]
fn a_windows_verbatim_unc_share_becomes_a_plain_unc_path() {
    let shown = pretty_path(Path::new(r"\\?\UNC\server\share\dir"), true);
    assert_eq!(shown, r"\\server\share\dir", "UNC 前缀要还原成双反斜杠");
}

/// ③ 非 Windows：哪怕字符串长得像 verbatim 前缀也原样输出（Linux 上那是文件名的一部分）。
#[test]
fn a_non_windows_path_is_shown_verbatim() {
    assert_eq!(
        pretty_path(Path::new("/home/me/.minecraft/versions/1.20.1"), false),
        "/home/me/.minecraft/versions/1.20.1",
        "非 Windows 的普通路径原样输出"
    );
    assert_eq!(
        pretty_path(Path::new(r"/tmp/\\?\keep-name"), false),
        r"/tmp/\\?\keep-name",
        "非 Windows 不许替换任何字符"
    );
}

/// 不误删：普通盘符路径、以及退化成一个前缀的串都原样返回。
#[test]
fn ordinary_and_degenerate_windows_paths_are_left_alone() {
    assert_eq!(
        pretty_path(Path::new(r"C:\plain\dir"), true),
        r"C:\plain\dir"
    );
    assert_eq!(pretty_path(Path::new(r"\\?\"), true), r"\\?\");
}
