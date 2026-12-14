//! M480 的守门：`ProxyProblem`（**码 + args**）与 prose 通道的逐字不变。
//!
//! 从 `proxy/tests.rs` 单开一个文件只为守 400 行硬线（那条文件在 M295 之后只剩 130 行余量）。
//! 两侧的判据分得很清：`proxy/tests.rs` 守「判定本身对不对」，这里守「结论怎么交给宿主」——
//! 码是 UI 查表的键、args 是上屏文本、prose 是 CLI 那一句（老口径，一字不许动）。

use crate::download::proxy::{ProxyProblem, ProxySetting};

/// CJK 判据（与 `i18n` 的 `bridge::is_cjk` 同一口径的测试副本）：`args` 里一个汉字都不许有。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// **M480：每个失败形状都有自己的码，`args` 里零 CJK，prose 一字未改。**
///
/// 这一条同时钉三件事：
///
/// | 断的东西 | 抓得住的坏法 |
/// |---|---|
/// | `code()` | 所有形状塞进同一个 `unusable` 码（那时 `{why}` 只能以中文散文过边界 ⇒ 英文界面漏中文，本 mission 要治的病） |
/// | `arg("raw")` = 原文 | 地址没进 args（界面上看不出是哪个地址用不了）、或者进了个脱敏坏掉的版本 |
/// | `prose()` 逐字 | **`problem()` 的口径被顺手改了**——CLI 与老调用方读的就是这一句（任务书明令「一字不改」） |
///
/// 表格的第三列是 M480 **之前**的原文（逐字抄自 base 上 `proxy.rs` 的那两个 `format!`）：
/// prose 通道的证据就是「这一列今天仍然逐字相等」。
#[test]
fn every_failure_shape_has_its_own_code_and_the_prose_is_untouched() {
    let cases: [(&str, &str, &str); 7] = [
        (
            "http://127.0.0.1:99999",
            ProxyProblem::CODE_PORT_NOT_NUMBER,
            "代理地址用不了（http://127.0.0.1:99999）：端口 99999 不是 1–65535 之间的数字",
        ),
        (
            "http://127.0.0.1:0",
            ProxyProblem::CODE_PORT_ZERO,
            "代理地址用不了（http://127.0.0.1:0）：端口 0 不是有效端口（要 1–65535）",
        ),
        (
            "http://127.0.0.1:",
            ProxyProblem::CODE_PORT_EMPTY,
            "代理地址用不了（http://127.0.0.1:）：端口是空的（`host:` 后面没有数字）",
        ),
        (
            "http://:7890",
            ProxyProblem::CODE_HOST_MISSING,
            "代理地址用不了（http://:7890）：缺少主机名（`host` 是空的）",
        ),
        (
            "socks5://127.0.0.1:1080",
            ProxyProblem::CODE_SCHEME_UNSUPPORTED,
            "代理地址用不了（socks5://127.0.0.1:1080）：本构建不支持 socks5 代理（只支持 http / https）",
        ),
        (
            "http://[::1:8080",
            ProxyProblem::CODE_IPV6_UNCLOSED,
            "代理地址用不了（http://[::1:8080）：IPv6 地址的方括号没有闭合",
        ),
        // 空白地址：`from_raw` 会把它翻成 `System`，所以这种 `Manual` 只能手拼（同 `proxy/tests.rs`）。
        (
            "   ",
            ProxyProblem::CODE_ADDRESS_EMPTY,
            "代理地址用不了（   ）：地址是空的（manual 档要填 `http://host:port`）",
        ),
    ];
    for (url, code, prose) in cases {
        let setting = ProxySetting::Manual {
            url: url.to_string(),
        };
        let problem = setting
            .problem_detail()
            .unwrap_or_else(|| panic!("{url} 必须被判为用不了"));
        assert_eq!(problem.code(), code, "{url} 走错了模板");
        assert_eq!(
            problem.arg("raw"),
            Some(url),
            "{url}：地址必须原样（脱敏后）进 args"
        );
        // prose 通道：一字不改（`problem()` 与 `prose()` 是同一句，不是两条路）。
        assert_eq!(problem.prose(), prose, "{url} 的 prose 被改了");
        assert_eq!(
            setting.problem().as_deref(),
            Some(prose),
            "{url}：`problem()` 与 `problem_detail().prose()` 必须是同一句"
        );
        // args 是**上屏文本**，它过边界进英文目录：一个汉字都不许有。
        for (name, value) in problem.args() {
            assert!(
                !value.chars().any(is_cjk),
                "{url} 的 args[{name}] 里还有中文：{value}"
            );
        }
        // 码本身也是 ASCII（UI 侧拿它当键查表）。
        assert!(!problem.code().chars().any(is_cjk), "{}", problem.code());
    }
}

