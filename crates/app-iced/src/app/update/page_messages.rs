//! 页面消息的落点（`on_page`）：解 M94 冲突时从 `update.rs` 拆出来。
//!
//! 为什么拆：`main` 上 `update.rs` 已经 **397 行**（M94 自己也是因此把下载页四支拆到
//! `update/download.rs`），日志页再往里塞「剪贴板 + 清日志」两支就顶破 400 硬线。
//! 与 M94 同一种做法：`app/update/**` 属本 mission scope。
//!
//! ## 穷尽性（M94 复审的 p3，本轮收掉）
//!
//! 这里是全 crate **唯一**对 [`pages::Message`] 的穷尽匹配点，所以**没有** `_ => {}` 兜底：
//! 谁往枚举里加变体却忘了接线，编译器立刻报 E0004。原来是 `_ => {}` + 注释「做穷尽性」——
//! 方向正好写反了，它**取消**穷尽性，把「漏接线」变成「点了没反应」。
//!
//! 代价：由前置分支（`on_download` / 本文件里的剪贴板分支）先消费的变体，在 match 里**仍要
//! 显式列出**。那是保住穷尽性的必要代价，也是这条守卫抓得住东西的原因。
//!
//! ## 边界（抓得住什么 / 抓不住什么）
//!
//! - 抓得住：**加一个 `pages::Message` 变体却没接线** → 编译失败（E0004），不会静默；
//! - 抓不住：加一个 `pages::Action` 变体 —— 它落进 `Action(action)` 的占位分支（打印一行
//!   `[page] 占位动作 …`），编译期不会报。这是占位期的既有设计，不是本文件能守的。

use unlucky_i18n::{Lang, LangChoice};

use crate::app::diag::diag;
use crate::pages;
use crate::ui::lang::LangState;
use unlucky_presenter::toast::ToastKind;

use super::*;

// M465：日志页「导入崩溃日志」的落点（对话框 + `AppCommand::ImportCrashLog`）。
// 单独一个文件而不是塞进本文件：那条链路要讲清「对话框不可注入 ⇒ 判据收到 `on_picked`」
// 和三个边界（取消 / 选错文件 / 不可读）各自归谁，写在这里会把本文件顶过 400 行。
mod logs_import;

// M625：`pages::Message::Action(..)` 的落点（实例动作行 + 设置页页头）。本文件在 394 行，
// 而那一族要讲清「删除的二次确认怎么认框」「保存提交的是哪一类草稿」，所以独立成文件。
mod actions;

// --------------------------------------------------------------- 界面语言（M106）
//
// 这三个方法住在本文件而不是 `app/state.rs`：`state.rs` 贴着 400 行硬线（M104 的 `agent`、
// M105 的 `download_draft` 都往那儿长），而 `set_language` 的唯一调用点就是本文件的
// `pages::Message::Language` 分支——落点与调用点放一起，读的人不用来回跳。
// 与 M93 把 appearance 那批 `App` 方法放进 `app/appearance.rs` 是同一手法。

