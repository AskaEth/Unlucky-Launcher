//! M686：版本清单 / 加载器版本失败的**稳定码**（`host/versions.rs` / `host/loader_versions.rs`）。
//!
//! ## 为什么码住在 dto
//!
//! 与 [`crate::dto::host_reasons`] / [`crate::dto::settings_reasons`] 同一条理由：`unlucky_i18n::Key`
//! 过不了进程边界，presenter 只能给**字符串码**；UI 侧接线表（`app/view/toast/keys.rs` 的
//! `keys/versions.rs`）把码映到目录 `Key`。
//!
//! ## 这些码取代了什么
//!
//! 改前两条 Toast 的 `{reason}` 装的是 core 的中文整句（`InstallError` / `LoaderError` 的
//! `Display`），模板外面还再拼一次前缀——实际会「拉取版本清单失败：拉取版本清单失败：…」。
//! 这里把**失败类别**搬进码本身：一个类别一条模板，参数只剩 ASCII 数据
//! （`{kind}` / `{version}`），`{reason}` 不再承载中文。
//!
//! ## 兜底
//!
//! 类别映射不到的失败（今天只有 `InstallErrorKind::Cancelled` 与「解析不出的加载器名」）走
//! `toast::VERSION_LIST_FAILED_CODE` / `toast::LOADER_VERSIONS_FAILED_CODE`：`{reason}` 收
//! **core 的稳定码**（`install_cancelled` / `loader_unknown`），仍不是中文。
//!
//! ## 句子 → 码 → 参数（ZhCn 模板见 `catalog/toast.rs` 链尾）
//!
//! | 码 | 参数 | 原中文句（类别化后见括注） |
//! |---|---|---|
//! | [`VERSION_LIST_NETWORK_CODE`] | — | `拉取版本清单失败：网络不可用` |
//! | [`VERSION_LIST_CONTENT_CODE`] | — | `拉取版本清单失败：清单内容不可用` |
//! | [`VERSION_LIST_IO_CODE`] | — | `拉取版本清单失败：本地缓存读写失败` |
//! | [`LOADER_VERSIONS_NETWORK_CODE`] | `{kind}` | `取不到 {kind} 的加载器版本：网络不可用` |
//! | [`LOADER_VERSIONS_CONTENT_CODE`] | `{kind}` | `…：加载器元数据不可用` |
//! | [`LOADER_VERSIONS_NOT_FOUND_CODE`] | `{kind}` `{version}` | `…：没有适配 {version} 的版本` |
//! | [`LOADER_VERSIONS_IO_CODE`] | `{kind}` | `…：本地缓存读写失败` |
//! | [`LOADER_VERSIONS_UNSUPPORTED_CODE`] | `{kind}` | `…：这个加载器不支持该游戏版本` |
//! | [`LOADER_VERSIONS_NO_GAME_VERSION_CODE`] | — | `没有选择原版版本` |
//!
//! 改前的句子在 `{reason}` 里带着 core 的原话（「所有候选源都失败」这类），类别化之后**变短**；
//! 原话仍留在 `prose`（老 UI / 认不出码时画它），没有丢。

use crate::dto::Reason;

/// 清单拉不到：网络侧（所有候选源失败 / 超时 / 连接错误）。
pub const VERSION_LIST_NETWORK_CODE: &str = "toast.versions.failed.network";
/// 清单拉到了但内容不可用（JSON 坏了 / sha1 不符 / 版本不在清单里）。
pub const VERSION_LIST_CONTENT_CODE: &str = "toast.versions.failed.content";
/// 清单缓存读写失败（本地 IO）。
pub const VERSION_LIST_IO_CODE: &str = "toast.versions.failed.io";
/// 加载器版本拉不到：网络侧。
pub const LOADER_VERSIONS_NETWORK_CODE: &str = "toast.loader_versions.failed.network";
/// 加载器版本拉到了但元数据不可用。
pub const LOADER_VERSIONS_CONTENT_CODE: &str = "toast.loader_versions.failed.content";
/// 官方元数据里没有适配该原版版本的加载器版本。
pub const LOADER_VERSIONS_NOT_FOUND_CODE: &str = "toast.loader_versions.failed.not_found";
/// 加载器元数据缓存读写失败（本地 IO）。
pub const LOADER_VERSIONS_IO_CODE: &str = "toast.loader_versions.failed.io";
/// 该加载器 / 该游戏版本走不通本启动器的安装路线。
pub const LOADER_VERSIONS_UNSUPPORTED_CODE: &str = "toast.loader_versions.failed.unsupported";
/// 还没选原版版本就查加载器版本（联网前就拒）。
pub const LOADER_VERSIONS_NO_GAME_VERSION_CODE: &str = "toast.loader_versions.no_game_version";
/// 「解析不出的加载器名」进兜底模板时 `{reason}` 的机器串（不是码，是一条中立说明）。
pub const LOADER_UNKNOWN_REASON: &str = "loader_unknown";

/// 全部 M686 稳定码（app-iced 的守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具。
pub const VERSIONS_REASON_CODES: &[&str] = &[
    VERSION_LIST_NETWORK_CODE,
    VERSION_LIST_CONTENT_CODE,
    VERSION_LIST_IO_CODE,
    LOADER_VERSIONS_NETWORK_CODE,
    LOADER_VERSIONS_CONTENT_CODE,
    LOADER_VERSIONS_NOT_FOUND_CODE,
    LOADER_VERSIONS_IO_CODE,
    LOADER_VERSIONS_UNSUPPORTED_CODE,
    LOADER_VERSIONS_NO_GAME_VERSION_CODE,
];

/// 稳定码 + 原文 + 参数 → [`Reason`]。`prose` 是**旧中文整句**（认不出码时画它），不是第二份译文。
#[must_use]
pub fn keyed(
    code: &'static str,
    prose: impl Into<String>,
    args: Vec<(&'static str, String)>,
) -> Reason {
    Reason::keyed(
        code,
        prose,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_is_ascii_and_starts_with_a_domain_prefix() {
        for code in VERSIONS_REASON_CODES {
            assert!(
                code.is_ascii()
                    && (code.starts_with("toast.versions.failed.")
                        || code.starts_with("toast.loader_versions.")),
                "码必须是 ASCII 且带域前缀：{code}"
            );
        }
        let mut sorted = VERSIONS_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(count, 9, "新增 / 删除码时必须同步更新这张表、接线表与夹具");
    }

    #[test]
    fn keyed_carries_code_prose_and_ascii_args() {
        let reason = keyed(
            LOADER_VERSIONS_NOT_FOUND_CODE,
            "取不到 Fabric 的加载器版本：LiteLoader 没有适配原版 1.21.9 的版本",
            vec![
                ("kind", "Fabric".to_string()),
                ("version", "1.21.9".to_string()),
            ],
        );
        assert_eq!(reason.code.as_deref(), Some(LOADER_VERSIONS_NOT_FOUND_CODE));
        assert!(
            reason.prose.starts_with("取不到 Fabric"),
            "prose 是旧中文整句"
        );
        assert_eq!(reason.args[0], ("kind".to_string(), "Fabric".to_string()));
    }
}
