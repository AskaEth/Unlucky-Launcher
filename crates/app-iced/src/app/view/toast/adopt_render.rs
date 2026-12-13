//! K8：导入已有版本失败 **25 条码的中/英逐条渲染**判据（12 问题 + 11 失败 + M711 两缺参码）。
//!
//! `args_guard` 只验「参数语言中立 + 占位符填全」；两条同形模板被接线表对调时，那把守卫
//! 全绿。这里逐条钉一句**可区分**的中/英关键片段，把「码指错 Key」变成必红。
//!
//! 覆盖 presenter 的 `ADOPT_PROBLEM_CODES`（13）+ `ADOPT_ERROR_CODES`（14），走生产渲染路径
//! [`super::super::render_reason`]（不是直接 `Catalog::render`），所以接线表与 `Reason` 的
//! 画法契约都在射程内。
//!
//! 抓不住：用户数据参数的真实内容（夹具是语言中立样本）；译文翻得好不好（这里只钉关键片段）。

use std::path::PathBuf;

use unlucky_core::game::adopt::{AdoptError, AdoptProblem};
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    adopt_error_reason, adopt_problem_reason, Reason, ADOPT_ERROR_CODES, ADOPT_PROBLEM_CODES,
};

use super::super::render_reason;
use super::args_guard_extra::ADOPT_FIXTURES;

/// `(码, 中文关键片段, 英文关键片段)`。
type Case = (&'static str, &'static str, &'static str);

const CASES: &[Case] = &[
    // ── AdoptProblem（12）
    ("manifest_missing", "缺少清单", "has no manifest"),
    (
        "version_id_invalid",
        "不能当目录名用",
        "cannot be used as a folder name",
    ),
    (
        "manifest_unreadable",
        "清单读不出来",
        "manifest could not be read",
    ),
    ("manifest_invalid_json", "不是合法 JSON", "not valid JSON"),
    ("manifest_missing_id", "缺少 id 字段", "has no id field"),
    (
        "manifest_id_mismatch",
        "与目录名 1.20.1 不一致",
        "does not match the folder name 1.20.1",
    ),
    (
        "directory_unreadable",
        "目录读不出来",
        "folder could not be read",
    ),
    (
        "outside_game_root",
        "解析到了游戏目录之外",
        "resolves outside the game folder",
    ),
    (
        "symlink_unresolvable",
        "符号链接解析失败",
        "symbolic link cannot be resolved",
    ),
    (
        "missing_parent",
        "父版本 1.20.1 不在盘上",
        "inherits from 1.20.1, which is not on disk",
    ),
    ("circular_inheritance", "继承成环", "forms a cycle"),
    (
        "inheritance_invalid",
        "继承链解析失败",
        "could not be resolved",
    ),
    // ── AdoptError（11）
    ("adopt_io", "文件读写失败", "reading or writing files"),
    (
        "adopt_version_not_found",
        "版本 1.20.1 不在盘上",
        "is not on disk",
    ),
    (
        "adopt_not_adoptable",
        "不能登记（2 个问题）",
        "cannot be registered (2 problem(s))",
    ),
    (
        "adopt_duplicate_name",
        "已有同名实例 survival",
        "named survival already exists",
    ),
    (
        "adopt_already_registered",
        "已经登记为实例 survival",
        "already registered as instance survival",
    ),
    (
        "adopt_target_not_empty",
        "运行目录已存在且非空",
        "run directory already exists and is not empty",
    ),
    (
        "adopt_target_invalid",
        "运行目录不可用",
        "run directory cannot be used",
    ),
    (
        "adopt_no_free_run_dir",
        "找不到空闲的实例目录名",
        "No free folder name",
    ),
    (
        "adopt_config_surface_unsafe",
        "配置目录指向了启动器数据目录之外",
        "configuration folder points outside",
    ),
    (
        "adopt_write_surface_in_game_tree",
        "启动器数据目录与游戏目录重叠",
        "overlaps the game folder",
    ),
    (
        "adopt_versions_unreadable",
        "versions 目录存在但读不出来",
        "versions folder exists but cannot be read",
    ),
    // ── M711 缺参码（模板不含占位符）
    (
        "adopt.problem.path_missing",
        "重新打开版本列表",
        "reopen the version list",
    ),
    (
        "adopt.failure.path_missing",
        "重新打开实例",
        "reopen the instance",
    ),
    // ── M717 显式 id 导入（模板不含占位符）
    (
        "adopt_import_id_conflict",
        "已经绑定了别的版本或名字",
        "already bound to a different version or name",
    ),
    (
        "adopt_import_root_not_discovered",
        "不在已发现的根里",
        "not one of the discovered roots",
    ),
];

/// 码对应的 args 夹具（与 `args_guard` 同一份数据）。
fn args_for(code: &str) -> &'static [(&'static str, &'static str)] {
    ADOPT_FIXTURES
        .iter()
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

/// 码是否作为**独立词**出现在句子里（`io` 不能命中 `operation`）。
fn contains_code(text: &str, code: &str) -> bool {
    text.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'))
        .any(|token| token == code)
}

#[test]
fn every_adopt_failure_code_renders_a_distinct_bilingual_sentence() {
    let mut expected: Vec<&str> = ADOPT_PROBLEM_CODES
        .iter()
        .chain(ADOPT_ERROR_CODES)
        .copied()
        .collect();
    let mut actual: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `ADOPT_PROBLEM_CODES` ∪ `ADOPT_ERROR_CODES`（13 + 14）"
    );

    for (code, zh_fragment, en_fragment) in CASES {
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
                !contains_code(text, code),
                "{code} 的码不该上屏（{side}）：{text}"
            );
            assert!(!text.contains('{'), "{code} 有占位符没填（{side}）：{text}");
        }
        assert!(!has_cjk(&en), "{code} 英文渲染含 CJK：{en}");
    }
}

