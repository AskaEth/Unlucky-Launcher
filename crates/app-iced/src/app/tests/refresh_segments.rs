//! M648：启动刷新在**界面这一侧**的判据（真 `CoreHost` + 临时数据根）。
//!
//! 四段的请求次数与到达在 presenter（`host/logs/refresh_tests.rs`）；这里守四件界面事实：
//!
//! | 用例 | 判据 | 抓得住 |
//! |---|---|---|
//! | [`the_first_frame_has_the_scan_skeleton_then_fills`] | 首帧 `ScanPhase::Scanning`、两段可延后数据为空；推进后四段都填上 | 可延后段派发后**同步**塞进视图（首帧不再是骨架）/ 回执永远不落地 |
//! | [`the_boot_theme_never_flips_when_the_deferred_segments_land`] | Boot 后 `ui` 是配置文件里的 Ink；四段到货后仍是 Ink | 把主题/外观接到 `SettingsChanged` 上（异步到货时「先深后浅」） |
//! | [`cmd_refresh_all_is_under_the_perf_threshold`] | 打开 `ULL_PERF_LOG` 时 `backend.dispatch(RefreshAll)` < 50 ms | 某一段又搬回 UI 线程（`java -version` 探测 / 大索引同步读） |
//! | [`the_boot_path_dispatches_refresh_all_exactly_once`] | `Message::Boot` 这条通路只派发一条 `RefreshAll` | app 侧将来在 `on_boot` 之外再加一处刷新发起 |

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use unlucky_core::launch::session_index::{self, SessionIndexEntry};
use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::{AppCommand, AppEvent, Backend};
use unlucky_presenter::host::{CoreHost, HostEnv};
use unlucky_presenter::prefs::ThemeMode;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::message::Message;
use crate::app::state::App;
use crate::cli::Options;
use crate::pages::model::ScanPhase;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m648-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// 喂一场历史会话：会话列表段不该靠空表过关（与 presenter 侧夹具同形）。
fn seed_session(env: &HostEnv) {
    let entry = SessionIndexEntry {
        session_id: "m648-ui-session".to_string(),
        instance_id: "m648-ui-instance".to_string(),
        instance_name: "M648 UI".to_string(),
        game_version: "1.20.1".to_string(),
        started_at: "2026-11-01T10:00:00.000Z".to_string(),
        ended_at: "2026-11-01T10:01:00.000Z".to_string(),
        duration_ms: 60_000,
        exit_code: Some(0),
        exit_type: Some("normal".to_string()),
        ..SessionIndexEntry::default()
    };
    let index = session_index::index_path(&env.sessions_root());
    if let Some(parent) = index.parent() {
        std::fs::create_dir_all(parent).expect("索引目录");
    }
    session_index::append(&index, &entry).expect("写会话索引");
}

/// 真后端 + 临时数据根的 App；`json` 会写进设置桥读取的那一份 `launcher.json`。
fn real_app(root: &Path, json: &str) -> App {
    let config = unlucky_presenter::backend::config_path(root);
    std::fs::create_dir_all(config.parent().expect("config 目录")).expect("建 config");
    std::fs::write(&config, json).expect("写 launcher.json");
    let env = HostEnv::at_root(root);
    seed_session(&env);
    App::with_presenter(
        Options {
            data_dir: Some(root.to_path_buf()),
            ..Options::default()
        },
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(CoreHost::new(env)),
        SettingsBridge::with_path(&config),
    )
}

/// 推进到 `done` 为真（每个 33 ms 拍之间让后台线程真的跑一会儿）。
fn advance_until(app: &mut App, done: impl Fn(&App) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if done(app) {
            return true;
        }
        app.advance(Duration::from_millis(33));
        std::thread::sleep(Duration::from_millis(5));
    }
    done(app)
}

