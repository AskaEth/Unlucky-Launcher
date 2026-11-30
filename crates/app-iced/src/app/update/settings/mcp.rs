//! MCP server 分组消息的落点（M482）：**设置写回**那一段（M101 的漏斗不变）。
//!
//! 消息口在 `pages/settings/mcp/mod.rs`（`pages::settings::mcp::Message`）。本文件把「用户改了哪个键」
//! 翻成 `AppCommand::SetSetting` —— presenter 已有的写回闭环（`host/dispatch.rs` 的 `SetSetting` 分支：
//! `settings::set` 落盘 → `apply_tuning` → 重发 `CoreEvent::SettingsChanged`）。
//!
//! ## 不做乐观回显
//!
//! 这里**不**改任何「当前值」：界面上的值是 presenter 快照（`pages::Model.settings`）的投影，只有
//! host 把 `SettingsChanged` 发回来才会变。理由与下载组同一条纪律——本地改一份、host 回来再改一次，
//! 两边打架时界面会各说一套（尤其是写盘失败：乐观回显会让用户以为改成了）。
//!
//! ## 端口：先本地判，再派发
//!
//! `Commit` 走 [`pages::settings::mcp::State::commit`] 的三态：
//!
//! | 返回值 | 这一支做什么 |
//! |---|---|
//! | `None`（没有草稿） | **什么都不做**：没有改动就没有写盘往返 |
//! | `Some(Ok(value))` | 派发 `AppCommand::SetSetting`（草稿已丢，快照重新成为唯一真值） |
//! | `Some(Err(_))` | **不派发**：草稿留着、键进拒绝态，行上画成拒绝（`mcp/rows.rs` 文件头） |
//!
//! 拒绝的判据与 core 的 schema 同源（`agent.mcp.port` 的区间 `1024..=65535`），见
//! `pages/settings/mcp/mod.rs` 的 `refusal_of`。
//!
//! ## M483：令牌**不走** `AppCommand`（本文件最重的一条）
//!
//! 令牌是 `Authorization: Bearer` 的凭据，而 `AppCommand` 是可序列化的 DTO（`dto/events.rs` 的
//! `derive(Serialize, Deserialize)`）——把明文塞进去就等于让秘密进了「命令通道」（事件日志、调试
//! 转储、mock 后端的事件回放）。所以两条令牌路径都改走**页面自己的** `SettingStore`
//! （`pages/settings/mcp/token.rs`，与 `pages/settings/ai/store.rs` 写 `ai.api_key` 同一条处置）：
//!
//! | 消息 | 落点 |
//! |---|---|
//! | `Message::Action`（`mcp.action.generate_token`） | `token::generate` → `token::write` → 明文进 `State::once`（「只这一次」面板） |
//! | `Message::Commit` 且键是 `agent.mcp.token` | `token::write`（用户粘贴的那一份；不显示） |
//!
//! 写盘之后快照不会自己刷新（`CoreEvent::SettingsChanged` 只从 host 的 `SetSetting` /
//! `refresh_all` 发出），所以两条路径都补一次 [`App::refresh_mcp_snapshot`]：动作键
//! `SETTINGS_REFRESH_ACTION` 在 `host::settings::set` 里直接返回 `Ok(())`（不写盘），而 `dispatch.rs`
//! 的 `SetSetting` 分支照常重发快照。**M520 之后它是这条动作键唯一的调用方**（Java 组那三处随该组的
//! 生产者一起删了）。

use super::super::*;

use unlucky_presenter::dto::AppCommand;

use pages::settings::ai::keys::SettingFailure;
use pages::settings::mcp::{token, GENERATE_TOKEN_ACTION};

