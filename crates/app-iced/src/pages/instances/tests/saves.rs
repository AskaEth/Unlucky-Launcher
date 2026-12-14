//! 「存档区」（M235）的**模型**判据：快照 → 页面要画的东西。
//!
//! 为什么只测一个纯函数：iced 0.14 的 `Element` 没有内省接口（与 `tests/launch_args.rs`
//! 同一取舍），画出来的行在测试里拿不到。所以把"快照 → 行/计数/失败线"全部压在
//! [`saves::from_state`] 里，在这里逐条钉住——页面那一支只负责把这些字段画出来。
//!
//! 守门形状：`detail.rs` 必须调 `saves::section(ui, saves, …)`（`instances/tests.rs` 的源码
//! 结构断言盯着 `detail_column` 里 MODS 与 SAVES 的先后；这里守模型）。

use unlucky_presenter::dto::{
    Reason, SavesArea, SavesFailureKind, SavesFailureOp, SavesFailureView, SavesListView,
    SavesSkipKind, SavesSkipView, ScreenshotPreview, ScreenshotView, ThumbnailView, WorldView,
    SAVES_DIR_NOT_DIR_CODE,
};
use unlucky_presenter::state::SavesState;

use super::super::saves::{failure_line, from_state};
use super::super::Texts;
use unlucky_i18n::Lang;

/// 2024-05-01 10:00 UTC（UTC 毫秒）。
const STAMP: u64 = 1_714_557_600_000;

fn view(instance: &str) -> SavesListView {
    SavesListView {
        instance: instance.to_string(),
        dir: "C:/mc/saves".to_string(),
        exists: true,
        worlds: vec![WorldView {
            dir: "Better World".to_string(),
            icon: true,
            modified_ms: Some(STAMP),
        }],
        screenshots_dir: "C:/mc/screenshots".to_string(),
        screenshots_exists: true,
        screenshots: vec![ScreenshotView {
            file: "2024-05-01_10.00.00.png".to_string(),
            bytes: 2_048,
            modified_ms: None,
            // M251：一像素的缩略图——这条用例只关心「格子/计数/副文案」的映射，不关心解码。
            preview: ScreenshotPreview::Ready(ThumbnailView {
                width: 1,
                height: 1,
                pixels: vec![0x2E, 0x7D, 0x4F, 0xFF],
            }),
        }],
        skipped: vec![SavesSkipView {
            area: SavesArea::Screenshots,
            file: "notes.txt".to_string(),
            reason: SavesSkipKind::NotAnImage,
        }],
        last_op: None,
    }
}

/// 已绑定实例的视图态（`bind` 是 presenter 内部的 `pub(super)`，这里直接写字段——
/// 它本来就是公开状态的一部分，与 `AppState::bind_saves` 走的是同一条路）。
fn bound_state(instance: &str) -> SavesState {
    SavesState {
        bound: Some(instance.to_string()),
        ..SavesState::default()
    }
}

/// 快照 → 行：世界带「有图标」，截图带大小；时间随本机偏移，取不到就说"时间未知"。
#[test]
fn the_snapshot_becomes_rows_with_stamps_and_badges() {
    let mut state = bound_state("a");
    state.changed(view("a"));
    let saves = from_state(&state, Lang::ZhCn.catalog());

    assert!(!saves.loading);
    assert!(!saves.retryable, "成功的快照不该带重试");
    assert_eq!(saves.worlds.len(), 1);
    assert_eq!(saves.worlds[0].name, "Better World");
    let zh_icon = Texts::of(Lang::ZhCn.catalog()).saves_world_icon();
    // 期望值从**同一个探测结果**来：CI 可能是 UTC、本机是 +08，断言不能钉死某个时区。
    let expected = crate::app::view::localtime::format_local(
        std::time::UNIX_EPOCH + std::time::Duration::from_millis(STAMP),
        crate::app::view::localtime::probe(),
    );
    assert!(
        saves.worlds[0].detail.contains(&expected),
        "世界的副文案要带本机时间 {expected:?}：{:?}",
        saves.worlds[0].detail
    );
    assert!(
        saves.worlds[0].detail.contains(zh_icon),
        "有 icon.png 的世界要带标记：{:?}",
        saves.worlds[0].detail
    );

    assert_eq!(saves.screenshots.len(), 1);
    assert_eq!(
        saves.thumbnails(),
        1,
        "带了像素的截图必须变成一格真图（不是占位）"
    );
    assert!(
        saves.screenshots[0].detail.contains("2.0 KB"),
        "截图的副文案要带大小：{:?}",
        saves.screenshots[0].detail
    );
    assert!(
        saves.screenshots[0]
            .detail
            .contains(Texts::of(Lang::ZhCn.catalog()).saves_time_unknown()),
        "mtime 缺失时要说『时间未知』，不许拿 0 或当前时间糊：{:?}",
        saves.screenshots[0].detail
    );

    // 计数与跳过：3 个世界 / 12 张截图这种句子在这一层拼好。
    assert_eq!(saves.count, "1 个世界 · 1 张截图");
    assert_eq!(saves.skipped, 1);
    assert_eq!(saves.skipped_note, "跳过 1 项");
}