#[test]
fn the_first_frame_has_the_scan_skeleton_then_fills() {
    let root = temp_root("skeleton");
    let mut app = real_app(&root, "{}");

    let _ = app.update(Message::Boot);

    // 首帧：实例扫描还没回来 ⇒ 已有骨架（不是「零行 = 没有实例」的空态）。
    assert_eq!(app.view.screen, crate::pages::Screen::Instances);
    assert_eq!(
        app.view.instances.scan,
        ScanPhase::Scanning,
        "首个实例快照未到时必须画扫描骨架"
    );
    // 两段可延后数据也还没到（它们不该在 Boot 这一拍同步塞进来）。
    assert!(app.state.log_sessions.is_empty(), "会话列表段不该同步到");
    assert!(app.state.java.vendors.is_empty(), "Java 页段不该同步到");
    // 页面树能建出来（骨架存在，不是整页空白/panic）。
    let _ = app.view();

    assert!(
        advance_until(&mut app, |app| {
            app.view.instances.scan == ScanPhase::Ready
                && app
                    .state
                    .log_sessions
                    .iter()
                    .any(|session| session.id == "m648-ui-session")
                && !app.state.java.vendors.is_empty()
        }),
        "20 s 内四段没有全部落地：scan={:?} logs={} java={}",
        app.view.instances.scan,
        app.state.log_sessions.len(),
        app.state.java.vendors.len()
    );
    assert_eq!(
        app.view.settings.len(),
        3,
        "设置组段（同步）也在视图模型里（download / mcp / M697 的 account）"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn the_boot_theme_never_flips_when_the_deferred_segments_land() {
    let root = temp_root("theme");
    let mut app = real_app(&root, r#"{"appearance":{"theme_mode":"dark"}}"#);

    let _ = app.update(Message::Boot);

    assert_eq!(app.theme_mode(), ThemeMode::Dark);
    assert_eq!(
        app.ui().name(),
        "ull-ink",
        "首帧主题必须已经是配置文件里的深板"
    );
    assert_eq!(app.appearance.flavor(), SchemeFlavor::Dark);
    // 注意：上面三条读的是**同一份状态的三面**，不是三份独立证据。M648 报告里那句
    // 「日志里 `[theme] ull-silver -> ull-ink` 只出现一次」是**人工观察，未进用例**：
    // `launcher.log` 是进程级单例（`set_dir` 会被并行用例改向），不能拿它当确定性判据。
    // 下面这条是独立的行为面：显式 dark 档不会被系统主题覆盖。
    let _ = app.update(Message::SystemTheme(iced::theme::Mode::Light));
    assert_eq!(app.ui().name(), "ull-ink", "显式 dark 档不许被系统主题翻掉");

    // 可延后段到货（会话列表 + Java 页）之后，主题一个字节都不许动。
    assert!(
        advance_until(&mut app, |app| {
            !app.state.log_sessions.is_empty() && !app.state.java.vendors.is_empty()
        }),
        "20 s 内可延后段没有到货"
    );
    assert_eq!(app.ui().name(), "ull-ink", "异步到货不许把主题翻回浅色");
    assert_eq!(app.appearance.flavor(), SchemeFlavor::Dark);

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn cmd_refresh_all_is_under_the_perf_threshold() {
    // 任务口径：**有 `ULL_PERF_LOG` 时**才判；没日志环境不许判死。
    if std::env::var_os("ULL_PERF_LOG").is_none() {
        return;
    }
    let root = temp_root("perf");
    let mut app = real_app(&root, "{}");
    let _ = app.update(Message::Boot);

    // 与 `perf::command_span` 量的是同一段（`backend.dispatch`）。
    let started = Instant::now();
    app.backend.dispatch(AppCommand::RefreshAll);
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(50),
        "cmd RefreshAll 在 UI 线程上用了 {elapsed:?}（>50ms：M580 的慢行会再落一条）"
    );

    std::fs::remove_dir_all(&root).ok();
}

/// 只记账、不回事件的后端（下面那条 app 侧「单一入口」断言用）。
#[derive(Default)]
struct CountingBackend {
    dispatched: Rc<RefCell<Vec<AppCommand>>>,
}

impl Backend for CountingBackend {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        Vec::new()
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.dispatched.borrow_mut().push(command);
    }
}

/// 冷启动路径上 `AppCommand::RefreshAll` 只许派发**一次**：presenter 侧删掉了 `build` 的双跑，
/// 这条守住 app 侧将来不再加第二处（在 `on_boot` 之外再 dispatch 一次就会红）。
#[test]
fn the_boot_path_dispatches_refresh_all_exactly_once() {
    let backend = CountingBackend::default();
    let recorded = Rc::clone(&backend.dispatched);
    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(backend),
        SettingsBridge::memory_only(),
    );

    let _ = app.update(Message::Boot);

    let dispatched = recorded.borrow();
    let refresh_all = dispatched
        .iter()
        .filter(|command| matches!(command, AppCommand::RefreshAll))
        .count();
    assert_eq!(
        refresh_all, 1,
        "冷启动只能派发一次 RefreshAll（app 侧再加一处就红）：{dispatched:?}"
    );
}
