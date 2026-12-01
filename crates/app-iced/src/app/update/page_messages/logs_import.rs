//! 「导入崩溃日志」的落点（M465）：日志页那颗按钮 → 系统文件选择框 → `AppCommand::ImportCrashLog`。
//!
//! ## 为什么这个 mission 只差这一段
//!
//! M458 就把 presenter 那一侧写完了（`host/dispatch.rs:123`：读文件 → 规则引擎 → `DiagnosisReady`
//! 或一条 Warn 提示），但 iced 侧**零派发**——整条链缺的只是「谁来给这个路径」。缺的原因登记在
//! `pages/content/packui.rs` / `presenter/host/saves.rs` / `core::launch::crash_bundle`：本仓没有
//! 原生文件选择框依赖。M465 引了 `rfd`（用户 2026-11-21 批准「第5点可以要」），本文件就是那条
//! 从按钮到命令的接线。
//!
//! ## 三层，各管一件事
//!
//! | 层 | 做什么 | 谁验 |
//! |---|---|---|
//! | [`choose_file`] | **唯一**碰 `rfd` 的地方：开框、返回选中的路径 | 真机（本机能不能开框见报告「没验的部分」） |
//! | [`on_result`] | 选择框的结果落点：`Some` 派命令、`None` 分「取消」与「本机没有对话框后端」 | `logs_import_tests`（注入假结果，断言 `AppCommand` 队列与提示） |
//! | presenter | 读文件 / 认不认得出问题 / 提示文案 | presenter 自己的用例（`host/logs_tests.rs`） |
//!
//! 分成两层不是为好看：**对话框本身不可注入**（`pick_file` 是同步阻塞的原生模态），所以判据必须
//! 落在对话框**后面**那一层——`on_result(app, Option<PathBuf>, missing_backend)` 就是那个注入点。
//! 用例直接喂 `Some(path)` / `None` / `missing_backend`，不需要真开框，也不会因为跑测试的机器
//! 没有桌面而假红。
//!
//! ## 四个边界归谁
//!
//! | 场景 | 这里做什么 | 为什么在这一层 |
//! |---|---|---|
//! | 用户取消 | `None` + 后端在 ⇒ **直接 return**：不报错、不清正文、不弹提示 | 「取消」不是错误，UI 什么都不该变 |
//! | **本机没有对话框后端**（Linux 没有 portal、也没有 zenity） | `None` + 探测说不存在 ⇒ **一条 Warn 提示说明原因** | 见下一节：rfd 在这种情况下返回的也是 `None`，不解释就成了「点了没反应」 |
//! | 选的不是崩溃日志 | 照样派命令 | 判「像不像崩溃日志」要靠规则引擎（认不认得出问题），**不在文件名或扩展名上预筛**——`hs_err_pid1234.log` / `crash-2024-…-client.txt` / 用户改过名的 `.txt` 都有，按后缀筛就是静默拒绝 |
//! | 文件不可读 / 没权限 | 照样派命令 | 同上：读盘失败的理由只有读的时候才知道，错误由 presenter 变成一条 Warn 提示 |
//!
//! 也就是说本层**不做任何文件预检**：一遍 `is_file()` / 一次 `read` 在这里都是第二份真相，
//! 而它的后果是把 presenter 的提示路径短路成「点了没反应」。
//!
//! ## 为什么「没有后端」要有自己的一条路
//!
//! rfd 的 xdg-portal 后端在**没有 portal 服务、也没有 `zenity`** 时不会报错：它 `log::error!`
//! 一行然后返回 `None`（`xdg_desktop_portal.rs:104` → `linux/zenity.rs:40`）——**与「用户取消」
//! 同一个返回值**。照「取消就静默」做，用户点下去什么都看不到，也无法区分自己是不是点错了。
//! 所以 `None` 分两条：探测说后端不在 ⇒ 提示；否则⇒ 当作取消。
//!
//! **探测只用来解释，不用来禁入口**：判据是 `DBUS_SESSION_BUS_ADDRESS` 有没有 + `PATH` 里有没有
//! `zenity`，这两条都是**近似**（bus 在但没有 portal 服务是可能的）。拿近似判据把一个真能用的
//! 入口置灰，比「点了弹一句提示」更坏——所以按钮永远可点，探到没有才解释。
//!
//! ## 对话框本身的两个取舍
//!
//! - **不加扩展名过滤器**：`rfd` 的 `add_filter` 在 Windows 上是**默认过滤**——用户看不见不匹配的
//!   文件，界面上也没有任何「为什么我的文件不在」。这正是上面那条「不许静默拒绝」的另一半。
//! - **不设父窗口**：`set_parent` 要 `HasWindowHandle`，而 `update` 这一层拿不到窗口句柄
//!   （iced 只在 `window::Event` 里给）。代价是对话框不是严格模态的（用户还能点启动器的其它部分），
//!   收益是不为此把窗口句柄从订阅里一路搬进状态层。登记在报告「没验 / 没做」一节。
//!
//! Linux 的运行期依赖写在 `packaging/docs/runtime-deps.md` §4。

