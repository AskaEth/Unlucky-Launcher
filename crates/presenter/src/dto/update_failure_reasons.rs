//! K6b：自更新失败 **17 个 kind 的稳定码**（`UpdateFailureView.reason` 用它们）。
//!
//! ## 码从哪来
//!
//! 不在这里另立词表：直接引用 [`UpdateErrorKind::as_str`]（`invalid_version` / `network` / …）。
//! [`UpdateErrorKind::ALL`] 是「全部 kind」的单一真源；下面的宏同时生成**穷尽 match**与码表——
//! 往枚举里加变体而没在这里补一行，会先在 `code_of` 的非穷尽 match 上编译失败。码表只服务三件事：
//! app 的接线表（码 → 目录 `Key`）、args 守卫的夹具覆盖、以及测试里的逐码渲染。
//!
//! ## 句子去哪了
//!
//! 17 个 kind 各一条通用句住在 `crates/i18n/src/catalog/update_failure.rs`。`UpdateFailureView`
//! 的 `message` 仍是 core 的 `Display`（含路径 / URL / 中文细节），只进日志与老事件回退；
//! 新事件走 `reason`，`prose` 只在码认不出时上屏。

use unlucky_core::update::{UpdateError, UpdateErrorKind};

/// 模板里的 `{path}` 清洗后为空时的缺参码（模板不含占位符；码的产地是 core）。
///
/// 不放进 [`UPDATE_FAILURE_CODES`]：那张表是「17 个 kind 各一条」的穷尽映射，而这条不是 kind。
/// 守卫与渲染用例用 `UPDATE_FAILURE_CODES.iter().chain([UPDATE_PATH_MISSING_CODE])`。
pub const UPDATE_PATH_MISSING_CODE: &str = UpdateError::CODE_PATH_MISSING;
/// 模板里的 `{version}` 清洗后为空时的缺参码（码的产地是 core 的 `effective_code()`）。
pub const UPDATE_VERSION_MISSING_CODE: &str = UpdateError::CODE_VERSION_MISSING;
/// 模板里的 `{url}` 清洗后为空时的缺参码（码的产地是 core 的 `effective_code()`）。
pub const UPDATE_URL_MISSING_CODE: &str = UpdateError::CODE_URL_MISSING;
/// 模板里的 `{key}` 清洗后为空时的缺参码（码的产地是 core 的 `effective_code()`）。
pub const UPDATE_KEY_MISSING_CODE: &str = UpdateError::CODE_KEY_MISSING;

macro_rules! update_failure_codes {
    ($($kind:ident),+ $(,)?) => {
        /// 穷尽 match：`UpdateErrorKind` 加新变体时这里先编译失败，逼着新码进码表。
        const fn code_of(kind: UpdateErrorKind) -> &'static str {
            match kind {
                $(UpdateErrorKind::$kind => UpdateErrorKind::$kind.as_str(),)+
            }
        }

        /// 自更新失败的全部码（顺序 = [`UpdateErrorKind::ALL`] 的声明顺序）。
        pub const UPDATE_FAILURE_CODES: &[&str] = &[
            $(code_of(UpdateErrorKind::$kind)),+
        ];
    };
}

update_failure_codes!(
    InvalidVersion,
    InvalidManifest,
    ChannelMismatch,
    SourceMissing,
    UnsupportedSource,
    Network,
    Io,
    DigestMismatch,
    SizeMismatch,
    SignatureMissing,
    SignatureMalformed,
    KeyringEmpty,
    SignatureUnknownKey,
    SignatureInvalid,
    LauncherMissing,
    LauncherNotExecutable,
    LauncherSizeMismatch,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_list_covers_every_kind_once() {
        assert_eq!(
            UPDATE_FAILURE_CODES.len(),
            UpdateErrorKind::ALL.len(),
            "码表必须与 core 的 ALL 等长"
        );
        for kind in UpdateErrorKind::ALL {
            assert!(
                UPDATE_FAILURE_CODES.contains(&kind.as_str()),
                "{} 没有进码表",
                kind.as_str()
            );
        }
        let mut sorted = UPDATE_FAILURE_CODES.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), UPDATE_FAILURE_CODES.len(), "码表里有重复项");
    }

    /// M714：字段级缺参码与 core 的 `effective_code()` 同源；缺参时语义码不变。
    #[test]
    fn field_missing_codes_follow_the_core_effective_code() {
        assert_eq!(UPDATE_VERSION_MISSING_CODE, "update.version_missing");
        assert_eq!(UPDATE_URL_MISSING_CODE, "update.url_missing");
        assert_eq!(UPDATE_KEY_MISSING_CODE, "update.key_missing");

        let version = UpdateError::from(
            unlucky_core::update::Version::parse("版本一").expect_err("不是合法版本号"),
        );
        assert_eq!(version.code(), "invalid_version");
        assert_eq!(version.effective_code(), UPDATE_VERSION_MISSING_CODE);

        let url = UpdateError::new(UpdateErrorKind::Network, "取更新清单失败")
            .with_arg("url", "https://example.com/更新包.zip");
        assert_eq!(url.effective_code(), UPDATE_URL_MISSING_CODE);

        let key = UpdateError::new(UpdateErrorKind::SignatureUnknownKey, "未知钥")
            .with_arg("key", "未知钥");
        assert_eq!(key.effective_code(), UPDATE_KEY_MISSING_CODE);
    }
}