impl App {
    /// MCP server 分组的一条消息。
    pub(super) fn on_settings_mcp(
        &mut self,
        message: pages::settings::mcp::Message,
    ) -> Task<Message> {
        use pages::settings::mcp::Message;

        match message {
            Message::Set { key, value } => {
                self.dispatch(AppCommand::SetSetting { key, value });
                Task::none()
            }
            Message::Edit { key, value } => {
                // 只改草稿：`body` 每一帧都从 `Groups.mcp` 读它，所以这里不必重建视图模型。
                self.settings.mcp.edit(&key, value);
                Task::none()
            }
            Message::Commit { key } => {
                // 借 `commit` 的返回值决定这一支做不做事；`Err` 的档次已经在页面上画出来了
                // （`State::is_refused`），这里不需要再拿它。
                match self.settings.mcp.commit(&key) {
                    // 令牌：明文进**进程内**的 `SettingStore`，不进 `AppCommand`（理由见文件头）。
                    // 粘贴进来的这一份**不**再显示一遍——用户刚自己敲的；只要清掉旧回执 + 刷新掩码。
                    Some(Ok(value)) if key == token::KEY => {
                        let secret = token::Secret::new(value);
                        match self.persist_mcp_token(&secret) {
                            Ok(()) => {
                                self.settings.mcp.clear_token_failure();
                                self.refresh_mcp_snapshot();
                            }
                            Err(reason) => self.settings.mcp.fail_token_write(reason),
                        }
                        self.view_dirty = true;
                    }
                    Some(Ok(value)) => self.dispatch(AppCommand::SetSetting { key, value }),
                    None | Some(Err(_)) => {}
                }
                Task::none()
            }
            Message::Action { key } => {
                // 认不出的动作键什么都不做（本组只有一个动作；宁可没反应，也不要猜着执行）。
                if key == GENERATE_TOKEN_ACTION {
                    self.generate_mcp_token();
                }
                Task::none()
            }
        }
    }

    /// 「生成新令牌」：取 OS 熵 → 写盘 → **明文进页面内存**（「只这一次」面板）→ 请 host 重发快照。
    ///
    /// 写盘失败时**不显示任何明文**（根本没有新明文）：面板改画那一句失败文案（原因按语言现求，
    /// 见 `pages/settings/mcp/token.rs::write` 的 `# Errors`）。
    fn generate_mcp_token(&mut self) {
        let generated =
            token::generate().and_then(|secret| self.persist_mcp_token(&secret).map(|()| secret));
        match generated {
            Ok(secret) => {
                self.settings.mcp.show_once(secret);
                self.refresh_mcp_snapshot();
            }
            Err(reason) => self.settings.mcp.fail_token_write(reason),
        }
        self.view_dirty = true;
    }

    /// 把令牌写进设置文件（`<数据根>/config/launcher.json`）。
    ///
    /// 没有设置文件路径（`SettingsBridge::memory_only`）时就地失败：令牌没有别的地方可落，
    /// 悄悄「成功」会让用户以为生成好了。
    ///
    /// `Err` 里是 [`SettingFailure`]（M485 / `token::write` 的口径：码 + core 原文 + args）。内存态那条
    /// 没有文件可写，交的不是 core 的码而是本页自己的一句话（`SettingFailure::prose`），照样上屏。
    fn persist_mcp_token(&mut self, secret: &token::Secret) -> Result<(), SettingFailure> {
        let Some(path) = self.bridge.path().map(std::path::Path::to_path_buf) else {
            return Err(SettingFailure::prose("内存态设置桥没有文件路径"));
        };
        token::write(&path, secret)
    }

