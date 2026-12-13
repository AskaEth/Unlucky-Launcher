//! `CoreHost::dispatch` 的指令实现（从 `host/mod.rs` 拆出，守 400 行上限）。
//!
//! 父模块的私有字段对子模块可见，所以这里直接读写 `self.env` / `self.tx` 等。

use crate::dto::{AccountNoticeCode, AppCommand, Backend, CoreEvent};
use crate::toast::{
    ToastKind, INSTANCE_NOT_RUNNING_CODE, ISOLATION_UPDATED_CODE, LAUNCH_ARGS_SAVED_CODE,
    STOP_REQUESTED_CODE,
};

use super::accounts::{self, LoginJob};
use super::{
    addon, game, java, launch, loader_versions, logs, logs_load, mods, saves, versions, CoreHost,
};

// M679：`dispatch.rs` 贴着 400 行硬线，两个命令族整块搬到子模块（**纯搬移**，分支体逐字不动）。
//
// 路由：安装 / 取消 / 内容安装 / 「下载 Java {major}」→ `dispatch_install`（`install.rs`）；
// 设置 / 自更新 → `dispatch_prefs`（`prefs.rs`）。两条路由都是**显式变体列表**（没有 `_ =>`），
// 新增一类命令时编译器会在这里报「不穷尽」，逼接线的人决定它归谁。
mod install;
mod prefs;