impl App {
    /// 页面消息：导航走路由栈，真业务命令派发，纯视图态改本地呈现。
    pub(super) fn on_page(&mut self, message: pages::Message) -> Task<Message> {
        // 下载页的四支（含「刷新下载源」）在 `update/download.rs`：`update.rs` 早已贴 400 行
        if self.on_download(&message) {
            return Task::none();
        }

        match message {
            pages::Message::Navigate(route) => {
                // M109：进内容库时补一次检索（首个动作不该是「再点一下搜索」）。
                // 判据在 `ensure_content_loaded` 里（已有结果/请求在飞就不重复打网络）。
                let entering_content = route == Route::Content;
                // M483 r1 复审 P2-1：离开设置页就丢掉 MCP 那一份「只显示一次」的令牌明文。屏上那句
                // 承诺是「离开这一页就没了」（`SettingsMcpTokenOnceBody`），而组的切组钩子只管
                // 「离开这一组」——切到实例页再回来还看得见，那是真实的二次暴露（离开工位/投屏）。
                // 判据与状态都在 `pages/settings/mcp/`，这里只调那一行。
                if route != Route::Settings && self.settings.mcp.clear_one_time() {
                    self.view_dirty = true;
                }
                // M457：页面内跳到别的一级页时清掉实例页的搜索关键词（判据与规矩在
                // `update/instances/search.rs` 的模块文档「谁清它」）。
                self.leave_instances_if_elsewhere(&route);
                self.state.navigate(route);
                self.remember_startup_page();
                self.view_dirty = true;
                self.refresh_view();
                if entering_content {
                    self.ensure_content_loaded();
                }
            }
            // M273 r1：自动发现的实例在**启动这一拍**说清「这一次用哪一边的运行目录」——
            // 判据（盘上有没有 mods/saves）决定的是「这次启动会读到哪份存档」，用户最需要知道的
            // 就是这一刻。文案走目录（`pages::instances::discovered_run_toast`），这里只搬。
            pages::Message::Launch(id) => {
                self.hint_discovered_run_dir(&id);
                self.dispatch(AppCommand::LaunchInstance(id))
            }
            // M159：自更新动作（检查 / 下载安装 / 忽略 / 立即重启 / 开关自动检查）
            pages::Message::Update(action) => return self.on_update_action(action),
            // M607：停止只是一条命令——「这一场是不是用户停的」由 presenter 的
            // `LaunchFinished.killed` 说明，app 侧不再自己记（旧 `stopped_by_user` 已删）。
            pages::Message::Stop(id) => self.dispatch(AppCommand::StopInstance(id)),
            // M466：两个转正开关（预模糊 / 页面弹簧）各有自己的落盘键，走单键写入器；
            // `on_appearance_switch` 返回 `false` 表示「不是它们」，原样交回 `on_appearance`。
            pages::Message::Appearance(change) => {
                if !self.on_appearance_switch(change.clone()) {
                    self.on_appearance(change);
                }
            }
            // M101：设置页的四条填页线共用一个投递口；组内变体在 `update/settings.rs` 里穷尽分发
            // （那一层没有 `_ =>`，见本文件末尾与 `update/settings/tests.rs` 的两条守门）
            pages::Message::Settings(group) => return self.on_settings(group),
            // M106：换界面语言（落盘 + 重建视图模型；档位不是业务命令，不派 `AppCommand`）。
            // 这是**唯一**一处绕开 M101 投递口的页面消息：语言档位不是「某一组的状态」，
            // 它要落盘到 `ui.language` 并重建整棵视图模型（设置页的语言行只是它的第一个出口）。
            pages::Message::Language(choice) => return self.set_language(choice),
            // M229：换主题档（Ink / Silver / 跟随系统）——换 `Ui` 的色板 + 落盘
            // `appearance.theme_mode`。与语言行同一条「页面消息直接改本地 + 落盘」的路。
            pages::Message::Theme(mode) => return self.set_theme_mode(mode),
            // M109：内容库那一套意图在自己的文件里穷尽分发（`update/content.rs`）
            pages::Message::Content(message) => return self.on_content(message),
            // M95：摘要落剪贴板（文本由页面造，这里只搬）
            pages::Message::CopySummary(text) => return iced::clipboard::write(text),
            // 下面四支已由 `on_download` 提前消化；显式列出而不是 `_ => {}`，见模块文档
            pages::Message::SelectVersion(_)
            | pages::Message::InstallVersion(_)
            | pages::Message::CancelInstall
            // M105 的三支 + M107 的四支 + 分类：全部由 `on_download` 提前消化（显式列出保住穷尽性）
            | pages::Message::SetLoader(_)
            | pages::Message::SetLoaderVersion(_)
            | pages::Message::SetInstanceName(_)
            | pages::Message::SetCategory(_)
            // M107 的四支同属下载页（查询 / 清空 / 主版本桶 / 折叠类型栏）
            | pages::Message::SetVersionQuery(_)
            | pages::Message::ClearVersionQuery
            | pages::Message::SelectMajor(_)
            | pages::Message::ToggleTypeRail => debug_assert!(false, "应由 on_download 消费"),
            // M95：清空日志是**呈现层**操作（`log_lines` 是 presenter 的公开快照字段，
            // 不派业务命令、不写持久状态）
            pages::Message::Action(pages::Action::ClearLogs) => {
                self.state.log_lines.clear();
                self.view_dirty = true;
                self.refresh_view();
            }
            // M157：实例页「启动参数」区（编辑写进页面状态；保存才派发命令）
            pages::Message::Instances(message) => return self.on_instance_message(message),
            // M114：账户页（三轨登录 / 列表动作 / 表单输入）
            pages::Message::Account(message) => return self.on_account(message),
            // M188：日志页与设置页的「打开日志文件夹」——同一个落点，路径从设置桥反推
            // （三模式都对），失败文本**进剪贴板**（打不开时用户至少能粘出去）。
            // M386：失败文本**不再一律带路径**——`logs_folder::open` 的三档失败各说自己那一步
            // （目录不可用时带路径，平台打开器拉不起来时带程序名 + OS 原文），口径见那个函数的
            // `# Errors` 表。
            pages::Message::Action(pages::Action::OpenLogs) => {
                return match crate::app::logs_folder::open() {
                    Ok(dir) => {
                        diag!("[logs] 已打开日志文件夹 {}", dir.display());
                        Task::none()
                    }
                    Err(error) => {
                        diag!("[logs] 打开日志文件夹失败：{error}");
                        iced::clipboard::write(error)
                    }
                };
            }
            // M223：实例页页头「导入」——以前是占位动作（点了只打一行日志），现在是
            // 「导入已有版本」向导的入口（M221 的 core 能力 + M223 的 presenter/GUI 接线）。
            pages::Message::Action(pages::Action::Import) => {
                return self.on_adopt(crate::app::adopt::AdoptMessage::Open);
            }
            // 还没接后端的占位动作：实例行四个（M625 已接，Duplicate 除外）与设置页页头两个。
            pages::Message::Action(action) => return self.on_page_action(action),
            // M453：会话选择器的两条意图。**都落真命令**——这正是本 mission 的内容：
            // 此前这两条在 iced 侧只出现在注释里（实现一直在 presenter，见 `host/dispatch.rs:116-120`）。
            //
            // 不本地回显：行与结论要等 host 发 `LogLinesChanged` / `DiagnosisReady` 回来再画，
            // 派发那一刻状态一个字节都不许动（与下载页同一条纪律，判据见本文件的
            // `logs_sessions_tests`，那里断言的是 `AppCommand` 队列的内容）。
            pages::Message::LogsOpenSession(id) => self.dispatch(AppCommand::OpenLogSession(id)),
            // 重扫一次会话目录。**这是唯一的手动路径**，自动推送只有三处（都来自 host）：
            // ①启动 `refresh_all`（`presenter/host/mod.rs:244`）②每场启动结束
            // （`host/handle.rs:191`）③安装收尾（`host/handle.rs:105`）。所以「别的进程/旧版本
            // 写进来的会话」「扫盘那次之后才落盘的会话」只有点这里才看得到。
            pages::Message::LogsRefreshSessions => self.dispatch(AppCommand::RefreshLogSessions),
            // M465：日志页「导入崩溃日志」→ 系统文件选择框 → `AppCommand::ImportCrashLog(path)`。
            // 对话框是**同步模态**的，所以这里没有「等选完」的第二条消息；「选中 / 取消」都在
            // `logs_import::on_picked` 里落完（那是注入点，三条边界用例打的是它，不是这颗按钮）。
            pages::Message::LogsImportCrash => logs_import::pick(self),
        }

        Task::none()
    }
}

