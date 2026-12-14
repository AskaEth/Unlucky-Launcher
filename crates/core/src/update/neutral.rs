//! 「可进模板参数」的唯一判据（M699 复审：`UpdateError` 与 `VersionError` 共用一份；
//! M700 起 `JavaError` / `TermuxError` / `VendorAttempt` 也走这一份）。
//!
//! 复制区间是 bug 的温床：上一版测试自己抄了一份 CJK 表，结果实现和测试一起漏掉
//! Ext-G/H。这里既给生产代码用，也给 `update::tests::error_cases` 直接用。

/// 是否属于 CJK（汉字/假名/谚文/全角/扩展区）。
///
/// 区间按 Unicode 15.1：基本区、扩展 A、兼容区、Ext-B..F（U+20000–U+2FA1F）、
/// Ext-G/H（U+30000–U+323AF）。Ext-I 在 U+2EBF0–U+2EE5F，已落在 U+20000–U+2FA1F。
pub(crate) fn is_cjk(c: char) -> bool {
    matches!(
        u32::from(c),
        0x2E80..=0x2FFF
            | 0x3000..=0x303F
            | 0x3040..=0x30FF
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFFEF
            | 0x20000..=0x2FA1F
            | 0x30000..=0x323AF
    )
}

/// 是否是可进模板参数的语言中立值：非空、无控制字符、无 CJK。
pub(crate) fn is_neutral_arg_value(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(|c| c.is_control() || is_cjk(c))
}

/// 用户数据参数（今天只有 `path`）：**允许 CJK**，但仍拒空值、控制字符与不可见格式字符。
///
/// 路径是用户机器上的真实字符串（`D:/游戏/暂存`），翻译不了也不该被过滤；模板里它是用户数据位。
/// 诊断参数（`channel` / `status` / `key` …）仍走 [`is_neutral_arg_value`]。
///
/// `Catalog::render` 是裸 `replace`，不会清洗不可见字符；RLO（U+202E）
/// 一类双向控制符会把句子显示顺序翻过来，所以这里一并拒掉。判据是「非空 + 非 Cc（`is_control`）+
/// 非 Cf/Zl/Zp」；`unicode-general-category` 不在依赖里，Cf 用显式区间表近似（Unicode 15.1）。
pub(crate) fn is_user_data_arg_value(text: &str) -> bool {
    !text.is_empty()
        && !text
            .chars()
            .any(|c| c.is_control() || is_invisible_format(c))
}

/// 用户数据参数的**清洗**版：剥掉 Cc（`is_control`）与 Cf/Zl/Zp（[`is_invisible_format`]），
/// 其余字符原样保留（中文、空格、盘符、分隔符都留）。
///
/// 为什么需要它：`is_user_data_arg_value` 是「整串能不能上模板」的判据，直接拿它做丢弃会让
/// 带一个 RLO 的真实路径**整条消失**，模板里的 `{path}` 就漏出来了。先清洗再判空，既能挡住
/// 不可见字符，也不会把可用路径误伤成缺参。
pub(crate) fn clean_user_data_arg_value(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() && !is_invisible_format(*c))
        .collect()
}

/// Cf（格式字符）与 Zl/Zp（行/段分隔符）的显式区间。
///
/// 为什么不用 `unicode-general-category`：core 保持零新增依赖。下表覆盖今天会出现在路径里的
/// 不可见字符族：软连字符、双向控制符与隔离符、零宽字符、BOM、行/段分隔符，以及常见的
/// 语言标签 / 音乐符号区。遗漏只会让某个冷门格式字符漏网，不会误伤正常文字。
fn is_invisible_format(c: char) -> bool {
    matches!(
        u32::from(c),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x2028
            | 0x2029
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}
