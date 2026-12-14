//! 缩略图墙的**页面模型判据**（M251）——从 `tests/saves.rs` 拆出（那边加完句柄复用的两条之后越过
//! 400 行硬线，与 `write.rs` 同一拆法）。
//!
//! 这一族只钉「快照里的三种预览状态 → 页面模型」与「句柄复用」，**不**画像素：
//! `Element` 没有内省接口，画出来对不对只能看 `DevDocs/artifacts/m251/` 的图（README 里写明哪张
//! 是排版、哪张是端到端真解码）。
//!
//! 句柄用例各拿**一份自己的表**（`from_state_with` 的第三个参数，M573）：进程级的表一旦被用例
//! 共享，「两次 `from_state` 拿到同一个句柄」就取决于别处有没有清表/淘汰 ⇒ 并行下不可测
//! （台账 §FLAKE-1）。只有 [`the_production_from_state_uses_the_process_cache`] 反过来必须走
//! 进程级表——它要罚的正是「生产入口没接上那张表」。

use std::collections::HashMap;

use iced::widget::image::Handle;

use super::super::super::saves::{
    from_state, from_state_with, process_handle_cached, Saves, ShotPreview, MAX_HANDLES,
};
use super::super::super::Texts;
use super::{bound_state, view, STAMP};
use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    ScreenshotPreview, ScreenshotThumbFailure, ScreenshotThumbKind, ScreenshotView, ThumbnailView,
};

/// 句柄 id 的取样口（只有 `Ready` 有句柄；别的一律 panic，免得断言在错误的状态上通过）。
fn handle_id(saves: &Saves) -> iced::widget::image::Handle {
    match &saves.screenshots[0].preview {
        ShotPreview::Ready { handle } => handle.clone(),
        other => panic!("第一格应当是缩略图，实际 {other:?}"),
    }
}

/// **缩略图墙的三种格子**（M251 · D54 第 6 条）：有像素 / 没轮到 / 具名失败，副文案各说各的。
///
/// 抓得住：①有像素却不画（`Ready` 被吞成占位）；②「没生成」与「失败」被合并成同一句
/// （用户没法分辨"刷新一下可能就有了"与"得自己去修文件"）；③失败原因没上屏（原文丢掉）。
/// 抓不住：像素画得对不对（`Element` 没有内省接口，只能靠 `DevDocs/artifacts/m251/` 的图）。
#[test]
pub(super) fn every_preview_state_gets_its_own_caption() {
    let texts = Texts::of(Lang::ZhCn.catalog());
    let mut snapshot = view("a");
    snapshot.screenshots = vec![
        ScreenshotView {
            file: "ok.png".to_string(),
            bytes: 2_048,
            modified_ms: Some(STAMP),
            preview: ScreenshotPreview::Ready(ThumbnailView {
                width: 2,
                height: 1,
                pixels: vec![1, 2, 3, 4, 5, 6, 7, 8],
            }),
        },
        ScreenshotView {
            file: "pending.png".to_string(),
            bytes: 4_096,
            modified_ms: Some(STAMP - 1),
            preview: ScreenshotPreview::NotGenerated,
        },
        ScreenshotView {
            file: "huge.png".to_string(),
            bytes: 9_437_184,
            modified_ms: Some(STAMP - 2),
            preview: ScreenshotPreview::Failed(ScreenshotThumbFailure {
                kind: ScreenshotThumbKind::TooLarge,
                detail: "9437184 > 8388608 字节".to_string(),
            }),
        },
    ];
    let mut state = bound_state("a");
    state.changed(snapshot);
    let saves = from_state(&state, Lang::ZhCn.catalog());

    assert_eq!(saves.thumbnails(), 1, "只有第一格有像素");
    assert!(matches!(
        saves.screenshots[0].preview,
        ShotPreview::Ready { .. }
    ));
    assert_eq!(
        saves.screenshots[1].preview,
        ShotPreview::Missing {
            note: texts.saves_preview_none().to_string()
        }
    );
    assert_eq!(
        saves.screenshots[2].preview,
        ShotPreview::Missing {
            note: texts
                .saves_preview_reason(ScreenshotThumbKind::TooLarge)
                .to_string()
        }
    );
    // 副文案三格一样是「大小 · 时间」：原因在框里，不把墙变得比图还吵（原文留在 DTO 里）。
    assert!(
        saves.screenshots[1].detail.starts_with("4.0 KB"),
        "没生成的那格也要有大小与时间：{:?}",
        saves.screenshots[1].detail
    );
    assert!(
        saves.screenshots[2].detail.starts_with("9.0 MB"),
        "失败的那格同样保留元数据：{:?}",
        saves.screenshots[2].detail
    );
}

