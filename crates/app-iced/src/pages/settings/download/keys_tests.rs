//! 设置页「下载与镜像」段的**键化**守门（M477，UI 侧）。
//!
//! ## 这一组守的是什么
//!
//! 用户可见缺陷：切到英文界面之后，这一段整段还是中文。修法有两半——**求值**（`keys.rs`：稳定码
//! → 目录 `Key` → 带 `args` 的句子）与**接线**（`rows.rs`：渲染器真的用了它）。只断前者，把
//! `rows.rs` 里的 `keys::label(..)` 换回 `item.label.clone()` 仍然全绿；所以这里的核心用例顺着
//! **真控件树**把画出去的字读回来（`marker::painted`，范式同 `app/view/toast/tests.rs`）。
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`every_code_in_the_table_has_translations`] | 接线表里每条码在两套语言里都能求出一句**非码**的文案；presenter 那 28 条 `CODE_*` 全在表里 | 反方向：presenter 明天新增一条码而忘了加行（那条会退回 prose；迁移行的 prose 为空 ⇒ **画空**，由下面那条钉住） |
//! | [`the_row_text_follows_the_interface_language`] | 同一组行在 `Lang::En` 下画英文、`Lang::ZhCn` 下画中文（**从控件树读回**） | 译文翻得对不对 |
//! | [`two_sets_of_args_paint_two_different_sentences`] | 同一个 `description_key` 换一个 `args` 值就换一句话——「模板进目录会说谎」这条反对意见的反证 | presenter 有没有把真值填进来（`unlucky-presenter` 侧的用例管） |
//! | [`an_unknown_code_falls_back_to_the_plain_text`] | **未迁移的行**（手写 prose）遇到表里没有的码 ⇒ 画那句 prose，不画 `⟪missing⟫` | 这条**走不到**「迁移行漏接线」那个场景（它的 prose 是手写的） |
//! | [`an_unrecognised_code_on_a_migrated_row_paints_nothing`] | **迁移的行**（`.keyed()`，prose 空）遇到表里没有的码 ⇒ 那一格**画空**（不画码、不画 `⟪missing⟫`）——「漏接线」的可见后果有人守着 | `rows.rs` 忘了调 `keys::label`（迁移行的 prose 本来就是空，画出来也是空；那一半靠上一条） |
//! | [`the_templates_only_use_the_shared_arg_names`] | 目录模板里的占位符全在 `SettingRowView::ARG_NAMES`（两侧共享的那一份）里，外加 UI 自己求的 `current` | 参数的值对不对 |
//!
//! 像素层面的折行 / 截断（英文普遍比中文长）**不在**这里：那是截图的事，
//! `DevDocs/artifacts/settingskey/` 那两张图守。

use std::collections::BTreeSet;

use unlucky_core::download::proxy::ProxyProblem;
use unlucky_design::color::SchemeFlavor;
use unlucky_design::typography::Platform;
use unlucky_i18n::catalog::placeholders;
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{SettingGroupView, SettingRowView};

use crate::theme::{Families, Ui};

