//! 事件 → 状态的落地（M546）：`AppEvent` 的唯一入口与 `CoreEvent` 的分发。
//!
//! 从 `state.rs` **纯搬移**（行数降下来，行为一行未改）。放在 `impl AppState` 的另一个 impl 块里，
//! 路径与可见性都不变：`AppState::apply` 仍是唯一的变更入口，`apply_core` 仍是 core 事件的分发点，
//! 形状与 [`super::content`] / [`super::live`] 一致。

use crate::dto::{AppEvent, CoreEvent, InstancePhase};

use super::AppState;

impl AppState {
    /// 应用一条事件（唯一状态变更入口）。
    pub fn apply(&mut self, event: AppEvent) {
        match event {
            AppEvent::Core(core) => self.apply_core(core),
            AppEvent::Agent(agent) => self.apply_agent(agent),
            AppEvent::DialogRequested(request) => {
                self.dialogs.push_request(request);
            }
            AppEvent::DialogClosed(id) => {
                self.dialogs.close(id);
            }
            AppEvent::Toast(toast) => {
                self.toasts.push_request(toast);
            }
        }
    }

    /// core 事件。
    pub fn apply_core(&mut self, event: CoreEvent) {
        match event {
            CoreEvent::InstancesChanged(instances) => {
                self.instances = instances;
                // 收到快照 = 就绪（M302 三态的唯一就绪判据，见 `InstancePhase`）
                self.instances_phase = InstancePhase::Ready;
            }
            // M302：只发「没就绪」的两态（扫盘起跑 / 超时兜底）；`Ready` 由上面那条隐含
            CoreEvent::InstancePhaseChanged(phase) => self.instances_phase = phase,
            CoreEvent::InstanceRuntimeChanged { id, runtime } => {
                if let Some(instance) = self.instances.iter_mut().find(|item| item.id == id) {
                    instance.runtime = runtime;
                }
            }
            CoreEvent::VersionListChanged(versions) => self.versions = versions,
            CoreEvent::LogSessionsChanged(sessions) => {
                // M672：`running` 位是 host 算好的唯一事实源；在跑集合的顺序（启动顺序）
                // 也以它为准，产品裁决③④的「最近启动」靠这份顺序。
                self.log_view.sync_running(&sessions);
                self.log_sessions = sessions;
            }
            CoreEvent::LogLinesChanged(lines) => self.replace_log_lines(lines),
            // M458：历史路径的「这批行属于哪一场」（只带索引里的真 id）；M459 的进历史视图判据同在这条
            CoreEvent::LogSessionOpened(session) => self.open_log_session(session),
            // M587：后台读取的加载态（作业进行中页面不能拿上一场的行冒充这一场）
            CoreEvent::LogSessionLoading(session) => self.log_loading(session),
            CoreEvent::LogAppended(batch) => self.append_live_lines(&batch),
            CoreEvent::LaunchFinished(finished) => {
                self.finish_log_session(&finished.session);
                // **不在这里拼文案**（M161）：presenter 不依赖 `unlucky-i18n`，写死的中文会在
                // 英文界面上弹出来。这里只记「又收尾了一场」，Toast 由 app 层按 key 现求
                // （与 `install_cancelled` 同一条纪律，见 `app/state/refresh.rs`）。
                self.launch_ends = self.launch_ends.saturating_add(1);
                self.last_launch_end = Some(Box::new(finished));
            }
            // M331：拦下 ≠ 收尾（进程没起），单独记一笔（形状在 `state/launch_guard.rs`）
            CoreEvent::LaunchBlocked(blocked) => self.launch_guard.note(*blocked),
            CoreEvent::DiagnosisReady(report) => self.diagnosis = Some(report),
            CoreEvent::AccountsChanged(accounts) => self.accounts = accounts,
            CoreEvent::DeviceLoginChanged(view) => self.apply_device_login(view),
            CoreEvent::AuthlibLoginChanged(view) => self.apply_authlib_login(view),
            CoreEvent::AccountNoticeChanged(notice) => self.account_notice = notice,
            CoreEvent::JavaChanged(page) => self.java = page,
            CoreEvent::InstallProgress(progress) => match progress {
                Some(progress) => {
                    let terminal = progress.stage.is_terminal();
                    self.install = Some(progress);
                    if terminal {
                        self.wizard.open = false;
                        self.wizard.submitting = false;
                    }
                }
                None => self.install = None,
            },
            // M722：安装成功的新实例 id 由 app 层消费（导航 + 选中）；状态机没有要落的东西。
            CoreEvent::InstanceInstalled(_) => {}
            CoreEvent::InstallCancelled => {
                self.install_cancelled = self.install_cancelled.saturating_add(1);
            }
            CoreEvent::SettingsChanged(groups) => self.settings_groups = groups,
            CoreEvent::LoaderVersions {
                kind,
                mc_version,
                result,
            } => {
                self.loader_versions
                    .entry(kind.as_str())
                    .or_default()
                    .insert(mc_version, result);
            }
            CoreEvent::NoticesChanged(notices) => self.notices = notices,
            CoreEvent::Update(view) => self.update = *view,
            // M113: import/export
            CoreEvent::Pack(event) => self.pack.apply(*event),
            // M223: 导入已有版本（唯一写入点：`AdoptState::apply`）
            CoreEvent::Adopt(event) => self.adopt.apply(*event),
            CoreEvent::ContentResults(results) => self.apply_content(*results),
            CoreEvent::ContentFailed(failure) => self.apply_content_failure(*failure),
            // M162：详情/版本列表（判断逻辑在 `state/content.rs`，这里只有一行投递）
            CoreEvent::ContentDetail { project, result } => {
                self.apply_content_detail(&project, *result)
            }
            // M224：本地 Mod（落地判据在 `state/mods.rs`，含迟到丢弃与在飞标记）
            CoreEvent::Mods(result) => self.mods.apply(*result),
            // M235：实例存档 / 截图（落地判据在 `state/saves.rs`，含迟到丢弃）
            CoreEvent::Saves(result) => self.saves.apply(*result),
        }
    }

    /// 覆盖某实例的启动进度（**只给单测用**：生产路径没有调用方，它就地改 `instances` 而不动
    /// `published` ⇒ 两份会分叉；生产推进度走 `CoreEvent::InstanceRuntimeChanged` → `apply`）。
    #[cfg(test)]
    pub fn set_progress(&mut self, id: &str, progress: crate::dto::Progress) {
        if let Some(instance) = self.instances.iter_mut().find(|item| item.id == id) {
            if let crate::dto::InstanceRuntime::Busy {
                progress: current, ..
            } = &mut instance.runtime
            {
                *current = progress;
            }
        }
    }
}
