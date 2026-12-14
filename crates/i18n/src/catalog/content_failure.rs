//! M691：内容页检索 / 详情失败的原因句（`dto::content_failure_reasons` 的 17 条码）。
//!
//! 域文件的形状见 [`crate::catalog`] 的「域装配」一节。本域**挂在装配链链尾**
//! （`toast_entries` 之后）：`content_entries` 在链中间，往那里追加会平移其后所有 key（金表是
//! `Key::ALL` 的逐 index 镜像，会整片红）。所以按纪律挂链尾、金表只追加。
//!
//! ## 一句话一条码
//!
//! 改前这些失败画的是 core 的中文原话（`ContentFailure.detail` 原文直画，M674 / M689 的 P1）。
//! 现在按**失败类别**各给一条完整的原因句：不把中文散文塞进 `{reason}`，也不在模板外面再拼前缀。
//! 参数只有 CurseForge 限流的 `{seconds}`（站点给的 `Retry-After`），其余为空。
//!
//! 码的产地是 core（`CONTENT_FAILURE_*_CODE`），presenter 原样转出；本文件只放译文。
//! 顺序与 `CONTENT_FAILURE_REASON_CODES` / 接线表 / 夹具一致；新增时**只追加**。

macro_rules! content_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // --- M691：Modrinth 那条路（OnlineError）
            ContentFailureOffline => (
                "The content site is unreachable; check your connection and retry.",
                "连不上内容站点，检查网络后重试。"
            ),
            ContentFailureNotFound => (
                "The content site has no such entry.",
                "内容站点上没有这个条目。"
            ),
            ContentFailureServer => (
                "The content site is having trouble; retry later.",
                "内容站点出错了，稍后重试。"
            ),
            ContentFailureUnsupported => (
                "This content request is not supported.",
                "这条内容请求走不通。"
            ),
            ContentFailureMalformed => (
                "The content site returned data that could not be read.",
                "内容站点返回的数据读不出来。"
            ),
            ContentFailureIo => (
                "The local content cache could not be read or written.",
                "本地内容缓存读写失败。"
            ),
            ContentFailureIntegrity => (
                "The downloaded content does not match what was declared.",
                "下载到的内容与声明不符。"
            ),
            // --- M691：CurseForge 那条路（CfError）
            ContentFailureCfNotConfigured => (
                "CurseForge needs your own API key; add it in Settings.",
                "CurseForge 需要你自带的 API Key，请在设置里填。"
            ),
            ContentFailureCfInvalidKey => (
                "CurseForge rejected the API key; replace it in Settings.",
                "CurseForge 拒了这把 API Key，请在设置里换一把。"
            ),
            ContentFailureCfRateLimited => (
                "CurseForge is rate limiting; wait a moment and retry.",
                "CurseForge 限流了，等一会儿再试。"
            ),
            ContentFailureCfRateLimitedWait => (
                "CurseForge is rate limiting; retry in {seconds} seconds.",
                "CurseForge 限流了，{seconds} 秒后再试。"
            ),
            ContentFailureCfNetwork => (
                "CurseForge is unreachable; check your connection and retry.",
                "连不上 CurseForge，检查网络后重试。"
            ),
            ContentFailureCfNotFound => (
                "CurseForge has no such entry.",
                "CurseForge 上没有这个条目。"
            ),
            ContentFailureCfServer => (
                "CurseForge is having trouble; retry later.",
                "CurseForge 服务端出错了，稍后重试。"
            ),
            ContentFailureCfMalformed => (
                "CurseForge returned data that could not be read.",
                "CurseForge 返回的数据读不出来。"
            ),
            ContentFailureCfUnsupported => (
                "CurseForge rejected this request.",
                "CurseForge 不接受这条请求。"
            ),
            ContentFailureCfDetailUnsupported => (
                "Project details are not wired up for CurseForge yet; switch to the Modrinth source.",
                "CurseForge 的详情/版本列表还没接通；先切到 Modrinth 源。"
            ),
        } }
    };
}

pub(crate) use content_failure_entries;
