//! M687：启动联网失败三码的**中文逐字渲染** + 「失败 Toast 画中文、不画码」端到端。
//!
//! ## 为什么需要这一条
//!
//! presenter 侧只断言 `code` 与 `args`（那个 crate 不依赖 i18n）；「码经**生产接线**接进目录之后
//! 画出来的中文对不对」必须在这里验：`keys::of` 是 UI 侧唯一的码 → `Key` 落点，
//! `Catalog::of(Lang::ZhCn).render` 渲染后与 [`CASES`] 逐字比较。**对调 versions/update 的
//! `Key` 会在这里红**——只匹配码的用例看不出来。
//!
//! ## 判据
//!
//! 1. 逐字夹具的码集合 == [`STARTUP_NET_REASON_CODES`]（新增码没给原句 ⇒ 红）；
//! 2. 每条码的中文渲染 == 夹具句子；英文渲染没有 CJK、没有残留占位符；
//! 3. **端到端**：`Toast::keyed` 的 `text` 是码本身，但经 `wording_of` 画出来是中文句——不是码。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    STARTUP_NET_BOTH_CODE, STARTUP_NET_REASON_CODES, STARTUP_NET_UPDATE_CODE,
    STARTUP_NET_VERSIONS_CODE,
};
use unlucky_presenter::toast::{Toast, ToastKind};

use super::super::{keys, wording_of};

type Case = (&'static str, &'static str);

const CASES: &[Case] = &[
    (
        STARTUP_NET_VERSIONS_CODE,
        "启动联网检查未完成：版本清单没取到。界面照常可用；重试请在「版本管理」页点「刷新」",
    ),
    (
        STARTUP_NET_UPDATE_CODE,
        "启动联网检查未完成：自更新检查没跑完。界面照常可用；重试请在设置 → 更新里点「立即检查」",
    ),
    (
        STARTUP_NET_BOTH_CODE,
        "启动联网检查未完成：版本清单没取到，自更新检查也没跑完。界面照常可用；重试请在「版本管理」页点「刷新」，或在设置 → 更新里点「立即检查」",
    ),
];

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

#[test]
fn every_startup_net_code_renders_the_zh_sentence_verbatim() {
    let mut covered: Vec<&str> = CASES.iter().map(|(code, _)| *code).collect();
    let mut expected: Vec<&str> = STARTUP_NET_REASON_CODES.to_vec();
    covered.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        covered, expected,
        "逐字夹具必须覆盖 `dto::STARTUP_NET_REASON_CODES`（新增码先给原句，再谈接线）"
    );

    for (code, sentence) in CASES {
        let key =
            keys::of(code).unwrap_or_else(|| panic!("{code} 在接线表里没有落点 ⇒ 只会画出码本身"));
        let rendered = Catalog::of(Lang::ZhCn).render(key, &[]);
        assert_eq!(&rendered, sentence, "{code} 的中文渲染必须逐字等于夹具句子");
    }
}

#[test]
fn every_startup_net_code_renders_english_without_leftover_placeholders() {
    for (code, _) in CASES {
        let key = keys::of(code).expect("接线表落点");
        let rendered = Catalog::of(Lang::En).render(key, &[]);
        assert!(
            !rendered.contains('{'),
            "{code} 的英文渲染残留占位符：{rendered:?}"
        );
        assert!(
            !has_cjk(&rendered),
            "{code} 的英文渲染仍含 CJK：{rendered:?}"
        );
    }
}

/// **端到端**：启动联网失败 Toast 的 `text` 是码本身，画出来必须是中文句（不是码）。
#[test]
fn startup_net_failure_toasts_are_drawn_as_chinese_not_the_code() {
    for (code, sentence) in CASES {
        let toast = Toast::keyed(ToastKind::Warn, code, Vec::new());
        assert_eq!(toast.text, *code, "text 应落码本身");
        let drawn = wording_of(Catalog::of(Lang::ZhCn), &toast);
        assert_eq!(&drawn, sentence, "{code} 经 Toast 画出的中文必须逐字命中");
        assert!(
            !drawn.contains(code),
            "稳定码不许上屏（那是兜底 text，不是文案）：{drawn}"
        );
    }
}
