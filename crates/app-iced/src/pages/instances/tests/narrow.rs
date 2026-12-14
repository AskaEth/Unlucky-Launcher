//! **窄窗退化**：窗口窄了整页切单列（`ListDetail` → `SingleColumn`），详情也不吃满窗口。
//!
//! M527 从 `tests.rs` 搬出（纯搬移）。版式由 `pages::layout` 决议、页面不自己算宽度，这条用例钉
//! 的是「1180 两列 / 700 单列」这条分界线，以及窄窗下正文列仍 ≤ 行宽上限。

use crate::pages::layout::{frame_metrics, measure_cap_px, PageLayout, PaneKit};

#[test]
fn narrow_widths_switch_the_page_to_one_column() {
    // 1180 / 900 → 两列；700 → 单列（整页切换）
    assert_eq!(
        frame_metrics(PaneKit::ListDetail, 1180.0).layout,
        PageLayout::ListDetail
    );
    assert_eq!(
        frame_metrics(PaneKit::ListDetail, 700.0).layout,
        PageLayout::SingleColumn
    );
    // 窄窗下详情不吃满窗口：正文列仍 ≤ 行宽上限
    let narrow = frame_metrics(PaneKit::ListDetail, 700.0);
    assert!(narrow.column <= measure_cap_px() + f32::EPSILON);
    assert!(narrow.secondary.is_none());
}
