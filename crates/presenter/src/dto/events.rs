//! 事件与指令：core/agent → app 的事件队列，app → core/agent 的用户意图。
//!
//! 三条通道（01c §5）：①不可变快照发布（`*Changed` 整体替换）②事件流（`LogAppended` /
//! `InstallProgress` / `DeviceLoginChanged`）③注入的显示服务（先落成事件，见 `DialogRequested`）。
//! 全部类型 `Serialize + Deserialize`：这是 IPC 契约（AGENTS §6）。

use serde::{Deserialize, Serialize};

use crate::dialogs::{DialogId, DialogRequest};
use crate::dto::CreateRequest;
use crate::dto::{
    // 主线（M109 的 Content* / M113 的 Pack*）与 M114 的 Authlib*/AccountNotice 的并集。
    AccountNotice,
    AccountView,
    AdoptCommand,
    AdoptEvent,
    AgentEvent,
    AuthlibLoginView,
    AuthlibRequest,
    ContentInstallRequest,
    ContentQuery,
    ContentResults,
    DeviceLoginView,
    DiagnosisReport,
    InstallProgressView,
    InstanceId,
    InstancePhase,
    InstanceRuntime,
    InstanceSummary,
    JavaPageView,
    LaunchArgsPatch,
    LaunchBlockedView,
    LaunchFailureView,
    LoaderKind,
    LogLine,
    LogOutcome,
    LogSession,
    ModFailureView,
    ModListView,
    ModsCommand,
    NoticeView,
    PackCommand,
    PackEvent,
    SavesCommand,
    SavesFailureView,
    SavesListView,
    SessionId,
    SettingGroupView,
    // M159: 自更新 —— 一条快照整体替换
    UpdateView,
    VersionCategory,
    VersionSummary,
};
use crate::toast::Toast;

// M224：`AppCommand` 的构造器（从本文件搬出去守 400 行硬线，纯搬移）
mod commands;

/// 启动会话的一段实时日志（host 尾随 JSONL 后按批次发）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveLogBatch {
    /// 会话 id
    pub session: SessionId,
    /// 新行（M644：打开正在跑的会话时是整场重读——页面先清正文，再整批收下）
    pub lines: Vec<LogLine>,
    /// 会话是否还在跑（false = 收尾，可以触发诊断/刷新列表）
    pub running: bool,
}

/// 一次启动收尾（磁贴状态回写 + 日志页会话列表刷新）。
///
/// **不带人读散文**（M161）：早先这里有一个 `summary: String`，内容是 presenter 拼的中文
/// （`正常退出` / `崩溃（exit 1）` / `启动失败：找不到 Java`）。于是英文界面上弹出的是中文 Toast，
/// 磁贴那行还叠成「Launch failed · 启动失败：…」。现在只给**结构**，文案由 app 层按 key 现求
/// （与 `InstallCancelled` 同一条纪律：presenter 不依赖 `unlucky-i18n`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchFinished {
    /// 实例 id
    pub id: InstanceId,
    /// 会话 id
    pub session: SessionId,
    /// 结局
    pub outcome: LogOutcome,
    /// 进程退出码（`None` = 进程没起来 / 平台没给）
    pub exit_code: Option<i32>,
    /// 从 spawn 到收尾的毫秒数（没起来时是 0）
    pub uptime_ms: u64,
    /// 失败发生在哪一步（`None` = 这一场没有装配/启动阶段的失败；
    /// 「跑起来又崩了」看 `outcome`）
    pub failure: Option<LaunchFailureView>,
    /// 是不是**启动器自己**结束的（用户点停止 / `tree_kill`；判据见
    /// `core::launch::launcher_stopped`）。`outcome` 三值不变；外部强杀（D10）为 `false`。
    pub killed: bool,
    /// 是不是**被外部程序结束**的（任务管理器 / `taskkill /F`；D10，判据在 core）。
    /// 与 [`Self::killed`] 互斥、同为 core `ExitAnalysis` 的直接投影（**不用退出码二次推导**）。
    /// 展示层据此与「游戏崩溃」分开：外部结束不开崩溃窗、Toast / 失败框换文案、日志页多一档。
    /// 覆盖边界：只命中「Windows exit 1 + 零错误输出」；stderr 有噪声的场次仍按崩溃显示。
    #[serde(default)]
    pub terminated_externally: bool,
}

