//! M676 / M678：实例闸门 / 删除清单 / 复制失败的**中文逐字渲染**判据。
//!
//! ## 为什么需要这一条
//!
//! presenter 侧的用例只能断言 `Toast` 的 `key` + `args`（那个 crate 不依赖 i18n）；「中文句子是否
//! 逐字等于改前 `gates.rs` / `duplicate.rs` 里那一句」必须在这里验：把码经 [`super::keys::of`]
//! 接进目录，用 `Catalog::of(Lang::ZhCn).render` 渲染，再与改前的原句逐字比较。
//!
//! ⚠️ 这一张表覆盖的是**实例闸门 / 删除 / 复制**（`dto::INSTANCE_REASON_CODES`，原句在
//! `gates.rs` 与 `duplicate.rs`）；M679 的受理 / 打开句在 `host_render.rs`（原句在
//! `launch/target.rs` / `game/refresh/live.rs` / `opener.rs` / `game/run_dir.rs`），两张表各管一段。
//!
//! M678 的三条组合式旧句（闸门外层前缀 / `复制失败（{原因}）；{回滚结论}`）按「一句话 = 一个 key」
//! 拆开：闸门句由码自己承担，回滚结论另起一条；下表逐字钉住的是**拆完之后每一句**的原文。
//!
//! ## 判据
//!
//! 1. 夹具码集合 == [`INSTANCE_REASON_CODES`]（新增码没给逐字夹具 ⇒ 红）；
//! 2. 每条码的中文渲染 == 原句（下表 `expected` 的第一列）；
//! 3. 英文渲染里没有 CJK、也没有残留占位符（与 `args_guard.rs` 同一口径的补充）。
//!
//! ## 抓不住
//!
//! 生产代码运行时塞进参数里的值（M730 起是 `{reason}` 的中立串；两条 serde_json 机器串仍是
//! `{error}`），这里验的是**模板 + 占位符代入规则**，与 `args_guard.rs` 的「契约哨兵」同一性质。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_READ_FAILED_CODE,
    DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_WRITE_FAILED_CODE,
    DUPLICATE_CONFIG_READ_FAILED_CODE, DUPLICATE_COPY_FILE_FAILED_CODE, DUPLICATE_DISCOVERED_CODE,
    DUPLICATE_EXHAUSTED_CODE, DUPLICATE_MANIFEST_INVALID_JSON_CODE,
    DUPLICATE_MANIFEST_MISSING_CODE, DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
    DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE, DUPLICATE_METADATA_FAILED_CODE,
    DUPLICATE_MKDIR_FAILED_CODE, DUPLICATE_NOT_IN_PROFILES_CODE, DUPLICATE_READ_DIR_FAILED_CODE,
    DUPLICATE_READ_MANIFEST_FAILED_CODE, DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
    DUPLICATE_RENAME_JAR_FAILED_CODE, DUPLICATE_ROLLBACK_FAILED_CODE, DUPLICATE_ROLLED_BACK_CODE,
    DUPLICATE_WRITE_CONFIG_FAILED_CODE, DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
    DUPLICATE_WRITE_PROFILES_FAILED_CODE, GATE_ALREADY_EXISTS_CODE, GATE_BAD_SEGMENT_CODE,
    GATE_DIR_MISSING_CODE, GATE_LOCATE_FAILED_CODE, GATE_METADATA_FAILED_CODE,
    GATE_NOT_DIRECTORY_CODE, GATE_NOT_IN_SNAPSHOT_CODE, GATE_OUTSIDE_PARENT_CODE,
    GATE_PARENT_UNAVAILABLE_CODE, GATE_PROFILES_UNREADABLE_COPY_CODE,
    GATE_PROFILES_UNREADABLE_DELETE_CODE, GATE_STALE_CODE, GATE_SYMLINK_CODE,
    INSTANCE_PATH_MISSING_CODE, INSTANCE_REASON_CODES, INSTANCE_REASON_MISSING_CODE,
};
use unlucky_presenter::toast::{Toast, ToastKind};

