//! M691：内容页检索 / 详情失败的**稳定码**（`host/addon/sources.rs` 与
//! `dto/content/curseforge.rs` 的 `ContentFailure.reason`）。
//!
//! ## 为什么码住在 dto
//!
//! 与 [`crate::dto::content_reasons`] / [`crate::dto::versions_reasons`] 同一条理由：`unlucky_i18n::Key`
//! 过不了进程边界，presenter 只能给**字符串码**；UI 侧接线表
//! （`app-iced/src/app/view/toast/keys/content_failure.rs`）把码映到目录 `Key`。
//!
//! ## 码的产地是 core（这一层只转出）
//!
//! 与 M683–M687 那几批不同：这里的失败**发生在 core**（`OnlineError` / `CfError`），core 已经
//! 按 M691 的加法交出 `code()` / `args()`（`addon::online` / `addon::curseforge` 的
//! `CONTENT_FAILURE_*_CODE`）。presenter 若在这里另写一份码，两处就会各自漂移；所以本模块
//! **原样转出** core 的字符串常量，再补一条只属于 presenter 的「详情未接通」。
//!
//! ## 这些码取代了什么
//!
//! 改前 `ContentFailure::new(kind, error.message())` 把 core 的中文原话装进 `detail`，页面把它
//! **原文直画**（M689 盘查；M674 已报未修的 P1）。现在句子按失败类别进目录：
//!
//! | 码 | 参数 | 什么时候 |
//! |---|---|---|
//! | [`ONLINE_OFFLINE_CODE`] | — | 连不上内容站点 |
//! | [`ONLINE_NOT_FOUND_CODE`] | — | 站点上查无此项 |
//! | [`ONLINE_SERVER_CODE`] | — | 站点出错（5xx / 429 退避后） |
//! | [`ONLINE_UNSUPPORTED_CODE`] | — | 这条请求走不通 |
//! | [`ONLINE_MALFORMED_CODE`] | — | 站点返回的形状读不出来 |
//! | [`ONLINE_IO_CODE`] | — | 本地缓存读写失败 |
//! | [`ONLINE_INTEGRITY_CODE`] | — | 内容与声明的摘要不符 |
//! | [`CF_NOT_CONFIGURED_CODE`] | — | 没配 CurseForge Key |
//! | [`CF_INVALID_KEY_CODE`] | — | Key 无效 / 无权 |
//! | [`CF_RATE_LIMITED_CODE`] | — | 限流，站点没给 `Retry-After` |
//! | [`CF_RATE_LIMITED_WAIT_CODE`] | `{seconds}` | 限流，站点给了等待秒数 |
//! | [`CF_NETWORK_CODE`] | — | 连不上 CurseForge |
//! | [`CF_NOT_FOUND_CODE`] | — | CurseForge 上没有这个条目 |
//! | [`CF_SERVER_CODE`] | — | CurseForge 服务端出错 |
//! | [`CF_MALFORMED_CODE`] | — | CurseForge 返回的数据读不出来 |
//! | [`CF_UNSUPPORTED_CODE`] | — | CurseForge 不接受这条请求 |
//! | [`CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE`] | — | CurseForge 详情/版本列表未接通 |
//!
//! `detail` 仍是 core 原话（日志 / 老事件回退）；**界面只读 `reason`**，缺 reason 才回退 detail
//! 并留一行 diag（见 `app::view::toast::failure_detail`）。
//!
//! ## 中文参数为什么不存在
//!
//! 这 17 条码的参数只有 `{seconds}`（数字）。core 的 `message` 是中文散文（逐源摘要也可能含中文），
//! 把它塞进 `{reason}` / `{detail}` 就等于把 P1 换个入口放回来；守卫 A（`args_guard`）会把这种
//! 夹具判红。原因句本身写全，不再嵌第二句。

use crate::dto::Reason;