/// core 侧事件（不可变快照发布 + 事件流，01c §5 的三条通道之二）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CoreEvent {
    /// 实例列表整体刷新
    InstancesChanged(Vec<InstanceSummary>),
    /// 实例列表的首屏三态变化（M302）。
    ///
    /// 只发「没就绪」的两态：`Scanning` = 新一轮扫描起跑（冷启动 / 点了「重新扫描」），
    /// `Stalled` = 起跑后超过 `host::game::refresh::SCAN_STALL`（15 s）仍没快照。
    /// **`Ready` 不从这里发**：收到 [`CoreEvent::InstancesChanged`] 本身就是就绪的判据
    /// （一条通道一个含义，免得「快照到了但没就绪」这种不可能态被写出来）。
    InstancePhaseChanged(InstancePhase),
    /// 单个实例运行时状态变化（启动进度/运行中/失败）
    InstanceRuntimeChanged {
        /// 实例 id
        id: InstanceId,
        /// 新状态
        runtime: InstanceRuntime,
    },
    /// 下载页版本列表刷新
    VersionListChanged(Vec<VersionSummary>),
    /// 日志会话列表刷新
    LogSessionsChanged(Vec<LogSession>),
    /// 当前会话日志行刷新（整批替换）
    LogLinesChanged(Vec<LogLine>),
    /// 刚打开的历史会话（M458）：页面上这批日志行**属于哪一场**。
    ///
    /// 为什么单独一条而不是往 [`Self::LogLinesChanged`] 里加字段：那是全仓构造点最多的载荷
    /// （host / mock / demo / 一堆测试），动形状的代价远大于收益；而「行属于谁」与「行」
    /// 本来就是两件事——实时路径 [`Self::LogAppended`] 正因为它自带 `session`，
    /// reducer 才一直能写对 `selected_session`（`state/live.rs`）。历史路径缺的正是这一句身份。
    ///
    /// 载荷**必须是会话索引里的真 id**：页面拿它和 `log_sessions.id` 比对（选择器高亮），
    /// 前缀或 `ImportCrashLog` 的 `file:<文件名>` 都配不上任何一行。写入口只有
    /// `host::logs::open`（解析成功才发这一条）。
    LogSessionOpened(SessionId),
    /// 历史会话的正文正在**后台读取**（M587）。
    ///
    /// `Some(id)` = 用户点了这一场，作业已派出：上一场的正文与结论都作废，页面画加载态。
    ///
    /// 载荷与 [`Self::LogSessionOpened`] 同口径（索引里的真 id）；旧结果丢不丢靠 host 的请求代次（`host/logs_load.rs`）。
    ///
    /// `None` = 那次作业被作废（又开了别的会话 / 导入崩溃日志顶掉正文），页面收起加载态、正文保持现状。
    LogSessionLoading(Option<SessionId>),
    /// 实时日志增量（启动中尾随 JSONL；`running=false` 表示会话收尾）
    LogAppended(LiveLogBatch),
    /// 启动收尾（磁贴状态回写 + toast）
    LaunchFinished(LaunchFinished),
    /// 启动**被拦下**（M331）：Java 与目标版本不符，且用户没显式指定要试那个 Java。
    ///
    /// 与 [`Self::LaunchFinished`] 分开是语义上必须的：那一族说的是「进程起过又挂了」，
    /// 这里是**根本没有受理进程**（`Launcher::spawn` 一次都没调用）。混成一条，磁贴就会写
    /// 「启动失败」，用户会去翻一个不存在的崩溃现场。界面收到它弹的是**启动前**的对话框
    /// （三个出口见 [`LaunchBlockedView`]：去设置改 Java / 仍要启动 / 下载 Java {major}），
    /// 不是崩溃卡片。
    LaunchBlocked(Box<LaunchBlockedView>),
    /// 诊断结论产出
    DiagnosisReady(DiagnosisReport),
    /// 账户列表刷新
    AccountsChanged(Vec<AccountView>),
    /// 微软登录状态刷新
    DeviceLoginChanged(DeviceLoginView),
    /// 第三方轨（authlib-injector）登录/校验状态刷新
    AuthlibLoginChanged(AuthlibLoginView),
    /// 账户页横幅（添加/删除/切换的结果；`None` = 清掉横幅）
    AccountNoticeChanged(Option<AccountNotice>),
    /// Java 页快照（发行版/回退链/运行时）
    JavaChanged(JavaPageView),
    /// 安装进度（`None` = 清掉进度面板）
    InstallProgress(Option<InstallProgressView>),
    /// **新建实例**安装成功的新实例 id（M722）：取消 / 失败不发，UI 据此跳实例页并选中。
    InstanceInstalled(InstanceId),
    /// 用户取消了安装（**不带人读文案**）
    ///
    /// 为什么只有信号没有文本：`presenter` 不依赖 `unlucky-i18n`，任何写死的中文都会和
    /// 页面语言打架（下载页目前渲染英文，一条中文 Toast 会**同屏一中一英**，复审 P2-2）。
    /// 文案由 app 层按 `Key` 现求：见 `pages::download::cancelled_toast`。
    InstallCancelled,
    /// 某 (加载器, 原版版本) 可用的加载器版本列表（下载页「安装选项」的版本下拉）。
    ///
    /// `result` 用 `Result` 而不是空列表：**取不到**与**确实没有**是两件事，
    /// 前者要给具名错误（不许让下拉显示成空还以为能装），后者是「这个组合官方就没有版本」。
    LoaderVersions {
        /// 加载器种类
        kind: LoaderKind,
        /// 目标原版版本
        mc_version: String,
        /// `Ok(最新在前)` / `Err(人读原因)`
        result: Result<Vec<String>, String>,
    },
    /// 设置分组刷新（设置页右栏）
    SettingsChanged(Vec<SettingGroupView>),
    /// 横幅通知刷新（隔离切换提示/启动失败等）
    NoticesChanged(Vec<NoticeView>),
    /// 内容库检索结果（M109）：**整批替换**（同一份 `query` 的命中项，含分页游标）
    ContentResults(Box<ContentResults>),
    /// 内容库检索失败（M109；M162 起带大类）：没网 / 站点 5xx / 缺密钥要能分开画
    ContentFailed(Box<crate::dto::ContentFailure>),
    /// 内容库项目详情 + 版本列表（M162）：`project` 是**请求时**选中的 id，迟到结果靠它判。
    ContentDetail {
        /// 请求时选中的项目 id
        project: String,
        /// `Ok` = 详情；`Err` = 失败大类 + 原因
        result: Box<Result<crate::dto::ContentDetail, crate::dto::ContentFailure>>,
    },
    // M113: import/export
    /// 导入/导出（M113）：进度、结果、探测诊断、导出预检（子枚举见 [`PackEvent`]）
    Pack(Box<PackEvent>),
    /// 导入已有版本（M223）：扫描 / 预检 / 完成 / 失败（子枚举见 [`AdoptEvent`]）
    ///
    /// 与 [`Self::Pack`] 分开是**语义**上必须的：整合包导入会把内容真搬进实例目录，
    /// 而这里只登记盘上已有的版本、写两份配置（`versions/` 一个字节都不动）。
    Adopt(Box<AdoptEvent>),
    /// 自更新（M159）：整份状态快照（检查结论 + 就位状态 + 用户是否已拒绝）。
    ///
    /// 与 `SettingsChanged` 同一条形态：快照整体替换，UI 不做增量合并。
    Update(Box<UpdateView>),
    /// 本地 Mod 列表 / 启停（M224）：`Ok` = 整份快照；`Err` = 具名原因 + 原文（文案由 app 现求）。
    Mods(Box<Result<ModListView, ModFailureView>>),
    /// 实例存档 / 截图的只读列表（M235）：`Ok` = 整份快照；`Err` = 具名原因 + 原文。
    ///
    /// 与 [`Self::Mods`] 分开：这一族**没有任何写路径**（U3 只做只读列表 + 打开文件夹）。
    Saves(Box<Result<SavesListView, SavesFailureView>>),
}