impl App {
    /// 自动发现实例的**运行目录提示**（M273 r1）：按下启动时说清这一次用的是哪一边。
    ///
    /// 判据全在 presenter（`isolation` 已经是「盘上有没有痕迹」的结论），这里不判盘、不猜。
    /// 同一条文案已经在屏幕上时不重复叠加——Toast 只有 4 秒 TTL，连点两次不该看到两行一样的字。
    fn hint_discovered_run_dir(&mut self, id: &str) {
        let Some(instance) = self
            .state
            .instances
            .iter()
            .find(|instance| instance.id == id)
        else {
            return;
        };
        if !unlucky_presenter::dto::is_discovered_instance(&instance.id) {
            return;
        }
        let text = pages::discovered_run_toast(self.lang().catalog(), &instance.isolation);
        if self
            .state
            .toasts
            .items()
            .iter()
            .any(|toast| toast.text == text)
        {
            return;
        }
        self.state.toasts.push(ToastKind::Info, text);
    }

    /// 当前生效的界面语言（= 目录选择；页面文案一律由它派生）。
    pub(in crate::app) fn lang(&self) -> Lang {
        self.lang.lang()
    }

    /// 设置页语言行要的两件：档位（画选中态）+ 生效语言（画回显）。
    pub(in crate::app) fn language(&self) -> pages::Language {
        self.lang.for_settings()
    }