/// 像素长度与宽高对不上时**不许**建句柄（`Handle::from_rgba` 不校验长度 ⇒ 画出来是花屏）。
///
/// 抓得住：把 `is_consistent()` 那道判断删掉（这时会走 `Ready`，`thumbnails()` 变 1 而断言要 0）。
#[test]
pub(super) fn inconsistent_pixels_are_shown_as_a_failure_not_a_broken_image() {
    let mut snapshot = view("a");
    snapshot.screenshots = vec![ScreenshotView {
        file: "short.png".to_string(),
        bytes: 10,
        modified_ms: Some(STAMP),
        preview: ScreenshotPreview::Ready(ThumbnailView {
            width: 4,
            height: 4,
            pixels: vec![0; 15],
        }),
    }];
    let mut state = bound_state("a");
    state.changed(snapshot);
    let saves = from_state(&state, Lang::ZhCn.catalog());
    assert_eq!(saves.thumbnails(), 0, "坏像素不该被当成图");
    assert_eq!(
        saves.screenshots[0].preview,
        ShotPreview::Missing {
            note: Texts::of(Lang::ZhCn.catalog())
                .saves_preview_reason(ScreenshotThumbKind::Decode)
                .to_string()
        }
    );
}

/// **句柄复用（M251 复审要求）**：同一张图两次 `from_state` 必须拿到**同一个 `Handle` id**。
///
/// 为什么这条是判据而不是细节：`Handle::from_rgba` 每次生成新 id，而 iced 的渲染器按 id 缓存
/// 纹理——id 一变就把像素重传一遍。`from_state` 挂在 `refresh_view` 上（每个 UI 事件都跑），
/// 一屏 60 张就是「每次事件重传 ≈6MB」。id 相同 ⇒ 纹理只上传一次。
///
/// 表是本用例自己的一份（M573）：不再清进程级表，所以「两拍之间被别人清掉」这个交错在这里
/// 不可能发生。
///
/// 抓得住：把缓存命中分支删掉（`handle_for` 总是 `Handle::from_rgba` ⇒ 两次 id 必不相同）、
/// `from_state_with` 没用传进去的表（第一拍的句柄不会落在这张表里）、键里漏掉 mtime/大小
/// （文件变了却复用旧句柄，见下一条）。
/// 抓不住：渲染器到底有没有复用纹理（那是 iced 内部，只能由「id 相同」推断）。
#[test]
pub(super) fn the_same_screenshot_reuses_one_handle() {
    let mut store: HashMap<String, Handle> = HashMap::new();
    let mut state = bound_state("a");
    state.changed(view("a"));

    let first = from_state_with(&state, Lang::ZhCn.catalog(), &mut store);
    assert_eq!(
        store.len(),
        1,
        "第一拍必须把句柄落进**传进去的**那张表（落到全局表就不在这儿）"
    );
    let second = from_state_with(&state, Lang::ZhCn.catalog(), &mut store);
    assert_eq!(
        handle_id(&first).id(),
        handle_id(&second).id(),
        "同一张图在两次 refresh_view 里必须复用同一个句柄（否则每帧重传纹理）"
    );
    assert_eq!(store.len(), 1, "命中不该让表变长");
}

