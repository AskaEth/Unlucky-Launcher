//! 「**手改坏值**」的每一种形态都要说清原值（r1 代码复审 p2）：负数 / 非整数 / 浮点 / 布尔 / `null`，
//! 以及 `retry_limit = 0` 落成「只试一次」那一条。
//!
//! M531：从 `download_tests.rs` 搬出只为守 400 行硬线（与 `selection_and_proxy.rs` 同一理由），
//! 两条用例的属性、断言与正文一字未改；改什么去哪找见 `download_tests.rs` 文件头那张表。

use super::*;

/// **每一种坏值形态都要说清原值**（r1 代码复审 p2：非整数坏值曾被静默丢掉）。
///
/// 任务书 P3-5 是无条件的「文件里的值与生效值不一致时，行上要写明原值 X 已按出厂 N 生效」，
/// 而「手改坏值」不止越界整数这一种。四种形态各验一遍：
///
/// | 文件里写的 | 生效值 | 行上必须出现 |
/// |---|---|---|
/// | `9999`（越界整数） | 出厂并发 | `原值 9999 已按出厂 {factory} 生效`（上面那条用例） |
/// | `-4`（负整数） | 出厂并发 | `原值 -4 已按出厂 {factory} 生效` |
/// | `"auto"`（类型不对） | 出厂并发 | `原值 auto 已按出厂 {factory} 生效` ← **本用例补的洞** |
/// | `8.5` / `true`（类型不对） | 3 | `原值 8.5 / true 已按出厂 3 生效` |
/// | `0`（retry 特例） | 1 | `原值 0 已按 1 生效`（上面那条用例） |
///
/// 抓得住：① 原值退回 `Value::as_i64`（非整数 → `None` → `let raw = raw?` 短路 ⇒ 一个字都不说）；
/// ② 字符串原值被 serde 加上引号（上屏成 `"auto"`）；③ `null` 被当成「写过」（会冒出
/// `原值 null …`）。
/// 抓不住：别的键（region / mirror / proxy_mode）同族缺口——那三条不在 P3-5 点名范围，
/// 已由 tower 登记为另一个 follow-up。
#[test]
fn every_bad_value_shape_says_what_the_raw_value_was() {
    // 负整数
    let (dir, env) = env_with(
        "bad-negative",
        serde_json::json!({ "download": { "concurrency": -4 } }),
    );
    let group_view = group(&env);
    let concurrency = row(&group_view, unlucky_core::download::config::KEY_CONCURRENCY);
    let factory = DEFAULT_MAX_CONCURRENCY.to_string();
    assert_eq!(
        chosen(concurrency),
        factory,
        "-4 越界 ⇒ 生效值是出厂 {factory}"
    );
    assert_eq!(
        note_code(concurrency),
        Some(SettingRowView::CODE_APPLIED_FACTORY)
    );
    assert_eq!(arg(concurrency, "raw"), "-4", "负整数也要原样上屏");
    std::fs::remove_dir_all(&dir).ok();

    // 类型不对：字符串 + 浮点（一次覆盖两个）
    let (dir, env) = env_with(
        "bad-types",
        serde_json::json!({ "download": { "concurrency": "auto", "retry_limit": 8.5 } }),
    );
    let group_view = group(&env);
    let concurrency = row(&group_view, unlucky_core::download::config::KEY_CONCURRENCY);
    let retry = row(&group_view, unlucky_core::download::config::KEY_RETRY_LIMIT);
    assert_eq!(
        chosen(concurrency),
        factory,
        "\"auto\" 不是整数 ⇒ 生效值是出厂 {factory}"
    );
    assert_eq!(
        note_code(concurrency),
        Some(SettingRowView::CODE_APPLIED_FACTORY)
    );
    assert_eq!(
        arg(concurrency, "raw"),
        "auto",
        "字符串坏值必须原样上屏（不带引号）"
    );

    assert_eq!(chosen(retry), "3", "8.5 不是整数 ⇒ 生效值是出厂 3");
    assert_eq!(
        arg(retry, "raw"),
        "8.5",
        "浮点坏值也要原样上屏（`8.5` 与 `8` 是两种不同的输入）"
    );
    std::fs::remove_dir_all(&dir).ok();

    // 布尔 / null：`true` 要说；`null` 等于没写（不该冒出「原值 null …」）
    let (dir, env) = env_with(
        "bad-bool-null",
        serde_json::json!({ "download": { "retry_limit": true, "concurrency": null } }),
    );
    let group_view = group(&env);
    let retry = row(&group_view, unlucky_core::download::config::KEY_RETRY_LIMIT);
    let concurrency = row(&group_view, unlucky_core::download::config::KEY_CONCURRENCY);
    assert_eq!(arg(retry, "raw"), "true", "布尔坏值也要原样上屏");
    assert_eq!(
        note_code(concurrency),
        None,
        "`null` 等于没写，不该有第二段"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// `retry_limit = 0`（旧版档位）落成「只试一次」：行上画 1，并说清原值是 0。
///
/// 抓得住：把 `0` 原样画上屏（那时引擎按 1 跑，界面说 0 —— 又一个「设置项说假话」）；
/// 或者把这句话写成「按出厂 3 生效」（实际生效值是 1，不是出厂 3）。
/// 抓不住：用户是否理解 0/1 同义（那是文案的事，本行 base 段已有说明）。
#[test]
fn a_zero_retry_in_the_file_is_shown_as_one_and_says_so() {
    let (dir, env) = env_with(
        "retry-zero",
        serde_json::json!({ "download": { "retry_limit": 0 } }),
    );

    let group = group(&env);
    let retry = row(&group, unlucky_core::download::config::KEY_RETRY_LIMIT);

    assert_eq!(chosen(retry), "1", "0 生效为 1（只试一次）");
    assert_eq!(
        note_code(retry),
        Some(SettingRowView::CODE_APPLIED_EFFECTIVE),
        "1 不是出厂值（出厂 3）⇒ 走「按生效值」那条模板"
    );
    assert_eq!(arg(retry, "raw"), "0");
    assert_eq!(arg(retry, "effective"), "1", "0 落成 1 这件事必须写出来");

    std::fs::remove_dir_all(&dir).ok();
}
