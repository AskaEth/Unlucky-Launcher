//! 设置页「Downloads」分组文案（M201 起有内容：这一组接了真控件；M477 起整段可翻）。
//!
//! 加 key 时把条目写进 `$($acc)*` 后面即可（形状见 [`crate::catalog`] 的「域装配」一节）。
//! 本域在装配链里排在 `settings_java_entries` 之后、`settings_ai_entries` 之前，所以金表那几行
//! 也落在 `SettingsJavaReasonInstallRootTooLong` 与 `SettingsGroupAssistant` 之间。
//!
//! ## M477：行文案进目录了，数字走 `{arg}`——正面回答本文件原先那段「不许进目录」的话
//!
//! M201 起本文件写着一条反对意见：下载组的行文案**故意不进目录**，因为句子里带着『生效值』
//! （「原值 9999 已按出厂 {factory} 生效」），「把数字搬进静态目录只会再长出一份会说谎的文案」。
//!
//! 那条担心的实质不是「模板不能进目录」，而是**值不能进目录**：一个写死 8 的静态句子，在文件里
//! 是 9999 或 core 改了出厂值之后，就成了界面在说假话。M477 的做法把两件事分开：
//!
//! | 进目录的 | 留在 args 里的 |
//! |---|---|
//! | 模板（`原值 {raw} 已按出厂 {factory} 生效`） | `raw` / `factory` / `effective` / `max`（presenter 现读现算） |
//!
//! 于是「同一个 key 换一个值就换一句话」是可以直接断言的（`tests` 里那条
//! `the_same_template_says_two_different_truths_with_two_sets_of_args` 就是这句反证）：
//! 模板是常量、句子不是。**目录里没有「会说话的值」**——`{factory}` / `{max}` / `{raw}` 的取值来自
//! core 的常量与文件原文，经 presenter 现场换算，界面不会比引擎多记一份出厂值。
//!
//! 哪些字面**故意**仍是字面（判据是「会不会指着某个真实值说话」，**不是「零数字」**）：说明里的
//! `9999` 是**举例的坏值**、`24h` 是产品常量、`1–{max}` 的起点 `1` 是区间下界——三者都不指代本机
//! 的任何真实值，跟着模板走不会说谎；真正会说话的值（出厂值 / 上限 / 原值 / 生效值）一律走 args。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**：模板里漏了占位符、中英两侧占位符不一致（`catalog::tests::placeholder_sets_match_across_languages`）、
//!   把某个数字抄成字面（上面那条用例）、同一 key 在不同 args 下渲染成同一句话（同理）。
//! - **抓不住**：presenter 有没有真的把这些 args 填上（那要 `unlucky-presenter`，它不依赖本 crate；
//!   边界两侧各有一条用例，见 `crates/presenter/src/host/settings/download/keys_tests.rs` 与
//!   `crates/app-iced/src/pages/settings/download/keys_tests.rs`），也抓不住英文长度在版面上的观感
//!   （截图守，`DevDocs/artifacts/settingskey/`）。

