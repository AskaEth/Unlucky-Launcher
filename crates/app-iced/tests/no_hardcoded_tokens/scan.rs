//! 门禁的字符串判定器与扫描器（`no_hardcoded_tokens.rs` 的四条门禁与自检都打这里）。
//!
//! 这里只有**纯字符串/文件系统谓词**：色值字面量、带数值参数的取色构造、`Color { … }` 结构体
//! 字面量、尺寸字面量、依赖行里的 slint。判据本身（哪条门禁用哪几条）仍在门禁文件的模块文档里。

use std::path::{Path, PathBuf};

/// 本 crate 根目录（编译期注入，换机器也成立）。
pub(super) fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// 递归收集 `dir` 下的 `.rs` 文件。
pub(super) fn rust_files(dir: &Path, collected: &mut Vec<PathBuf>) {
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

pub(super) fn sources() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    rust_files(&manifest_dir().join("src"), &mut files);

    assert!(
        files.len() >= 8,
        "只扫到 {} 个源文件：扫描逻辑坏了，这条门禁等于没跑",
        files.len()
    );

    files
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("读不动 {}：{error}", path.display()));
            (path, text)
        })
        .collect()
}

/// `#RRGGBB` / `#AARRGGBB` 形式的色值字面量（至少含一个数字，避开 `#RRGGBB` 这种占位写法）。
pub(super) fn hex_color_at(bytes: &[u8], start: usize) -> Option<&str> {
    let digits = bytes.get(start + 1..start + 7)?;
    let all_hex = digits
        .iter()
        .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_whitespace());
    let has_number = digits.iter().any(u8::is_ascii_digit);

    if all_hex && has_number {
        // 后面不能再跟着十六进制字符（否则是更长的 token，不是 6 位色值）
        let next = bytes.get(start + 7).copied();
        if next.is_none_or(|byte| !byte.is_ascii_hexdigit()) {
            return Some("hex 色值字面量（#RRGGBB）");
        }
    }

    None
}

/// 带数值参数的取色构造（`Color::from_rgb(0.1, …)`、`Color::from_rgb8(103, 80, 164)`、`color!(0x12, …)`）。
///
/// **子串匹配要注意前后缀**：`from_rgb(` 匹配不到 `from_rgb8(`，所以 8 bit 那个必须单独列出来
/// （reviewer 造样就是这么绕过去的）。
const NUMERIC_COLOR_CALLS: [&str; 8] = [
    "Color::from_rgb(",
    "Color::from_rgb8(",
    "Color::from_rgba(",
    "Color::from_rgba8(",
    "Color::from_hex(",
    "Color::rgba(",
    "Color::rgb8(",
    "color!(",
];

/// 取色构造后面是不是跟着数值字面量（允许 `Color::from_rgba8(color.r, …)` 这类搬运）。
pub(super) fn numeric_color_call(text: &str) -> Option<&'static str> {
    for pattern in NUMERIC_COLOR_CALLS {
        let mut from = 0;
        while let Some(found) = text[from..].find(pattern) {
            let after = from + found + pattern.len();
            let next = text[after..].trim_start().chars().next();

            // 参数以数字或 `0x`/`#` 开头才算字面量；`Color::from_rgba8(color.r, …)` 是搬运，放行。
            if next.is_some_and(|ch| ch.is_ascii_digit() || ch == '#') {
                return Some(pattern);
            }

            from = after;
        }
    }

    None
}

/// 结构体字面量取色：`Color { r: 0.4, g: 0.3, b: 0.6, a: 1.0 }`。
///
/// 判据：`Color {` 之后 64 个字符内同时出现 `r:` 与 `g:` 且有数字（`Color { a: 0.0, .. }` 这种
/// 只改 alpha 的写法不会命中，因为它没有 `r:`）。
pub(super) fn color_struct_literal(text: &str) -> bool {
    let mut from = 0;
    while let Some(found) = text[from..].find("Color {") {
        let after = from + found + "Color {".len();
        let window: String = text[after..].chars().take(64).collect();
        let has_channels = window.contains("r:") && window.contains("g:");
        let has_number = window.chars().any(|ch| ch.is_ascii_digit());

        if has_channels && has_number {
            return true;
        }

        from = after;
    }

    false
}

/// 判断某个布局调用后面是不是直接跟了尺寸字面量；`0`（= 无内边距）放行。
///
/// iced 里尺寸经常被包一层：`.width(Length::Fixed(123.0))`、`.padding(Padding::from([12.0, 8.0]))`、
/// `.size(Size::new(10.0, 10.0))` —— 所以遇到这些包装要**往里剥一层**再判。
pub(super) fn size_literal(argument: &str) -> Option<String> {
    let mut rest = argument.trim_start();

    for wrapper in ["Length::Fixed(", "Padding::from(", "Size::new("] {
        if let Some(after) = rest.strip_prefix(wrapper) {
            rest = after.trim_start().trim_start_matches(['[', '(']);
            break;
        }
    }

    let number: String = rest
        .trim_start()
        .chars()
        .take_while(|ch| ch.is_ascii_digit() || *ch == '.')
        .collect();

    if number.is_empty() || number.trim_end_matches('.').parse::<f64>() == Ok(0.0) {
        return None;
    }

    Some(number)
}

/// 依赖行里出现 `slint` 就算违规（注释行放过：说明并存期要提到 slint）。
pub(super) fn manifest_has_slint_dependency(manifest: &str) -> Vec<String> {
    manifest
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let trimmed = line.trim_start();
            !trimmed.starts_with('#') && trimmed.contains("slint")
        })
        .map(|(index, line)| format!("Cargo.toml:{} {line}", index + 1))
        .collect()
}