    /// 请 presenter 重发一份设置快照（`CoreEvent::SettingsChanged`），不写盘、不发网络。
    ///
    /// `SETTINGS_REFRESH_ACTION` 是这条**动作键**（`settings.action.refresh`）：`host::settings::set`
    /// 见到它直接返回 `Ok(())`，于是 `dispatch.rs` 的 `SetSetting` 分支照常执行它那几个副作用臂
    /// （重建引擎 / 重发快照 / 清 Java 链）。语义是通用的「我刚自己写完了，请重发快照」——M520 把这
    /// 条键**改名**成现在这个：原名是 `java.action.refresh`（M204 当初为 Java 组的「一次原子写三键」
    /// 加的），而 M520 删掉 Java 组之后那个前缀指着一个不存在的组，会误导下一个读代码的人
    /// （M483 已经把这条登记成债）。改名不破坏兼容：这条串不是 schema 键、不进任何持久格式。
    fn refresh_mcp_snapshot(&mut self) {
        self.dispatch(AppCommand::SetSetting {
            key: unlucky_presenter::dto::SETTINGS_REFRESH_ACTION.to_string(),
            value: String::new(),
        });
    }
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;

/// M483 的三条**令牌**用例（真 `CoreHost` + 临时数据根，形状与 `mcp_tests.rs` 同一套夹具）。
///
/// 为什么住在本文件而不是 `mcp_tests.rs`：那个文件已经 342 行，再塞这三条就过 400 行硬线。放在这里
/// 反而更贴近被守的东西——生成 / 粘贴这两支 handler 就在上面几十行，谁改落点这里必须跟着改。
#[cfg(test)]
mod token_e2e {
    use super::tests::{real_app, send};
    use super::GENERATE_TOKEN_ACTION;

    use crate::app::update::App;

    use crate::pages;
    use unlucky_presenter::dto::SettingGroupView;

    /// 令牌的 schema 键（与 `token::KEY` 同一份契约；这里单写一处是为了断言里的字面量看得见）。
    const TOKEN: &str = "agent.mcp.token";

    /// 令牌行的（说明码, `{chars}`）——「掩码说的是哪件事」只能从这两样上问。
    fn token_mask(settings: &[SettingGroupView]) -> Option<(String, String)> {
        let row = unlucky_presenter::dto::find_row(settings, TOKEN)?;
        Some((
            row.description_key.clone().unwrap_or_default(),
            row.args.get("chars").cloned().unwrap_or_default(),
        ))
    }

    /// 扫描式断言：明文**一个字都不许**出现在这四处的 `Debug` / JSON 里（快照 / 模型 / 组状态 / 全组）。
    ///
    /// 抓得住：①凭据被放进一个 `derive(Debug)` 的裸 `String`（`drafts` 那条老路就是这样：粘贴的
    /// 令牌会原样出现在 `State { drafts: {…} }` 里）；②有人把明文塞进 `SettingRowView` / 模型。
    /// 抓不住：有人手写 `expose()` 进日志（那要人读）。
    fn assert_never_in_debug(app: &App, secret: &str, when: &str) {
        for (what, text) in [
            ("快照 Debug", format!("{:?}", app.settings_snapshot())),
            (
                "快照 JSON",
                serde_json::to_string(app.settings_snapshot()).expect("快照可序列化"),
            ),
            ("页面模型 Debug", format!("{:?}", app.view.settings)),
            ("组状态 Debug", format!("{:?}", app.settings.mcp)),
            ("全组状态 Debug", format!("{:?}", app.settings)),
        ] {
            assert!(
                !text.contains(secret),
                "{when}：{what} 里出现了令牌明文（凭据只能以 `Secret` 的掩码形态存在）"
            );
        }
    }