macro_rules! settings_download_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 文本行的提交按钮（`pages/settings/download.rs` 的 text 行）
            SettingsDownloadsApply => ("Apply", "应用"),
            // ── M477：本组的段标题与八行正文（key 的稳定码在 presenter 的
            // `dto/settings.rs`，UI 侧的接线表在 `app-iced/.../settings/download/keys.rs`）
            SettingsDownloadsGroupTitle => ("Downloads and mirrors", "下载与镜像"),
            SettingsDownloadsConcurrencyLabel => ("Concurrency", "并发数"),
            SettingsDownloadsConcurrencyHint => (
                "How many files download at once: factory {factory}, adjustable 1–{max} (a hard engine limit, so typing 9999 cannot drag the machine down); out of range or hand-edited garbage takes effect as the factory value",
                "同时下载的文件数：出厂 {factory}，可调 1~{max}（引擎硬上限，防止填 9999 把机器拖死）；越界或手改坏值按出厂值生效"
            ),
            SettingsDownloadsRetryLabel => ("Attempts per source", "单源尝试次数"),
            SettingsDownloadsRetryHint => (
                "How many times one source is tried, first try included (factory {factory}). Both 0 and 1 mean “try once, no retry” — 0 was a step the old UI offered, it does not mean “do not download”. Switching sources is not limited by this",
                "同一个源最多试几次（含首次；出厂 {factory}）。0 与 1 都等于「只试一次、不重试」——0 是旧版提供的档位，不代表「不下载」。换源不受此限"
            ),
            SettingsDownloadsRegionLabel => ("Region detection", "地区判定"),
            SettingsDownloadsRegionHint => (
                "auto = timezone + language + probing; decides whether domestic mirrors are tried first",
                "auto = 时区+语言+探测；决定是否优先国内镜像"
            ),
            SettingsDownloadsMirrorLabel => ("Mirror preference", "镜像偏好"),
            SettingsDownloadsMirrorHint => (
                "auto = ranked by health score; official = official sources first",
                "auto = 按健康度评分；official = 官方源优先"
            ),
            SettingsDownloadsProxyModeLabel => ("Proxy mode", "代理模式"),
            SettingsDownloadsProxyModeHint => (
                "none = no proxy at all (the HTTP_PROXY environment variable is not read either) / system = follow the system proxy environment / manual = use the address below",
                "none = 不走代理（连环境变量里的 HTTP_PROXY 也不读）/ system = 跟随系统环境变量代理 / manual = 用下面填的地址"
            ),
            SettingsDownloadsProxyUrlLabel => ("HTTP proxy", "HTTP 代理"),
            SettingsDownloadsProxyUrlHint => (
                "Only used in manual mode; the other modes ignore this address. Empty under manual means the system proxy. An address that cannot be parsed means a direct connection and the raw value stays",
                "只在 manual 模式生效（其它模式忽略这段地址）；manual 留空则用系统代理；地址写法不对时按直连处理，原值保留"
            ),
            // 独占第二段：这一句是**运行时**结论（这一档真的用不了），与静态说明之间用 `\n` 分段
            SettingsDownloadsProxyFallback => (
                "Fell back to a direct connection: {problem}",
                "已回落到直连：{problem}"
            ),
            // ── M480：`{problem}` 的**第二跳**（`ProxyProblem::code()` → 这些句子）
            //
            // 为什么是八条而不是三条：`{problem}` 那半句是 core 现场拼的中文原因（空 / scheme /
            // host / 端口四类各一句 + reqwest 残余一句）。只给一个「地址用不了」的码，那半句就得
            // 以**中文散文**的身份过边界，英文界面照样漏中文——正是本轮要治的病。所以**一个码一句
            // 完整原因**，模板里没有「再嵌一句」的层级。
            //
            // `{raw}` = 用户写的那串地址（core 已脱敏）：它本身就把端口 / scheme / userinfo 摊在
            // 句子里，所以「是哪个端口」不需要第二个参数（理由见 `core/download/proxy/problem.rs`）。
            SettingsDownloadsProxyProblemAddressEmpty => (
                "the proxy address cannot be used ({raw}): it is empty (manual mode needs a URL like http://host:port)",
                "代理地址用不了（{raw}）：地址是空的（manual 档要填 http://host:port）"
            ),
            SettingsDownloadsProxyProblemSchemeUnsupported => (
                "the proxy address cannot be used ({raw}): this build does not support that scheme (only http / https)",
                "代理地址用不了（{raw}）：本构建不支持这种 scheme 的代理（只支持 http / https）"
            ),
            SettingsDownloadsProxyProblemIpv6Unclosed => (
                "the proxy address cannot be used ({raw}): the bracket of that IPv6 address is not closed",
                "代理地址用不了（{raw}）：IPv6 地址的方括号没有闭合"
            ),
            SettingsDownloadsProxyProblemHostMissing => (
                "the proxy address cannot be used ({raw}): the host name is missing",
                "代理地址用不了（{raw}）：缺少主机名（host 是空的）"
            ),
            SettingsDownloadsProxyProblemPortEmpty => (
                "the proxy address cannot be used ({raw}): the port is empty (nothing after the colon)",
                "代理地址用不了（{raw}）：端口是空的（冒号后面没有数字）"
            ),
            SettingsDownloadsProxyProblemPortZero => (
                "the proxy address cannot be used ({raw}): port 0 is not a valid port (1–65535)",
                "代理地址用不了（{raw}）：端口 0 不是有效端口（要 1–65535）"
            ),
            SettingsDownloadsProxyProblemPortNotNumber => (
                "the proxy address cannot be used ({raw}): the port is not a number between 1 and 65535",
                "代理地址用不了（{raw}）：端口不是 1–65535 之间的数字"
            ),
            SettingsDownloadsProxyProblemRejected => (
                "the proxy address cannot be used ({raw}): the way it is written is not accepted",
                "代理地址用不了（{raw}）：地址写法不被接受（请求库不认这个写法）"
            ),
            SettingsDownloadsGhProxyLabel => ("GitHub proxy prefix (gh-proxy)", "GitHub 加速前缀（gh-proxy）"),
            SettingsDownloadsGhProxyHint => (
                "Empty = follow the built-in default (gh-proxy.com is applied automatically when mirrors are tried first or the region is domestic); off = disabled, no gh-proxy candidate is generated; a URL prefix = override it; currently in effect: {current}",
                "留空 = 跟随内置默认（镜像优先/国内判定时自动套 gh-proxy.com）；填 off = 关闭（不生成任何 gh-proxy 候选）；填一个 URL 前缀 = 覆盖它；当前生效：{current}"
            ),
            // `{current}` 的三档由 UI 侧用下面三条现求（值走 args，句子走模板）
            SettingsDownloadsGhBuiltin => ("following the built-in default", "跟随内置默认"),
            SettingsDownloadsGhOff => ("disabled (off)", "已关闭（off）"),
            SettingsDownloadsGhPrefix => ("overridden to {prefix}", "覆盖为 {prefix}"),
            SettingsDownloadsDetectRegionLabel => ("Detect region again", "重新检测地区"),
            SettingsDownloadsDetectRegionHint => (
                "Drops the 24h region cache so the next download decides again",
                "清掉 24h 地区缓存，下次下载重新判定"
            ),
            // ── 「原值 … 生效」两句：本文件原先那条反对意见的正解（模板进目录、数字走 args）
            SettingsDownloadsAppliedFactory => (
                "Raw value {raw} took effect as the factory {factory}",
                "原值 {raw} 已按出厂 {factory} 生效"
            ),
            SettingsDownloadsAppliedEffective => (
                "Raw value {raw} took effect as {effective}",
                "原值 {raw} 已按 {effective} 生效"
            ),
        } }
    };
}