pub use unlucky_core::addon::curseforge::{
    CONTENT_FAILURE_CF_INVALID_KEY_CODE as CF_INVALID_KEY_CODE,
    CONTENT_FAILURE_CF_MALFORMED_CODE as CF_MALFORMED_CODE,
    CONTENT_FAILURE_CF_NETWORK_CODE as CF_NETWORK_CODE,
    CONTENT_FAILURE_CF_NOT_CONFIGURED_CODE as CF_NOT_CONFIGURED_CODE,
    CONTENT_FAILURE_CF_NOT_FOUND_CODE as CF_NOT_FOUND_CODE,
    CONTENT_FAILURE_CF_RATE_LIMITED_CODE as CF_RATE_LIMITED_CODE,
    CONTENT_FAILURE_CF_RATE_LIMITED_WAIT_CODE as CF_RATE_LIMITED_WAIT_CODE,
    CONTENT_FAILURE_CF_SERVER_CODE as CF_SERVER_CODE,
    CONTENT_FAILURE_CF_UNSUPPORTED_CODE as CF_UNSUPPORTED_CODE,
};
pub use unlucky_core::addon::online::{
    CONTENT_FAILURE_INTEGRITY_CODE as ONLINE_INTEGRITY_CODE,
    CONTENT_FAILURE_IO_CODE as ONLINE_IO_CODE,
    CONTENT_FAILURE_MALFORMED_CODE as ONLINE_MALFORMED_CODE,
    CONTENT_FAILURE_NOT_FOUND_CODE as ONLINE_NOT_FOUND_CODE,
    CONTENT_FAILURE_OFFLINE_CODE as ONLINE_OFFLINE_CODE,
    CONTENT_FAILURE_SERVER_CODE as ONLINE_SERVER_CODE,
    CONTENT_FAILURE_UNSUPPORTED_CODE as ONLINE_UNSUPPORTED_CODE,
};

/// CurseForge 的详情 / 版本列表还没接通（presenter 自己产：core 没有这条路径）。
pub const CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE: &str =
    "content.failure.cf_detail_unsupported";

/// 全部 M691 稳定码（app-iced 的守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/content_failure.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、
/// 接线表与夹具。
pub const CONTENT_FAILURE_REASON_CODES: &[&str] = &[
    ONLINE_OFFLINE_CODE,
    ONLINE_NOT_FOUND_CODE,
    ONLINE_SERVER_CODE,
    ONLINE_UNSUPPORTED_CODE,
    ONLINE_MALFORMED_CODE,
    ONLINE_IO_CODE,
    ONLINE_INTEGRITY_CODE,
    CF_NOT_CONFIGURED_CODE,
    CF_INVALID_KEY_CODE,
    CF_RATE_LIMITED_CODE,
    CF_RATE_LIMITED_WAIT_CODE,
    CF_NETWORK_CODE,
    CF_NOT_FOUND_CODE,
    CF_SERVER_CODE,
    CF_MALFORMED_CODE,
    CF_UNSUPPORTED_CODE,
    CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE,
];

/// 稳定码 + 参数 → [`Reason`]；`prose` 是 core 原话（认不出码时画它，不是第二份译文）。
///
/// 参数名的类型是 `&'static str`，与目录占位符逐字相同。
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
    fn every_code_is_ascii_and_prefixed_with_the_content_failure_domain() {
        for code in CONTENT_FAILURE_REASON_CODES {
            assert!(code.is_ascii(), "{code}");
            assert!(
                code.starts_with("content.failure."),
                "内容页失败码必须落在同一个域里：{code}"
            );
        }
    }

    #[test]
    fn every_code_is_registered_once() {
        let mut sorted = CONTENT_FAILURE_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(count, 17, "新增 / 删除码时必须同步更新这张表与目录");
    }

    #[test]
    fn keyed_carries_the_code_the_prose_and_the_args() {
        let reason = keyed(
            CF_RATE_LIMITED_WAIT_CODE,
            "CurseForge 限流（HTTP 429，Retry-After=7s）",
            vec![("seconds", "7".to_string())],
        );
        assert_eq!(reason.code.as_deref(), Some(CF_RATE_LIMITED_WAIT_CODE));
        assert_eq!(reason.args, vec![("seconds".to_string(), "7".to_string())]);
    }
}