/// 首帧（已绑定、还没有快照）是 `loading`；没有绑定则什么都不算"已加载"。
#[test]
fn a_bound_instance_without_a_snapshot_is_loading() {
    let state = bound_state("a");
    let saves = from_state(&state, Lang::En.catalog());
    assert!(saves.loading);
    assert!(!saves.loaded());

    let idle = from_state(&SavesState::default(), Lang::En.catalog());
    assert!(!idle.loading, "不在详情页不该画『正在读取』");
    assert!(!idle.loaded());
}

/// 两个目录都不存在 ⇒ `missing`（画"还没有目录"那句，而不是"这里空空的"）。
/// 目录在但里面什么都没有 ⇒ `nothing_yet`。
#[test]
fn missing_directories_and_empty_ones_are_different_states() {
    let mut state = bound_state("a");
    let mut gone = view("a");
    gone.exists = false;
    gone.screenshots_exists = false;
    gone.worlds.clear();
    gone.screenshots.clear();
    gone.skipped.clear();
    state.changed(gone);
    let saves = from_state(&state, Lang::En.catalog());
    assert!(saves.missing);
    assert!(!saves.nothing_yet(), "缺目录不该被当成『目录在但是空的』");

    let mut state = bound_state("a");
    let mut empty = view("a");
    empty.worlds.clear();
    empty.screenshots.clear();
    empty.skipped.clear();
    state.changed(empty);
    let saves = from_state(&state, Lang::En.catalog());
    assert!(!saves.missing);
    assert!(saves.nothing_yet());
}

/// 失败：读盘失败**可重试**，打开文件夹失败**不可重试**（重试按钮会去重新列目录，那是错的动作）。
///
/// 抓得住：把两种失败合成一条「重试」；也抓得住"失败顺手把列表清掉"（用户看不见上一次读到的东西）。
#[test]
fn only_list_failures_offer_a_retry() {
    for (kind, retryable) in [
        (SavesFailureKind::DirUnusable, true),
        (SavesFailureKind::InstanceUnavailable, true),
        (SavesFailureKind::OpenFailed, false),
    ] {
        let mut state = bound_state("a");
        state.changed(view("a"));
        state.failed(SavesFailureView {
            instance: "a".to_string(),
            file: String::new(),
            op: None,
            kind,
            detail: "Access is denied.".to_string(),
            reason: None,
        });
        let saves = from_state(&state, Lang::En.catalog());
        assert!(!saves.loading);
        assert_eq!(saves.retryable, retryable, "{kind:?} 的重试口径错了");
        assert!(saves.error.is_some(), "{kind:?} 没有画出失败");
        assert_eq!(saves.worlds.len(), 1, "{kind:?} 把旧列表清掉了");
        assert_eq!(saves.screenshots.len(), 1);
    }
}