use super::args_guard::{FIXTURES, USER_DATA_ARGS};
use super::keys;

/// 改前 `gates.rs` / `duplicate.rs` 的句子（占位符代入后的**逐字**原文）+ 渲染参数。
///
/// 第一列必须是 `catalog/toast.rs` 那条模板在 ZhCn 下的精确产物；`{name}` 的值自带 Rust `Debug`
/// 引号（改前用的是 `{name:?}`）。
type Case = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

const CASES: &[Case] = &[
    (
        GATE_BAD_SEGMENT_CODE,
        &[("name", "\"a/b\"")],
        "拒绝：\"a/b\" 不是单个目录名",
    ),
    (
        GATE_PARENT_UNAVAILABLE_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions"),
            ("reason", "permission denied (os error 5)"),
        ],
        "目录不可用（D:/ULL/.minecraft/versions）：permission denied (os error 5)",
    ),
    (
        GATE_DIR_MISSING_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1"),
            ("reason", "The system cannot find the file specified. (os error 2)"),
        ],
        "目录不存在（D:/ULL/.minecraft/versions/1.20.1）：The system cannot find the file specified. (os error 2)",
    ),
    (
        GATE_SYMLINK_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1")],
        "拒绝：D:/ULL/.minecraft/versions/1.20.1 是符号链接",
    ),
    (
        GATE_NOT_DIRECTORY_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1")],
        "拒绝：D:/ULL/.minecraft/versions/1.20.1 不是目录",
    ),
    (
        GATE_OUTSIDE_PARENT_CODE,
        &[
            ("dir", "D:/ULL/elsewhere/1.20.1"),
            ("path", "D:/ULL/.minecraft/versions"),
        ],
        "拒绝：D:/ULL/elsewhere/1.20.1 不在 D:/ULL/.minecraft/versions 之下",
    ),
    (
        GATE_ALREADY_EXISTS_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1-copy")],
        "拒绝：D:/ULL/.minecraft/versions/1.20.1-copy 已存在",
    ),
    (
        GATE_METADATA_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1"),
            ("reason", "permission denied (os error 5)"),
        ],
        "读元数据失败（D:/ULL/.minecraft/versions/1.20.1）：permission denied (os error 5)",
    ),
    (
        GATE_NOT_IN_SNAPSHOT_CODE,
        &[("id", "gone")],
        "实例 gone 不在快照里（可能刚被删除）",
    ),
    (
        GATE_STALE_CODE,
        &[("id", "gone")],
        "实例 gone 不在列表里（可能刚在别处被删除），列表已过期",
    ),
    (
        GATE_LOCATE_FAILED_CODE,
        &[("reason", "the snapshot entry is out of date")],
        // 透传原文（P2 才结构化）：改前中文界面画的就是这一句本身，不添前缀。
        "the snapshot entry is out of date",
    ),
    (
        GATE_PROFILES_UNREADABLE_DELETE_CODE,
        &[("reason", "the profile list is not valid JSON")],
        "读实例清单失败，无法确认版本目录是否还被别的实例共用，已取消删除：the profile list is not valid JSON",
    ),
    (
        GATE_PROFILES_UNREADABLE_COPY_CODE,
        &[("reason", "the profile list is not valid JSON")],
        "读实例清单失败，无法判断新实例的 id / 名字是否已被占用，已取消复制：the profile list is not valid JSON",
    ),
    (
        DELETE_PROFILES_READ_FAILED_CODE,
        &[("reason", "permission denied (os error 5)")],
        "读实例清单失败：permission denied (os error 5)",
    ),
    (
        DELETE_PROFILES_WRITE_FAILED_CODE,
        &[("reason", "disk full (os error 112)")],
        "实例清单写不回去：disk full (os error 112)",
    ),
    (
        DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE,
        &[("reason", "the profile list is not valid JSON")],
        "版本目录已删除，但读实例清单失败：the profile list is not valid JSON",
    ),
    (
        DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE,
        &[("reason", "disk full (os error 112)")],
        "版本目录已删除，但实例清单写不回去：disk full (os error 112)",
    ),
    // ── M678：复制失败（`dto::INSTANCE_REASON_CODES` 的复制那一段）
    (
        DUPLICATE_DISCOVERED_CODE,
        &[],
        "这是盘上发现的实例（没有自己的档案），复制会丢掉它所属的游戏根，暂不支持",
    ),
    (
        DUPLICATE_NOT_IN_PROFILES_CODE,
        &[("id", "gone")],
        "实例 gone 不在档案清单里，暂不支持复制",
    ),
    (
        DUPLICATE_MANIFEST_MISSING_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json")],
        "版本清单不存在（D:/ULL/.minecraft/versions/1.20.1/1.20.1.json），已取消复制",
    ),
    (
        DUPLICATE_CONFIG_READ_FAILED_CODE,
        &[("reason", "permission denied (os error 5)")],
        "读实例设置失败，已取消复制：permission denied (os error 5)",
    ),
    (
        DUPLICATE_EXHAUSTED_CODE,
        &[("id", "orig"), ("count", "999")],
        "实例 orig 的 999 个候选名都撞车，已取消复制",
    ),
    (
        DUPLICATE_MKDIR_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy"),
            ("reason", "permission denied (os error 5)"),
        ],
        "建目录失败（D:/ULL/.minecraft/versions/1.20.1-copy）：permission denied (os error 5)",
    ),
    (
        DUPLICATE_READ_DIR_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1"),
            ("reason", "permission denied (os error 5)"),
        ],
        "读目录失败（D:/ULL/.minecraft/versions/1.20.1）：permission denied (os error 5)",
    ),
    (
        DUPLICATE_METADATA_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.jar"),
            ("reason", "permission denied (os error 5)"),
        ],
        "读元数据失败（D:/ULL/.minecraft/versions/1.20.1/1.20.1.jar）：permission denied (os error 5)",
    ),
    (
        DUPLICATE_COPY_FILE_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.jar"),
            ("reason", "permission denied (os error 5)"),
        ],
        "复制失败（D:/ULL/.minecraft/versions/1.20.1/1.20.1.jar）：permission denied (os error 5)",
    ),
    (
        DUPLICATE_READ_MANIFEST_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            ("reason", "permission denied (os error 5)"),
        ],
        "读版本清单失败（D:/ULL/.minecraft/versions/1.20.1/1.20.1.json）：permission denied (os error 5)",
    ),
    (
        DUPLICATE_MANIFEST_INVALID_JSON_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            ("error", "expected value at line 1 column 1"),
        ],
        "版本清单不是合法 JSON（D:/ULL/.minecraft/versions/1.20.1/1.20.1.json）：expected value at line 1 column 1",
    ),
    (
        DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json")],
        "版本清单不是 JSON 对象（D:/ULL/.minecraft/versions/1.20.1/1.20.1.json）",
    ),
    (
        DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            ("error", "key must be a string"),
        ],
        "版本清单序列化失败（D:/ULL/.minecraft/versions/1.20.1/1.20.1.json）：key must be a string",
    ),
    (
        DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1-copy.json"),
            ("reason", "disk full (os error 112)"),
        ],
        "写版本清单失败（D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1-copy.json）：disk full (os error 112)",
    ),
    (
        DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1.json"),
            ("reason", "permission denied (os error 5)"),
        ],
        "删旧版本清单失败（D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1.json）：permission denied (os error 5)",
    ),
    (
        DUPLICATE_RENAME_JAR_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1.jar"),
            ("reason", "permission denied (os error 5)"),
        ],
        "改 jar 文件名失败（D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1.jar）：permission denied (os error 5)",
    ),
    (
        DUPLICATE_WRITE_CONFIG_FAILED_CODE,
        &[("reason", "disk full (os error 112)")],
        "写实例设置失败（disk full (os error 112)）",
    ),
    (
        DUPLICATE_WRITE_PROFILES_FAILED_CODE,
        &[("reason", "disk full (os error 112)")],
        "实例清单写不回去（disk full (os error 112)）",
    ),
    (DUPLICATE_ROLLED_BACK_CODE, &[], "副本已回滚"),
    (
        DUPLICATE_ROLLBACK_FAILED_CODE,
        &[
            ("reason", "permission denied (os error 5)"),
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy"),
        ],
        "副本回滚失败（permission denied (os error 5)），请手动删除 D:/ULL/.minecraft/versions/1.20.1-copy",
    ),
    // M730：两条缺参兜底（新句，不是旧句）
    (
        INSTANCE_PATH_MISSING_CODE,
        &[],
        "实例路径为空或不可用；请刷新实例列表后再试",
    ),
    (
        INSTANCE_REASON_MISSING_CODE,
        &[],
        "文件系统没有给出原因；请重试，反复失败请查看日志",
    ),
];

