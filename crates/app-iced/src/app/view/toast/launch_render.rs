//! K6a 复审 P2-2：启动失败链 **43 条码的中/英逐条渲染**判据（M712 加入缺参码）。
//!
//! ## 为什么需要这一条
//!
//! `args_guard` 只验「诊断参数语言中立 + 占位符填全」；两条**同形**模板（例如
//! `LaunchAssemblyMissingMainClass` 与 `LaunchAssemblyEmptyClasspath`，都无占位符、都是英文）
//! 被接线表对调时，那把守卫全绿。这里逐条钉一句**可区分**的中/英关键片段，把「码指错 Key」
//! 变成必红。
//!
//! 覆盖 28 条 K6a 新码（M712 加入缺参码）+ M681 的 15 条老码；参数取自 args 守卫的同一份夹具，走生产渲染路径
//! [`super::render_reason`]（不是直接 `Catalog::render`），所以接线表与 `launch.watchdog` 的
//! 按参数选句都在射程内。
//!
//! 抓不住：用户数据参数的真实内容（夹具是语言中立样本）；译文翻得好不好（这里只钉关键片段）。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    Reason, LAUNCH_FAILURE_CORE_CODES, LAUNCH_FAILURE_IDENTITY_BRANCH_CODES,
    LAUNCH_FAILURE_REASON_CODES,
};

use super::super::render_reason;
use super::args_guard_extra::LAUNCH_CORE_FIXTURES;
use super::args_guard_launch::LAUNCH_FIXTURES;

/// `(码, 中文关键片段, 英文关键片段)`。
type Case = (&'static str, &'static str, &'static str);

// M710：K6a 新码的片段表单开（本文件守 400 行）；M712/M713 加入缺参码后 28 条。
#[path = "launch_render_k6a.rs"]
mod launch_render_k6a;
// M710：15 条 M681 老码的片段表单开。
#[path = "launch_render_m681.rs"]
mod launch_render_m681;

use self::launch_render_k6a::K6A_CASES;
use self::launch_render_m681::M681_CASES;

/// 码对应的 args 夹具（K6a 28 条 + M681 15 条，同一份 args 守卫数据）。
fn args_for(code: &str) -> &'static [(&'static str, &'static str)] {
    LAUNCH_CORE_FIXTURES
        .iter()
        .chain(LAUNCH_FIXTURES.iter())
        .find(|(name, _)| *name == code)
        .map(|(_, args)| *args)
        .unwrap_or_else(|| panic!("没有 {code} 的 args 夹具"))
}

fn reason(code: &'static str, args: &[(&'static str, &'static str)]) -> Reason {
    Reason::keyed(
        code,
        code,
        args.iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
    )
}

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

#[test]
fn every_launch_failure_code_renders_a_distinct_bilingual_sentence() {
    // 覆盖面：28 条新码 + 15 条老码，正好等于 presenter 的三张表。
    let mut expected: Vec<&str> = LAUNCH_FAILURE_REASON_CODES
        .iter()
        .chain(LAUNCH_FAILURE_CORE_CODES)
        .chain(LAUNCH_FAILURE_IDENTITY_BRANCH_CODES)
        .copied()
        .collect();
    let mut actual: Vec<&str> = K6A_CASES
        .iter()
        .chain(M681_CASES.iter())
        .map(|(code, _, _)| *code)
        .collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `LAUNCH_FAILURE_REASON_CODES` ∪ core 码 ∪ 身份分支码"
    );

    for (code, zh_fragment, en_fragment) in K6A_CASES.iter().chain(M681_CASES.iter()) {
        let args = args_for(code);
        let zh = render_reason(Catalog::of(Lang::ZhCn), &reason(code, args));
        let en = render_reason(Catalog::of(Lang::En), &reason(code, args));
        assert!(
            zh.contains(zh_fragment),
            "{code} 中文缺少 {zh_fragment:?}：{zh}"
        );
        assert!(
            en.contains(en_fragment),
            "{code} 英文缺少 {en_fragment:?}：{en}"
        );
        for (side, text) in [("zh-CN", &zh), ("en", &en)] {
            assert!(
                !text.contains(code),
                "{code} 的码不该上屏（{side}）：{text}"
            );
            assert!(!text.contains('{'), "{code} 有占位符没填（{side}）：{text}");
        }
        assert!(!has_cjk(&en), "{code} 英文渲染含 CJK：{en}");
    }
}

