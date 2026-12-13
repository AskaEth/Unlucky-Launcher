//! `SettingError::args()` / `machine()`（M685 从 `error.rs` 整块搬出，守 400 行硬线）。
//!
//! 这里只放「参数怎么取」与「语言中立机器串」；`Display` 的旧文案仍在 `error.rs`（一个字不动）。

use super::{io_code, io_reason, SettingError};

impl SettingError {
    /// 目录参数：`(占位符名, 上屏文本)`。名字与中英模板里的 `{名字}` 逐字相同，调用方**原样透传**
    /// （不改名、不拼句子、不在这里做任何本地化）。
    ///
    /// 每次调用现算（路径 / 底层错误 / 迁移版本都要格式化），不是缓存的表：一条错误只上屏一次。
    ///
    /// `Io` 那一支的 `{reason}` 只给**兜底码**：认得的 `kind` 有自己的句子，多塞一句英文没意义（M486）。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Io { path, source } => {
                let path = path.display().to_string();
                if io_code(source.kind()) == Self::CODE_IO {
                    vec![("path", path), ("reason", io_reason(source))]
                } else {
                    vec![("path", path)]
                }
            }
            Self::Json { path, source } => vec![
                ("path", path.display().to_string()),
                ("reason", source.to_string()),
            ],
            Self::ReadOnly { path } => vec![("path", path.display().to_string())],
            Self::Unreadable { path, compat } => vec![
                ("path", path.display().to_string()),
                ("compat", compat.as_str().to_string()),
            ],
            Self::UnknownKey { key } => vec![("key", key.clone())],
            Self::InvalidValue { key, reason, .. } => {
                vec![("key", key.clone()), ("reason", reason.clone())]
            }
            Self::DeprecatedKey { key, replaced_by } => {
                vec![
                    ("key", key.clone()),
                    ("replaced_by", (*replaced_by).to_string()),
                ]
            }
            Self::ChainBroken { reason } => vec![("reason", reason.clone())],
            Self::Migration { from, to, reason } => vec![
                ("from", from.to_string()),
                ("to", to.to_string()),
                ("reason", reason.clone()),
            ],
            Self::Platform(err) => vec![("reason", err.to_string())],
        }
    }

    /// 一条**语言中立**的机器串：给「把一条错误嵌进另一句」的调用方（M685）。
    ///
    /// 设置页的几条 Toast 要保留「设置 {key} 失败：{error}」这层外壳，而 `{error}` 不能是
    /// `Display`（那是中文，英文界面会中英混排）。这条通道的取值：
    ///
    /// | 变体 | 机器串 |
    /// |---|---|
    /// | `Io` | [`io_reason`]（`kind` + errno，与系统语言无关） |
    /// | `Json` | serde 的英文原文 |
    /// | `InvalidValue` | `neutral_reason`（`ValueKind::problem` 给的英文说法；`None` 时退回 `Display`） |
    /// | 其余 | `Display`（旧中文原句） |
    ///
    /// `ReadOnly` / `Unreadable` 这类变体**不做英文中立化**：它们的中文句子（「文件只读，拒绝保存」）
    /// 比 `码 name=value` 机器串对用户有用得多，宁可在英文界面留一句中文。这是已知缺口，
    /// 属 C 系列（core 剩余 reason 键化）的债，不在 M685 的 scope。
    ///
    /// **`Display` 不受影响**：那是 CLI 与老调用方的通道，继续打中文原句。
    #[must_use]
    pub fn machine(&self) -> String {
        match self {
            Self::Io { source, .. } => io_reason(source),
            Self::Json { source, .. } => source.to_string(),
            Self::InvalidValue {
                neutral_reason: Some(reason),
                ..
            } => reason.clone(),
            other => other.to_string(),
        }
    }
}