/// **只拿到失败、一份快照都没有**时，不许被画成"这里还没有世界"。
///
/// 抓得住：`nothing_yet()` 只看"两个列表都空"——那样"读不了"会顶着两句"这里空空的"，
/// 用户会把权限问题读成"我没有存档"。
#[test]
fn a_failure_without_a_snapshot_is_not_an_empty_list() {
    let mut state = bound_state("a");
    state.failed(SavesFailureView {
        instance: "a".to_string(),
        file: String::new(),
        op: None,
        kind: SavesFailureKind::DirUnusable,
        detail: "Access is denied.".to_string(),
        reason: None,
    });
    let saves = from_state(&state, Lang::En.catalog());
    assert!(saves.error.is_some());
    assert!(!saves.has_view, "没有快照却记成了有");
    assert!(!saves.nothing_yet(), "纯失败态被画成了空列表");
    assert_eq!(saves.count, "", "没有快照不该画计数");
}

/// 失败主句跟着语言与大类走，OS 原文只进括号（M161 的文案纪律）。
#[test]
fn the_failure_line_follows_the_language_and_keeps_the_detail_in_brackets() {
    let failure = SavesFailureView {
        instance: "a".to_string(),
        file: String::new(),
        op: None,
        kind: SavesFailureKind::DirUnusable,
        detail: "Access is denied.".to_string(),
        reason: None,
    };
    let zh = failure_line(&failure, Texts::of(Lang::ZhCn.catalog()));
    assert!(zh.starts_with("读取 saves/ 失败："), "{zh}");
    assert!(zh.ends_with("（Access is denied.）"), "{zh}");

    let en = failure_line(&failure, Texts::of(Lang::En.catalog()));
    assert!(en.starts_with("Could not read saves/:"), "{en}");
    assert!(en.contains("Access is denied."), "{en}");

    // 没有原文时不留一对空括号。
    let bare = SavesFailureView {
        detail: String::new(),
        ..failure
    };
    let text = failure_line(&bare, Texts::of(Lang::ZhCn.catalog()));
    assert!(!text.contains('（'), "空原文留下了一对括号：{text}");
}

/// M707：存档目录原因画成目录句（`saves.not_dir`），**不画 `detail`**。
#[test]
fn a_saves_dir_reason_draws_the_keyed_reason_not_the_detail() {
    let failure = SavesFailureView {
        instance: "a".to_string(),
        file: String::new(),
        op: None,
        kind: SavesFailureKind::DirUnusable,
        detail: "SYNTHETIC-DETAIL-不画".to_string(),
        reason: Some(Box::new(Reason::keyed(
            SAVES_DIR_NOT_DIR_CODE,
            "core prose",
            vec![("path".to_string(), "D:/ULL/run/saves".to_string())],
        ))),
    };
    let zh = failure_line(&failure, Texts::of(Lang::ZhCn.catalog()));
    assert!(zh.contains("不是目录"), "{zh}");
    assert!(!zh.contains("SYNTHETIC-DETAIL"), "失败行画了 detail：{zh}");
    assert!(!zh.contains(SAVES_DIR_NOT_DIR_CODE), "稳定码不许上屏：{zh}");

    let en = failure_line(&failure, Texts::of(Lang::En.catalog()));
    assert!(en.contains("not a directory"), "{en}");
    assert!(!en.contains("SYNTHETIC-DETAIL"), "失败行画了 detail：{en}");
    assert!(!en.contains("中文"), "英文档不许出现中文：{en}");
}