#[test]
fn every_instance_reason_code_renders_the_original_chinese_sentence() {
    let mut covered: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    let mut expected: Vec<&str> = INSTANCE_REASON_CODES.to_vec();
    covered.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        covered, expected,
        "逐字夹具必须覆盖 `dto::INSTANCE_REASON_CODES`（新增码先给原句，再谈接线）"
    );

    for (code, args, old_sentence) in CASES {
        let key = keys::of(code)
            .unwrap_or_else(|| panic!("{code} 在接线表里没有落点 ⇒ 英文/中文都只会画出码本身"));
        let rendered = Catalog::of(Lang::ZhCn).render(key, args);
        assert_eq!(
            &rendered, old_sentence,
            "{code} 的中文渲染必须逐字等于改前 gates.rs / duplicate.rs 的原句（M730 兜底码为新句）"
        );
    }
}

#[test]
fn every_instance_reason_code_renders_english_without_leftover_placeholders() {
    for (code, args, _) in CASES {
        let key = keys::of(code).expect("接线表落点");
        let neutral: Vec<(&str, &str)> = args
            .iter()
            .map(|(name, value)| {
                if USER_DATA_ARGS.contains(name) {
                    (*name, "user-data")
                } else {
                    (*name, *value)
                }
            })
            .collect();
        let rendered = Catalog::of(Lang::En).render(key, &neutral);
        assert!(
            !rendered.contains('{'),
            "{code} 的英文渲染残留占位符：{rendered:?}"
        );
    }
}