    /// 点「生成新令牌」⇒ ①盘上真的有那一份；②明文只在页面内存里；③快照 / 模型 / `Debug` 串一处都没有
    /// 它；④掩码跟着回读成「已配置（64 个字符）」。
    ///
    /// 抓得住：① handler 没接 `Action`（点了没反应）；② 生成了但没写盘（或写到了别的键）；
    /// ③ 明文被塞进 `SettingRowView` / 模型（那是本 mission 最重的一条边界，扫描式断言当场红）；
    /// ④ 写盘之后没请 host 重发快照（掩码还停在「未配置」）。
    /// 抓不住：外部 MCP 客户端拿这个令牌能不能连上（那是 `crates/agent` 的事，本 mission 不承诺）。
    #[test]
    fn generating_a_token_writes_it_and_shows_it_exactly_once() {
        let (mut app, config, dir) = real_app("generate");
        assert_eq!(
            token_mask(app.settings_snapshot()),
            Some(("settings.mcp.row.token.missing".to_string(), String::new())),
            "出厂：没配置（说明走 missing 那一条，没有 {{chars}} 可说）"
        );

        send(
            &mut app,
            pages::settings::mcp::Message::Action {
                key: GENERATE_TOKEN_ACTION.to_string(),
            },
        );

        let token = app
            .settings
            .mcp
            .one_time()
            .expect("生成成功之后明文必须在页面内存里（「只这一次」面板从它取）")
            .expose()
            .to_string();
        assert_eq!(token.len(), 64, "32 字节 → 64 位十六进制：{token}");

        let written = std::fs::read_to_string(&config).expect("生成之后 launcher.json 必须存在");
        // 文件是嵌套 JSON（`agent` → `mcp` → `token`），断的是值本身（键路径由下面的快照回读守）。
        assert!(
            written.contains(&format!("\"token\": \"{token}\"")),
            "盘上必须是刚生成的那一份：token={token} file={written}"
        );

        // 扫描式：快照 / 页面模型 / 组状态 / 全组状态四处的 `Debug` 与 JSON 都不许出现明文。
        assert_never_in_debug(&app, &token, "生成之后");

        // 掩码回读：配置过 ⇒ 另一条说明 + 字符数。快照与页面模型两处都要对。
        let (code, chars) = token_mask(app.settings_snapshot()).expect("令牌行必须在快照里");
        assert_eq!(code, "settings.mcp.row.token.configured");
        assert_eq!(chars, "64", "掩码说的是「已配置（64 个字符）」");
        let (view_code, view_chars) = token_mask(&app.view.settings).expect("同一页也要回读");
        assert_eq!(
            (view_code.as_str(), view_chars.as_str()),
            (code.as_str(), chars.as_str())
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 离开**设置页**（不是只离开这一组）同样丢掉明文——屏上那句承诺是「离开这一页就没了」。
    ///
    /// 复审实测（r1 P2-1）：生成后 `Navigate(Instances)` → `Navigate(Settings)`，明文仍在内存里、
    /// 回同一格又画一遍。那不是措辞问题：离开工位/投屏时它照样在屏上。
    ///
    /// 抓得住：`app/update/page_messages.rs` 的 `Navigate` 那一行被删（明文会活到下一次切组）。
    #[test]
    fn leaving_the_settings_page_drops_the_one_time_token() {
        use unlucky_presenter::router::Route;

        let (mut app, _config, dir) = real_app("navigate");
        send(
            &mut app,
            pages::settings::mcp::Message::Action {
                key: GENERATE_TOKEN_ACTION.to_string(),
            },
        );
        assert!(app.settings.mcp.one_time().is_some(), "刚生成，明文在场");

        let _ = app.on_page(pages::Message::Navigate(Route::Instances));
        assert!(
            app.settings.mcp.one_time().is_none(),
            "离开设置页之后明文不许留在内存里（屏上那句承诺是「离开这一页就没了」）"
        );

        let _ = app.on_page(pages::Message::Navigate(Route::Settings));
        assert!(
            app.settings.mcp.one_time().is_none(),
            "回到设置页也不许再画出明文"
        );
        let (code, chars) = token_mask(&app.view.settings).expect("令牌行必须在快照里");
        assert_eq!(code, "settings.mcp.row.token.configured");
        assert_eq!(chars, "64", "掩码仍然说「已配置（64 个字符）」");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 「只这一次」是真的：**切走本组 ⇒ 明文从内存里消失**，切回来只看到掩码。
    ///
    /// 抓得住：① 切组钩子没接（`app/update/appearance.rs` 那一行被删）——明文会一直留在 `State` 里，
    /// 用户切回来又看见一遍，那叫「藏起来」不叫「只显示一次」；② 清场把快照也清了（掩码得留着：
    /// 它说的是「配置过、多少字符」，那不是秘密）。
    #[test]
    fn leaving_the_group_drops_the_one_time_token_and_keeps_the_mask() {
        use crate::pages::appearance::Change;

        let (mut app, _config, dir) = real_app("leave");
        send(
            &mut app,
            pages::settings::mcp::Message::Action {
                key: GENERATE_TOKEN_ACTION.to_string(),
            },
        );
        assert!(app.settings.mcp.one_time().is_some(), "刚生成，明文在场");

        // 切到别的组：走的是设置页左列真正发的那条消息（`frame::group_item` 的 `SelectGroup`）。
        let _ = app.on_page(pages::Message::Appearance(Change::SelectGroup(0)));
        assert!(
            app.settings.mcp.one_time().is_none(),
            "切走本组之后明文不许留在内存里"
        );

        // 切回来：明文不再出现，掩码照旧说「已配置（64 个字符）」。
        let _ = app.on_page(pages::Message::Appearance(Change::SelectGroup(6)));
        assert!(
            app.settings.mcp.one_time().is_none(),
            "切回来明文不会再出现"
        );
        let (code, chars) = token_mask(&app.view.settings).expect("令牌行必须在快照里");
        assert_eq!(code, "settings.mcp.row.token.configured");
        assert_eq!(chars, "64");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 用户**自己粘贴**一个令牌：写入同样的落点，但**不再显示一遍**（他刚自己敲的），掩码跟着变。
    ///
    /// 抓得住：① `Commit` 那一支没把令牌键特判掉（那时明文会走 `AppCommand::SetSetting` 这条**可序列化**
    /// 的命令通道——本 mission 的红线）；② 特判了但没写盘 / 没刷新快照（掩码仍说「未配置」）；
    /// ③ 粘贴也弹出「只这一次」面板（用户刚敲完的字又给他看一遍，噪声）。
    #[test]
    fn pasting_a_token_writes_it_without_showing_it_again() {
        // 形状像真凭据的一串（不是 "my-own-token" 那种英文短语）：扫描断言要能真的命中它。
        let pasted = "pasted-secret-token-abcdef0123456789";
        let (mut app, config, dir) = real_app("paste");
        send(
            &mut app,
            pages::settings::mcp::Message::Edit {
                key: TOKEN.to_string(),
                value: format!("  {pasted}  "),
            },
        );

        // **扫描点①**：Edit 之后（草稿在场）——粘贴路径与生成路径是同一类凭据，同一个掩码类型。
        assert_never_in_debug(&app, pasted, "粘贴之后（草稿在场）");

        // 中间态：用户还在这一页上做别的事（改端口草稿），令牌草稿仍在内存里。
        send(
            &mut app,
            pages::settings::mcp::Message::Edit {
                key: "agent.mcp.port".to_string(),
                value: "48000".to_string(),
            },
        );
        // **扫描点②**：Commit 之前（草稿仍在）。
        assert_never_in_debug(&app, pasted, "Commit 之前（草稿仍在）");

        send(
            &mut app,
            pages::settings::mcp::Message::Commit {
                key: TOKEN.to_string(),
            },
        );

        // **扫描点③**：Commit 之后（草稿已丢，盘上是明文——那是应该的：文件里总要有个令牌）。
        assert_never_in_debug(&app, pasted, "Commit 之后");

        let written = std::fs::read_to_string(&config).expect("粘贴之后 launcher.json 必须存在");
        assert!(
            written.contains(pasted),
            "粘贴的那个令牌要落盘（trim 过的）：{written}"
        );
        assert!(
            app.settings.mcp.one_time().is_none(),
            "粘贴的那一份不再显示（用户刚自己敲的）"
        );

        let (code, chars) = token_mask(&app.view.settings).expect("令牌行必须在快照里");
        assert_eq!(code, "settings.mcp.row.token.configured");
        assert_eq!(
            chars,
            pasted.chars().count().to_string(),
            "掩码里的字符数来自 store 的真值"
        );

        std::fs::remove_dir_all(&dir).ok();
    }
}
