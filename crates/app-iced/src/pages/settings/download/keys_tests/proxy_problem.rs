//! **M480 的 UI 侧守门**：代理问题那八条 core 码在设置页上怎么变成一句话。
//!
//! 从 `keys_tests.rs` 单开一个文件只为守 400 行硬线（那条文件在 M477 之后只剩 25 行余量）。
//!
//! 这一族守的是**第二跳**：「HTTP 代理」那一行的第二段是 `已回落到直连：{problem}`，而
//! `args["problem"]` 装的是 core 的**码**（`ProxyProblem::code()`）。于是那一格要靠 `keys::of`
//! 再翻一次，并且**认不出就画空**（契约 (a)）。三件事都在这里钉：
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | [`every_problem_code_paints_in_both_languages`] | 八条码里漏接一条（那一格画空 ⇒ 英文界面上「已回落到直连」后面什么都没有）／某条模板漏翻（英文侧出现汉字） |
//! | [`the_problem_sentence_names_the_address_it_came_with`] | `{raw}` 没被填（句子里留着 `{raw}`）／地址被写死成常量 |
//! | [`an_unrecognised_problem_code_paints_the_note_empty`] | core 加了码而这里没接线时，界面**画空**而不是把码或 `{problem}` 印出来 |

use super::*;

/// CJK 判据（与 `i18n` 的 `bridge::is_cjk` 同一口径的测试副本；本文件只用来断「英文那一格没汉字」）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 一行「HTTP 代理」+ 第二段：`note_key` 是那句框架，`args` 是 core 交的码与地址。
///
/// 形状与 presenter 真正交出来的那一份逐字段相同（`host/settings/download.rs` 的 `group()`）：
/// `problem` 是**码**、`raw` 是脱敏后的地址，其余一个字段都没有。
fn proxy_row(code: &str, address: &str) -> SettingGroupView {
    let row = SettingRowView::text("download.proxy_url", "", "", address)
        .keyed(
            SettingRowView::CODE_PROXY_URL_LABEL,
            SettingRowView::CODE_PROXY_URL_HINT,
        )
        .note(SettingRowView::CODE_PROXY_FALLBACK)
        .arg("problem", code)
        .arg("raw", address);
    SettingGroupView::new("download", "")
        .keyed(SettingRowView::CODE_GROUP_TITLE)
        .with(row)
}

/// 这一帧里那一段「说明 + 第二段」（渲染器把它们用 `\n` 拼成一格）。
fn hint_of(texts: &[String], needle: &str) -> String {
    texts
        .iter()
        .find(|text| text.contains(needle))
        .cloned()
        .unwrap_or_else(|| panic!("没画出含「{needle}」的那一格：{texts:?}"))
}

/// **八条码 × 两种语言**：每条都能翻出一句该语言的文案，且上屏的**没有**稳定码、没有生占位符。
///
/// 抓得住：① 表里漏接一条（`keys::of` 给 `None` ⇒ 第二段整段不出现 ⇒ 下面的 `contains` 红）；
/// ② 某条模板漏翻（英文侧出现汉字 ⇒ CJK 断言红）；③ 有人把码本身画出来（`contains(code)` 红）；
/// ④ 占位符没填（`{raw}` / `{problem}` 原样上屏 ⇒ "不许留占位符" 断言红）。
#[test]
fn every_problem_code_paints_in_both_languages() {
    let cases: [(&str, &str, &str); 8] = [
        (
            ProxyProblem::CODE_ADDRESS_EMPTY,
            "it is empty",
            "地址是空的",
        ),
        (
            ProxyProblem::CODE_SCHEME_UNSUPPORTED,
            "does not support that scheme",
            "不支持这种 scheme",
        ),
        (ProxyProblem::CODE_IPV6_UNCLOSED, "IPv6", "方括号没有闭合"),
        (
            ProxyProblem::CODE_HOST_MISSING,
            "host name is missing",
            "缺少主机名",
        ),
        (
            ProxyProblem::CODE_PORT_EMPTY,
            "the port is empty",
            "端口是空的",
        ),
        (
            ProxyProblem::CODE_PORT_ZERO,
            "port 0 is not a valid port",
            "端口 0 不是有效端口",
        ),
        (
            ProxyProblem::CODE_PORT_NOT_NUMBER,
            "not a number between 1 and 65535",
            "端口不是 1–65535",
        ),
        (
            ProxyProblem::CODE_REJECTED,
            "the way it is written is not accepted",
            "地址写法不被接受",
        ),
    ];
    for (code, english, chinese) in cases {
        let groups = [proxy_row(code, "http://127.0.0.1:99999")];

        let en = hint_of(
            &painted(&groups, Lang::En),
            "Fell back to a direct connection",
        );
        assert!(
            en.contains(english),
            "{code} 的英文模板没画出来（或漏接线）：{en}"
        );
        assert!(!en.chars().any(is_cjk), "{code} 的英文那一格还有中文：{en}");

        let zh = hint_of(&painted(&groups, Lang::ZhCn), "已回落到直连");
        assert!(zh.contains(chinese), "{code} 的中文模板没画出来：{zh}");

        for text in [&en, &zh] {
            assert!(!text.contains(code), "界面把稳定码印出来了：{text}");
            assert!(
                !text.contains('{') && !text.contains('}'),
                "界面上留着没填的占位符：{text}"
            );
        }
    }
}