pub(crate) use settings_download_entries;

#[cfg(test)]
mod tests {
    use crate::catalog::{placeholders, Catalog, Key};
    use crate::lang::Lang;

    /// **本文件原先那条反对意见的反证**：同一个 key，换一套 args 就换一句话。
    ///
    /// 模板是常量、句子不是——这正是「搬进静态目录」与「目录里长出一份会说谎的文案」之间的分界。
    ///
    /// 抓得住：① 有人把「原值 9999 已按出厂 {factory} 生效」这种**带值的整句**抄回目录（两套 args 会
    /// 渲染成同一句，本用例红）；② 模板里把 `{raw}` / `{factory}` / `{effective}` 写成了字面
    /// （同上）；③ `Catalog::render` 退化成「只替换第一处」或「不替换」（下面每段都断到具体子串）。
    /// 抓不住：presenter 有没有把**真的**那组值填进来（那要 `unlucky-presenter`，它不依赖本 crate；
    /// 另一侧的用例见本文件模块头）。
    #[test]
    fn the_same_template_says_two_different_truths_with_two_sets_of_args() {
        for lang in Lang::ALL {
            let catalog = Catalog::of(*lang);
            let nine = catalog.render(
                Key::SettingsDownloadsAppliedFactory,
                &[("raw", "9999"), ("factory", "8")],
            );
            let minus = catalog.render(
                Key::SettingsDownloadsAppliedFactory,
                &[("raw", "-4"), ("factory", "8")],
            );
            assert_ne!(nine, minus, "{}：换一个原值必须换一句话", lang.tag());
            assert!(nine.contains("9999"), "{nine}");
            assert!(minus.contains("-4"), "{minus}");

            // 出厂值也走 args：core 改了 `DEFAULT_*`，这句话跟着变，界面不会多记一份。
            let factory12 = catalog.render(
                Key::SettingsDownloadsAppliedFactory,
                &[("raw", "9999"), ("factory", "12")],
            );
            assert_ne!(nine, factory12, "{}：出厂值必须是 arg", lang.tag());
            assert!(factory12.contains("12"), "{factory12}");

            // retry 的 0 → 1 走另一句（「按生效值」，不是「按出厂」）。
            let zero = catalog.render(
                Key::SettingsDownloadsAppliedEffective,
                &[("raw", "0"), ("effective", "1")],
            );
            let two = catalog.render(
                Key::SettingsDownloadsAppliedEffective,
                &[("raw", "0"), ("effective", "2")],
            );
            assert_ne!(zero, two, "{}", lang.tag());
            assert!(zero.contains('1') && two.contains('2'));

            // 缺参时占位符原样留着（不 panic、不猜空串）：截图上一眼可见。
            let missing = catalog.render(Key::SettingsDownloadsAppliedFactory, &[("raw", "9999")]);
            assert!(missing.contains("{factory}"), "{missing}");
        }
    }