use std::path::PathBuf;

use unlucky_i18n::catalog::Key;
use unlucky_presenter::dto::AppCommand;
use unlucky_presenter::toast::ToastKind;

use crate::app::diag::diag;
use crate::app::state::App;

/// 用户点了「导入崩溃日志」：探测后端 → 开系统文件选择框 → 按结果落地。
pub(in crate::app) fn pick(app: &mut App) {
    let picked = choose_file(app);
    on_picked(app, picked);
}

/// 选择框的结果落点（**可注入的判据点**，见模块文档的三层表）——后端探测由 [`backend_missing`] 喂。
pub(in crate::app) fn on_picked(app: &mut App, picked: Option<PathBuf>) {
    on_result(app, picked, backend_missing());
}

/// 结果落地（**判据打这一层**：四个边界里的前两个在这里分开）。
///
/// - `picked = Some(path)`：原样交给 presenter（不做任何文件预检，理由见模块文档的边界表）；
/// - `picked = None, missing_backend = false`：用户取消 ⇒ **什么都不做**，尤其**不清**
///   `log_lines` / `diagnosis`（用户刚打开一场历史会话，点开框又取消，正文不该消失）；
/// - `picked = None, missing_backend = true`：本机没有对话框后端 ⇒ 一条 Warn 提示说明原因。
///   文案走目录（[`Key::LogsPickerUnavailable`]），语气是「这台机器缺什么」，不是「你操作错了」。
pub(in crate::app) fn on_result(app: &mut App, picked: Option<PathBuf>, missing_backend: bool) {
    let Some(path) = picked else {
        if missing_backend {
            let text = app.lang().catalog().text(Key::LogsPickerUnavailable);
            app.state.toasts.push(ToastKind::Warn, text);
            diag!("[logs] 文件选择框没有后端（Linux：需 xdg-desktop-portal 或 zenity）");
            return;
        }
        // 这一行只是取证：真「取消」不该对用户说什么，一句提示都不弹才对。
        diag!("[logs] 文件选择框没有返回文件（用户取消）");
        return;
    };
    // `to_string_lossy`：presenter 的 `analyze_crash_file` 收 `&str`（那是 M458 定的契约）。
    // 非 UTF-8 路径会带替换字符、读不到文件 ⇒ presenter 回一条「找不到崩溃日志」的 Warn 提示，
    // 不会静默。要根治得让命令收 `PathBuf`，那是 presenter 侧的契约改动，不在本 mission 里。
    app.dispatch(AppCommand::ImportCrashLog(
        path.to_string_lossy().into_owned(),
    ));
}

/// 打开系统文件选择框（**全仓唯一**的 `rfd` 调用点）。
///
/// 标题取自目录（[`Key::LogsImportCrash`]）：同一句话既是按钮文案也是对话框标题，中英各出各的。
/// 无过滤器、无父窗口的理由见模块文档。
fn choose_file(app: &App) -> Option<PathBuf> {
    let title = app.lang().catalog().text(Key::LogsImportCrash);
    rfd::FileDialog::new().set_title(title).pick_file()
}

/// 本机有没有「原生对话框后端」。
///
/// Windows / macOS 走系统自带的对话框（`IFileOpenDialog` / `NSOpenPanel`），**恒为有**；
/// 只有 Linux 可能两套都没有——那里两个候选后端是 xdg portal（跑在会话 D-Bus 上）与 `zenity`
/// （一个可执行文件）。判据见模块文档「为什么『没有后端』要有自己的一条路」。
#[cfg(target_os = "linux")]
fn backend_missing() -> bool {
    let portal = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|bus| !bus.is_empty());
    !portal && !on_path("zenity")
}

/// 见 [`backend_missing`]：非 Linux 平台恒有后端，这个函数是**编译期死代码**的分支。
#[cfg(not(target_os = "linux"))]
fn backend_missing() -> bool {
    false
}

/// `PATH` 里有没有这个可执行文件（只在 Linux 上用到）。
///
/// 不调外部命令（`which`）：那是 **spawn 一个子进程**，而本仓对子进程只有一条纪律
/// （`core::platform::child::quiet*`，Windows 还要 `CREATE_NO_WINDOW`）。这里只是在几个目录里
/// 找一个文件，不启进程，比那套便宜也简单。
#[cfg(target_os = "linux")]
fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            let candidate = dir.join(program);
            candidate.is_file()
        })
    })
}