/// 统一事件队列的元素：core / agent / UI 自产（对话框、Toast）都走这一条路，
/// 这样 [`crate::state::AppState::apply`] 是唯一的状态变更入口。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AppEvent {
    /// 来自 core
    Core(CoreEvent),
    /// 来自 agent
    Agent(AgentEvent),
    /// core/agent 请求弹对话框（会进队列，一次一条）
    DialogRequested(DialogRequest),
    /// 关闭指定对话框（任务完成收起进度条）
    DialogClosed(DialogId),
    /// 右下角 Toast
    Toast(Toast),
}

/// app → core/agent 的用户意图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppCommand {
    /// 重新扫描实例目录 + 全部页面快照（启动时与手改文件后）
    RefreshAll,
    /// **只**重扫实例目录（M302：「扫描超时 · 重新扫描」按钮）。
    ///
    /// 与 [`AppCommand::RefreshAll`] 的区别：不重拉版本清单（一条网络请求）、不重读账户 /
    /// 设置 / Java / 更新快照——用户点的只是「把列表再扫一遍」。
    ///
    /// M654：这条还是**唯一**会重跑多根发现的入口——运行中新建的 `.minecraft` 只有点它才会进
    /// 列表；[`AppCommand::RefreshAll`] 与其它刷新一律复用启动时那份发现缓存（不隐式读盘找根）。
    RefreshInstances,
    /// 启动实例
    LaunchInstance(InstanceId),
    /// 仍然启动（M331）：用户看完了「Java 不符」的对话框，明确要试这一次。
    ///
    /// 等价于 CLI 的 `--java`（显式指定）：`core` 的 `select::decide` 一路 `Proceed`。
    /// **只放过这一次**——host 不写任何设置，下一次点启动照旧会被拦。
    LaunchInstanceAnyway(InstanceId),
    /// 停止实例（含取消启动中的管线）
    StopInstance(InstanceId),
    /// 拉取某分类的版本列表
    ListVersions(VersionCategory),
    /// 安装指定版本（下载页行内「安装」按钮；原版）
    InstallVersion(String),
    /// 取消安装（阶段边界生效：当前阶段跑完就停，不再进下一阶段）
    CancelInstall,
    /// 新建实例（向导提交：版本 + 加载器 + 名字）
    CreateInstance(CreateRequest),
    /// 拉取某原版版本可用的加载器版本（下载页「安装选项」的版本下拉）
    ListLoaderVersions {
        /// 加载器种类
        kind: LoaderKind,
        /// 目标原版版本（`1.20.1`）
        mc_version: String,
    },
    /// 修改实例隔离档位（写实例设置文件）
    SetIsolation {
        /// 实例 id
        id: InstanceId,
        /// `isolated` / `shared`
        mode: String,
    },
    /// 写实例启动参数（M157 的「启动参数」区：JVM/游戏参数、内存、Java、图形后端）
    ///
    /// 补丁语义：`None` = 这一项不改；`Some("")` = 清空回「跟随全局」。
    SetInstanceLaunchArgs {
        /// 实例 id
        id: InstanceId,
        /// 五项补丁
        patch: LaunchArgsPatch,
    },
    /// 刷新日志会话列表
    RefreshLogSessions,
    /// 打开某个会话（拉取日志行 + 触发诊断）
    OpenLogSession(SessionId),
    /// 只取某一场的规则引擎结论（M605：崩溃页的自动判据要问「规则有没有确定结论」）。
    ///
    /// 与 [`Self::OpenLogSession`] 的区别：**不换**日志正文、**不换**选中身份，回程只有
    /// `CoreEvent::DiagnosisReady`。只在自动判据的除 ④ 以外的门槛成立时由 app 派发——AI 关着时这条
    /// 读取不会发生，本地诊断在崩溃页上的输出与 M604 逐字段相同。
    DiagnoseSession(SessionId),
    /// 导入崩溃日志文件做规则分析（`hs_err_pid*.log` / `latest.log`）
    ImportCrashLog(String),
    /// 加一个离线账户
    AddOfflineAccount(String),
    /// 删除账户（按 id 或名字）
    RemoveAccount(String),
    /// 切换当前启动账户
    SwitchAccount(String),
    /// 开始微软设备码登录（CLI/无浏览器场景、备用通道）
    StartDeviceLogin,
    /// 开始微软授权码登录（拉起系统默认浏览器 + 本地回调，GUI 的默认入口）
    StartBrowserLogin,
    /// 取消/关掉微软登录面板（已发出的请求会在收尾时丢弃结果）
    CancelDeviceLogin,
    /// 加一个第三方皮肤站（authlib-injector）账户：校验服务器 + 密码登录
    ///
    /// **凭据红线**：`request.password` 只是这一次的请求值，host 用完即弃，绝不进回程 DTO。
    AddAuthlibAccount(AuthlibRequest),
    /// 只校验第三方皮肤站地址（服务发现）：结果走 `AuthlibLoginChanged`
    ProbeAuthlibServer(String),
    /// 关掉账户页横幅（页面上的 × / Dismiss）
    DismissAccountNotice,
    /// 安装指定发行版的托管 JDK（`temurin` / `oracle` / `microsoft` / `zulu`）
    ///
    /// 装哪个大版本由 `java::target_major` 决定（**第一条实例**的要求）——这是设置页那条出口。
    /// 启动被拦下时要用另一条（[`Self::InstallJavaFor`]）：那里要的是**被拦下这条实例**的要求。
    InstallJava(String),
    /// 装一个**指定大版本**的托管 JDK（M334：启动被拦下对话框里的「下载 Java {major}」出口）。
    ///
    /// 与 [`Self::InstallJava`] 走**同一条**下载通道（core 的 `java::install` 四家回退链 →
    /// `CoreEvent::JavaChanged`），差别只有大版本从哪来：那条取「第一条实例的要求」，这条取
    /// 拦下时算出来的那一个（1.12.2 要 8，而列表第一条可能要 17）。
    InstallJavaFor {
        /// 要装的大版本（`LaunchBlockedView::install_major`）
        major: u32,
    },
    /// 写一条设置（`key` 必须是 core schema 里的键）
    SetSetting {
        /// schema 键
        key: String,
        /// 新值（字符串形态；host 按 schema 类型转换）
        value: String,
    },
    /// 关掉一条横幅通知
    DismissNotice(String),
    /// 向 AI 提问（会话状态在 app 侧，agent 只回事件）
    AskAgent(String),
    /// 中断当前 AI 流
    StopAgent,
    /// YOLO 开关（跳过确认，审计照记）
    SetYolo(bool),
    /// 检索内容库（M109；结果经 [`CoreEvent::ContentResults`] 回来）
    SearchContent(ContentQuery),
    /// 把某个内容项目装进指定实例（M109；整合包不支持，host 会拒绝并给原因）
    InstallContent(Box<ContentInstallRequest>),
    /// 取某个内容项目的详情与版本列表（M162；结果经 [`CoreEvent::ContentDetail`] 回来）
    LoadContentDetail(Box<crate::dto::ContentDetailRequest>),
    // M113: import/export
    /// 整合包导入/导出（M113）：导入 / 预检 / 确认写盘 / 关面板（子枚举见 [`PackCommand`]）
    Pack(Box<PackCommand>),
    /// 导入已有版本（M223）：扫描 / 预检 / 确认登记 / 关面板（子枚举见 [`AdoptCommand`]）
    Adopt(Box<AdoptCommand>),
    // M159: 自更新
    /// 查一次更新（设置页「立即检查」；会清掉「忽略这个版本」的标记并重新请求网络）
    CheckUpdate,
    /// 把当前候选下载下来、校验、替换本程序（结果经 [`CoreEvent::Update`] 回来）
    ApplyUpdate,
    /// 忽略**这一个候选版本**（记的是版本号，不是「别再问我」）。
    ///
    /// 语义三条（`UpdateView::skipped` 的契约，`dto::update` 的模块文档与用例守着）：
    /// 同一次运行里同一个版本不再弹提示条；**更高的版本照弹**（0.2.3 被忽略不影响 0.2.4）；
    /// 设置页的「立即检查」会清掉它。候选本身仍留在快照里，设置页可手动装。
    DismissUpdate,
    /// 开关「启动时静默检查」。
    ///
    /// 落点是主配置 `config/launcher.json` 的 `update.auto_check`（M161 从更新域自己的
    /// `cache/update/prefs.json` 迁过来的 schema 键）——`ull config get update.auto_check`
    /// 读到的是同一个值。
    SetUpdateAutoCheck(bool),
    /// 本地 Mod 列表 / 启停（M224；子枚举与语义见 [`ModsCommand`] 的文档）。
    Mods(Box<ModsCommand>),
    /// 实例存档 / 截图的只读列表（M235；子枚举与语义见 [`SavesCommand`] 的文档）。
    Saves(Box<SavesCommand>),
    /// 打开实例的版本目录（M625；平台打开器与多根解析在 host）。
    OpenInstanceFolder(InstanceId),
    /// 删除实例（M625，**破坏性**；UI 已二次确认，host 重新过四道路径闸门；在跑 ⇒ 拒）。
    DeleteInstance(InstanceId),
    /// 复制实例（M634）：复制版本目录并登记新档案，新 id / 名字 / 版本 id 由 host 确定性递增。
    DuplicateInstance(InstanceId),
    /// 把一组设置键重置为 schema 出厂值（M625；`keys` 来自快照的行，默认值由 host 查 schema）。
    ResetSettings(Vec<String>),
}

#[cfg(test)]
mod tests;