    /// 会说话的那几个值**只能是占位符**——这是「模板进目录、值走 args」的正面清单。
    ///
    /// 抓得住：把出厂值 / 上限 / 原值 / 生效值抄成字面（那时 core 的 `DEFAULT_*` 或
    /// `MAX_CONCURRENCY` 一改，界面就与引擎说的不一样了，而且没有人会想起去改目录）。
    /// 抓不住：`9999`（说明里的**举例坏值**，不指代任何真实值）与 `24h`（产品常量，不进 args）。
    #[test]
    fn the_value_carrying_templates_keep_their_numbers_as_args() {
        let expected: &[(Key, &[&str])] = &[
            (Key::SettingsDownloadsConcurrencyHint, &["factory", "max"]),
            (Key::SettingsDownloadsRetryHint, &["factory"]),
            (Key::SettingsDownloadsAppliedFactory, &["raw", "factory"]),
            (
                Key::SettingsDownloadsAppliedEffective,
                &["raw", "effective"],
            ),
            (Key::SettingsDownloadsGhProxyHint, &["current"]),
            (Key::SettingsDownloadsGhPrefix, &["prefix"]),
            (Key::SettingsDownloadsProxyFallback, &["problem"]),
            // M480：`{problem}` 的第二跳——八条都只带 `{raw}`（脱敏后的地址）。
            (Key::SettingsDownloadsProxyProblemAddressEmpty, &["raw"]),
            (
                Key::SettingsDownloadsProxyProblemSchemeUnsupported,
                &["raw"],
            ),
            (Key::SettingsDownloadsProxyProblemIpv6Unclosed, &["raw"]),
            (Key::SettingsDownloadsProxyProblemHostMissing, &["raw"]),
            (Key::SettingsDownloadsProxyProblemPortEmpty, &["raw"]),
            (Key::SettingsDownloadsProxyProblemPortZero, &["raw"]),
            (Key::SettingsDownloadsProxyProblemPortNotNumber, &["raw"]),
            (Key::SettingsDownloadsProxyProblemRejected, &["raw"]),
        ];
        for lang in Lang::ALL {
            let catalog = Catalog::of(*lang);
            for (key, names) in expected {
                let mut found = placeholders(catalog.text(*key));
                for name in *names {
                    let at = found.iter().position(|item| item == name);
                    assert!(
                        at.is_some(),
                        "{} 的 {} 缺占位符 {{{name}}}：{}",
                        lang.tag(),
                        key.name(),
                        catalog.text(*key)
                    );
                    found.remove(at.expect("刚查过"));
                }
                assert!(
                    found.is_empty(),
                    "{} 的 {} 多出没人填的占位符 {found:?}",
                    lang.tag(),
                    key.name()
                );
            }
        }
    }

    /// **本段英文侧零 CJK、中文侧有汉字**（M477 把「英文界面整段中文」这条投诉的判据落在这里）。
    ///
    /// 抓得住：① 某条模板漏翻（英文侧抄了中文，或者中英两侧抄串——`chinese_catalog_is_actually_chinese`
    /// 只判「两侧不同」，一句中英混排也能过）；② 全角标点混进英文（`：` / `（）` 这些在英文句子里
    /// 很扎眼）。
    /// 抓不住：英文翻得地不地道（人看），也抓不住版式（英文更长，折行/截断靠截图）。
    #[test]
    fn the_download_templates_are_english_on_one_side_only() {
        let en = Catalog::of(Lang::En);
        let zh = Catalog::of(Lang::ZhCn);
        let mut checked = 0;
        for key in Key::ALL {
            if !key.name().starts_with("SettingsDownloads") {
                continue;
            }
            checked += 1;
            let english = en.text(*key);
            assert!(
                !english.chars().any(is_cjk),
                "{} 的英文里还有 CJK：{english}",
                key.name()
            );
            assert!(
                zh.text(*key).chars().any(is_cjk),
                "{} 的中文里一个汉字都没有（大概率是抄串了）：{}",
                key.name(),
                zh.text(*key)
            );
        }
        assert_eq!(
            checked, 34,
            "本组 34 条（Apply + M477 的 23 条 + M480 的 8 条 + M697 的 2 条）"
        );
    }

    /// CJK 判据（与 `crate::bridge::is_cjk` 同一口径的测试副本）。
    fn is_cjk(ch: char) -> bool {
        matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
    }

    /// 本组每条 key 的两侧占位符必须一致（`catalog::tests` 有一条全表版；这条只盯本组，
    /// 红的时候不用在全表 900+ 行里找）。
    #[test]
    fn the_group_placeholders_match_across_languages() {
        let en = Catalog::of(Lang::En);
        let zh = Catalog::of(Lang::ZhCn);
        let mut checked = 0;
        for key in Key::ALL {
            if !key.name().starts_with("SettingsDownloads") {
                continue;
            }
            checked += 1;
            let mut left = placeholders(en.text(*key));
            let mut right = placeholders(zh.text(*key));
            left.sort_unstable();
            right.sort_unstable();
            assert_eq!(left, right, "{}", key.name());
        }
        assert_eq!(
            checked, 34,
            "本组 34 条（Apply + M477 的 23 条 + M480 的 8 条 + M697 的 2 条）"
        );
    }
}