    /// 换界面语言（设置页语言行 → `pages::Message::Language`）。
    ///
    /// 四件事缺一不可：①档位与结论换掉 ②视图模型重建（`view_dirty` + `refresh_view`，目录是
    /// 视图模型的一部分）③落盘（重启后保持所选语言）④**返回**字体就绪这一步的 `Task`（M641：
    /// 切语言这一拍不联网；缺字体由显式步骤处理）。返回的 `Task` 由执行器跑（生产）；单测只拿到
    /// 它、不执行——所以「切语言不起下载线程」有测试可打。
    pub(in crate::app) fn set_language(&mut self, choice: LangChoice) -> Task<Message> {
        if choice == self.lang.choice() {
            return Task::none();
        }
        self.lang = LangState::of(choice);
        self.lang.log();
        if !self.bridge.persist_ui_language(choice.setting_value()) {
            diag!("[i18n] 语言偏好没落盘（配置只读或数据根解析不出来）：本次生效，重启会回到旧值");
        }
        self.lang.log_cjk();
        self.view_dirty = true;
        self.refresh_view();
        self.font_step()
    }

    /// **单测专用**：把界面语言直接钉成 `lang`，不落盘、不打日志、不重扫字体。
    ///
    /// 为什么要它（M370）：真机上语言是**探测**出来的（`LangState::boot`：`ULL_LANG` > 配置
    /// `ui.language` > 系统 locale > 英文）。用例若从**产品路径**取文案、期望值又取自
    /// `Catalog::of(Lang::ZhCn)`，判定就随**跑测试那台机器**的语言漂：开发机 zh-CN 绿，CI 的
    /// ubuntu runner / 容器里 `LANG` 未设置 ⇒ 落英文 ⇒ 红（M370 实测 5 条：`m298` 的退出码断言
    /// 与 `m349` 的四条）。钉住之后这些用例只判「目录里那句是什么」。
    ///
    /// 钉的是产品里**真实存在的那一档**（`LangChoice::Fixed`，与设置页手选同一档），被拿掉的只有
    /// 「这台机器说哪国话」。不用 `ULL_LANG=zh_cn`（测试里 `set_var`）的理由：那是**进程级写**，
    /// 并行用例正在别的线程构造 `App`，会把它们一起改掉（`motion_sync/tests.rs` 对 `ULL_MOTION`
    /// 有同一条实测结论）；改产品回退策略（无 locale ⇒ 中文）更不行——无 locale 落英文是 D28 的
    /// 有意行为，为测试改产品是把判据搬到错的一侧。
    #[cfg(test)]
    pub(in crate::app) fn pin_language(&mut self, lang: Lang) {
        self.lang = LangState::of(LangChoice::Fixed(lang));
        self.view_dirty = true;
        self.refresh_view();
    }
}

#[cfg(test)]
mod tests {
    use unlucky_design::color::SchemeFlavor;
    use unlucky_i18n::LangChoice;
    use unlucky_presenter::mock::MockBackend;
    use unlucky_presenter::settings_bridge::SettingsBridge;

    use crate::app::state::App;
    use crate::cli::Options;
    use crate::pages;
    use crate::theme::Families;

    const FAMILIES: Families = Families {
        text: "Segoe UI",
        display: "Segoe UI",
        mono: "Consolas",
    };

    /// 不碰磁盘的 App（mock 后端 + 内存设置桥），与 `app/tests.rs` 的 `headless` 同型。
    fn headless() -> App {
        App::with_presenter(
            Options::default(),
            FAMILIES,
            SchemeFlavor::Light,
            Box::new(MockBackend::new()),
            SettingsBridge::memory_only(),
        )
    }

    /// M106：设置页语言行点一下 → 生效语言与视图模型都跟着换。
    ///
    /// 抓得住：①`pages::Message::Language` 没接进 `on_page`（点了没反应，编译器不会报——它接得住，
    /// 但接错了分支就静默）；②`set_language` 只改字段不重建视图（界面要等下一次刷新才变）；
    /// ③档位与生效语言各说各话（设置页会画错选中态）。
    /// 抓不住：界面真的画成中文了没有（那要截图，见 `DevDocs/artifacts/m106/`）。
    #[test]
    fn the_language_message_switches_the_catalog_and_rebuilds_the_view() {
        let mut app = headless();
        assert_eq!(
            app.view.lang,
            app.lang(),
            "首帧的视图模型要已经按生效语言建好"
        );

        let _ = app.update(crate::app::message::Message::Page(
            pages::Message::Language(LangChoice::Fixed(unlucky_i18n::Lang::ZhCn)),
        ));
        assert_eq!(app.lang(), unlucky_i18n::Lang::ZhCn);
        assert_eq!(app.view.lang, unlucky_i18n::Lang::ZhCn, "目录要跟着换");
        assert_eq!(
            app.language(),
            pages::Language {
                choice: LangChoice::Fixed(unlucky_i18n::Lang::ZhCn),
                effective: unlucky_i18n::Lang::ZhCn,
            }
        );

        let refreshes = app.refreshes;
        let _ = app.update(crate::app::message::Message::Page(
            pages::Message::Language(LangChoice::Fixed(unlucky_i18n::Lang::En)),
        ));
        assert_eq!(app.view.lang, unlucky_i18n::Lang::En);
        assert_eq!(app.refreshes, refreshes + 1, "换语言要重建一次视图模型");

        // 同一档再点一次：什么都不该发生（不白重建）
        let refreshes = app.refreshes;
        let _ = app.update(crate::app::message::Message::Page(
            pages::Message::Language(LangChoice::Fixed(unlucky_i18n::Lang::En)),
        ));
        assert_eq!(app.refreshes, refreshes, "同一档不该再重建");
    }

