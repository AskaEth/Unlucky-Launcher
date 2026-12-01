//! Java 组**保存**这一拍：一次原子落盘。（M204 起是本文件的形状，M520 收窄。）
//!
//! ## M520 删掉了本文件的大半，说明为什么
//!
//! 这里原来守的是 M204 加的「写盘成功之后请 host 重发设置快照」——那条动作键
//! （当日叫 `java.action.refresh`）存在的**唯一**理由，是让 presenter 快照里 `java` 组那七行变新。
//! M520 盘查出那一组**没有任何渲染器**（iced 的 Java 页是自绘表单，直接读写 `launcher.json`；唯一
//! 画过它的是退役的 Slint 树）⇒ 生产者删了，这条链在 Java 这边也就没有对象了。于是：
//!
//! - 第一条（`saving_the_java_form_refreshes_the_host_settings_snapshot`）只留**磁盘那一半**，改名
//!   [`saving_the_java_form_writes_both_keys_in_one_pass`]；断言快照的那几句随生产者一起消失；
//! - 「保存会派发那条动作键」整条删掉——它断言的 dispatch 已经不存在，留着就是「用例断自己」；
//! - 「被拒的保存不许请求刷新」也整条删掉——Java 页不再请求刷新，那条判据恒真。
//!
//! **动作键本身没死**：MCP 令牌行还在用它（`app/update/settings/mcp.rs::refresh_mcp_snapshot`），
//! M520 把它从 `java.action.refresh` 改名成 `settings.action.refresh`
//! （`dto::SETTINGS_REFRESH_ACTION`），语义是通用的「我刚自己写完了，请重发快照」。那一侧有自己的
//! 用例（`update/settings/mcp_tests.rs`）。
//!
//! ## 留下的用例各守什么
//!
//! | 用例 | 后端 | 证明 |
//! |---|---|---|
//! | `saving_the_java_form_writes_both_keys_in_one_pass` | **真 `CoreHost` + 临时数据根** | 一次 `store.save()` 把两个键都写进磁盘（字节级证据） |
//! | `a_refused_save_never_touches_the_disk` | 假后端（静默） | 本地校验挡住时磁盘一个字节不动，回执是具名原因 |
//! | `pressing_scan_starts_a_real_scan` | 假后端（静默） | 「立即扫描」是真接线，不是只画了颗按钮 |
//! | `saving_while_a_scan_is_running_queues_the_rescan_and_says_so` | 假后端（静默） | 在飞时保存 ⇒ 重扫排队 + 回执照实说 |

use std::cell::RefCell;
use std::rc::Rc;

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::{AppCommand, AppEvent, Backend};
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::cli::Options;
use crate::pages;
use crate::theme::Families;

use super::*;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 一条 Java 分组消息 → 页面消息（与 `tests/java.rs` 同一个漏斗）。
fn java(message: pages::settings::java::Message) -> Message {
    Message::Page(pages::Message::Settings(
        pages::settings::GroupMessage::Java(message),
    ))
}

