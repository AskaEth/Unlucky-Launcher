//! M722 的 presenter 侧判据：隔离写盘失败不静默 / 通知条同 id 只留一条。

use crate::dto::{AppCommand, AppEvent, Backend, NoticeLevel, NoticeView};
use crate::host::env::HostEnv;
use crate::host::CoreHost;
use crate::toast::ToastKind;

fn temp_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ull-m722-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// 判据 ②-C：`SetIsolation` 的写盘失败走 **Error Toast**，不是静默。
///
/// 用一个不存在的实例 id 让 `game::set_isolation` 在 `ensure_profile` 处失败，然后检查
/// `dispatch` 回流的事件里确实有一条 Error Toast。抓得住：把 `Err(reason)` 分支改成
/// `let _ = reason;`（界面什么都不会说）。
#[test]
fn a_failed_isolation_write_surfaces_an_error_toast() {
    let dir = temp_root("isolation-toast");
    let mut host = CoreHost::headless(HostEnv::at_root(&dir));
    host.dispatch(AppCommand::SetIsolation {
        id: "missing-instance".to_string(),
        mode: "shared".to_string(),
    });
    let events = host.drain_events();
    assert!(
        events.iter().any(|event| matches!(
            event,
            AppEvent::Toast(toast) if toast.kind == ToastKind::Error
        )),
        "写盘失败必须走 Error Toast，实际事件：{events:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 判据 ③-C：同一 id 的通知重复到达只留一条（`push_notice` 的「先删后加」）。
///
/// 抓得住：把 `retain(|existing| existing.id != notice.id)` 删掉——同一场隔离切换会在列表里
/// 叠出两条，通知条也跟着画两条。
#[test]
fn push_notice_keeps_only_one_entry_per_id() {
    let dir = temp_root("notice-dedupe");
    let mut host = CoreHost::headless(HostEnv::at_root(&dir));
    for body in ["first", "second"] {
        host.push_notice(NoticeView::keyed(
            "isolation:demo",
            NoticeLevel::Warn,
            crate::dto::ISOLATION_SWITCHED_CODE,
            Vec::new(),
            body,
        ));
    }
    let events = host.drain_events();
    let notices = events
        .iter()
        .filter_map(|event| match event {
            AppEvent::Core(crate::dto::CoreEvent::NoticesChanged(notices)) => Some(notices),
            _ => None,
        })
        .next_back()
        .expect("push_notice 必须发 NoticesChanged");
    assert_eq!(notices.len(), 1, "同一场只许留一条：{notices:?}");
    assert_eq!(notices[0].body, "second", "后到的那条要覆盖前一条");
    std::fs::remove_dir_all(&dir).ok();
}