/// **来源那一行**（M274 多根）：必须是这一份快照读的那个目录，两种语言都说出来。
///
/// 为什么非要有这一行：便携目录与官方启动器是两个不同的根，两个根里都可能有一个叫 `A` 的实例。
/// 世界名分辨不出来源，只有路径能分辨（也是排障时要问的第一件事）。
///
/// 抓得住：来源行拿了别的实例 / 别的根的路径（界面上一模一样的错），或切了根却没跟着变；
/// 抓不住：页面真的把这一行画出来（`Element` 没有内省接口，见模块文档）。
#[test]
fn the_source_line_names_the_folder_that_was_read() {
    let mut state = bound_state("a");
    state.changed(view("a"));
    let zh = from_state(&state, Lang::ZhCn.catalog());
    let en = from_state(&state, Lang::En.catalog());
    assert!(
        zh.source.contains("C:/mc/saves"),
        "来源行没带目录：{:?}",
        zh.source
    );
    assert!(en.source.contains("C:/mc/saves"), "{:?}", en.source);
    assert_ne!(zh.source, en.source, "切换语言时这一行要变");

    // 换一个根（另一个 `.minecraft`）⇒ 这一行跟着变（不许留在旧路径上）。
    let mut other = view("a");
    other.dir = "D:/official/.minecraft/saves".to_string();
    let mut state = bound_state("a");
    state.changed(other);
    let moved = from_state(&state, Lang::ZhCn.catalog());
    assert!(
        moved.source.contains("D:/official"),
        "换了根之后来源行没跟着变：{:?}",
        moved.source
    );
}

/// **M679 端到端**：运行目录派生失败的 `Reason` 画成目录里的中文句，不是稳定码。
///
/// 与 `mods` 那条（`tests/mods.rs`）同一条判据：页内红字与 Toast 共用 `render_reason`，
/// 所以这里断言的就是 `refresh.rs` 拼 Toast 时会拿到的那一句。
#[test]
fn a_run_dir_failure_is_drawn_as_chinese_not_the_stable_code() {
    use unlucky_presenter::dto::{Reason, RUN_DIR_CONFIG_READ_FAILED_CODE};

    let failure = SavesFailureView {
        instance: "a".to_string(),
        file: String::new(),
        op: None,
        kind: SavesFailureKind::InstanceUnavailable,
        detail: String::new(),
        reason: Some(Box::new(Reason::keyed(
            RUN_DIR_CONFIG_READ_FAILED_CODE,
            RUN_DIR_CONFIG_READ_FAILED_CODE,
            vec![(
                "error".to_string(),
                "permission denied (os error 5)".to_string(),
            )],
        ))),
    };
    let zh = failure_line(&failure, Texts::of(Lang::ZhCn.catalog()));
    assert_eq!(
        zh, "读取 saves/ 失败：实例已不存在（读实例设置失败：permission denied (os error 5)）",
        "失败行必须画目录里的中文句"
    );
    assert!(
        !zh.contains(RUN_DIR_CONFIG_READ_FAILED_CODE),
        "稳定码不许上屏：{zh}"
    );
    let en = failure_line(&failure, Texts::of(Lang::En.catalog()));
    assert_eq!(
        en,
        "Could not read saves/: the instance is gone（Could not read the instance settings: permission denied (os error 5)）",
        "英文档也不许出现中文"
    );
}

mod preview;
mod write;

/// **M690**：`SavesFailureView.detail` 不参与渲染——页内红字只读 `reason`（与 Toast 同源）。
///
/// 抓得住：`failure_line` 退回把 `detail` 拼进括号（M679 之前的形状）——这条立刻红。
#[test]
fn the_saves_failure_detail_is_never_drawn() {
    use unlucky_presenter::dto::{saves_reason, SAVES_FS_FAILURE_CODE};

    let failure = SavesFailureView {
        instance: "a".to_string(),
        file: "Better World".to_string(),
        op: Some(SavesFailureOp::Delete),
        kind: SavesFailureKind::WriteConflict,
        detail: "D:/SHOULD-NOT-APPEAR/detail".to_string(),
        reason: Some(Box::new(saves_reason(
            SAVES_FS_FAILURE_CODE,
            "D:/ULL/saves/Better World: conflict",
            vec![
                ("path", "D:/ULL/saves/Better World".to_string()),
                ("reason", "conflict".to_string()),
            ],
        ))),
    };
    let zh = failure_line(&failure, Texts::of(Lang::ZhCn.catalog()));
    assert_eq!(
        zh, "删除 Better World 失败：同名世界已存在（D:/ULL/saves/Better World：conflict）",
        "页内红字必须只画 reason"
    );
    assert!(!zh.contains("SHOULD-NOT-APPEAR"), "`detail` 不许上屏：{zh}");
}