/// **主用例**：改内存 + JVM 参数 ⇒ 点保存 ⇒ 两个键都在磁盘上。
///
/// 链子全长（与本组的产品路径逐段对应）：`Message::EditMemory/EditJvm` → `State` 草稿 →
/// `Message::Save` → `store::save`（**一次** `store.save()` 写两个键）。断言落在**磁盘字节**上，
/// 不落在任何中间变量上。
///
/// M520 之前这条还断言「host 发回来的快照也变了」——那是 M204 那条动作键在 Java 这边的唯一理由，
/// 而 presenter 的 `java` 组生产者已随 M520 删掉（没有任何渲染器读它），所以那几句一起消失。
///
/// 抓得住：
/// 1. 写盘没真发生（`store::save` 的 `save()` 被删）⇒ 磁盘断言红；
/// 2. 只写了一个键（两条 `set` 被合掉一条）⇒ 另一条断言红；
/// 3. 内存那一行的草稿没接进写回（`EditMemory` 的 handler 被摘）⇒ 磁盘上还是出厂值 ⇒ 红。
///
/// 抓不住：真实鼠标点击（本用例从 `Message` 起跑）；「页面上的值是不是旧值」这一半——写盘成功后
/// 页面本来就该显示新值，旧值那一半由 `tests/java.rs` 的拒绝用例守（本地校验不过时文件一个字节
/// 不动、回执是具名原因）。
#[test]
fn saving_the_java_form_writes_both_keys_in_one_pass() {
    let dir = std::env::temp_dir().join(format!("ull-m204-java-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ULL/config")).expect("config 目录");
    let config = dir.join(".ULL/config/launcher.json");

    let env = unlucky_presenter::host::HostEnv::at_root(&dir);
    let mut app = App::with_presenter(
        Options {
            data_dir: Some(dir.clone()),
            ..Options::default()
        },
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(unlucky_presenter::host::CoreHost::new(env)),
        // 设置桥也指向同一个根：不碰用户的真配置。
        SettingsBridge::with_path(unlucky_presenter::backend::config_path(&dir)),
    );
    // 首屏：产品路径在 `on_boot` 里派的就是这一条（真 host 会发 `SettingsChanged`）。
    app.dispatch(AppCommand::RefreshAll);
    assert!(!config.is_file(), "前提：临时根里还没有设置文件");

    let _ = app.update(java(pages::settings::java::Message::EditMemory(
        "6144".to_string(),
    )));
    let _ = app.update(java(pages::settings::java::Message::EditJvm(
        "-XX:+UseG1GC".to_string(),
    )));
    let _ = app.update(java(pages::settings::java::Message::Save));

    let written = std::fs::read_to_string(&config).expect("写回之后 launcher.json 必须存在");
    assert!(
        written.contains("\"default_memory_mb\": 6144"),
        "磁盘上必须真的有 6144：{written}"
    );
    assert!(
        written.contains("-XX:+UseG1GC"),
        "磁盘上必须真的有那段 JVM 参数（同一次 save 写进去的）：{written}"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// 静默后端：只记账、不回事件（下面两条用例只关心 App 层有没有把动作接上）。
struct Recorder(Rc<RefCell<Vec<AppCommand>>>);

impl Backend for Recorder {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        Vec::new()
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.0.borrow_mut().push(command);
    }
}

/// 本地校验把保存拦下来时，**磁盘一个字节都不许动**，回执要是**具名原因**。
///
/// 为什么留这一条（M520）：原来它还有第二个断言「一次刷新都不许请求」，那个断言的对象（Java 页
/// 派发动作键）已经随 `java` 组生产者一起删了，留下它就是「用例断自己」。剩下的这两半仍然活：
/// `validate()` 在产品路径上真的挡在前面、`Notice::Refused` 真的带着具名原因。
///
/// 抓得住：把 `validate()` 从 `save_java_settings` 里摘掉（或挪到落盘之后）⇒ 128 真的写进
/// `launcher.json` ⇒ 红；把具名原因换成那句通用的「写不进去」⇒ 红。
/// 抓不住：写盘失败（IO / 只读）的回执文案（那是 `tests/java.rs` 的 `write_notice` 用例）。
#[test]
fn a_refused_save_never_touches_the_disk() {
    use pages::settings::java::Notice;

    let dir = std::env::temp_dir().join(format!("ull-m204-java-refuse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("config")).expect("config 目录");
    let path = dir.join("config/launcher.json");

    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(Recorder(Rc::new(RefCell::new(Vec::new())))),
        SettingsBridge::with_path(&path),
    );
    // 128 MB 低于 schema 的下限（512）：本地校验就该拦下，不写盘。
    let _ = app.update(java(pages::settings::java::Message::EditMemory(
        "128".to_string(),
    )));
    let _ = app.update(java(pages::settings::java::Message::Save));

    // 越界的内存要在本地就被拒（具名原因 = schema 下限 512 那条文案，不是通用的「写不进去」）。
    let notice = app
        .settings
        .java
        .notice
        .clone()
        .expect("被拒的保存必须留下一条回执");
    let Notice::Refused(reason) = notice else {
        panic!("越界的内存必须是具名的本地拒绝：{notice:?}");
    };
    assert_eq!(
        reason.label(),
        unlucky_i18n::Key::SettingsJavaReasonMemoryRange,
        "拒绝原因要落到「超出允许范围」那条文案上"
    );
    assert!(!path.exists(), "被拒的保存不许碰磁盘");

    std::fs::remove_dir_all(&dir).ok();
}

// --------------------------------------------------------------- 「立即扫描」真的接线

/// 「立即扫描」在 App 层是**真接线**的：`Message::Scan` ⇒ 起一次真扫盘（不是只画了颗按钮）。
///
/// 为什么这一条住在本文件（而不是 `tests/java.rs`）：那个文件 374 行、`tests.rs` 正好 400 行，
/// 再开一个模块文件就要往 `tests.rs` 加一行 `mod`（400 → 401，撞 `gate` 的 400 行红线）。
/// 主题上也勉强算同一族：两者都是「设置页那一组对 App 做了什么」的守卫（这条守扫描入口，
/// 上面几条守写回闭环）。
///
/// 抓得住：`on_settings_java` 的 `Message::Scan => return self.start_java_scan()` 被改成
/// `Task::none()`（只画按钮不接线 —— 用户在早期投诉里点名的那一条）⇒ `report().running`
/// 仍是 `false`、`scanning` 仍是 `None` ⇒ 红（实测见报告「变异验证」M3）。
/// 抓不住：扫描**结论**是否写对了（那是 `pages/settings/java/tests/runtime.rs` 的事），
/// 也抓不住真实鼠标点击（本用例从 `Message` 起跑）。
#[test]
fn pressing_scan_starts_a_real_scan() {
    // 用截图档构造（`Options.screenshot = Some(..)`）**只为一个目的**：让首屏那次
    // `auto_scan_java_if_due` 不发生（`hydrate_java_settings` 的截图分支灌种子后直接 return），
    // 于是「开局没有扫描在跑」这个前提是确定的。手动点「立即扫描」走的是**同一条产品代码**
    // （`start_java_scan` → `ScanSlot::start`），截图档不拦它。
    let dir = std::env::temp_dir().join(format!("ull-m204-java-scan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("config")).expect("config 目录");
    let path = dir.join("config/launcher.json");
    let mut app = App::with_presenter(
        Options {
            screenshot: Some(std::path::PathBuf::from("m204-scan.png")),
            ..Options::default()
        },
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(Recorder(Rc::new(RefCell::new(Vec::new())))),
        SettingsBridge::with_path(&path),
    );
    assert!(
        !app.settings.java.scan.report().running,
        "这一条的前提：构造时没有扫描在跑"
    );

    let _ = app.update(java(pages::settings::java::Message::Scan));

    let report = app.settings.java.scan.report();
    assert!(
        report.running,
        "「立即扫描」必须真的起一条扫描线程：{report:?}"
    );
    assert!(
        app.settings.java.scanning.is_some(),
        "状态行要能区分「正在扫描」（`scanning` 不能还是 None）"
    );

    // 别把这条用例起的真扫盘留给后面的用例：置取消位，线程会在下一个候选边界退出。
    app.settings.java.scan.cancel();
    std::fs::remove_dir_all(&dir).ok();
}

// --------------------------------------------------------------- M373：在飞时保存 ⇒ 重扫排队 + 照实说

/// 卡在作业里直到开门（或取消）的作业：让「首屏扫描还在跑」这个前提确定，不靠 `bridged_app`
/// 构造时那次**真扫本机**的快慢。
mod held {
    use std::sync::atomic::{AtomicBool, Ordering};

    static GATE: AtomicBool = AtomicBool::new(false);

    pub(super) fn open(open: bool) {
        GATE.store(open, Ordering::SeqCst);
    }

    pub(super) fn job(
        _candidates: &[unlucky_core::game::java::staged::Candidate],
        cancelled: &dyn Fn() -> bool,
        _progress: &mut dyn FnMut(usize, usize),
    ) -> Vec<crate::pages::settings::java::RuntimeRow> {
        while !GATE.load(Ordering::SeqCst) && !cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Vec::new()
    }
}

/// **M373 的主判据**：首屏扫描还在跑时保存三键 ⇒ ①回执说「重扫排在后面」而不是只说「已保存」
/// ②请求计数 = 2（首屏 1 + 保存 1）③这一轮仍在飞（队列化，不是取消并重启）。变异证明与实跑输出
/// 见 `DevDocs/artifacts/rescan/M373.md`；排队那轮扫出**新目录**这一半由
/// `pages/settings/java/tests/rescan.rs` 守（这里排上的是真扫盘作业，收尾必须撤掉）；「不在飞 ⇒
/// 回执是 `PrefsSaved`」那一档在 `java_not_running`。
#[test]
fn saving_while_a_scan_is_running_queues_the_rescan_and_says_so() {
    use pages::settings::java::scan::Outcome;
    use pages::settings::java::Notice;

    let (mut app, path) = bridged_app("java-rescan-queued");
    app.settings.java.scan = pages::settings::java::store::ScanSlot::default();
    held::open(false);
    let slot = app.settings.java.scan.clone();
    assert_eq!(
        slot.start_with(Vec::new(), Vec::new(), false, held::job),
        Outcome::Running,
        "前提：先起一轮卡住的扫描"
    );

    let home = path.parent().unwrap().parent().unwrap().to_path_buf();
    let jdks = home.join("JDKs").display().to_string();
    let _ = app.update(java(pages::settings::java::Message::EditInstallRoot(
        jdks.clone(),
    )));
    let before = slot.scan_requests();
    let _ = app.update(java(pages::settings::java::Message::SavePrefs));

    assert_eq!(
        app.settings.java.notice,
        Some(Notice::PrefsSavedRescanQueued),
        "在飞时保存：回执必须说清「已保存、扫描结束后按新目录重扫」——只说「已保存」就是说谎"
    );
    assert_eq!(before, 1, "前提：这一槽之前只请过首屏那一次");
    assert_eq!(
        slot.scan_requests(),
        before + 1,
        "保存必须再请一次重扫（在飞 ⇒ 排队，不是拒绝）"
    );
    assert!(slot.scan_queued(), "请求必须真的排在槽里");
    assert!(
        slot.report().running,
        "这一轮仍在飞：队列化不是「取消并重启」{:?}",
        slot.report()
    );
    assert_eq!(app.settings.java.prefs.install_root, jdks, "落点真的落盘了");

    // 收尾：放开并取消——排队的那一次排的是**真扫盘**作业，不撤掉就会真扫本机。
    held::open(true);
    slot.cancel();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while slot.report().running && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!slot.report().running, "取消之后线程必须退出");
    assert!(
        !slot.scan_queued(),
        "取消要把排队的那一次一起撤掉（否则用户点了取消，它还会自己跑）"
    );
    std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).ok();
}

// M373 r1 P2-3：「不在飞 ⇒ 回执是 `PrefsSaved`」那一档另开文件（`tests.rs` 的 `mod` 声明不在
// 本 mission 的 scope 里，所以从本文件按 `#[path]` 挂上去）。
#[path = "java_not_running.rs"]
mod java_not_running;
