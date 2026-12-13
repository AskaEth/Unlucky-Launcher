//! `pages::Message::Action(..)` 的落点（M625 / M634）：实例页动作行 + 设置页页头。
//!
//! 盘查（M610 UI-01）说得很直：五个看起来能点的按钮只写一行 `diag!`。M625 把其中四个接上真命令；
//! M634 补上最后一个 **Duplicate**（M625 时它被拆出去，理由「复制实例要决策复制什么、重名怎么处理」，
//! 现在那个决策已经由 M634 的 mission 口径定死，实现落在 presenter 的 `instance_actions/duplicate.rs`）。
//!
//! | 动作 | 落点 |
//! |---|---|
//! | `Duplicate` | `AppCommand::DuplicateInstance(id)`（复制什么 / 新 id / 回滚都在 presenter） |
//! | `OpenFolder` | `AppCommand::OpenInstanceFolder(id)`（平台打开器在 presenter，不硬编码 explorer） |
//! | `Delete` | 先弹**二次确认**（列出要删的 `versions/<version_id>`），确认后才派 `DeleteInstance` |
//! | `ResetSection` | 当前分组在快照里的值键 → `AppCommand::ResetSettings`（见 `settings/actions.rs`） |
//! | `SaveSettings` | 把快照背书组的文本草稿按各自 `Commit` 路径交出去 |
//!
//! 复制**不要**确认框：它只新增目录与档案，原实例一个字节不改（回滚由 presenter 负责），
//! 与删除的破坏性不是一档。
//!
//! 其余 `Action` 变体仍是占位（`More` / `RefreshSources` / `BrowseVersions` / `ImportModpack` /
//! `CheckSources` / `CopyDiagnostics` / `AddOverride`）：它们没有对应的真意图，本单不替产品做决定。
//! `NewInstance` 自 M722 起跳到下载页（先选版本再装）；`ClearLogs` / `OpenLogs` / `Import` 排在
//! `on_page` 更早的分支里，这里只为匹配穷尽性显式列出。
//!
//! ## 删除的「认框不认人」
//!
//! 模态队列只画框、不记目标（`DialogRequest` 没有业务字段）。主按钮落点在
//! `app/update/dialog.rs`，那里用 [`App::instance_delete_target`] **逐字比对**当前框的标题与正文
//! 是否等于「当前选中实例」的删除提示：别的框（崩溃卡 / Java 守卫）的主按钮不会误兑掉这个目标。
//! 取消 / 遮罩 / Esc 走既有的关闭分支，一个命令都不派——零副作用。

use iced::Task;
use unlucky_presenter::dialogs::{DialogKind, DialogSource};
use unlucky_presenter::dto::{AppCommand, InstanceSummary};

use crate::app::diag::diag;
use crate::app::state::App;
use crate::pages::Action;

/// 删除实例确认框的文案：`(标题, 正文, 主按钮, 次按钮)`。
///
/// 文案仍全部来自目录（i18n key）；函数住在这里而不是 `pages/instances`，是因为那个模块是私有的，
/// 而 `pages/mod.rs` 的再导出表不在本 mission scope 里。**同一个函数**同时服务「压框」与
/// [`App::instance_delete_target`] 的逐字比对——两处各拼一遍文本就会出现「框里的字和判据的字差一个空格」。
///
/// 正文是实例删除**自己的** key（[`unlucky_i18n::Key::InstancesDeleteBody`]），不复用世界删除的
/// `InstancesSavesDeleteBody`：presenter 在共用版本目录时只移除本条、文件保留（M629），
/// 而世界那句无条件承诺「全部内容都会被删除」。
fn instance_delete_prompt(
    catalog: unlucky_i18n::Catalog,
    instance: &InstanceSummary,
) -> (String, String, String, String) {
    let dir = format!("versions/{}", instance.version_id);
    let mut body = catalog.render(
        unlucky_i18n::Key::InstancesDeleteBody,
        &[("dir", dir.as_str())],
    );
    if unlucky_presenter::dto::is_discovered_instance(&instance.id) {
        body.push('\n');
        body.push_str(catalog.text(unlucky_i18n::Key::InstancesDiscoveredNote));
    }
    (
        format!(
            "{}: {}",
            catalog.text(unlucky_i18n::Key::InstancesDelete),
            instance.name
        ),
        body,
        catalog.text(unlucky_i18n::Key::InstancesDelete).to_string(),
        catalog
            .text(unlucky_i18n::Key::InstancesSavesCancel)
            .to_string(),
    )
}

