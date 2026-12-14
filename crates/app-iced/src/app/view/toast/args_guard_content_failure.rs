//! M691：内容页检索 / 详情失败（`dto::content_failure_reasons` 的 17 条码）的 **args 夹具**。
//!
//! 判据仍在 [`super::args_guard_extra`]（夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净），
//! 这里只有数据。夹具值口径与既有表一致：只有 CurseForge 限流那一条有参数，值是数字（ASCII）。
//!
//! `{reason}` / `{detail}` 这类诊断参数**不出现**：这些码的模板不嵌第二句中文——core 的原话只
//! 留在 `prose`（认不出码时的回退），不进参数通道。

use unlucky_presenter::dto::{
    CF_INVALID_KEY_CODE, CF_MALFORMED_CODE, CF_NETWORK_CODE, CF_NOT_CONFIGURED_CODE,
    CF_NOT_FOUND_CODE, CF_RATE_LIMITED_CODE, CF_RATE_LIMITED_WAIT_CODE, CF_SERVER_CODE,
    CF_UNSUPPORTED_CODE, CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE, ONLINE_INTEGRITY_CODE,
    ONLINE_IO_CODE, ONLINE_MALFORMED_CODE, ONLINE_NOT_FOUND_CODE, ONLINE_OFFLINE_CODE,
    ONLINE_SERVER_CODE, ONLINE_UNSUPPORTED_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/content_failure.rs` 的声明顺序）。
pub(super) const CONTENT_FAILURE_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (ONLINE_OFFLINE_CODE, &[]),
    (ONLINE_NOT_FOUND_CODE, &[]),
    (ONLINE_SERVER_CODE, &[]),
    (ONLINE_UNSUPPORTED_CODE, &[]),
    (ONLINE_MALFORMED_CODE, &[]),
    (ONLINE_IO_CODE, &[]),
    (ONLINE_INTEGRITY_CODE, &[]),
    (CF_NOT_CONFIGURED_CODE, &[]),
    (CF_INVALID_KEY_CODE, &[]),
    (CF_RATE_LIMITED_CODE, &[]),
    (CF_RATE_LIMITED_WAIT_CODE, &[("seconds", "7")]),
    (CF_NETWORK_CODE, &[]),
    (CF_NOT_FOUND_CODE, &[]),
    (CF_SERVER_CODE, &[]),
    (CF_MALFORMED_CODE, &[]),
    (CF_UNSUPPORTED_CODE, &[]),
    (CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE, &[]),
];