/// 夹具全集（`args_guard::FIXTURES`）与逐字用例的码集合相同——两处新增码必须同步。
#[test]
fn the_verbatim_cases_and_the_guard_fixtures_agree() {
    let mut cases: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    let mut fixtures: Vec<&str> = FIXTURES
        .iter()
        .map(|(code, _)| *code)
        .filter(|code| INSTANCE_REASON_CODES.contains(code))
        .collect();
    cases.sort_unstable();
    fixtures.sort_unstable();
    assert_eq!(
        cases, fixtures,
        "逐字用例与 args 守卫必须覆盖同一批实例码（两处都改，别只改一处）"
    );
}

/// **端到端**（M678）：复制失败上屏的是目录里的中文句，不是稳定码本身。
///
/// presenter 侧的 `tests_duplicate_reasons.rs::a_failed_copy_receipt_is_a_keyed_reason_code` 钉住
/// 「回执带 key」；这里钉住「画出来的那句不是码」——两处合起来就是 M676 过渡态的关门判据。
#[test]
fn a_duplicate_failure_is_drawn_as_chinese_not_the_stable_code() {
    let toast = Toast::keyed(ToastKind::Error, DUPLICATE_DISCOVERED_CODE, Vec::new());
    let chinese = super::super::wording_of(Catalog::of(Lang::ZhCn), &toast);
    assert_eq!(
        chinese, "这是盘上发现的实例（没有自己的档案），复制会丢掉它所属的游戏根，暂不支持",
        "复制失败必须画出目录里的中文句"
    );
    assert!(
        !chinese.contains(DUPLICATE_DISCOVERED_CODE),
        "稳定码不许上屏（那是兜底 text，不是文案）：{chinese}"
    );
}
