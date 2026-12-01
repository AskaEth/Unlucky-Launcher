//! MCP 分组的**运行期状态与本地校验**（M483 从 `mcp/mod.rs` 拆出：那边已到 431 行，
//! 越过了仓库的 400 行硬线；拆法照 `download.rs` → `download/` 那一次「纯搬移」）。
//!
//! 状态只归本组：**当前值不在这里**（那是 presenter 快照），这里只有「用户正在敲的草稿 / 被本地
//! 校验拒掉的键 / 那一份只显示一次的令牌明文」。明文是唯一的秘密面：`token::Secret` 的 `Debug` 掩码，
//! 而且只活到用户切走本组（`clear_one_time`，钩子在 `app/update/appearance.rs`）。

use std::collections::{BTreeMap, BTreeSet};

use unlucky_presenter::dto::SettingRowView;

use crate::pages::settings::ai::keys::SettingFailure;

use super::token;

/// 本组要在**本地**先判的键。其余键不在这里判：`settings::parse_value` 与 schema 才是权威，本文件
/// 不替它们说话（判两遍、判得不一样比不判更糟）。
const PORT_KEY: &str = "agent.mcp.port";

/// 端口区间，与 core 的 `SettingSpec::int("agent.mcp.port", 47_823, (1024, 65535), …)` **同源**。
///
/// 改那边就要改这里：`app/update/settings/mcp_tests.rs` 里
/// `an_invalid_port_is_refused_and_not_a_byte_reaches_the_disk` 用真 host 钉住两端（`65536` 被拒、
/// `48001` 写得进去）。
pub(crate) const PORT_MIN: i64 = 1024;
/// 端口上界（同上）。
pub(crate) const PORT_MAX: i64 = 65535;

/// MCP 分组的运行期状态（**只归本组**）。
///
/// 四样东西：用户正在敲、还没提交的**文本草稿**（端口那些非秘密行），上一次提交被本地校验拒掉的键，
/// 令牌行的草稿（**单独一格，`Secret` 掩码**），以及 M483 那一份**只显示一次**的令牌明文
/// （+ 上一次写盘失败的标记）。
/// **当前值不在这里**——它来自 presenter 快照（`States::settings`），这里存一份就成了第二份真相。
/// 令牌是唯一的例外：它**永远不进快照**（快照只有字符数），明文只能住在这里，且只住到用户切走本组。
#[derive(Debug, Default)]
pub struct State {
    /// schema 键 → 正在输入但还没提交的文本。
    drafts: BTreeMap<String, String>,
    /// 上一次 [`State::commit`] 被本地校验拒掉的键（画成拒绝态；用户一改就清掉）。
    refused: BTreeSet<String>,
    /// 刚写进文件的那一份令牌明文（「只这一次」面板的全部内容）。
    once: Option<token::Secret>,
    /// 令牌行**正在输入、还没提交**的草稿（`agent.mcp.token` 不走 `drafts`：那张表是裸 `String`，
    /// 而整条 `Debug` 链会把明文印出来 —— 与 `once` 同一档凭据，同一档处置）。
    token_draft: Option<token::Secret>,
    /// 上一次令牌写盘失败的原因（M485：`ai::keys::SettingFailure`，码 + core 原文 + args；`None` = 没失败）。
    ///
    /// 以前这一格是 `bool`，面板只能画一句固定的「没能写进 launcher.json」——真的原因（哪个文件、
    /// 为什么）丢掉了。现在存一条 [`SettingFailure`]，由目录按语言现求（与助手页的回执同一条通道）。
    token_failure: Option<SettingFailure>,
}

impl State {
    /// 这一行此刻要显示的文本：有草稿用草稿，否则用快照里那个值（= 文件里的值）。
    ///
    /// **令牌行走另一格**（[`State::token_draft`]）：那是凭据，草稿也得是 `Secret`（`Debug` 掩码）。
    pub(crate) fn text_of<'a>(&'a self, row: &'a SettingRowView) -> &'a str {
        if row.key == token::KEY {
            return self
                .token_draft
                .as_ref()
                .map_or(row.value_text.as_str(), token::Secret::expose);
        }
        self.drafts
            .get(&row.key)
            .map_or(row.value_text.as_str(), String::as_str)
    }

    /// 记一条草稿（`text_field` 的 `on_input` 落点；**不派发**任何指令）。
    ///
    /// 顺手清掉拒绝标记：用户一动手就该看到「红字没了」，而不是等他再点一次「应用」。
    ///
    /// **令牌键（`agent.mcp.token`）不进 [`State::drafts`]**：那是一张 `BTreeMap<String, String>`，
    /// 而 `State` → `Groups` → `App` 整条链都是 `derive(Debug)` —— 粘贴进来的令牌明文会原样印进
    /// 任何一次 `{:?}`（日志 / panic 消息 / 断言失败输出）。凭据一律走 `Secret`（掩码），
    /// 与同页「只这一次」那一份同一个类型（M483 r1 复审 P2-2）。
    pub(crate) fn edit(&mut self, key: &str, value: String) {
        self.refused.remove(key);
        if key == token::KEY {
            self.token_draft = Some(token::Secret::new(value));
            return;
        }
        self.drafts.insert(key.to_string(), value);
    }

