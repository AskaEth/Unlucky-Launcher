//! 后台任务的回流消息：`HostTask` 是**主**「线程 → host」载荷（M648 起还有一条窄槽，见下）。
//!
//! 线程只做 core 调用（网络/磁盘），产出的都是 `crate::dto` 的 DTO；
//! host 的 `tick` 把它们翻成 [`crate::dto::CoreEvent`]。
//! 这样「跨线程传的是什么」在一处看全，也不会出现半成品领域类型漏回 UI。
//!
//! # 第二条线程 → host 通道（M648，明账）
//!
//! 启动刷新的「会话列表 / Java 页」两段经 `host/logs/refresh.rs` 的 `Startup::outbox`
//! （`Arc<Mutex<Vec<Reply>>>`）回 host，**不经 `HostTask`**。为什么允许：
//!
//! 1. `HostTask` 的穷尽 match 在 `host/handle.rs`；M648 的文件作用域不含它，加变体必然 E0004；
//! 2. 这条通道仍然由 [`spawn`] 起线程、由 `CoreHost::tick` 收口、经**同一个** `CoreHost::send`
//!    发**既有** `CoreEvent`（UI 与用例看到的事件没有第三种）；
//! 3. 回执带启动代次 + 发车时的已发计数，两道防过期闸只在这条窄槽上。
//!
//! **后续怎么折回 `HostTask`**：放开 `handle.rs` 后加
//! `HostTask::StartupLogs { epoch, sent, sessions }` / `HostTask::StartupJava { epoch, sent, page }`
//! 两个变体，在 `handle` 里做同样的代次/计数判断，再删掉 `Startup::outbox` 与
//! `CoreHost::settle_startup_replies`。折回之前，**本文件的「唯一通道」前提不成立**——
//! 新增线程回程要么走 `HostTask`（首选），要么按上面三条登记到这个清单里。
//!
//! # 日志那条不当后台任务（M383）
//!
//! 曾经有四个变体专给日志：`Logs`（会话列表 + 行 + 诊断）、`Tail`（实时增量）、`Crash`（崩溃分析）、
//! `Sessions`（只换左栏）。四个都**零构造点**——日志读的是本地 JSONL 与索引，读一次是毫秒级，
//! 早就改成在 host 线程上同步做完了：[`super::CoreHost`] 的 `RefreshLogSessions` /
//! `OpenLogSession` / `ImportCrashLog` 直接 `send(CoreEvent::…)`，实时尾随走
//! `handle::poll_tail`（发 `CoreEvent::LogAppended`）。留着这四变体等于给同一条通道留两份
//! 互不相干的实现，接手的人会以为真有后台日志线程。M383 按「零构造点 ⇒ 删」处置。
//!
//! **M587 更正了其中一条的前提**：`open_session` 的读**不是**毫秒级。M580 实测 20 万行 /
//! 24 MB 的会话整份解析要 3.7~4.3 s，压在 UI 线程上就是「点开一场历史日志，界面冻住 4 秒」。
//! 所以只把**整份读取**搬回后台（[`HostTask::LogSession`]，形状抄最贴近的
//! [`HostTask::Instances`]：读盘快照 + 代次丢弃），会话列表 / 尾随 / 导入仍在 host 线程上同步。
//! 不是把 M383 那四个变体复活：它们零调用点的结论仍然成立，这次只加一个**有真构造点**的。
//!
//! **M648 再更正一条**：**启动那一次的会话列表**（`refresh_all` 里）不再同步——它可能读很大的
//! 索引，已搬到 `host/logs/refresh.rs` 的窄槽（见上）。剩下的日志路径仍是同步：手动
//! `RefreshLogSessions`、实时尾随、`ImportCrashLog`、以及 `LaunchEnd` / `InstallDone` 后那次
//! 「重列会话」；它们读的是小索引或必须与尾随器同刻对齐。
//!
//! **M605 再补一个只诊断变体**（[`HostTask::Diagnosis`]）：崩溃页的自动判据要问「规则有没有
//! 确定结论」，而 `LaunchFinished` 不带它。它与 [`HostTask::LogSession`] 的区别是回程**只发**
//! `DiagnosisReady`（不换日志正文、不换选中身份），构造点是 app 派发的
//! `AppCommand::DiagnoseSession`——**只有自动判据的除 ④ 以外的门槛都成立时才问**，AI 关着时这条读取
//! 根本不会发生（崩溃页因此与 M604 逐字段相同）。

use std::sync::mpsc::{Receiver, Sender};