impl App {
    /// 一条页面动作。
    pub(in crate::app) fn on_page_action(&mut self, action: Action) -> Task<crate::app::Message> {
        match action {
            Action::NewInstance => self.navigate_download_for_new_instance(),
            // M722（NAVDEAD ①）：以前这里落到兜底的 `diag!("[page] 占位动作 …")`——页头「新建实例」
            // 点了只写一行日志。它要的是下载页（先选版本再装），所以直接把路由跳到 `Download`；
            // 安装成功后的落点见 `app/update/clock.rs::pump` 的 `InstanceInstalled`。
            Action::OpenFolder => self.open_instance_folder(),
            Action::Delete => self.request_delete_instance(),
            Action::ResetSection => self.reset_settings_section(),
            Action::SaveSettings => self.save_settings_drafts(),
            // M634：复制不弹确认（只新增副本，原实例不受影响）；复制内容与回滚都在 presenter。
            Action::Duplicate => self.duplicate_instance(),
            // 这三支在 `on_page` 里已被更早的分支消费；显式列出保住穷尽性（见模块文档）。
            Action::ClearLogs | Action::OpenLogs | Action::Import => {
                debug_assert!(false, "应由 on_page 的专门分支消费");
                diag!("[page] 动作 {action:?} 应由 on_page 消费");
            }
            other => diag!("[page] 占位动作 {other:?} pressed（没有对应 AppCommand）"),
        }
        Task::none()
    }

    /// 页头「新建实例」→ 下载页（M722）。导航走 `AppState::navigate`（路由栈唯一写入口），
    /// 与导航轨 / 页面内 `Navigate` 同一条路；`refresh_view` 让下载页的预取判据立刻跑一次。
    fn navigate_download_for_new_instance(&mut self) {
        self.state
            .navigate(unlucky_presenter::router::Route::Download);
        self.view_dirty = true;
        self.refresh_view();
    }

    /// 打开实例目录：只派命令，路径解析与平台打开器都在 presenter（多根 / 隔离档它才知道）。
    fn open_instance_folder(&mut self) {
        if let Some(id) = self.selected_instance_id() {
            self.dispatch(AppCommand::OpenInstanceFolder(id));
        }
    }

    /// 复制实例：只派命令（复制什么 / 新 id / 失败回滚都在 presenter）。
    ///
    /// 成功后的列表刷新也由 presenter 的 `refresh_instances` 发起（扫描回程是同一份
    /// `InstancesChanged`），页面不另发刷新——两处各刷一次只会让列表闪两下。
    fn duplicate_instance(&mut self) {
        if let Some(id) = self.selected_instance_id() {
            self.dispatch(AppCommand::DuplicateInstance(id));
        }
    }

    /// 删除实例的**第一步**：二次确认框（破坏性动作，绝不直接删）。
    ///
    /// 确认框列出 `versions/<version_id>`；自动发现型的正文多一句「这是盘上发现的实例」。
    /// 主按钮落点见 [`Self::instance_delete_target`] 与 `app/update/dialog.rs`。
    fn request_delete_instance(&mut self) {
        let Some(id) = self.selected_instance_id() else {
            return;
        };
        let Some(instance) = self.state.instances.iter().find(|entry| entry.id == id) else {
            return;
        };
        let (title, body, primary, secondary) =
            instance_delete_prompt(self.lang().catalog(), instance);
        self.state.dialogs.push(
            DialogSource::UserAction,
            title,
            body,
            DialogKind::Confirm { primary, secondary },
        );
        self.view_dirty = true;
    }

    /// 当前这个确认框是不是**当前选中实例**的删除确认（主按钮的唯一判据）。
    ///
    /// 逐字比对标题 + 正文而不是只看「有没有 Confirm 框」：框里没有业务字段，而提示文本由
    /// 实例名 + 版本目录唯一确定；语言不在这期间变化（模态挡住导航与语言行）。
    pub(in crate::app) fn instance_delete_target(&self) -> Option<InstanceSummary> {
        let id = self.selected_instance_id()?;
        let instance = self.state.instances.iter().find(|entry| entry.id == id)?;
        let (title, body, ..) = instance_delete_prompt(self.lang().catalog(), instance);
        let current = self.state.dialogs.current()?;
        (current.title == title
            && current.body == body
            && matches!(current.kind, DialogKind::Confirm { .. }))
        .then(|| instance.clone())
    }
}

#[cfg(test)]
#[path = "actions_tests.rs"]
mod tests;
