//! 「只这一次」面板的页面侧断言（M483，从 `mcp/tests.rs` 拆出：那边已到 400 行硬线）。
//!
//! 三件事：① 明文只活在 `State` 里且 `Debug` 掩码（扫描式断言）；② 面板只在有东西可说时出现；
//! ③ 取证种子（`ULL_MCP_TOKEN_ONCE`）在非截图通道里必须关着——否则产品运行会画出一份假明文。
//!
//! 真 `CoreHost` 那一半（生成 → 落盘 → 切组 → 明文消失）在 `app/update/settings/mcp.rs` 的
//! `token_e2e` 模块：那要一个真的 `App`。

use unlucky_design::color::SchemeFlavor;
use unlucky_i18n::Lang;

use crate::theme::{Families, Ui};

use super::token::Secret;
use super::State;

/// 一帧 UI 令牌（面板的断言要一个 `Ui`：颜色/圆角都从它取）。
fn ui() -> Ui {
    Ui::new(
        SchemeFlavor::Light,
        Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    )
}

// ---------------------------------------------------------------- M483：一次性明文

/// 「只这一次」的真正含义：明文只活在 `State` 里，`Debug` 掩码，**离开本组即丢**。
///
/// 抓得住：① 明文被放进一个 `derive(Debug)` 的裸 `String`（一次 `{:?}` 就进日志/断言输出）；
/// ② `clear_one_time` 没把明文清掉（切回来还能看见——那叫「藏起来」不叫「只显示一次」）；
/// ③ 清场不幂等（调用方靠返回值决定重绘，恒 `true` 会让每一帧都重绘）。
#[test]
fn the_one_time_token_lives_only_in_page_memory_and_dies_on_leaving() {
    let secret = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let mut state = State::default();
    assert!(state.one_time().is_none(), "没生成过 ⇒ 没有明文可画");
    assert!(
        state.token_failure().is_none(),
        "没失败过 ⇒ 不画失败回执（否则一进页面就一句红字）"
    );

    state.show_once(Secret::new(secret));
    assert_eq!(
        state.one_time().map(Secret::expose),
        Some(secret),
        "生成之后那一份明文要在状态里（面板从它取）"
    );

    // **扫描式**断言：`State` 与 `Groups`（`App` 那一层）两处 `Debug` 都不许出现明文。
    let debug = format!("{state:?}");
    assert!(
        !debug.contains(secret),
        "State 的 Debug 串里出现了明文：{debug}"
    );
    let mut held = State::default();
    held.show_once(Secret::new(secret));
    let groups = format!(
        "{:?}",
        super::super::Groups {
            mcp: held,
            ..Default::default()
        }
    );
    assert!(
        !groups.contains(secret),
        "Groups 的 Debug 串里出现了明文（`App` 一路都是 `derive(Debug)`）：{groups}"
    );

    assert!(
        state.clear_one_time(),
        "有东西可清 ⇒ 返回 true（调用方据此重绘）"
    );
    assert!(
        state.one_time().is_none(),
        "离开本组之后明文必须已经不在内存里"
    );
    assert!(
        !state.clear_one_time(),
        "清场要幂等：没东西可清就返回 false"
    );
}

/// **粘贴**进来的令牌草稿同样不许进 `Debug`（M483 r1 复审 P2-2）。
///
/// 那条老路：令牌键与端口行共用 `drafts: BTreeMap<String, String>`，而 `State` → `Groups` → `App`
/// 全链 `derive(Debug)` ⇒ `format!("{state:?}")` 会把粘贴的明文原样印出来。现在令牌键单独住在
/// `token_draft: Option<Secret>`，与「只这一次」那一份同一个掩码类型。
///
/// 抓得住：有人把 `edit` 里的令牌分支删掉（草稿又回到 `drafts` 那张裸 `String` 表里）。
#[test]
fn a_pasted_token_draft_is_masked_in_debug_output() {
    let pasted = "pasted-secret-token-abcdef0123456789";
    let mut state = State::default();
    state.edit("agent.mcp.token", pasted.to_string());

    let debug = format!("{state:?}");
    assert!(
        !debug.contains(pasted),
        "State 的 Debug 串里出现了粘贴的令牌明文：{debug}"
    );
    assert!(
        debug.contains("Secret(***)"),
        "令牌草稿要以 `Secret` 的掩码形态出现（这才是「凭据走同一个类型」的证据）：{debug}"
    );
    let groups = format!(
        "{:?}",
        super::super::Groups {
            mcp: state,
            ..Default::default()
        }
    );
    assert!(
        !groups.contains(pasted),
        "Groups 的 Debug 串里出现了粘贴的令牌明文：{groups}"
    );
}

