//! M724：详情页「上次游玩」的本机时区渲染（判据 A/B 的入口层断言）。
//!
//! 纯函数的逐位断言在 `app/view/localtime.rs` 的内联用例里；这里守 `last_played_at`
//! 这条产品入口：偏移注得进去、探不到时保留 `UTC` 标记、坏串原样返回。

use unlucky_i18n::Lang;

use super::super::instances::last_played_at;

const HOUR: i32 = 3_600;

/// 判据 A：`+08:00` 下 UTC 晚上 19:22 落到次日 03:22。
#[test]
fn plus_eight_shifts_to_the_next_day() {
    assert_eq!(
        last_played_at(
            Some("2026-10-29T19:22:00Z"),
            Lang::En.catalog(),
            Some(8 * HOUR)
        ),
        "2026-10-30 03:22"
    );
}

/// 判据 B：偏移探不到时退回 `… UTC`，标记必须保留。
#[test]
fn missing_offset_keeps_the_utc_marker() {
    assert_eq!(
        last_played_at(Some("2026-10-29T19:22:00Z"), Lang::En.catalog(), None),
        "2026-10-29 19:22 UTC"
    );
}

/// 短串 / 非 ASCII / 不存在的日期原样返回；「从未游玩」仍是唯一走词表的那一支。
#[test]
fn malformed_and_missing_stamps_are_not_guessed() {
    let en = Lang::En.catalog();
    assert_eq!(last_played_at(None, en, Some(0)), "Never");
    assert_eq!(last_played_at(Some("2026-10"), en, Some(0)), "2026-10");
    assert_eq!(last_played_at(Some("昨天"), en, Some(0)), "昨天");
    assert_eq!(
        last_played_at(Some("2026-02-30T00:00:00Z"), en, Some(0)),
        "2026-02-30T00:00:00Z"
    );
    assert_eq!(
        last_played_at(None, Lang::ZhCn.catalog(), Some(0)),
        "从未游玩"
    );
}
