//! M465 用例的**共用夹具**：假后端 + 几条事件构造器。
//!
//! 拆成独立文件只为守 400 行硬线（AGENTS §3.1）：三个用例文件各自装一件事，夹具只写一份。
//! 每个条目都加了 `pub(super)`，于是 `logs_import_tests` 与 `logs_import_attr_tests` 都能用，
//! 而它们在 `#[cfg(test)]` 之外不存在（只有 `mod` 声明那一行带 `cfg(test)`）。
//!
//! ## 假后端替身的是谁
//!
//! [`Scripted`] 替的是 `presenter/host/dispatch.rs:123` 那一条 `ImportCrashLog` 臂的**两个出口**
//! （`Ok` → `DiagnosisReady`，`Err` → 一条 Warn Toast）——不是替那个函数本身。真函数在 presenter 里，
//! 有自己的用例（含「文件不存在」一条）。本夹具验的是 iced 侧对两个出口的反应。

use std::cell::RefCell;
use std::rc::Rc;

use unlucky_presenter::dto::{
    AppCommand, AppEvent, Backend, CoreEvent, Diagnosis, DiagnosisReport, DiagnosisSeverity,
    LiveLogBatch, LogLevel, LogLine,
};
use unlucky_presenter::settings_bridge::SettingsBridge;
use unlucky_presenter::toast::{Toast, ToastKind};

use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// presenter 的回执替身（见模块文档「两种后端」）。
///
/// - `seed`：`drain_events` 一次性交出的夹具事件（会话 / 历史视图），交完即空；
/// - `reply`：`ImportCrashLog` 到达时排进队列的那**一条**答复，`None` = 不回（= 还在飞）。
pub(super) struct Scripted {
    log: Rc<RefCell<Vec<AppCommand>>>,
    pub(super) seed: Vec<AppEvent>,
    pub(super) reply: Option<AppEvent>,
}

impl Backend for Scripted {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        std::mem::take(&mut self.seed)
    }

    fn dispatch(&mut self, command: AppCommand) {
        if matches!(&command, AppCommand::ImportCrashLog(_)) {
            if let Some(reply) = self.reply.take() {
                self.seed.push(reply);
            }
        }
        self.log.borrow_mut().push(command);
    }
}

/// 不碰磁盘的 App（mock 数据 + 内存设置桥）。`seed` 为后端一次性交出的夹具事件。
pub(super) fn headless_with(
    seed: Vec<AppEvent>,
    reply: Option<AppEvent>,
) -> (App, Rc<RefCell<Vec<AppCommand>>>) {
    let log: Rc<RefCell<Vec<AppCommand>>> = Rc::new(RefCell::new(Vec::new()));
    let backend = Scripted {
        log: Rc::clone(&log),
        seed,
        reply,
    };
    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        unlucky_design::color::SchemeFlavor::Light,
        Box::new(backend),
        SettingsBridge::memory_only(),
    );
    // 夹具事件可能已被 `with_presenter` 抽干；再 pump 一次是幂等的（队列空 = 什么都不做）。
    app.pump();
    (app, log)
}

/// 一条实时日志行（夹具：让「正文」有内容，于是「取消不许清正文」可判）。
pub(super) fn live_line() -> AppEvent {
    AppEvent::Core(CoreEvent::LogAppended(LiveLogBatch {
        session: "s-live".to_string(),
        lines: vec![LogLine {
            text: "[12:00:00] [main/INFO]: hello".to_string(),
            level: LogLevel::Info,
        }],
        running: true,
    }))
}

/// presenter 对 `ImportCrashLog` 的**失败**出口：一条 Warn 提示（`host/dispatch.rs` 的
/// `ImportCrashLog` `Err` 臂）。
///
/// **M475 更正**：这条出口的文案**不再取自 presenter**。那 4 条中文已经键化——presenter 现在交的是
/// `CrashImportError { code, args }`（稳定码 + 参数），句子由目录按 key 现求。所以 `text` 在这里只是
/// **样例载荷**：本夹具替的是「app 收到一条 Warn Toast」这件事，不替 presenter 的取值；断言也照旧
/// **不**比对文案，只判「有一条非空的 Warn 提示」。
pub(super) fn warn_reply(text: &str) -> AppEvent {
    AppEvent::Toast(Toast::text_only(ToastKind::Warn, text))
}

/// presenter 对 `ImportCrashLog` 的**成功**出口：`DiagnosisReady`，会话 id 是 `file:<文件名>`。
///
/// 这正是 M458 定的形状：**不发身份**（没有 `LogSessionOpened`），所以这个 id 永远不在会话索引里。
pub(super) fn diagnosis_reply(session: &str) -> AppEvent {
    AppEvent::Core(CoreEvent::DiagnosisReady(DiagnosisReport {
        session: session.to_string(),
        diagnosis: Diagnosis {
            rule: "graphics.opengl_not_supported".to_string(),
            cause_key: "diagnose.cause.graphics.opengl_not_supported".to_string(),
            severity: DiagnosisSeverity::Warning,
            confidence: 85,
            groups: Default::default(),
            system_text: None,
            fix: None,
        },
    }))
}