use crate::dto::{
    // 主线（M109 ContentResults / M105 LoaderKind / M113 PackEvent）与 M114 的账户轨并集。
    AccountView,
    AuthlibLoginView,
    ContentDetail,
    ContentFailure,
    ContentResults,
    DeviceLoginView,
    InstallProgressView,
    InstanceId,
    InstanceRuntime,
    InstanceSummary,
    JavaPageView,
    LaunchFinished,
    LoaderKind,
    NoticeView,
    PackEvent,
    Reason,
    SessionId,
    SkinImage,
    VersionSummary,
};
use crate::toast::Toast;

/// 后台任务 → host 的消息。
#[derive(Debug, Clone, PartialEq)]
pub enum HostTask {
    /// 版本清单（下载页）
    ///
    /// `Err` 是**结构化原因**（M686：稳定码 + ASCII 参数 + 旧中文 `prose`），不再是拼好的中文串——
    /// Toast 按码现求，见 `handle.rs` 的 `toast_keyed_reason` 出口。
    Versions(Result<Vec<VersionSummary>, Reason>),
    /// 实例快照（M302：扫盘在后台线程，回程靠代次判「谁说了算」）
    ///
    /// 载荷里**只有**扫盘结果（每条运行时态都是 `Idle`）：把运行时态盖回去要读 host 自己的
    /// `launches/pending/failed`，那一半留在 host 线程（见 `handle::apply_instances`）。
    Instances {
        /// 发起这次扫描时领的代次（[`super::game::Scan`]）；与当代次不符 = 已有更新的刷新在飞，
        /// 这份结果过期了（可能带着刚被删掉的实例），一律丢。
        epoch: u64,
        /// 扫出来的磁贴
        instances: Vec<InstanceSummary>,
        /// 纯扫盘耗时（毫秒）：可观测口径，回归时拿它比快慢（不是"感觉快了"）
        elapsed_ms: u64,
    },
    /// 加载器版本清单（下载页「安装选项」的下拉）
    LoaderVersions {
        /// 加载器种类
        kind: LoaderKind,
        /// 目标原版版本（缓存键的一部分，回传原样）
        mc_version: String,
        /// `Ok(最新在前)` / `Err(结构化原因：稳定码 + ASCII 参数，M686)`
        result: Result<Vec<String>, Reason>,
    },
    /// 内容库检索（M109；`Err` = 失败大类 + 一句人读原因）
    Content(Box<Result<ContentResults, ContentFailure>>),
    /// 内容库项目详情 + 版本列表（M162）：项目 id 随载荷一起回来（迟到结果靠它判）
    ContentDetail {
        /// 请求时选中的项目 id
        project: String,
        /// `Ok` = 详情；`Err` = 失败大类 + 原因
        result: Box<Result<ContentDetail, ContentFailure>>,
    },
    // M113: import/export
    /// 导入/导出（M113）：一条事件 + 任务代次
    ///
    /// 代次是 **pack 自己的一条**（`host::addon::pack` 的 `pack_epoch()`，按 host 分开），**不**与
    /// [`HostTask::Install`] 的 `CoreHost::install_epoch` 共用 —— 共用会让「关一次导入面板」
    /// 把下载页正在跑的安装静默丢掉（复审 r1 P2-7）。取消/关面板之后回来的旧事件按这条代次
    /// 丢掉，面板不会被重新点亮。
    Pack {
        /// 事件载荷（进度 / 结果 / 探测诊断 / 预检 / 完成）
        event: Box<PackEvent>,
        /// 任务代次
        epoch: u64,
    },
    // M223: 导入已有版本
    /// 扫描 / 预检 / 确认的结果（一条事件 + 任务代次）
    ///
    /// 代次是 adopt 自己的（`CoreHost::adopt_epoch`），**不**与安装或 pack 的代次共用：
    /// 关一次导入面板不该把下载页在跑的安装静默丢掉。
    Adopt {
        /// 事件载荷（扫描 / 预检 / 完成 / 失败）
        event: Box<crate::dto::AdoptEvent>,
        /// 任务代次
        epoch: u64,
    },
    /// 历史会话的整份读取回程（M587）。
    ///
    /// 由 `host::logs_load::spawn_read` 在后台线程构造；`epoch` 是打开请求的代次，
    /// 与 `CoreHost::log_epoch` 不符 ⇒ 这份结果属于一次已被顶掉的请求，整份丢掉。
    LogSession(Box<super::logs_load::LogLoad>),
    /// 崩溃会话的**只诊断**回程（M605）。
    ///
    /// 由 `host::logs_load::spawn_diagnosis` 在后台线程构造。与 [`Self::LogSession`] 的区别：
    /// 只带规则引擎结论，**不碰**日志正文与选中身份（崩溃窗要等它判「规则有没有把握」，
    /// 但不能因为一次自动分析把主窗的日志页换掉）。
    Diagnosis {
        /// 这一条结论属于哪一场（会话不在索引里时回传请求时的 id）。
        session: SessionId,
        /// 规则引擎结论（`None` = 没有结论，收口时补 `host::no_conclusion`）。
        report: Option<Box<crate::dto::DiagnosisReport>>,
    },
    /// 安装进度（高频，host 只做聚合与转发）
    Install {
        /// 进度快照
        progress: Box<InstallProgressView>,
        /// 任务代次（[`super::CoreHost`] 的 `install_epoch`）
        ///
        /// 取消/重新开工都会把代次 +1，于是**旧任务还在飞的事件**带着旧代次回来，
        /// host 一眼就能认出来并丢掉。没有这一层的话：取消后 `InstallProgress(None)` 刚把面板
        /// 收回，下一条「下载中」事件立刻把它点亮——用户看到的就是「点了取消没反应」（M105 实测）。
        epoch: u64,
    },
    /// 安装收尾（成功带实例名，失败带**大类 + 文案**）
    InstallDone {
        /// 最终进度快照
        progress: Box<InstallProgressView>,
        /// 成功时为 `Ok(实例名)`；失败时带分类（离线 ≠ 查无此项）
        result: Result<String, ContentFailure>,
        /// 任务代次（语义同 [`HostTask::Install`] 的 `epoch`）
        epoch: u64,
    },
    /// **新建实例**安装成功（M722）：登记返回的稳定 id。
    ///
    /// 与 [`HostTask::InstallDone`] 分开：那条的成功载荷只有**实例名**，而 UI 要「选中新实例」必须
    /// 拿 id（同名不同版本、或复用已有档案时名字都不是身份）。这里只由版本安装的成功分支发一次，
    /// 内容安装（把 mod 装进已有实例）没有新实例，不发。
    InstanceInstalled {
        /// 新实例 id
        id: InstanceId,
    },
    /// 账户列表
    Accounts(Vec<AccountView>),
    /// 设备码登录状态
    Login(Box<DeviceLoginView>),
    /// 第三方轨（authlib-injector）登录/校验状态
    Authlib(Box<AuthlibLoginView>),
    /// 账户皮肤抓取结果（`skin = None` = 没取到；UI 退回首字母块）
    Avatar {
        /// 账户 id
        id: String,
        /// 皮肤原图
        skin: Option<SkinImage>,
    },
    /// Java 页（发行版/回退链/运行时）
    Java(Box<JavaPageView>),
    /// 启动开始（pid + 会话 id）
    LaunchStarted {
        /// 实例 id
        id: InstanceId,
        /// 会话 id
        session_id: SessionId,
        /// 进程号
        pid: u32,
    },
    /// 启动阶段推进（磁贴进度环）
    Runtime {
        /// 实例 id
        id: InstanceId,
        /// 阶段状态
        runtime: InstanceRuntime,
    },
    /// 启动收尾
    LaunchEnd(Box<LaunchFinished>),
    /// 横幅通知（隔离切换提示等）
    Notice(Box<NoticeView>),
    /// Toast
    Toast(Box<Toast>),
    /// 自更新（M159）：检查/应用的回报（载荷已翻成 DTO，见 `host::update::Report`）
    Update(Box<crate::host::update::Report>),
    /// 本地 Mod 列表 / 启停（M224）：列表快照或具名失败（见 `host::mods::Report`）
    Mods(Box<super::mods::Report>),
    /// 实例存档 / 截图的只读列表（M235）：快照或具名失败（见 `host::saves::Report`）
    Saves(Box<super::saves::Report>),
}

/// 后台线程用的发送端（`Sender` 克隆即可）。
pub type JobSender = Sender<HostTask>;

/// host 侧的接收端。
pub type JobReceiver = Receiver<HostTask>;

/// 建一对通道。
pub fn channel() -> (JobSender, JobReceiver) {
    std::sync::mpsc::channel()
}

/// 起一个带名字的后台线程（名字只进 panic 信息，方便定位）。
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name(format!("ull-host-{name}"))
        .spawn(job)
        .unwrap_or_else(|error| panic!("起不来后台线程 {name}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_carries_tasks_across_threads() {
        let (tx, rx) = channel();
        let handle = spawn("test", move || {
            tx.send(HostTask::Toast(Box::new(Toast {
                id: 1,
                ..Toast::text_only(crate::toast::ToastKind::Info, "hi")
            })))
            .expect("发送");
        });
        handle.join().expect("线程结束");
        let task = rx.recv().expect("收到");
        assert!(matches!(task, HostTask::Toast(toast) if toast.text == "hi"));
    }
}