/// **同一个码、两套 args**：换个端口 / 换个主机 ⇒ 码不变、`{raw}` 变（「码说的是病，args 说的是这台机器」）。
///
/// 抓得住：把地址抄成常量（两个不同的地址会渲染成同一句话）。
#[test]
fn the_same_code_carries_different_args_for_different_addresses() {
    let one = ProxySetting::Manual {
        url: "http://127.0.0.1:99999".to_string(),
    }
    .problem_detail()
    .expect("端口越界");
    let two = ProxySetting::Manual {
        url: "http://10.0.0.2:8o80".to_string(),
    }
    .problem_detail()
    .expect("端口不是数字");
    assert_eq!(one.code(), two.code(), "同一类病 ⇒ 同一个码");
    assert_ne!(
        one.arg("raw"),
        two.arg("raw"),
        "两串地址必须各进各的 args（否则界面上是同一句话）"
    );

    // 端口换了、形状没换：码还是那一个。
    let three = ProxySetting::Manual {
        url: "http://127.0.0.1:70000".to_string(),
    }
    .problem_detail()
    .expect("端口越界");
    assert_eq!(one.code(), three.code());
    assert_ne!(one.arg("raw"), three.arg("raw"));

    // 形状换了 ⇒ 码必须换（端口越界 vs 端口 0 是两句话）。
    let zero = ProxySetting::Manual {
        url: "http://127.0.0.1:0".to_string(),
    }
    .problem_detail()
    .expect("端口 0");
    assert_ne!(one.code(), zero.code(), "两种形状不许共用一个码");
}

/// **validate 放行、reqwest 不认**的那一类（带空格的串）也有自己的码。
///
/// 为什么单独一条：这一支是 `validate` 之后才发生的，也就是「码不是从 validate 的表里挑出来的」
/// 唯一一处——漏了它，GUI 上这一类会既没有码也没有句子（画空）。
#[test]
fn the_reqwest_only_rejection_has_its_own_code_too() {
    let setting = ProxySetting::Manual {
        url: "not a url".to_string(),
    };
    let problem = setting
        .problem_detail()
        .expect("带空格的串 reqwest 不认（validate 自己判不出来）");
    assert_eq!(problem.code(), ProxyProblem::CODE_REJECTED);
    assert_eq!(problem.arg("raw"), Some("not a url"));
    // prose 的骨架仍是 M480 之前那一句（前缀 + 「地址写法不被接受（…）」）。
    let prose = problem.prose();
    assert!(
        prose.starts_with("代理地址用不了（not a url）：地址写法不被接受（"),
        "{prose}"
    );
    assert!(
        prose.chars().any(is_cjk),
        "prose 是中文通道（CLI 用），这里必须还是中文：{prose}"
    );
}

/// 合规地址 / 另外两档 ⇒ **没有问题**（`problem_detail()` 也是 `None`，GUI 不会挂假警告）。
#[test]
fn a_usable_address_has_no_problem_detail() {
    for ok in [
        "http://127.0.0.1:7890",
        "127.0.0.1:7890",
        "http://[::1]:8080",
    ] {
        assert!(
            ProxySetting::Manual {
                url: ok.to_string()
            }
            .problem_detail()
            .is_none(),
            "{ok} 不该有问题"
        );
    }
    assert!(ProxySetting::Direct.problem_detail().is_none());
    assert!(ProxySetting::System.problem_detail().is_none());
}
