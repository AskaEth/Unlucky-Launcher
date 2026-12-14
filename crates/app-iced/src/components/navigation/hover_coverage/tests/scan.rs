//! 源码扫描的**原语**（M537）：目录遍历 + 生产代码截断 + 裸 `button(` 计数。
//!
//! 全部 `pub(super)`：只给 `hover_coverage` 这一棵测试模块（`sites` / `readers`）用。
//!
//! 手法与 `components/gate.rs` / `pages/tests/scan.rs` 一致：`CARGO_MANIFEST_DIR` + `read_dir`
//! 扫真源码，而不是 `include_str!` 白名单——白名单正是 M536 那条被复审推翻的形态（白名单外
//! 新写的站点它看不见）。

use std::path::{Path, PathBuf};

fn src_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path, collected: &mut Vec<PathBuf>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|error| panic!("读不动 {}：{error}", dir.display()));
    for entry in entries {
        let path = entry.expect("目录项读失败").path();
        if path.is_dir() {
            rust_files(&path, collected);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            collected.push(path);
        }
    }
}

/// 这个路径是不是**测试模块**：`tests.rs` / `tests/` 下的文件 / `*_tests.rs`。
///
/// 它们的整份内容都是测试代码，`#[cfg(test)]` 截断对它们不适用（文件本身就是用
/// `#[cfg(test)] mod tests;` 挂上去的），而测试里写 `button(` / `layer_color(` 是在**验证**站点
/// ——所以两条核对都不该把它们数成站点。
pub(super) fn is_test_module(path: &str) -> bool {
    path.ends_with("tests.rs") || path.contains("/tests/") || path.ends_with("_tests.rs")
}

/// 全部源文件的（相对 `src/` 的路径, 可扫描的代码）。
///
/// 只跳过 [`is_test_module`] 认的**测试文件**（`tests.rs` / `tests/` / `*_tests.rs`）；
/// **不按 `#[cfg(test)]` 截断**——本仓有大量文件把 `#[cfg(test)] mod tests;` 写在文件**中间**
/// （`app/dialog/view.rs`、`components/buttons/mod.rs`），也有把 `#[cfg(test)]` 写在函数体里的
/// （`pages/appearance/section/mod.rs` 的取词口 `t`）。按第一处截断会把这些站点整个切掉，
/// 核对于是假绿（M537 第一版就是这样：`section/mod.rs` 的 `choice` 根本没被数进来）。
/// 内联测试模块里的 `button(` / `layer_color(` 由「测试文件才跳过」这条口径兜不住，但那类文件
/// 今天一处也没有——`scan::the_scanner_counts_only_bare_button_constructions` 会把真源码的
/// 计数钉出来，改了一看就知道。
pub(super) fn sources() -> Vec<(String, String)> {
    let root = src_dir();
    let mut files = Vec::new();
    rust_files(&root, &mut files);
    files.sort();
    assert!(
        files.len() >= 100,
        "只扫到 {} 个源文件：扫描逻辑坏了，核对等于没跑",
        files.len()
    );

    files
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("读不动 {}：{error}", path.display()));
            let relative = path
                .strip_prefix(&root)
                .expect("源文件都在 src/ 下")
                .to_string_lossy()
                .replace('\\', "/");
            (relative, text)
        })
        .collect()
}

/// 只留**生产**源文件（去掉测试模块）。
pub(super) fn product_sources() -> Vec<(String, String)> {
    sources()
        .into_iter()
        .filter(|(path, _)| !is_test_module(path))
        .collect()
}

/// 代码行（跳过注释行：文档里写 `button(` 是在解释坑，不该判违规）。
pub(super) fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines().enumerate().filter_map(|(index, line)| {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            None
        } else {
            Some((index + 1, line))
        }
    })
}

/// 一行里出现了几次**裸** `button(` 构造：`panel_button(` / `text_button(` / `forced_button(` 这些
/// 是别的构造函数，`button::Style` 是类型路径，都不算。
pub(super) fn bare_button_calls(line: &str) -> usize {
    let mut count = 0;
    let mut from = 0;
    while let Some(found) = line[from..].find("button(") {
        let at = from + found;
        let prefixed = line[..at]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
        if !prefixed {
            count += 1;
        }
        from = at + "button(".len();
    }
    count
}

/// 一份生产代码里某个符号出现几次（只数代码行）。
pub(super) fn count_calls(text: &str, needle: &str) -> usize {
    code_lines(text)
        .map(|(_, line)| line.matches(needle).count())
        .sum()
}

/// 扫描器自己的体检：不许把 `xxx_button(` / `button::Style` 算成构造点，注释行不算，
/// 测试模块要跳过，真源码树要读得到。
///
/// 抓得住：①有人把前缀判定写成 `ends_with("button(")`（`panel_button(` 会漏进计数）；
/// ②把注释行也算进去（两条主核对会一起假红）；③把 `shell/tests.rs` / `hover_coverage/tests/`
/// 这类文件也算成站点（它们里面写满了 `button(` 的样本字符串，核对会把自己数成站点）。
#[test]
fn the_scanner_counts_only_bare_button_constructions() {
    assert_eq!(bare_button_calls("    let x = button(body)"), 1);
    assert_eq!(
        bare_button_calls("    button(a).style(button::Style::default())"),
        1
    );
    assert_eq!(bare_button_calls("    panel_button(card.toggle, msg)"), 0);
    assert_eq!(bare_button_calls("    text_button(ui, variant)"), 0);
    assert_eq!(bare_button_calls("    forced_button(plain, None)"), 0);
    assert_eq!(
        bare_button_calls("let (a, b) = (button(x), button(y));"),
        2,
        "一行两处也要数清"
    );

    let commented = "// 这里不要写 button(\nlet x = button(y);";
    assert_eq!(
        code_lines(commented)
            .map(|(_, line)| bare_button_calls(line))
            .sum::<usize>(),
        1,
        "注释行不算"
    );

    // 真源码树读得到（读不到就 panic，别让两条主核对在空集合上假绿）。
    let files = product_sources();
    assert!(files
        .iter()
        .any(|(path, _)| path == "components/navigation/mod.rs"));

    // 测试模块要跳过：`shell/tests.rs` 里那句 `source.match_indices("button(stack)")` 含
    // `button(`，本文件自己更是写满了样本 —— 不跳过就会把核对自己数成站点。
    assert!(!is_test_module("components/navigation/mod.rs"));
    assert!(is_test_module("shell/tests.rs"));
    assert!(is_test_module("app/dialog/view/motion_tests.rs"));
    assert!(is_test_module(
        "components/navigation/hover_coverage/tests/scan.rs"
    ));
}