/// M736：`{instance}` 为空 / 不可见 / 纯空白时，渲染成「该实例」句——不留空串、不漏占位符。
///
/// 抓得住：空串原样代入（旧行为会渲染成「实例  的隔离档位…」）、只含 U+200B / RLO 的 id、
/// 接线表把空实例又指回带 `{instance}` 的 Key。抓不住：非空 id 的真实内容（它原样上屏）。
#[test]
fn empty_instance_renders_the_this_instance_sentence() {
    use unlucky_core::game::GameError;

    for instance in ["", "\u{200b}", "\u{202e}", "   "] {
        let args = [("instance", instance)];
        let zh = render_reason(
            Catalog::of(Lang::ZhCn),
            &reason(GameError::CODE_CUSTOM_ISOLATION_WITHOUT_DIR, &args),
        );
        let en = render_reason(
            Catalog::of(Lang::En),
            &reason(GameError::CODE_CUSTOM_ISOLATION_WITHOUT_DIR, &args),
        );
        assert!(zh.contains("该实例没有设置游戏目录"), "{instance:?} → {zh}");
        assert!(
            en.contains("this instance has no game directory"),
            "{instance:?} → {en}"
        );
        for text in [&zh, &en] {
            assert!(!text.contains('{'), "占位符漏上屏：{text}");
            assert!(!text.contains("  "), "空实例留下双空格：{text:?}");
        }
    }

    // 非空 id 仍走带 `{instance}` 的原句（兜底只换空的那一支）。
    let named = [("instance", "my-world")];
    let zh = render_reason(
        Catalog::of(Lang::ZhCn),
        &reason(GameError::CODE_CUSTOM_ISOLATION_WITHOUT_DIR, &named),
    );
    assert!(zh.contains("实例 my-world 没有设置游戏目录"), "{zh}");
}

/// P3-1：`launch.watchdog` 按 `args.reason` 选解释句；未知 reason 回退通用句并保留 slug。
#[test]
fn watchdog_reason_picks_the_matching_explanation() {
    let args = |reason: &str| {
        vec![
            ("pid".to_string(), "1234".to_string()),
            ("reason".to_string(), reason.to_string()),
            ("waited_ms".to_string(), "120000".to_string()),
            ("limit_ms".to_string(), "60000".to_string()),
            (
                "log_path".to_string(),
                "D:/ULL/.minecraft/logs/sessions/s.log".to_string(),
            ),
        ]
    };
    let render = |lang: Lang, reason_text: &str| {
        render_reason(
            Catalog::of(lang),
            &Reason::keyed("launch.watchdog", "launch.watchdog", args(reason_text)),
        )
    };

    let startup_zh = render(Lang::ZhCn, "startup_timeout");
    assert!(
        startup_zh.contains("启动后一直没有任何日志")
            && startup_zh.contains("等了 120000 毫秒（上限 60000 毫秒）")
            && startup_zh.contains("ULL_LAUNCH_STARTUP_TIMEOUT_SECS"),
        "{startup_zh}"
    );
    let shutdown_zh = render(Lang::ZhCn, "shutdown_timeout");
    assert!(
        shutdown_zh.contains("游戏已开始关闭但一直没退出")
            && shutdown_zh.contains("等了 120000 毫秒（上限 60000 毫秒）")
            && shutdown_zh.contains("ULL_LAUNCH_SHUTDOWN_GRACE_SECS"),
        "{shutdown_zh}"
    );
    let startup_en = render(Lang::En, "startup_timeout");
    assert!(
        startup_en.contains("produced no log output")
            && startup_en.contains("after 120000 ms (limit 60000 ms)")
            && startup_en.contains("ULL_LAUNCH_STARTUP_TIMEOUT_SECS"),
        "{startup_en}"
    );
    let shutdown_en = render(Lang::En, "shutdown_timeout");
    assert!(
        shutdown_en.contains("started closing but never exited")
            && shutdown_en.contains("after 120000 ms (limit 60000 ms)")
            && shutdown_en.contains("ULL_LAUNCH_SHUTDOWN_GRACE_SECS"),
        "{shutdown_en}"
    );

    let unknown = render(Lang::ZhCn, "mystery_timeout");
    assert!(
        unknown.contains("mystery_timeout"),
        "未知 reason 的 slug 要保留：{unknown}"
    );
    assert!(
        !unknown.contains("启动后一直没有任何日志") && !unknown.contains("游戏已开始关闭"),
        "未知 reason 必须回退通用句而不是猜一条：{unknown}"
    );
}

/// M712：空路径从 **core 的 `effective_code()` + `args()`** 一路走到渲染，`{path}` 不许漏出来。
///
/// 变异：把 `LaunchError::effective_code()` 改回 `code()` ⇒ 这里拿到 `launch.io` 与不含 `path`
/// 的参数，渲染结果留着 `{path}`，本用例红。
#[test]
fn an_empty_launch_path_never_renders_a_placeholder() {
    use unlucky_core::launch::error::LaunchError;

    let error = LaunchError::Io {
        op: "create_session",
        path: std::path::PathBuf::from("\u{200b}"),
        source: std::io::Error::new(std::io::ErrorKind::NotFound, "denied"),
    };
    assert_eq!(error.effective_code(), LaunchError::CODE_PATH_MISSING);
    let reason = Reason::keyed(
        error.effective_code(),
        error.to_string(),
        error
            .args()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    );
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(
            !rendered.contains('{'),
            "{lang:?} 空路径渲染漏了占位符：{rendered}"
        );
    }
}
