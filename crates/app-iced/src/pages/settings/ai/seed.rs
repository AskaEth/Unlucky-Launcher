//! 「助手」分组的**出图种子**（`ULL_AI_STATE`）：M174 的三档 + M390 的 `-yolo` 后缀。
//!
//! 从 `state.rs` 纯搬移出来的唯一理由是 400 行硬线（`guards.yml` 的 file-size 门禁）：
//! M390 往 `State` 里加了 `ai.yolo` 之后那边到 408 行。判据与行为一字未改——`State::screenshot_seed`
//! 仍是同一个函数、同一条入口（`app/state/construct.rs` → `hydrate_ai_settings`）。

use std::path::PathBuf;

use super::outcome::{ProbeKind, ProbeResult};
use super::state::{Probe, SaveNotice, State};

/// 截图通道这一次进程要写的 `config/launcher.json`（M484 的两条写盘失败种子共用）。
///
/// 与 `App::new` 选设置桥时**同一个来源**：给了 `--data-dir <root>` 就是
/// `unlucky_presenter::backend::config_path(root)`（`<root>/.ULL/config/launcher.json`），没给才退回
/// `SettingsBridge::open()`（便携落点）。为什么要在种子这里自己解析命令行：种子活在
/// `State::screenshot_seed` 里，拿不到 `Options`，而 M484 的证据要求「回执里的路径是**真的**那个文件」
/// ——路径错一位，那张截图就是假话。解析只认 `--data-dir <v>` / `--data-dir=<v>` 两种写法（与
/// `cli.rs` 同）。
pub(crate) fn shot_config_path() -> Option<PathBuf> {
    if let Some(root) = data_dir_arg() {
        return Some(unlucky_presenter::backend::config_path(
            std::path::Path::new(&root),
        ));
    }
    unlucky_presenter::settings_bridge::SettingsBridge::open()
        .path()
        .map(std::path::Path::to_path_buf)
}

/// 命令行里的 `--data-dir`（`None` = 没给）。
fn data_dir_arg() -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--data-dir=") {
            return Some(value.to_string());
        }
        if arg == "--data-dir" {
            return args.next();
        }
    }
    None
}

impl State {
    /// 取证开关 `ULL_AI_STATE`（只给 `--screenshot` 用，见 `app/state/construct.rs`）。
    ///
    /// 为什么要它：D30 的状态矩阵要出「未配置 / 已配置并测过 / 测试失败」三张图，而真实路径要
    /// 点按钮、要联网。语义与 `ULL_UPDATE_STATE` / `ULL_ACCOUNT_STATE` 一致：只影响这一次进程。
    ///
    /// M390：任一种子可加 `-yolo` 后缀（`configured-yolo` / `verified-yolo` / `unconfigured-yolo`），
    /// 出「YOLO 开着」的那张图——开关两侧的文案不一样（开着才画红字告警），不然后者永远没人看过。
    ///
    /// M479：保存回执那一格（文件层面拒绝写）——给「回执按语言现求」出图。
    ///
    /// M484：那一格改名为 `save-write-failed`，且改成**真发起一次写**（见下面那一支的注释）：M479 的
    /// 种子种的是一条**没有参数**的码，而 M484 起的句子要 `{path}`（哪个文件只读），种子要是还手搓码，
    /// 截图上就会印出一个没人替换的 `{path}`——那正是要治的病。
    #[must_use]
    pub fn screenshot_seed(raw: &str) -> Option<Self> {
        let mut state = Self {
            storage: true,
            ..Self::default()
        };
        let raw = raw.trim();
        let (raw, yolo) = match raw.strip_suffix("-yolo") {
            Some(rest) => (rest, true),
            None => (raw, false),
        };
        state.yolo = yolo;
        match raw {
            "unconfigured" => {}
            "configured" => {
                state.base_url = "https://api.deepseek.com/v1".to_string();
                state.model = "deepseek-chat".to_string();
                state.key_chars = 32;
            }
            // M479：保存被**文件层面**拒掉的那一格。这条回执以前画的是 `store.rs` 里的中文整句
            // （「配置文件只读：…」/ core 的「文件只读，拒绝保存: …」），英文界面上就是一句中文。
            // 现在交的是稳定码（M485 起连同 core 的原文与 args 一起装成 `SettingFailure`）、句子在目录里
            // ——这一格是那条修复**看得见**的证据（D30：截图不是饰品）。
            // M484：**真发起一次写**，让 core 自己拒绝。这条种子不手搓错误值——它调的就是产品那条
            // `store::save`（同一个 `SettingStore::set`，同一份 schema），文件只读时拿回来的是
            // core 真的那条 `SettingError::ReadOnly`，产品路径把它原样装成 `SettingFailure`（M485）。
            //
            // 出图口径（D30）：`--data-dir` 指向的 `config/launcher.json` 先 `chmod -w`，于是「写盘失败」
            // 是**真的**；文件可写时这条种子什么都不会种（回执空着，一眼能看出是跑错了）。
            // 路径来源与产品同一条：`SettingsBridge::open()`（截图通道要带 `ULL_SCREENSHOT_REAL_HOST=1`，
            // 否则桥是内存态、没有路径）。
            "save-write-failed" => {
                state.base_url = "https://api.deepseek.com/v1".to_string();
                state.model = "deepseek-chat".to_string();
                state.key_chars = 32;
                if let Some(path) = shot_config_path() {
                    if let Err(reason) = super::store::save(&path, &state) {
                        state.notice = Some(SaveNotice::Failed(reason));
                    }
                }
            }
            other => {
                let kind = match other {
                    "verified" => ProbeKind::Passed,
                    "failed-auth" => ProbeKind::Auth,
                    "failed-model" => ProbeKind::ModelNotFound,
                    "failed-unreachable" => ProbeKind::Unreachable,
                    "failed-timeout" => ProbeKind::Timeout,
                    _ => return None,
                };
                state.base_url = "https://api.deepseek.com/v1".to_string();
                state.model = "deepseek-chat".to_string();
                state.key_chars = 32;
                // r1 复审 P2-1：种子的**形状**必须由产品路径（`ProbeResult::from_outcome`）决定，
                // 这里只伪造「结论是哪一档」。手填 `ProbeResult` 的字段会让「失败态目标为空」
                // 这类缺陷只在产品上出现、截图永远看不见。
                state.probe = Probe::Done(ProbeResult::screenshot_seed(
                    kind,
                    state.resolved_base_url(),
                    state.model.clone(),
                    412,
                ));
            }
        }
        Some(state)
    }
}
