//! M722 出图夹具：把通知条 / 隔离档 / 运行态钉到某一张图上。
//!
//! 语义与 `ULL_TOAST_FIXTURE` / `ULL_MODS_FIXTURE` 同族：**只影响这一次进程**，产品路径读不到
//! 这些变量。截图通道强制 `MockBackend`（D30 可复现），mock 的实例快照是在 `RefreshAll` 的
//! `pump` 里落地的，所以本函数必须在 `on_boot` 的 `dispatch(RefreshAll)` **之后**调用。
//!
//! | 变量 | 取值 | 效果 |
//! |---|---|---|
//! | `ULL_NOTICE_FIXTURE` | `isolation` / `launch` / `both` | 注入对应 `NoticeView`（稳定码 + 一段正文） |
//! | `ULL_ISOLATION_FIXTURE` | `isolated` / `shared` | 把 mock 快照里的实例都改成这一档 |
//! | `ULL_RUNNING_FIXTURE` | `1` | 第一条实例改成 `Running`（隔离 chip 禁用 + 原因那两张图） |

use unlucky_presenter::dto::{
    AppEvent, CoreEvent, InstanceRuntime, NoticeLevel, NoticeView, ISOLATION_SWITCHED_CODE,
    LAUNCH_WARNING_CODE,
};

use crate::app::state::App;

/// 应用三个环境变量（都不在时一个字节都不改）。
pub(super) fn apply(app: &mut App) {
    if let Some(mode) = isolation_fixture() {
        for instance in &mut app.state.instances {
            instance.isolation = mode.to_string();
        }
        app.view_dirty = true;
    }
    if running_fixture() {
        if let Some(first) = app.state.instances.first_mut() {
            first.runtime = InstanceRuntime::Running {
                pid: std::process::id(),
            };
        }
        app.view_dirty = true;
    }
    if let Some(notices) = notices_fixture() {
        let ids: Vec<&str> = notices.iter().map(|notice| notice.id.as_str()).collect();
        crate::app::diag::diag!("[shot] ULL_NOTICE_FIXTURE ids={ids:?}");
        app.state
            .apply(AppEvent::Core(CoreEvent::NoticesChanged(notices)));
        app.view_dirty = true;
    }
}

fn isolation_fixture() -> Option<&'static str> {
    match std::env::var("ULL_ISOLATION_FIXTURE").ok()?.trim() {
        "isolated" => Some("isolated"),
        "shared" => Some("shared"),
        _ => None,
    }
}

fn running_fixture() -> bool {
    matches!(
        std::env::var("ULL_RUNNING_FIXTURE").ok().as_deref(),
        Some("1")
    )
}

fn notices_fixture() -> Option<Vec<NoticeView>> {
    let isolation = NoticeView::keyed(
        "isolation:survival",
        NoticeLevel::Warn,
        ISOLATION_SWITCHED_CODE,
        Vec::new(),
        "Shared dir D:\\ull\\.minecraft has mods and saves; this instance now reads them too.",
    );
    let launch = NoticeView::keyed(
        "launch-warn:survival",
        NoticeLevel::Info,
        LAUNCH_WARNING_CODE,
        Vec::new(),
        "Java 21 is required by this version; the selected Java 17 will be replaced for this launch.",
    );
    match std::env::var("ULL_NOTICE_FIXTURE").ok()?.trim() {
        "isolation" => Some(vec![isolation]),
        "launch" => Some(vec![launch]),
        "both" => Some(vec![isolation, launch]),
        _ => None,
    }
}
