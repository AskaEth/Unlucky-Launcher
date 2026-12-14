//! M707：本地 Mod 读写失败（8 码，含 M711 两缺参码）与存档目录原因（2 码）的**逐条中/英渲染**判据；
//! M709 追加写路径三类与读/写两个缺参码（`SAVES_WRITE_REASON_CODES` / `SAVES_PATH_MISSING_CODE`）。
//!
//! `args_guard` 只验「参数语言中立 + 占位符填全」；两条同形模板被接线表对调时那把守卫全绿。
//! 这里逐条钉一句**可区分**的中/英关键片段，把「码指错 Key」变成必红。
//!
//! 覆盖 [`MODS_ERROR_CODES`] ∪ [`SAVES_DIR_REASON_CODES`] ∪ [`SAVES_WRITE_REASON_CODES`]
//! （M730 的三句可操作文案也在后者里），走生产渲染路径
//! [`super::super::render_reason`]（不是直接 `Catalog::render`），所以接线表与 `Reason`
//! 的画法契约都在射程内。
//!
//! 抓不住：用户数据参数的真实内容（夹具是语言中立样本）；译文翻得好不好（这里只钉关键片段）。

use std::path::PathBuf;

use unlucky_core::addon::mods::ModError;
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    Reason, MODS_ERROR_CODES, SAVES_DIR_REASON_CODES, SAVES_WRITE_REASON_CODES,
};

use super::super::render_reason;
use super::args_guard_extra::MODS_SAVES_FIXTURES;

/// `(码, 中文关键片段, 英文关键片段)`。
type Case = (&'static str, &'static str, &'static str);

const CASES: &[Case] = &[
    // ── ModError（8：6 类 + M711 两缺参码）
    (
        "mods.unsafe_name",
        "不可用于启停",
        "cannot be used for toggling",
    ),
    (
        "mods.dir_unusable",
        "mods 目录不可用",
        "mods folder is not usable",
    ),
    (
        "mods.not_found",
        "mods 目录里没有",
        "No such file in the mods folder",
    ),
    (
        "mods.not_a_regular_file",
        "不是普通文件",
        "not a regular file",
    ),
    ("mods.collision", "同名文件已存在", "already exists"),
    (
        "mods.rename",
        "改名被文件系统拒绝",
        "refused by the file system",
    ),
    (
        "mods.file_missing",
        "模组文件名为空或不可用",
        "mod file name is empty or unusable",
    ),
    (
        "mods.dir_missing",
        "mods 目录路径为空或不可用",
        "mods folder path is empty or unusable",
    ),
    // ── SavesError 的两条可达原因（2）
    (
        "saves.symlink",
        "符号链接（不跟随）",
        "symbolic link (not followed)",
    ),
    ("saves.not_dir", "不是目录", "not a directory"),
    // ── SavesWriteError 的三类可达判据（3；M709）
    (
        "saves.write.symlink",
        "那个路径是符号链接",
        "the path is a symbolic link",
    ),
    (
        "saves.write.not_found",
        "那个路径已经不在了",
        "the path is gone",
    ),
    (
        "saves.write.not_dir",
        "那个路径不是目录",
        "the path is not a directory",
    ),
    // ── M730：三类可操作失败（越界 / 同名 / 太大）
    (
        "saves.write.boundary",
        "请从列表里重新选世界",
        "pick the world from the list again",
    ),
    (
        "saves.write.conflict",
        "请换一个名字或落点",
        "pick a different name or destination",
    ),
    ("saves.write.too_large", "请分批备份", "back it up in parts"),
    (
        "saves.write.path_missing",
        "目标路径为空或不可用",
        "target path is empty or unusable",
    ),
    (
        "saves.path_missing",
        "存档目录路径为空或不可用",
        "saves folder path is empty or unusable",
    ),
];

/// 码对应的 args 夹具（与 `args_guard` 同一份数据）。
fn args_for(code: &str) -> &'static [(&'static str, &'static str)] {
    MODS_SAVES_FIXTURES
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

/// core 的 mod 错误 → 生产同款 `Reason`（`effective_code()` + `args()`）。
fn mod_reason(error: &ModError) -> Reason {
    Reason::keyed(
        error.effective_code(),
        error.to_string(),
        error
            .args()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// M711：`{file}` 清洗后为空 ⇒ 换 `mods.file_missing`，渲染不出 `{`。
#[test]
fn an_empty_cleaned_mod_file_renders_no_placeholder() {
    let error = ModError::UnsafeName {
        file: "\u{200b}".to_string(),
        detail: "空".to_string(),
    };
    let reason = mod_reason(&error);
    assert_eq!(reason.code.as_deref(), Some("mods.file_missing"));
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }
}

/// M711：`{dir}` 清洗后为空 ⇒ 换 `mods.dir_missing`，渲染不出 `{`。
#[test]
fn an_empty_cleaned_mod_dir_renders_no_placeholder() {
    let error = ModError::ModsDirUnusable {
        dir: PathBuf::from("\u{200b}"),
        detail: "空".to_string(),
    };
    let reason = mod_reason(&error);
    assert_eq!(reason.code.as_deref(), Some("mods.dir_missing"));
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }
}

/// M711：含 U+200B 的文件名先清洗再进 `{file}`。
#[test]
fn a_zero_width_mod_file_is_cleaned_and_shown() {
    let error = ModError::UnsafeName {
        file: "a\u{200b}.jar".to_string(),
        detail: "含分隔符".to_string(),
    };
    let reason = mod_reason(&error);
    assert_eq!(reason.code.as_deref(), Some("mods.unsafe_name"));
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(rendered.contains("a.jar"), "{lang:?}：{rendered}");
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }
}

/// M711：含 U+200B 的目录先清洗再进 `{dir}`。
#[test]
fn a_zero_width_mod_dir_is_cleaned_and_shown() {
    let error = ModError::ModsDirUnusable {
        dir: PathBuf::from("D:/a\u{200b}b/mods"),
        detail: "不是目录".to_string(),
    };
    let reason = mod_reason(&error);
    assert_eq!(reason.code.as_deref(), Some("mods.dir_unusable"));
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(rendered.contains("D:/ab/mods"), "{lang:?}：{rendered}");
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }
}

/// 清洗后的路径（`D:/a\u{200B}b` → `D:/ab`）进模板后 `{path}` 必须被填上。
#[test]
fn a_cleaned_write_path_fills_the_path_placeholder() {
    let reason = reason("saves.write.symlink", &[("path", "D:/ab")]);
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(rendered.contains("D:/ab"), "{lang:?}：{rendered}");
        assert!(!rendered.contains('{'), "{lang:?}：{rendered}");
    }
}

#[test]
fn every_mods_saves_code_renders_a_distinct_bilingual_sentence() {
    let mut expected: Vec<&str> = MODS_ERROR_CODES
        .iter()
        .chain(SAVES_DIR_REASON_CODES)
        .chain(SAVES_WRITE_REASON_CODES)
        .copied()
        .collect();
    let mut actual: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `MODS_ERROR_CODES` ∪ `SAVES_DIR_REASON_CODES` ∪ `SAVES_WRITE_REASON_CODES`"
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
                !text.contains(code),
                "{code} 的码不该上屏（{side}）：{text}"
            );
            assert!(!text.contains('{'), "{code} 有占位符没填（{side}）：{text}");
        }
        assert!(!has_cjk(&en), "{code} 英文渲染含 CJK：{en}");
    }
}