impl CoreHost {
    /// 下发一条用户意图（`Backend::dispatch` 的实现体）。
    pub(super) fn dispatch_command(&mut self, command: AppCommand) {
        self.dispatch_inner(command);
    }
}
impl CoreHost {
    /// 指令分发（见 `dispatch_command`）。
    fn dispatch_inner(&mut self, command: AppCommand) {
        match command {
            AppCommand::RefreshAll => self.refresh_all(),
            // M302：「扫描超时 · 重新扫描」只重扫实例目录（不重拉版本清单、不重读账户/设置）。
            //
            // M505 r1（复审 P1）：**不是纯刷新**。这条请求唯一的用武之地是「在飞那趟可能永远
            // 不回来」，纯刷新会被在飞那趟直接满足（不派线程、不换代次、连意图都不置）⇒ 恢复
            // 路径变成空操作、挂死的扫描把整个会话冻住。它走 `retry_scan`：破闸门（放弃在飞那轮，
            // 不动代次）+ 立刻派新一趟。也不是 `AfterChange`（没有任何东西刚被改）。
            // 注意：用户能点到这个按钮时扫描必然已经 overdue（按钮只在 `Stalled` 里画），所以
            // `request_scan` 的 `overdue()` 自愈与它是等效的——这条入口保留为语义入口 / 纵深防御，
            // 两条守门用例的分工见 `game/refresh_retry_tests.rs` 的文件头。
            //
            // M654：用户**显式**重扫也是唯一允许重跑多根发现的闸门（`game/rediscover.rs`）：
            // 新建的 `.minecraft` 只有在这里才会被看见；别的刷新路径一律复用缓存，不读盘找根。
            AppCommand::RefreshInstances => game::rediscover::rescan(self),
            AppCommand::LaunchInstance(id) => self.start_launch(&id),
            // M331：「仍要启动」= 用户显式要试这一次（等价 CLI 的 `--java`），不写任何设置
            AppCommand::LaunchInstanceAnyway(id) => self.start_launch_anyway(&id),
            AppCommand::StopInstance(id) => match self.running_pid(&id) {
                Some(pid) => match launch::stop(pid) {
                    Ok(()) => self.toast_keyed(ToastKind::Info, STOP_REQUESTED_CODE, Vec::new()),
                    Err(reason) => self.toast(ToastKind::Error, reason),
                },
                None => self.toast_keyed(ToastKind::Warn, INSTANCE_NOT_RUNNING_CODE, Vec::new()),
            },
            AppCommand::ListVersions(_) => versions::spawn_list(self.env.clone(), self.tx.clone()),
            AppCommand::ListLoaderVersions { kind, mc_version } => {
                loader_versions::spawn_list(self.env.clone(), self.tx.clone(), kind, mc_version);
            }
            // M679：安装 / 取消 / Java 安装整块搬到 `dispatch/install.rs`（纯搬移）。
            other @ (AppCommand::InstallVersion(_)
            | AppCommand::CreateInstance(_)
            | AppCommand::CancelInstall
            | AppCommand::InstallContent(_)
            | AppCommand::InstallJavaFor { .. }) => self.dispatch_install(other),
            AppCommand::SetIsolation { id, mode } => {
                match game::set_isolation(&self.env, &id, &mode) {
                    Ok(()) => {
                        self.toast_keyed(ToastKind::Success, ISOLATION_UPDATED_CODE, Vec::new());
                        self.refresh_instances();
                    }
                    Err(reason) => self.toast(ToastKind::Error, reason),
                }
            }
            AppCommand::SetInstanceLaunchArgs { id, patch } => {
                match self.apply_launch_args(&id, &patch) {
                    Ok(()) => {
                        self.toast_keyed(ToastKind::Success, LAUNCH_ARGS_SAVED_CODE, Vec::new());
                        self.refresh_instances();
                    }
                    // M690：校验 / 读写失败都带码 + 参数；句子由 app 层按目录现求。
                    Err(reason) => self.toast_keyed_reason(ToastKind::Error, &reason),
                }
            }
            AppCommand::RefreshLogSessions => {
                // M672：运行中的会话也在这个列表里（`running` 位由 `live_tail` 一处算好）。
                self.publish_log_sessions();
            }
            AppCommand::OpenLogSession(id) => self.open_session(&id),
            // M605：只诊断（崩溃页自动判据）。后台读，回程只发 `DiagnosisReady`。
            AppCommand::DiagnoseSession(id) => {
                logs_load::spawn_diagnosis(self.env.clone(), self.tx.clone(), id);
            }
            // M458：导入崩溃文件**只发结论、不发身份**（`LogSessionOpened`）——它的会话 id 是
            // `file:<文件名>`，索引里没有这一场，发出去只会把选择器弄成「全都没选中」。
            // 这一条与本页其它「换正文」的路径不同是刻意的，别把它补齐。
            //
            // M587：导入要顶掉在飞的历史读取（它会把用户刚导入的结论换成旧那一场的正文）。
            AppCommand::ImportCrashLog(path) => {
                self.cancel_log_load();
                match logs::analyze_crash_file(&path) {
                    Ok(import) => {
                        self.send(CoreEvent::DiagnosisReady(import.report));
                        // M475：成功那条也走**键**。「导入的日志：{name}」以前是 presenter 拼好的中文
                        // ——英文界面照样弹整句中文。文件名从 `name` 参数走，句子由 app 层按语言拼。
                        self.toast_keyed(
                            ToastKind::Info,
                            crate::toast::CRASH_IMPORTED_CODE,
                            vec![("name".to_string(), import.name)],
                        );
                    }
                    Err(failure) => self.toast_keyed(ToastKind::Warn, failure.code, failure.args),
                }
            }
            // 账户增删切：结果走**页面横幅**（`AccountNoticeChanged`），不发 toast。
            //
            // M475 更正：这里原来写的理由是「app-iced 不渲染 toast」——**那句从 M298 起就是假的**
            // （`view.rs` 挂 `toast::layer`，`view/toast.rs` 画，`view/toast/tests.rs` 守）。仍然
            // 不发 toast 的理由是另一个：账户操作的结果要**留在页面上**（哪一条被删、切到了谁），
            // 而 toast 会 4 秒后自己消失——一条会过期的横幅不是横幅。
            AppCommand::AddOfflineAccount(name) => match accounts::add_offline(&self.env, &name) {
                Ok(display) => {
                    self.notice(AccountNoticeCode::Added, &display, "");
                    self.refresh_accounts();
                }
                Err(failure) => {
                    self.notice_failure(failure, &name);
                    self.refresh_accounts();
                }
            },
            AppCommand::RemoveAccount(key) => match accounts::remove(&self.env, &key) {
                Ok(display) => {
                    if self.active_account.as_deref() == Some(key.as_str()) {
                        self.active_account = None;
                    }
                    self.notice(AccountNoticeCode::Removed, &display, "");
                    self.refresh_accounts();
                }
                Err(failure) => {
                    self.notice_failure(failure, &key);
                    self.refresh_accounts();
                }
            },
            AppCommand::SwitchAccount(id) => {
                let name = self
                    .accounts
                    .iter()
                    .find(|account| account.id == id)
                    .map_or_else(|| id.clone(), |account| account.name.clone());
                self.active_account = Some(id);
                self.refresh_accounts();
                self.notice(AccountNoticeCode::Switched, &name, "");
            }
            AppCommand::DismissAccountNotice => {
                self.send(CoreEvent::AccountNoticeChanged(None));
            }
            AppCommand::StartDeviceLogin => {
                self.login = Some(LoginJob::new());
                let job = self.login.clone().unwrap_or_default();
                self.send(CoreEvent::DeviceLoginChanged(crate::dto::DeviceLoginView {
                    phase: crate::dto::DeviceLoginPhase::Requesting,
                    message: "正在向微软申请设备码…".to_string(),
                    ..crate::dto::DeviceLoginView::new()
                }));
                accounts::start_login(self.env.clone(), self.tx.clone(), job);
            }
            AppCommand::StartBrowserLogin => {
                self.login = Some(LoginJob::new());
                let job = self.login.clone().unwrap_or_default();
                self.send(CoreEvent::DeviceLoginChanged(crate::dto::DeviceLoginView {
                    phase: crate::dto::DeviceLoginPhase::Requesting,
                    message: "正在准备浏览器登录（本地回调端口）…".to_string(),
                    ..crate::dto::DeviceLoginView::new()
                }));
                accounts::start_browser_login(self.env.clone(), self.tx.clone(), job);
            }
            AppCommand::CancelDeviceLogin => {
                if let Some(job) = &self.login {
                    job.cancel();
                }
                self.login = None;
                // 第三方轨的面板也归这条「关掉登录面板」：两条轨都不该留一个转不完的圈
                if let Some(job) = &self.authlib {
                    job.cancel();
                }
                self.authlib = None;
                self.send(CoreEvent::DeviceLoginChanged(
                    crate::dto::DeviceLoginView::new(),
                ));
                self.send(CoreEvent::AuthlibLoginChanged(
                    crate::dto::AuthlibLoginView::new(),
                ));
            }
            AppCommand::AddAuthlibAccount(request) => {
                self.authlib = Some(LoginJob::new());
                let job = self.authlib.clone().unwrap_or_default();
                self.send(CoreEvent::AuthlibLoginChanged(
                    crate::dto::AuthlibLoginView::running(&request.server, "正在校验服务器地址…"),
                ));
                accounts::start_authlib_login(self.env.clone(), self.tx.clone(), job, request);
            }
            AppCommand::ProbeAuthlibServer(server) => {
                // 只探活：后台线程跑服务发现，结果回到同一条 `AuthlibLoginChanged`
                let env = self.env.clone();
                let tx = self.tx.clone();
                accounts::spawn_probe(env, tx, server);
            }
            AppCommand::InstallJava(vendor) => {
                self.java_busy = true;
                self.java_message = format!("正在安装 Java（{vendor}）…");
                self.refresh_java();
                java::spawn_install(
                    self.env.clone(),
                    self.tx.clone(),
                    unlucky_core::game::java::JdkVendor::parse(&vendor),
                );
            }
            // M679：设置 / 自更新整块搬到 `dispatch/prefs.rs`（纯搬移）。
            other @ (AppCommand::SetSetting { .. }
            | AppCommand::CheckUpdate
            | AppCommand::ApplyUpdate
            | AppCommand::DismissUpdate
            | AppCommand::SetUpdateAutoCheck(_)) => self.dispatch_prefs(other),
            AppCommand::DismissNotice(id) => {
                self.notices.retain(|notice| notice.id != id);
                self.send(CoreEvent::NoticesChanged(self.notices.clone()));
            }
            // M109：内容库检索（网络在后台线程，结果经 `HostTask::Content` 回来）
            AppCommand::SearchContent(query) => {
                addon::spawn_search(self.env.clone(), self.tx.clone(), query);
            }
            // M162：详情/版本列表（选中项目才发；结果经 `CoreEvent::ContentDetail` 回来）
            AppCommand::LoadContentDetail(request) => {
                addon::spawn_detail(self.env.clone(), self.tx.clone(), *request);
            }
            // M109：把某个内容项目装进指定实例。取消标记与安装面板共用同一条路
            // （`CancelInstall` 会把标记置位，下载在阶段边界收尾）。
            // M113: import/export —— 导入 / 预检 / 确认写盘 / 关面板
            AppCommand::Pack(command) => self.pack(*command),
            // M223: 导入已有版本 —— 扫描 / 预检 / 确认登记 / 关面板
            AppCommand::Adopt(command) => self.adopt(*command),
            // M224：本地 Mod 列表 / 启停（磁盘在后台线程碰；这里只算"游戏在不在跑"）
            AppCommand::Mods(command) => {
                let id = match &*command {
                    crate::dto::ModsCommand::List(id) => id.clone(),
                    crate::dto::ModsCommand::SetEnabled { id, .. } => id.clone(),
                };
                // 运行中挡在 host 这一侧（不只是 UI 灰掉）：Windows 上进程正持有 jar，
                // rename 必然失败，与其让用户读一句 OS 报错，不如直说。
                let running = self.in_flight(&id);
                mods::dispatch(self.env.clone(), self.tx.clone(), *command, running);
            }
            // M235：实例存档 / 截图的只读列表 + 打开文件夹；M247 加了三个写操作。
            //
            // **写操作要看"游戏在不在跑"**（M247 补齐，与 `AppCommand::Mods` 同款判据）：
            // Windows 上进程占着世界目录 ⇒ rename/删除会撞共享冲突；**Linux 上删一个正在跑的世界
            // 会成功**——那是在用户正在玩的时候把存档删掉。所以判据放在 host 这一侧、落 core 之前，
            // 在飞就回一条结构化失败「游戏正在运行，先退出再操作」，一个字节都不碰盘。
            // 读路径与「打开文件夹」不受影响（它们不改盘）。
            AppCommand::Saves(command) => {
                let id = saves::instance_of(&command).to_string();
                let running = self.in_flight(&id);
                saves::dispatch(self.env.clone(), self.tx.clone(), *command, running);
            }
            // M625：实例目录 / 设置重置（实现体见 `instance_actions.rs`，dispatch.rs 贴 400 行硬线）。
            AppCommand::OpenInstanceFolder(id) => self.open_instance_folder(&id),
            AppCommand::DeleteInstance(id) => self.delete_instance(&id),
            // M634：复制实例（复制什么 / 新 id / 回滚全在 `instance_actions/duplicate.rs`）。
            AppCommand::DuplicateInstance(id) => self.duplicate_instance(&id),
            AppCommand::ResetSettings(keys) => {
                for (key, value) in super::instance_actions::reset_pairs(&keys) {
                    self.dispatch_inner(AppCommand::SetSetting { key, value });
                }
            }
            // AI 对话：agent 的 GUI host 未落地前用脚本回复（不接真实模型）
            other @ (AppCommand::AskAgent(_) | AppCommand::StopAgent | AppCommand::SetYolo(_)) => {
                self.chat.dispatch(other);
                for event in self.chat.drain_events() {
                    self.events.push_back(event);
                }
            }
        }
    }
}