    /// 这个键现在是不是「上一条提交被本地拒了」（渲染器唯一的拒绝态读取口）。
    pub(crate) fn is_refused(&self, key: &str) -> bool {
        self.refused.contains(key)
    }

    /// 提交一条草稿。
    ///
    /// - `None` = 没有草稿（点了「应用」但一个字都没改）⇒ 调用方**什么都不做**：不写盘、不刷新；
    /// - `Some(Ok(value))` = 可以写回（草稿当场丢掉，快照随即成为唯一真值）；
    /// - `Some(Err(refusal))` = 本地拒了（**草稿留着**、键进拒绝态，原因见 [`Refusal`]）。
    ///
    /// 令牌键走单独一格（理由见 [`State::edit`]）：**交了值就当场丢草稿**，与别的文本行同一语义。
    pub(crate) fn commit(&mut self, key: &str) -> Option<Result<String, Refusal>> {
        if key == token::KEY {
            let secret = self.token_draft.take()?;
            self.refused.remove(key);
            return Some(Ok(secret.expose().trim().to_string()));
        }
        let value = self.drafts.get(key)?.clone();
        if let Some(refusal) = refusal_of(key, &value) {
            self.refused.insert(key.to_string());
            return Some(Err(refusal));
        }
        self.drafts.remove(key);
        self.refused.remove(key);
        Some(Ok(value.trim().to_string()))
    }

    /// 记下刚生成 / 刚写进去的那一份令牌明文（「只这一次」面板的唯一来源）。
    ///
    /// 同时清掉失败标记：上一次写失败的回执已经在说另一件事了。
    pub(crate) fn show_once(&mut self, secret: token::Secret) {
        self.once = Some(secret);
        self.token_failure = None;
    }

    /// M625：当前有草稿的键（页头「保存」按它逐条走本组自己的提交路径）。
    ///
    /// 令牌行走另一格（[`Self::token_draft`]）：那是一份凭据，提交要走 `Message::Commit` 的
    /// 令牌分支（明文直接进进程内 `SettingStore`，不进 `AppCommand`）。
    pub(crate) fn pending_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.drafts.keys().cloned().collect();
        if self.token_draft.is_some() {
            keys.push(token::KEY.to_string());
        }
        keys
    }

    /// 「生成新令牌」写盘失败：面板改画那句失败文案（不画明文——根本没有新明文）。
    ///
    /// `failure` 是 `token::write` / `token::generate` 交出来的 [`SettingFailure`]，面板用
    /// `ai::keys::reason` 现求。原样存着、不拆不改：句子归目录。
    pub(crate) fn fail_token_write(&mut self, failure: SettingFailure) {
        self.once = None;
        self.token_failure = Some(failure);
    }

    /// 这一帧要画的那一份一次性明文（`None` = 没有可显示的东西）。
    pub(crate) fn one_time(&self) -> Option<&token::Secret> {
        self.once.as_ref()
    }

    /// 上一次令牌写盘失败的原因（成功 / 切组都会清掉）；`None` = 没失败。
    pub(crate) fn token_failure(&self) -> Option<&SettingFailure> {
        self.token_failure.as_ref()
    }

    /// 只清掉「上一次写盘失败」的回执（粘贴成功时用：不动那一份一次性明文）。
    pub(crate) fn clear_token_failure(&mut self) {
        self.token_failure = None;
    }

    /// 丢掉那一份一次性明文（+ 失败标记）。返回 `true` = 确实有东西被清掉（调用方据此决定重绘）。
    ///
    /// **谁调**：`app/update/appearance.rs` 的切组钩子（用户切走本组 ⇒ 秘密不再留在内存里）。
    /// 这是「只显示一次」的执行点——一次性秘密留在内存里等你回来，那叫「藏起来」不叫「只显示一次」。
    pub(crate) fn clear_one_time(&mut self) -> bool {
        let had = self.once.take().is_some() || self.token_failure.is_some();
        self.token_failure = None;
        had
    }
}

/// 本地校验的拒绝原因（本组只有整数端口一种可判的文本行）。
///
/// 四档与任务书的四个反例一一对上（空 / 0 / 65536 / 非数字）：留着档次不是为了文案（本轮不许建
/// 新 key，界面上那一格画的是**这一行自己的范围句**），而是为了让用例能指认「是哪一档被拒了」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// 草稿是空的。
    Empty,
    /// 不是整数。
    NotNumber,
    /// 0（端口 0 不是「随便挑一个」，OS 会分配临时端口，那与「对外固定端口」是两件事）。
    Zero,
    /// 不在 [`PORT_MIN`]..=[`PORT_MAX`] 里。
    OutOfRange,
}

/// 一个草稿值该不该被本地拒掉；`None` = 合法（或者这个键不在本地判定范围内）。
pub(crate) fn refusal_of(key: &str, value: &str) -> Option<Refusal> {
    if key != PORT_KEY {
        return None;
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Some(Refusal::Empty);
    }
    let Ok(port) = trimmed.parse::<i64>() else {
        return Some(Refusal::NotNumber);
    };
    if port == 0 {
        return Some(Refusal::Zero);
    }
    if !(PORT_MIN..=PORT_MAX).contains(&port) {
        return Some(Refusal::OutOfRange);
    }
    None
}
