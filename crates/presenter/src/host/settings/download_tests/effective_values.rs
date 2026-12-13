//! 「**行上画的是生效值**」的两条：越界原值要写明，合规原值不许冒出那句话（P3-5 主用例 + 反例）。
//!
//! M531：从 `download_tests.rs` 搬出只为守 400 行硬线（与 `selection_and_proxy.rs` 同一理由），
//! 两条用例的属性、断言与正文一字未改；改什么去哪找见 `download_tests.rs` 文件头那张表。

use super::*;

/// **P3-5 主用例**：文件里是坏值 9999，行上画的是引擎真在用的出厂值，并把原值写明白。
///
/// 抓得住：① 宿主把文件值当生效值画（改回 `int(env, ..)`）⇒ 选中的 chip 变成 `9999`，红；
/// ② 那句「原值 9999 已按出厂 {factory} 生效」被删掉或写成常量 ⇒ 文案断言红；
/// ③ core 的回落口径被改成「夹到边界 64」⇒ 选中项变成 64，红。
/// 抓不住：界面上这行是否真的画出来（那是 `pages/settings/download.rs` 的 body 与截图的事），
/// 也抓不住用户是否看得懂那句话。
#[test]
fn an_out_of_range_file_value_shows_the_engine_value_and_names_the_raw_one() {
    let (dir, env) = env_with(
        "concurrency",
        serde_json::json!({ "download": { "concurrency": 9999 } }),
    );

    let group = group(&env);
    let concurrency = row(&group, unlucky_core::download::config::KEY_CONCURRENCY);

    assert_eq!(
        group.id, "download",
        "设置页按这个 id 找组（app-iced `pages/settings/download.rs` 的 GROUP_ID）；改名会静默退回演示行"
    );
    let factory = DEFAULT_MAX_CONCURRENCY.to_string();
    assert_eq!(
        chosen(concurrency),
        factory,
        "行上画的必须是引擎生效值（出厂 {factory}），不是文件里的 9999"
    );
    // M477：结论句是**码 + 数**（句子在目录里，中英各一份）。presenter 这层只证明「哪条模板、
    // 填了哪几个值」——所以这里断码与参数，不断那串中文（它已经不在这一层了）。
    assert_eq!(
        note_code(concurrency),
        Some(SettingRowView::CODE_APPLIED_FACTORY),
        "原值越界 ⇒ 走「按出厂生效」那条模板"
    );
    assert_eq!(arg(concurrency, "raw"), "9999", "原值必须现读");
    assert_eq!(
        arg(concurrency, "factory"),
        DEFAULT_MAX_CONCURRENCY.to_string(),
        "出厂值现取 core 的常量"
    );
    // P2-2 那条排版约定还在：结论**自成一段**（现在由 `note_key` 承担，UI 用换行拼第二段）；
    // 迁移后的行 prose 通道空着（契约 (a)）。
    assert!(concurrency.description.is_empty(), "prose 必须留空");
    assert_eq!(
        concurrency.description_key.as_deref(),
        Some(SettingRowView::CODE_CONCURRENCY_HINT)
    );
    assert_eq!(arg(concurrency, "max"), MAX_CONCURRENCY.to_string());
    assert_eq!(
        tuning_of(&env).max_concurrency,
        DEFAULT_MAX_CONCURRENCY,
        "同一份文件经 core 的翻译层也必须是出厂值（两处口径不许漂）"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// 文件里写的就是生效值 ⇒ **不许**冒出「原值 …」那句话（否则它是常量而不是判决）。
///
/// 抓得住：`applied_note` 不管三七二十一都返回 `Some`（把那句话变成装饰）。
/// 抓不住：句子出现的**位置**（埋在哪一段文案里）。
#[test]
fn a_file_value_that_matches_the_engine_value_gets_no_note() {
    let (dir, env) = env_with(
        "in-range",
        serde_json::json!({ "download": { "concurrency": 2, "retry_limit": 5 } }),
    );

    let group = group(&env);
    let concurrency = row(&group, unlucky_core::download::config::KEY_CONCURRENCY);
    let retry = row(&group, unlucky_core::download::config::KEY_RETRY_LIMIT);

    assert_eq!(chosen(concurrency), "2");
    assert_eq!(chosen(retry), "5");
    for row in [concurrency, retry] {
        // M477：没有差异 ⇒ 没有第二段模板（`note_key` 为 None），prose 也仍然是空的。
        assert_eq!(note_code(row), None, "没有差异就不该有第二段：{}", row.key);
        assert!(row.description.is_empty(), "{}", row.key);
        assert!(
            !row.args.contains_key("raw"),
            "没有差异时连 `raw` 都不该出现在 args 里：{:?}",
            row.args
        );
    }

    std::fs::remove_dir_all(&dir).ok();
}

/// 档位表必须够到 schema 的上界：**用户能把并发调到 32 / 64**。
///
/// 抓得住：`CONCURRENCY_LADDER` 被缩成 `["4","8","16"]`（界面只能选到 16，而 schema 仍允许 64，
/// 想调大只能手改文件）⇒ 红。抓不住的：schema 区间本身（`MAX_CONCURRENCY` 那条由 core 的
/// `the_schema_contract_is_single_sourced` 守）。
#[test]
fn the_concurrency_ladder_reaches_the_schema_ceiling() {
    let (dir, env) = env_with("ladder", serde_json::json!({}));
    let group_view = group(&env);
    let concurrency = row(&group_view, unlucky_core::download::config::KEY_CONCURRENCY);
    let options: Vec<&str> = concurrency.options.iter().map(String::as_str).collect();
    assert_eq!(
        options,
        ["4", "8", "16", "32", "64"],
        "并发档位就是用户能点到的那些值（出厂值必在表里）"
    );
    std::fs::remove_dir_all(&dir).ok();
}
