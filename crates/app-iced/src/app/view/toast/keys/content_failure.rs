//! M691：内容页检索 / 详情失败（`dto::content_failure_reasons`）的稳定码 → 目录 `Key`。
//!
//! 码的产地是 core（`CONTENT_FAILURE_*_CODE`），presenter 原样转出；这里只负责「这个码用哪条
//! 译文」。段位与 `content::TABLE` / `install::TABLE` / `settings::TABLE` / `versions::TABLE` /
//! `startup_net::TABLE` 同形，由父模块 [`super::table`] 串成一条序列。
//!
//! 参数只有 CurseForge 限流的 `{seconds}`（数字），其余为空——中文原话不进参数（M691 的 P1）。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    CF_INVALID_KEY_CODE, CF_MALFORMED_CODE, CF_NETWORK_CODE, CF_NOT_CONFIGURED_CODE,
    CF_NOT_FOUND_CODE, CF_RATE_LIMITED_CODE, CF_RATE_LIMITED_WAIT_CODE, CF_SERVER_CODE,
    CF_UNSUPPORTED_CODE, CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE, ONLINE_INTEGRITY_CODE,
    ONLINE_IO_CODE, ONLINE_MALFORMED_CODE, ONLINE_NOT_FOUND_CODE, ONLINE_OFFLINE_CODE,
    ONLINE_SERVER_CODE, ONLINE_UNSUPPORTED_CODE,
};

/// 内容页失败原因（M691）的接线表。
pub(super) const TABLE: &[(&str, Key)] = &[
    (ONLINE_OFFLINE_CODE, Key::ContentFailureOffline),
    (ONLINE_NOT_FOUND_CODE, Key::ContentFailureNotFound),
    (ONLINE_SERVER_CODE, Key::ContentFailureServer),
    (ONLINE_UNSUPPORTED_CODE, Key::ContentFailureUnsupported),
    (ONLINE_MALFORMED_CODE, Key::ContentFailureMalformed),
    (ONLINE_IO_CODE, Key::ContentFailureIo),
    (ONLINE_INTEGRITY_CODE, Key::ContentFailureIntegrity),
    (CF_NOT_CONFIGURED_CODE, Key::ContentFailureCfNotConfigured),
    (CF_INVALID_KEY_CODE, Key::ContentFailureCfInvalidKey),
    (CF_RATE_LIMITED_CODE, Key::ContentFailureCfRateLimited),
    (
        CF_RATE_LIMITED_WAIT_CODE,
        Key::ContentFailureCfRateLimitedWait,
    ),
    (CF_NETWORK_CODE, Key::ContentFailureCfNetwork),
    (CF_NOT_FOUND_CODE, Key::ContentFailureCfNotFound),
    (CF_SERVER_CODE, Key::ContentFailureCfServer),
    (CF_MALFORMED_CODE, Key::ContentFailureCfMalformed),
    (CF_UNSUPPORTED_CODE, Key::ContentFailureCfUnsupported),
    (
        CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE,
        Key::ContentFailureCfDetailUnsupported,
    ),
];

#[cfg(test)]
mod tests {
    use super::super::of;
    use super::*;
    use unlucky_i18n::{Catalog, Lang};
    use unlucky_presenter::dto::CONTENT_FAILURE_REASON_CODES;

    /// **M691 逐字**：每条码经**生产接线**（`keys::of`）渲染出的中文就是原句；一个码都不上屏。
    ///
    /// 变异证明：把 `ONLINE_OFFLINE_CODE` 接到 `Key::ContentFailureNotFound` ⇒ 第一条对的句子
    /// 变成「内容站点上没有这个条目。」⇒ 本用例 red。
    #[test]
    fn every_content_failure_code_renders_its_zh_sentence_verbatim() {
        type Case = (
            &'static str,
            &'static str,
            &'static [(&'static str, &'static str)],
        );
        let cases: &[Case] = &[
            (ONLINE_OFFLINE_CODE, "连不上内容站点，检查网络后重试。", &[]),
            (ONLINE_NOT_FOUND_CODE, "内容站点上没有这个条目。", &[]),
            (ONLINE_SERVER_CODE, "内容站点出错了，稍后重试。", &[]),
            (ONLINE_UNSUPPORTED_CODE, "这条内容请求走不通。", &[]),
            (ONLINE_MALFORMED_CODE, "内容站点返回的数据读不出来。", &[]),
            (ONLINE_IO_CODE, "本地内容缓存读写失败。", &[]),
            (ONLINE_INTEGRITY_CODE, "下载到的内容与声明不符。", &[]),
            (
                CF_NOT_CONFIGURED_CODE,
                "CurseForge 需要你自带的 API Key，请在设置里填。",
                &[],
            ),
            (
                CF_INVALID_KEY_CODE,
                "CurseForge 拒了这把 API Key，请在设置里换一把。",
                &[],
            ),
            (
                CF_RATE_LIMITED_CODE,
                "CurseForge 限流了，等一会儿再试。",
                &[],
            ),
            (
                CF_RATE_LIMITED_WAIT_CODE,
                "CurseForge 限流了，7 秒后再试。",
                &[("seconds", "7")],
            ),
            (CF_NETWORK_CODE, "连不上 CurseForge，检查网络后重试。", &[]),
            (CF_NOT_FOUND_CODE, "CurseForge 上没有这个条目。", &[]),
            (CF_SERVER_CODE, "CurseForge 服务端出错了，稍后重试。", &[]),
            (CF_MALFORMED_CODE, "CurseForge 返回的数据读不出来。", &[]),
            (CF_UNSUPPORTED_CODE, "CurseForge 不接受这条请求。", &[]),
            (
                CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE,
                "CurseForge 的详情/版本列表还没接通；先切到 Modrinth 源。",
                &[],
            ),
        ];
        let mut covered: Vec<&str> = cases.iter().map(|(code, _, _)| *code).collect();
        let mut expected: Vec<&str> = CONTENT_FAILURE_REASON_CODES.to_vec();
        covered.sort_unstable();
        expected.sort_unstable();
        assert_eq!(covered, expected, "逐字夹具必须覆盖全部内容页失败码");

        for (code, sentence, args) in cases {
            let key = of(code).unwrap_or_else(|| panic!("{code} 在接线表里没有落点"));
            let zh = Catalog::of(Lang::ZhCn).render(key, args);
            assert_eq!(&zh, sentence, "{code} 的中文渲染必须逐字命中");
            assert!(!zh.contains(code), "稳定码不许上屏：{zh}");
            let en = Catalog::of(Lang::En).render(key, args);
            assert!(!en.contains('{'), "{code} 英文残留占位符：{en}");
            assert!(!en.contains(code), "稳定码不许上屏：{en}");
        }
    }
}
