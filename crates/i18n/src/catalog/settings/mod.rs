//! 设置页文案：**一个分组一个文件**，与页面侧的 `pages/settings/**` 同构。
//!
//! 为什么拆到这个粒度：设置页正文接下来由四条并行 mission 分别接（java / download /
//! language+appearance / ai+about），它们都会往设置页加 key。一个分组一个文件之后，每条线只改
//! 自己那个文件，`catalog.rs` 的装配链一行都不用动（链里已经把这五个域接好了）。
//!
//! | 文件 | 分组（`pages/settings` 的 `GROUPS`） | 现状 |
//! |---|---|---|
//! | [`general`] | General（Language / Theme / Startup page / Close button）+ **`data` 段的自绘一节**（M488） | 语言 / 日志 + `SettingsData*`（M520：presenter 那半边已删，这批 key 只剩自绘页在用） |
//! | [`accent`] | Appearance 组的**强调色**一族（M250） | 7 条 key（标签 / 预设 / 三档失败原因 / 说明） |
//! | [`bg_note`] | 背景图两句**自写**诊断（空路径 / 图头不认识；M314，挂链尾） | 2 条 key |
//! | [`demo_label`] | 六组「演示行」的**标签**（M314 r1 补；值仍是数据，不建 key） | 17 条 key |
//! | [`appearance`] | Appearance（Density / Corner style / Motion / Text scale） | 预留，暂无 key |
//! | [`java`] | Java（Runtime / Default memory / JVM arguments） | 页面 100+ 条（M520：快照行的 `SettingsJavaRow*` 16 条随生产者删） |
//! | [`download`] | Downloads（Preferred source / Concurrency / Verify checksums） | 24 条（M201 的 Apply + M477 的 23 条） |
//! | [`ai`] | AI / About + **`mcp` 段的快照行**（M479）+ **`SettingError` 十六条码**（M484 / M486） | 助手页文案 + `SettingsMcpRow*` 14 条 + `SettingsMcpToken*` 3 条 + `SettingsError*` 16 条 |
//!
//! M484 的 `SettingsError*` 十六条（`core::setting::error::SettingError` 的码 → 中英模板）也落在
//! [`ai`] 里：它是**跨分组**的事实（任何写盘失败都可能出现），今天只有助手页的密钥行与 MCP 的令牌行
//! 把它们上屏；新建域同样要碰 `catalog.rs` 的装配链。目录侧的清单在 `#[cfg(test)] mod error_keys;`。
//! M486 把 `Io` 那一族按 `io::ErrorKind` 分化成 1 条兜底 + 6 条人话（中文界面那格不再出现
//! `permission denied (os error 5)`）。
//!
//! **为什么 `data` / `mcp` 没有自己的文件**：新建域要往 `catalog.rs`（398 行）的装配链里加一行，
//! 而 `data` 是「通用」栏的另一半、`mcp` 是助手的对外面 ⇒ 分别落在 `general` / `ai` 里，
//! 双语各一处，理由写在那两个文件的文件头（M479）。
//!
//! 「预留」的文件里是**空转移器**（只把累积表原样交给下一个域）：加 key 时把条目写进它
//! `$($acc)*` 后面即可——签名不用改，`catalog.rs` 不用碰，跨线零冲突。

// M479 r1（复审 P2-1）：四段快照行的「码 ↔ Key ↔ args」清单。**只在测试构建里存在**——
// 它是一条守卫，不是产品代码；挂在这里（而不是 `catalog.rs` 的装配链）就不必碰那个 398 行的文件。
#[cfg(test)]
mod rows;

// M484/M486：`SettingError` 十六条码的「码 ↔ Key ↔ args」清单。同上——守卫，不是产品代码。
#[cfg(test)]
mod error_keys;

mod accent;
mod ai;
mod appearance;
mod bg_note;
mod demo_label;
mod download;
mod general;
mod java;
// M740：关闭按钮两档 + 启动页两键（通用页文案；按只追加纪律挂链尾）。
mod window_startup;

pub(crate) use accent::settings_accent_entries;
pub(crate) use ai::settings_ai_entries;
pub(crate) use appearance::settings_appearance_entries;
pub(crate) use bg_note::settings_bg_note_entries;
pub(crate) use demo_label::settings_demo_label_entries;
pub(crate) use download::settings_download_entries;
pub(crate) use general::settings_general_entries;
pub(crate) use java::settings_java_entries;
pub(crate) use window_startup::settings_window_startup_entries;