/// M711：问题清单与整次失败各一条「清洗后为空 ⇒ presenter 换缺参码，渲染不出 `{`」。
#[test]
fn an_empty_cleaned_adopt_path_renders_no_placeholder() {
    let problem = AdoptProblem::ManifestUnreadable {
        path: PathBuf::from("\u{200b}"),
        message: "io".to_string(),
    };
    let reason = adopt_problem_reason(&problem);
    assert_eq!(
        reason.code.as_deref(),
        Some("adopt.problem.path_missing"),
        "清洗后为空 ⇒ 问题码换成缺参码"
    );
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }

    let error = AdoptError::TargetNotEmpty {
        path: PathBuf::from("\u{200b}"),
    };
    let reason = adopt_error_reason(&error);
    assert_eq!(
        reason.code.as_deref(),
        Some("adopt.failure.path_missing"),
        "清洗后为空 ⇒ 失败码换成缺参码"
    );
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }
}

/// M711：含 U+200B 的路径先清洗再进 `{path}`（不是整条丢弃）。
#[test]
fn an_adopt_path_with_a_zero_width_space_is_cleaned_and_shown() {
    let problem = AdoptProblem::ManifestUnreadable {
        path: PathBuf::from("D:/a\u{200b}b/1.20.1.json"),
        message: "io".to_string(),
    };
    let reason = adopt_problem_reason(&problem);
    assert_eq!(reason.code.as_deref(), Some("manifest_unreadable"));
    assert!(
        reason
            .args
            .iter()
            .any(|(name, value)| name == "path" && value == "D:/ab/1.20.1.json"),
        "{:?}",
        reason.args
    );
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(
            rendered.contains("D:/ab/1.20.1.json"),
            "{lang:?}：{rendered}"
        );
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }
}

/// 码认得出时，core 的原文（含 serde 行列号 / 中文诊断）不再上屏。
///
/// 页面侧若改回直画 `message`，`app/adopt/tests.rs::a_keyed_failure_does_not_paint_the_core_detail`
/// 会红；这里钉的是目录渲染本身不把 `prose` 拼进去。
#[test]
fn a_keyed_adopt_sentence_does_not_replay_the_core_detail() {
    let code = "manifest_invalid_json";
    let detail = "expected value at line 1 column 2";
    let reason = Reason::keyed(
        code,
        detail,
        vec![(
            "path".to_string(),
            "/game/versions/1.20.1/1.20.1.json".to_string(),
        )],
    );
    let rendered = render_reason(Catalog::of(Lang::ZhCn), &reason);
    assert!(rendered.contains("不是合法 JSON"), "{rendered}");
    assert!(
        !rendered.contains("line 1 column 2"),
        "行列号只留在 message / 日志里：{rendered}"
    );
}