/// 文件被覆盖（mtime 变）⇒ **必须换一个新句柄**（缓存键里含 mtime 的另一半证据）。
///
/// 两拍都用**同一张**本地表：mtime 从 `STAMP` 变成 `STAMP + 1`，大小与路径都不变——只有 mtime
/// 这一格能解释 id 不同。
///
/// 抓得住：句柄键只按 `(目录, 文件名)` 或漏掉 mtime（截图被覆盖后仍画旧像素 ⇒ 两次 id 相同）。
#[test]
pub(super) fn a_changed_screenshot_gets_a_new_handle() {
    let mut store: HashMap<String, Handle> = HashMap::new();
    let mut snapshot = view("a");
    snapshot.screenshots[0].modified_ms = Some(STAMP);
    let mut state = bound_state("a");
    state.changed(snapshot);
    let first = from_state_with(&state, Lang::ZhCn.catalog(), &mut store);

    let mut changed = view("a");
    changed.screenshots[0].modified_ms = Some(STAMP + 1);
    let mut state = bound_state("a");
    state.changed(changed);
    let second = from_state_with(&state, Lang::ZhCn.catalog(), &mut store);

    assert_ne!(
        handle_id(&first).id(),
        handle_id(&second).id(),
        "mtime 变了就是另一张图，必须换句柄"
    );
    assert_eq!(store.len(), 2, "换图之后旧键与新键各占一格");
}

/// **上限淘汰（M573 补的判据）**：填满 [`MAX_HANDLES`] 再插一条 ⇒ 旧表整表清掉、新条目在。
///
/// 为什么以前没有这条：淘汰分支长在「取全局表」里面，用例要验它就得往进程级表里灌 120 条——
/// 那会把并行用例的键一起清掉（台账 §FLAKE-1 的另一半）。表变成参数之后可以只在本地表上验。
///
/// 抓得住：把 `store.clear()` 删掉（表会变成 121 条，`len == 1` 不成立）、或清完之后忘了插入
/// （表空、格子仍是真图 ⇒ 下面的 id 断言不成立）。
#[test]
pub(super) fn a_full_table_is_dropped_when_a_new_shot_arrives() {
    let mut store: HashMap<String, Handle> = HashMap::new();
    for index in 0..MAX_HANDLES {
        store.insert(
            format!("old-{index}"),
            Handle::from_rgba(1, 1, vec![0, 0, 0, 255]),
        );
    }
    let mut state = bound_state("a");
    state.changed(view("a"));

    let saves = from_state_with(&state, Lang::ZhCn.catalog(), &mut store);

    assert_eq!(saves.thumbnails(), 1, "上限淘汰不该把这一格吞掉");
    assert_eq!(store.len(), 1, "满表插入应当整表清空后只留新条目");
    let only = store.values().next().expect("新条目没进表");
    assert_eq!(
        only.id(),
        handle_id(&saves).id(),
        "表里留下的那一条必须就是这一格画出来的句柄"
    );
}

/// **生产路径守门（M573，照 M502 的 `the_production_attach_uses_the_process_cache`）**：
/// [`from_state`] 真把句柄写进**进程级**表。
///
/// 其余用例都走 `from_state_with`（各拿一份自己的表），于是「锁全局表 + 交表」——也就是
/// [`from_state`] 的全部内容——一条断言都没有：把它改成传一份局部的 `HashMap::new()`，上面几条
/// 全绿而生产缓存静默失效（每帧仍重传纹理）。这条用例走的就是生产入口本身。
///
/// 为什么**不需要**独占进程级表：只查自己那个唯一键（目录带进程 id + 序号），不清表、不数长度，
/// 所以能与别的用例并行。前提是没有别的用例往那张表里灌到 [`MAX_HANDLES`]（灌满才会整表清空）。
#[test]
pub(super) fn the_production_from_state_uses_the_process_cache() {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = format!(
        "C:/m573/{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let mut snapshot = view("a");
    snapshot.screenshots_dir = dir.clone();
    let shot = snapshot.screenshots[0].clone();
    let mut state = bound_state("a");
    state.changed(snapshot);

    let saves = from_state(&state, Lang::ZhCn.catalog());

    assert_eq!(saves.thumbnails(), 1);
    assert!(
        process_handle_cached(&dir, &shot),
        "from_state 没把句柄写进进程级表 —— 生产缓存根本没接上（M573 要罚的就是这个）"
    );
}