/// **`{raw}` 那一格是 core 给的真地址**：换一个地址就换一句话，且带口令的地址已经脱敏。
///
/// 抓得住：① 第二段里没填地址（`{raw}` 原样上屏、或者那句只有「地址用不了」）；② 地址被写死；
/// ③ 脱敏在这一跳丢了（口令明文上屏）。
#[test]
fn the_problem_sentence_names_the_address_it_came_with() {
    let one = painted(
        &[proxy_row(
            ProxyProblem::CODE_PORT_NOT_NUMBER,
            "http://10.0.0.2:99999",
        )],
        Lang::En,
    );
    let two = painted(
        &[proxy_row(
            ProxyProblem::CODE_PORT_NOT_NUMBER,
            "http://127.0.0.1:8o80",
        )],
        Lang::En,
    );
    let first = hint_of(&one, "Fell back to a direct connection");
    let second = hint_of(&two, "Fell back to a direct connection");
    assert!(first.contains("http://10.0.0.2:99999"), "{first}");
    assert!(second.contains("http://127.0.0.1:8o80"), "{second}");
    assert_ne!(first, second, "两串地址必须画出两句不同的话");

    // 口令：core 在 `args["raw"]` 里已经打过星，UI 这一跳不许把它还原（它也无从还原）。
    let secret = hint_of(
        &painted(
            &[proxy_row(
                ProxyProblem::CODE_PORT_NOT_NUMBER,
                "http://user:***@127.0.0.1:99999",
            )],
            Lang::En,
        ),
        "Fell back to a direct connection",
    );
    assert!(secret.contains("user:***@"), "{secret}");
}

/// **认不出的问题码 ⇒ 那一格画空**（契约 (a)：不画码、不留 `{problem}`），主说明不受牵连。
///
/// 这正是「core 明天加了一条码、UI 忘了接线」那一刻的可见后果：界面上「已回落到直连」整段消失，
/// 而静态说明照常。
#[test]
fn an_unrecognised_problem_code_paints_the_note_empty() {
    let groups = [proxy_row(
        "download.proxy.problem.future_shape",
        "http://127.0.0.1:99999",
    )];
    let texts = painted(&groups, Lang::En);
    let hint = hint_of(&texts, "Only used in manual mode");
    assert!(
        !hint.contains("Fell back to a direct connection"),
        "认不出的码必须画空，不许画半句：{hint}"
    );
    assert!(
        !hint.contains("future_shape") && !hint.contains('{'),
        "既不画码也不留占位符：{hint}"
    );
    assert!(
        !texts.iter().any(|text| text.contains("future_shape")),
        "整个控件树里都不许出现那条码：{texts:?}"
    );
    // 主说明还在（第二段画空 ≠ 整行消失）。
    assert!(hint.contains("proxy"), "{hint}");
}

/// 缺 `args["problem"]`（老快照 / 半截数据）同样画空，而不是画 `{problem}`。
#[test]
fn a_missing_problem_code_paints_the_note_empty_too() {
    let row = SettingRowView::text("download.proxy_url", "", "", "http://127.0.0.1:99999")
        .keyed(
            SettingRowView::CODE_PROXY_URL_LABEL,
            SettingRowView::CODE_PROXY_URL_HINT,
        )
        .note(SettingRowView::CODE_PROXY_FALLBACK)
        .arg("raw", "http://127.0.0.1:99999");
    let group = SettingGroupView::new("download", "")
        .keyed(SettingRowView::CODE_GROUP_TITLE)
        .with(row);
    let texts = painted(std::slice::from_ref(&group), Lang::En);
    let hint = hint_of(&texts, "Only used in manual mode");
    assert!(!hint.contains("Fell back to a direct connection"), "{hint}");
    assert!(!hint.contains('{'), "{hint}");
}