use super::super::demo_groups;
use super::{body, keys, marker};
use crate::pages::settings::States;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 一份「像 presenter 会交过来的」快照：**带 key 与 args**，prose 落成码本身。
///
/// 为什么自己搭：presenter 的 `group()` 要 `HostEnv`（读盘）且不在公开面上（`host::settings` 是私有
/// 模块）。本文件守的是**渲染器**那一半；两半的契约由 `SettingRowView::CODE_*` / `ARG_NAMES` 那几条
/// 共享常量扣在一起，`every_code_in_the_table_has_translations` 逐个查。
fn snapshot(raw: &str, note: bool) -> Vec<SettingGroupView> {
    // 出厂值现取 core 的常量：这条夹具模拟的是 presenter 发过来的那一行，值不许自己写一份。
    let factory = unlucky_core::download::config::DEFAULT_MAX_CONCURRENCY.to_string();
    let mut concurrency = SettingRowView::choice(
        "download.concurrency",
        SettingRowView::CODE_CONCURRENCY_LABEL,
        SettingRowView::CODE_CONCURRENCY_HINT,
        &["4", "8", "16", "32", "64"],
        2,
    )
    .keyed(
        SettingRowView::CODE_CONCURRENCY_LABEL,
        SettingRowView::CODE_CONCURRENCY_HINT,
    )
    .arg("factory", factory)
    .arg("max", "64");
    if note {
        concurrency = concurrency
            .note(SettingRowView::CODE_APPLIED_FACTORY)
            .arg("raw", raw);
    }
    let gh = SettingRowView::text(
        "download.gh_proxy",
        SettingRowView::CODE_GH_PROXY_LABEL,
        SettingRowView::CODE_GH_PROXY_HINT,
        "",
    )
    .keyed(
        SettingRowView::CODE_GH_PROXY_LABEL,
        SettingRowView::CODE_GH_PROXY_HINT,
    )
    .arg("state", SettingRowView::CODE_GH_STATE_PREFIX)
    .arg("prefix", "https://gh.example/");
    vec![
        SettingGroupView::new("download", SettingRowView::CODE_GROUP_TITLE)
            .keyed(SettingRowView::CODE_GROUP_TITLE)
            .with(concurrency)
            .with(gh),
    ]
}

/// 用给定语言画一次本组，把控件树里画出去的字读回来。
fn painted(groups: &[SettingGroupView], lang: Lang) -> Vec<String> {
    let ui = Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES);
    let states = States {
        appearance: None,
        groups: demo_groups(),
        settings: groups,
    };
    let element = body(&ui, states, lang, None).expect("有快照就必须画真控件");
    marker::painted(&element)
}

/// 接线表必须**覆盖 presenter 的每一条码**，且两套语言里都求得出非码的文案。
///
/// 抓得住：① 表里漏一条（那条退回 prose；迁移行的 prose 为空 ⇒ **画空**，后果由下一条用例钉住）；
/// ② 目录里漏一条译文（`render` 会给出
/// `⟪missing:…⟫`）；③ 码被改名了而表没跟（同一处红）；④ presenter 新增一条 `CODE_*` 却没人接线。
/// 抓不住：译文翻得好不好（人看）。
#[test]
fn every_code_in_the_table_has_translations() {
    // presenter 那 28 条码：逐个都在表里。`ARG_NAMES` 顺便证明契约常量取得到（跨 crate 关联常量）。
    let declared = [
        SettingRowView::CODE_GROUP_TITLE,
        SettingRowView::CODE_CONCURRENCY_LABEL,
        SettingRowView::CODE_CONCURRENCY_HINT,
        SettingRowView::CODE_RETRY_LABEL,
        SettingRowView::CODE_RETRY_HINT,
        SettingRowView::CODE_REGION_LABEL,
        SettingRowView::CODE_REGION_HINT,
        SettingRowView::CODE_MIRROR_LABEL,
        SettingRowView::CODE_MIRROR_HINT,
        SettingRowView::CODE_PROXY_MODE_LABEL,
        SettingRowView::CODE_PROXY_MODE_HINT,
        SettingRowView::CODE_PROXY_URL_LABEL,
        SettingRowView::CODE_PROXY_URL_HINT,
        SettingRowView::CODE_PROXY_FALLBACK,
        SettingRowView::CODE_GH_PROXY_LABEL,
        SettingRowView::CODE_GH_PROXY_HINT,
        SettingRowView::CODE_GH_STATE_BUILTIN,
        SettingRowView::CODE_GH_STATE_OFF,
        SettingRowView::CODE_GH_STATE_PREFIX,
        SettingRowView::CODE_DETECT_REGION_LABEL,
        SettingRowView::CODE_DETECT_REGION_HINT,
        SettingRowView::CODE_APPLIED_FACTORY,
        SettingRowView::CODE_APPLIED_EFFECTIVE,
        SettingRowView::CODE_PREFETCH_LABEL,
        SettingRowView::CODE_PREFETCH_HINT,
        // M735：CurseForge API Key 行
        SettingRowView::CODE_CF_KEY_LABEL,
        SettingRowView::CODE_CF_KEY_MISSING,
        SettingRowView::CODE_CF_KEY_SAVED,
    ];
    assert_eq!(declared.len(), 28, "本段 28 条码");
    // M480：表里另外还有 core 的八条**问题码**（`ProxyProblem::CODE_*`，presenter 只透传）。
    let proxy_codes = [
        ProxyProblem::CODE_ADDRESS_EMPTY,
        ProxyProblem::CODE_SCHEME_UNSUPPORTED,
        ProxyProblem::CODE_IPV6_UNCLOSED,
        ProxyProblem::CODE_HOST_MISSING,
        ProxyProblem::CODE_PORT_EMPTY,
        ProxyProblem::CODE_PORT_ZERO,
        ProxyProblem::CODE_PORT_NOT_NUMBER,
        ProxyProblem::CODE_REJECTED,
    ];
    assert_eq!(
        keys::TABLE.len(),
        declared.len() + proxy_codes.len(),
        "接线表 = presenter 的 28 条 + core 的 8 条问题码"
    );
    for code in declared.into_iter().chain(proxy_codes) {
        assert!(keys::of(code).is_some(), "{code} 不在接线表里");
    }

    for lang in Lang::ALL {
        let catalog = Catalog::of(*lang);
        for &(code, key) in keys::TABLE {
            let text = catalog.text(key);
            assert_ne!(text, code, "{} 的 {code} 画出来还是码本身", lang.tag());
            assert!(
                !text.starts_with('⟪'),
                "{} 的 {code} 缺译：{text}",
                lang.tag()
            );
        }
    }
}