/// 令牌草稿的**生命周期**：编辑 → 显示在输入框里；提交 → 拿到 trim 过的值且草稿当场丢掉。
///
/// 抓得住：①`text_of` 没走 `token_draft`（粘贴的字不进输入框）；②提交之后草稿还留着（下一帧又画一遍，
/// 而那张表已经不是掩盖码的类型了）；③提交没 trim（首尾空格进 schema）。
#[test]
fn the_token_draft_is_shown_then_dropped_on_commit() {
    let row = unlucky_presenter::dto::SettingRowView::text("agent.mcp.token", "", "", "");
    let mut state = State::default();
    assert_eq!(state.text_of(&row), "", "没草稿时显示快照里的值（恒空串）");
    assert!(
        state.commit("agent.mcp.token").is_none(),
        "没有草稿 ⇒ 什么都不交"
    );

    state.edit("agent.mcp.token", "  deadbeef  ".to_string());
    assert_eq!(state.text_of(&row), "  deadbeef  ", "输入框显示草稿原样");
    assert_eq!(
        state.commit("agent.mcp.token"),
        Some(Ok("deadbeef".to_string())),
        "交出去的是 trim 过的值"
    );
    assert_eq!(
        state.text_of(&row),
        "",
        "提交之后草稿丢掉：快照重新成为唯一真值"
    );
}

/// 面板**只在有东西可说时**出现：有明文 → 有；写盘失败 → 有（失败回执）；都没有 → 没有。
#[test]
fn the_once_panel_appears_only_while_there_is_something_to_show() {
    let ui = ui();
    let catalog = Lang::En.catalog();
    let mut state = State::default();
    assert!(
        super::once::once_panel(&ui, &state, catalog).is_none(),
        "什么都没发生 ⇒ 不画回执块（否则设置页下面永远挂一块空卡）"
    );

    state.show_once(Secret::new("0123456789abcdef"));
    assert!(
        super::once::once_panel(&ui, &state, catalog).is_some(),
        "生成成功 ⇒ 画出那一份明文"
    );

    // M485：失败原因是一份 `SettingFailure`（码 / core 原文 / args），面板按语言现求；这里种一条真码。
    state.fail_token_write(crate::pages::settings::ai::keys::SettingFailure::skipped(
        unlucky_core::setting::error::SettingError::CODE_READ_ONLY,
    ));
    assert!(
        super::once::once_panel(&ui, &state, catalog).is_some(),
        "写盘失败 ⇒ 画一句失败文案（不画明文：根本没有新明文）"
    );
    assert!(state.one_time().is_none());

    assert!(state.clear_one_time());
    assert!(
        super::once::once_panel(&ui, &state, catalog).is_none(),
        "切组之后回执块与明文一起消失"
    );
}

/// 取证种子（`ULL_MCP_TOKEN_ONCE`）在**非截图通道**里必须是 `None`：产品路径逐像素不变。
///
/// 抓得住：有人把种子的 gating 去掉（那时任何进程只要带着这个环境变量都会画出一份**假的明文**）。
/// 判据与 `ULL_AI_STATE` / `ULL_JAVA_STATE` 同一档：那两个只在 `options.screenshot.is_some()` 时读，
/// 这里对应的是「命令行里有 `--screenshot`」——`cargo test` 的命令行里没有它，所以恒为 `None`。
#[test]
fn the_evidence_seed_is_off_outside_the_screenshot_channel() {
    assert!(
        !std::env::args().any(|arg| arg == "--screenshot" || arg.starts_with("--screenshot=")),
        "这条用例的前提：测试进程不是截图通道"
    );
    assert!(
        super::once::evidence_seed().is_none(),
        "非截图通道里种子必须关着（否则产品运行会画出一份假的明文）"
    );
}