    /// `pin_language` 的判据：**钉住的那一档真的生效**，两个方向都压得过宿主机 locale。
    ///
    /// 抓得住：`pin_language` 只改档位不改结论、或只改 `App.lang` 不重建视图（`view.lang` 还停在
    /// 上一档）——这两种写法都会让 m298 / m349 那批用例继续随宿主机语言漂。
    /// 抓不住：`LangState::boot` 自己读到了什么（那是 `SystemLocale` / `EnvLocale` 的事）。
    #[test]
    fn pinning_the_language_beats_the_host_locale_in_both_directions() {
        let mut app = headless();
        for lang in [unlucky_i18n::Lang::ZhCn, unlucky_i18n::Lang::En] {
            app.pin_language(lang);
            assert_eq!(app.lang(), lang, "钉住的那一档必须生效：{lang:?}");
            assert_eq!(app.view.lang, lang, "目录要跟着换（视图模型按它建）");
        }
    }

    /// 抓得住：有人给 `on_page` 的 match 重新加 `_ => {}` 兜底 —— 那正是 M94 复审的 p3：
    /// 兜底让「加了变体忘了接线」从**编译错误**退化成「点了没反应」，这条测试把它拽回来。
    /// 抓不住：别的兜底写法（把 match 拆成 if-else 链、给子枚举加通配之后再漏变体），
    /// 也抓不住「加了变体但接错分支」——那两条只有编译器和人读得出来。
    #[test]
    fn the_page_match_has_no_wildcard_fallback() {
        let source = include_str!("page_messages.rs");
        let wildcards: Vec<(usize, &str)> = source
            .lines()
            .enumerate()
            .filter(|(_, line)| {
                let trimmed = line.trim();
                trimmed.starts_with("_ =>") || trimmed.starts_with("_=>")
            })
            .map(|(index, line)| (index + 1, line))
            .collect();

        assert!(
            wildcards.is_empty(),
            "on_page 里出现了 `_ =>` 兜底（行 {:?}）：它会取消对 pages::Message 的穷尽性，\
             新变体漏接线时编译器不再报 E0004",
            wildcards
        );
    }
}

/// 日志页会话选择器在 app 层的接线判据（M453）。
///
/// 独立成文件（`page_messages/logs_sessions_tests.rs`）而不是塞进上面那个 `mod tests`：
/// 本条要的是「命令**真的**出了 UI 层」，与那三条（语言 / 钉语言 / 不许 `_ =>`）不是一件事，
/// 而且本文件贴着 400 行硬线（拆法与 `app/update/download_wiring.rs` 同一种）。
#[cfg(test)]
mod logs_sessions_tests;

/// 日志页「导入崩溃日志」在 app 层的接线判据（M465）——三个文件，各装一件事。
///
/// 与 `logs_sessions_tests` 一样独立成文件：它断的是「`AppCommand` 队列里有什么」以及
/// **三条边界 + 两条归属**（取消 / 没有后端 / 选错文件 / 不可读；`selected_session` 不被弄脏、
/// 不被历史视图当成被挡住那一场）。塞进上面那个 `mod tests` 会把本文件顶过 400 行硬线。
///
/// 拆成三份是因为第一版一份 486 行（`git ls-files` 的 file-size 判据对测试文件同样成立）：
/// [`logs_import_fixture`] 只放假后端与事件构造器，[`logs_import_tests`] 判「真派发了没有」，
/// [`logs_import_attr_tests`] 判两条文件边界与 M458·M459 的归属。
#[cfg(test)]
mod logs_import_attr_tests;
#[cfg(test)]
mod logs_import_fixture;
#[cfg(test)]
mod logs_import_tests;