/// 模板里的占位符只许用**共享白名单**里的名字（外加 UI 自己求的 `current`）。
///
/// 抓得住：模板写 `{raww}` 而 presenter 发 `raw`（界面上会留一个 `{raww}`）；也抓得住有人往模板里
/// 塞了一个没人填的占位符。
/// 抓不住：presenter 那边真的填了（`unlucky-presenter` 侧的用例断言它发出的键名在白名单里）。
#[test]
fn the_templates_only_use_the_shared_arg_names() {
    let allowed: BTreeSet<&str> = SettingRowView::ARG_NAMES
        .iter()
        .copied()
        .chain(["current"])
        .collect();
    for lang in Lang::ALL {
        let catalog = Catalog::of(*lang);
        for &(code, key) in keys::TABLE {
            for name in placeholders(catalog.text(key)) {
                assert!(
                    allowed.contains(name),
                    "{} 的 {code} 用了白名单外的占位符 {{{name}}}",
                    lang.tag()
                );
            }
        }
    }
}

/// **主用例**：同一组行，`Lang::En` 画英文、`Lang::ZhCn` 画中文——从真控件树读回。
///
/// 变异证明：把 `rows.rs` 的 `keys::label(catalog, item)` 换回 `item.label.clone()`
/// （= 兜底 prose = 稳定码），两条断言的英文/中文都不会出现 ⇒ 本用例红。
#[test]
fn the_row_text_follows_the_interface_language() {
    let groups = snapshot("9999", true);
    let english = painted(&groups, Lang::En);
    let chinese = painted(&groups, Lang::ZhCn);

    // 标题：两套语言的原文（目录里的那两条）。
    assert!(
        english.iter().any(|text| text == "Concurrency"),
        "英文界面里没有英文标题：{english:?}"
    );
    assert!(
        chinese.iter().any(|text| text == "并发数"),
        "中文界面里没有中文标题：{chinese:?}"
    );
    // 说明（带 args 的那句）：中英各自成形，且都带着 **args 里的值**（出厂值 / 64 / 9999）。
    let en_hint = english
        .iter()
        .find(|text| text.contains("files download at once"))
        .unwrap_or_else(|| panic!("英文说明没画出来：{english:?}"));
    let factory = unlucky_core::download::config::DEFAULT_MAX_CONCURRENCY.to_string();
    assert!(
        en_hint.contains(&format!("factory {factory}")) && en_hint.contains("1–64"),
        "{en_hint}"
    );
    let zh_hint = chinese
        .iter()
        .find(|text| text.contains("同时下载的文件数"))
        .unwrap_or_else(|| panic!("中文说明没画出来：{chinese:?}"));
    assert!(
        zh_hint.contains(&format!("出厂 {factory}")) && zh_hint.contains("1~64"),
        "{zh_hint}"
    );

    // 中文界面上**不许**出现英文那句的拼接残渣，反之亦然（抄串的最直观形态）。
    assert!(!chinese
        .iter()
        .any(|text| text.contains("files download at once")));
    assert!(!english.iter().any(|text| text.contains("同时下载的文件数")));

    // 断两段结构：说明里那条结论自成一行（`\n` 分隔）。
    assert!(
        en_hint.contains(&format!(
            "Raw value 9999 took effect as the factory {factory}"
        )),
        "第二段没画出来：{en_hint:?}"
    );
    // gh-proxy 那一行：`{current}` 是**两跳**（档位码 → 档位短句 → 整句）。
    let gh = english
        .iter()
        .find(|text| text.contains("currently in effect"))
        .unwrap_or_else(|| panic!("gh-proxy 说明没画出来：{english:?}"));
    assert!(
        gh.contains("overridden to https://gh.example/"),
        "覆盖档没填进句子：{gh}"
    );
}

/// **反证**：同一个 `description_key`，换一个 `args` 值就换一句**不同的话**。
///
/// 这条是 `catalog/settings/download.rs` 模块头那条反对意见（「把数字搬进静态目录只会再长出一份会
/// 说谎的文案」）的正面回答：模板进目录、值走 args ⇒ 目录里没有数字，句子跟着文件里的值变。
///
/// 抓得住：① `raw` 被拍平成常量（两句话会一样）；② 渲染器忽略了 args（同上）；③ `note_key` 没被画
/// 出来（两句都只剩说明，`raw` 一个字都不出现）。
#[test]
fn two_sets_of_args_paint_two_different_sentences() {
    let a = painted(&snapshot("9999", true), Lang::En);
    let b = painted(&snapshot("auto", true), Lang::En);
    let sentence = |texts: &[String]| {
        texts
            .iter()
            .find(|text| text.contains("took effect"))
            .cloned()
            .unwrap_or_else(|| panic!("没有结论那一句：{texts:?}"))
    };
    let first = sentence(&a);
    let second = sentence(&b);
    assert_ne!(first, second, "两套 args 画出了同一句话");
    assert!(first.contains("9999"), "{first}");
    assert!(second.contains("auto"), "{second}");

    // 没有第二段时（`note_key = None`）那半句不许出现——否则它就是常量而不是判决。
    let plain = painted(&snapshot("9999", false), Lang::En);
    assert!(
        !plain.iter().any(|text| text.contains("took effect")),
        "没有差异就不该有结论句：{plain:?}"
    );
    assert!(
        plain
            .iter()
            .any(|text| text.contains("files download at once")),
        "说明本身仍要在：{plain:?}"
    );
}

/// **未迁移的行**（prose 是真散文）遇到表里没有的码 ⇒ 退回 **prose**，不画 `⟪missing⟫`。
///
/// 抓得住：兜底通道被删掉（改成画 `⟪missing:x⟫`、或改成画稳定码）——两条断言都会红。
/// 抓不住：**迁移行的漏接线**（迁移行的 prose 是空串，这条用例手写的 prose 走不到那个场景；
/// 那件事由 `an_unrecognised_code_on_a_migrated_row_paints_nothing` 守）。
#[test]
fn an_unknown_code_falls_back_to_the_plain_text() {
    // 这条路径的输入是**未迁移的段 / 老快照**：prose 是真散文，key 认不出 ⇒ 照旧画 prose。
    // 这里**不能**用 `.keyed()`：它按契约 (a) 清空 prose（那是迁移后行的规则），而老数据的形状是
    // 「prose 有、key 有但不认识」——直接填字段才是那个形状。
    let mut unknown =
        SettingRowView::text("download.proxy_url", "手写的兜底文案", "手写的兜底说明", "");
    unknown.label_key = Some("future.code.here".to_string());
    unknown.description_key = Some("future.code.hint".to_string());
    let mut group = SettingGroupView::new("download", "手写的段标题").with(unknown);
    group.title_key = Some("future.code.title".to_string());
    let texts = painted(std::slice::from_ref(&group), Lang::En);

    assert!(
        texts.iter().any(|text| text == "手写的兜底文案"),
        "认不出的码必须退回 prose：{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.starts_with('⟪')),
        "不许画 `⟪missing⟫`（那是缺译诊断的形状，不是兜底）：{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.is_empty()),
        "更不许画空白行：{texts:?}"
    );
}

/// **迁移后的行**（`.keyed()`，prose 空）遇到表里没有的码 ⇒ 那一格**画空**，不画码。
///
/// 这条是 `keys.rs` 模块头「认不出会怎样：**画空，不是画码**」那句的可执行版本，也是契约 (a) 的
/// 代价唯一有人看着的地方：迁移行的 prose 是空串，`of()` 返回 `None` 时那一格没有任何东西可画。
///
/// 抓得住：① 有人「为了好查」把认不出的码画出来（`render` 里 `of(code?)` 换成
/// `Some(code.to_string())` 那一类兜底），或者改成画 `⟪missing:…⟫`——`assert_eq!` 的整表比对
/// 与随后那条「不许 `⟪`」断言都会红；② 每行少画/多画一格（两格 = 标题 + 说明）。
/// 抓不住：`rows.rs` 忘了调 `keys::label`——迁移行的 prose 本来就是空串，漏调画出来也是空。
/// 那一半由 `the_row_text_follows_the_interface_language` 管（它断的是**认识的**码画出了译文）。
#[test]
fn an_unrecognised_code_on_a_migrated_row_paints_nothing() {
    // `.keyed()` 就是迁移后行的构造方式：它把 prose 清空（契约 (a)），只剩 key + args。
    let migrated = SettingRowView::text(
        "download.proxy_url",
        SettingRowView::CODE_PROXY_URL_LABEL,
        SettingRowView::CODE_PROXY_URL_HINT,
        "",
    )
    .keyed("future.code.here", "future.code.hint");
    let group = SettingGroupView::new("download", "").keyed("future.code.title");
    let texts = painted(std::slice::from_ref(&group.with(migrated)), Lang::En);

    assert_eq!(
        texts,
        vec![String::new(), String::new()],
        "迁移行认不出码时必须画空（两格 = 标题 + 说明）：{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.starts_with('⟪')),
        "不许画 `⟪missing⟫`（那是缺译诊断的形状）：{texts:?}"
    );
}

/// 没 key 的行（老快照）照旧画 prose，一个字都不变——向后兼容那半边。
#[test]
fn a_row_without_keys_keeps_its_plain_text() {
    let old = SettingRowView::choice(
        "download.concurrency",
        "并发数",
        "同时下载的文件数",
        &["4"],
        0,
    );
    let group = SettingGroupView::new("download", "下载与镜像").with(old);
    let texts = painted(std::slice::from_ref(&group), Lang::En);
    assert!(texts.iter().any(|text| text == "并发数"), "{texts:?}");
    assert!(
        texts.iter().any(|text| text == "同时下载的文件数"),
        "{texts:?}"
    );
}

// M735：命名空间判据单开一格（`keys_tests.rs` 已贴 400 行；本组今天有两个域：
// 下载段 `SettingsDownloads*` 与 CurseForge Key 行 `SettingsOnline*`）。
#[path = "keys_tests/online_namespace.rs"]
mod online_namespace;

// M735：凭据行的控件树断言（标题 / 两档状态说明真的进了树；值那一格永远是空的）。
#[path = "keys_tests/secret_row.rs"]
mod secret_row;

#[path = "keys_tests/proxy_problem.rs"]
mod proxy_problem;
