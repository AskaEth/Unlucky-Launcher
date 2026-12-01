//! `layer` 的单元测试：叠层顺序 / 同路径遮蔽 / 仅大小写不同的重名条目（含反例）。
//!
//! 从 `layer.rs` 拆出来只为守住 400 行红线（`guards.yml` 的 `file-size`）；判据与产品
//! 路径一个字没改，用例仍调 `plan_overrides` / `resolve`。

use super::*;
use crate::addon::pack::OverrideFile;

fn entry(dir: &str, path: &str, source: FileSource, sha1: &str) -> PlanOverride {
    PlanOverride {
        dir: dir.to_string(),
        path: path.to_string(),
        source,
        sha1: sha1.to_string(),
        size: 1,
        disabled: false,
        note: None,
        shadowed: None,
    }
}

fn group_of(dir: &str, side: PackSide, files: &[(&str, &str)]) -> PackOverrides {
    PackOverrides {
        dir: dir.to_string(),
        side,
        files: files
            .iter()
            .map(|(path, sha1)| OverrideFile {
                path: (*path).to_string(),
                sha1: (*sha1).to_string(),
                size: 1,
            })
            .collect(),
    }
}

/// `server-overrides/` **不进客户端导入**（Modrinth 官方语义：安装器的 `strip_prefix` 链只有
/// `overrides/` 与 `client-overrides/`）：一条都不进计划，只回一个「跳过了几个」的计数。
///
/// 抓得住：`plan_overrides` 里那句 `if group.side == PackSide::Server { … continue }` 被删掉——
/// 那时 Server 的 2 条会混进计划（`overrides.len()` 3 ≠ 1、`skipped == 0`），本节立刻红。
///
/// 为什么这轮才补：展平这段以前长在 `ImportPlan::build` 里（吃真 `PackArchive`），够不到；
/// 现在它是纯函数（M337 r1 / 复审 P2-2 的抽移），这一支才第一次有断言。
#[test]
fn server_overrides_never_enter_the_plan() {
    let manifest = PackManifest {
        overrides: vec![
            group_of("overrides", PackSide::Both, &[("config/a.toml", "aaaa")]),
            group_of(
                "server-overrides",
                PackSide::Server,
                &[("server.properties", "bbbb"), ("config/a.toml", "cccc")],
            ),
        ],
        ..PackManifest::new("server 侧样例")
    };
    let mut notes = Vec::new();
    let (overrides, skipped) =
        plan_overrides(&manifest, &mut notes).expect("这份样例没有大小写重名");

    assert_eq!(overrides.len(), 1, "只有 Both 侧那一条进计划");
    assert_eq!(overrides[0].path, "config/a.toml");
    assert_eq!(overrides[0].source, FileSource::Overrides);
    assert_eq!(
        skipped, 2,
        "server-overrides/ 的 2 条被跳过（`plan.rs` 据此落一条注记）"
    );
    assert!(notes.is_empty(), "跳过的文件不是遮蔽，不该产注记");
}

#[test]
fn the_later_layer_wins_and_the_earlier_one_is_shadowed() {
    // 叠层顺序：overrides/（Both）在前、client-overrides/（Client）在后 ⇒ 后者胜。
    let mut overrides = vec![
        entry(
            "overrides",
            "config/dup.toml",
            FileSource::Overrides,
            "aaaa",
        ),
        entry(
            "client-overrides",
            "config/dup.toml",
            FileSource::ClientOverrides,
            "bbbb",
        ),
    ];
    let mut notes = Vec::new();
    resolve(&mut overrides, &mut notes);

    let shadowed = overrides[0].shadowed.as_ref().expect("前一条要被标记");
    assert_eq!(shadowed.winner, FileSource::ClientOverrides);
    assert_eq!(shadowed.winner_dir, "client-overrides");
    assert!(!shadowed.same_bytes, "同路径不同哈希");
    assert!(overrides[1].shadowed.is_none(), "胜者不标遮蔽");
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].message_key, keys::NOTE_OVERRIDE_SHADOWED);
    assert_eq!(notes[0].path.as_deref(), Some("config/dup.toml"));
    let message = &notes[0].message;
    for expected in [
        "overrides/config/dup.toml",
        "client-overrides/config/dup.toml",
        "内容不同",
    ] {
        assert!(message.contains(expected), "缺 {expected}：{message}");
    }
}

#[test]
fn identical_bytes_are_reported_as_same_bytes() {
    let mut overrides = vec![
        entry(
            "overrides",
            "config/same.toml",
            FileSource::Overrides,
            "aaaa",
        ),
        entry(
            "client-overrides",
            "config/same.toml",
            FileSource::ClientOverrides,
            "aaaa",
        ),
    ];
    let mut notes = Vec::new();
    resolve(&mut overrides, &mut notes);

    assert!(overrides[0].shadowed.as_ref().expect("标记").same_bytes);
    assert!(
        notes[0].message.contains("逐字节相同"),
        "内容一致要说清楚，别让人以为丢了东西：{}",
        notes[0].message
    );
}

#[test]
fn different_paths_with_the_same_bytes_are_never_shadowed() {
    // 同哈希不同路径 = 两份文件，不是重复声明。按哈希去重会**静默丢一个文件**。
    let mut overrides = vec![
        entry("overrides", "mods/a.jar", FileSource::Overrides, "aaaa"),
        entry("overrides", "mods/b.jar", FileSource::Overrides, "aaaa"),
    ];
    let mut notes = Vec::new();
    resolve(&mut overrides, &mut notes);

    assert!(overrides.iter().all(|entry| entry.shadowed.is_none()));
    assert!(notes.is_empty());
}

#[test]
fn the_same_path_twice_inside_one_group_is_shadowed_too() {
    // 同侧重复（模型被合并 / 手造时才会出现）：照样只落地一次，且注记两份来自同一目录。
    let mut overrides = vec![
        entry("overrides", "mods/x.jar", FileSource::Overrides, "aaaa"),
        entry("overrides", "mods/x.jar", FileSource::Overrides, "bbbb"),
    ];
    let mut notes = Vec::new();
    resolve(&mut overrides, &mut notes);

    assert_eq!(
        overrides[0].shadowed.as_ref().expect("标记").winner,
        FileSource::Overrides
    );
    assert_eq!(notes.len(), 1);
}

/// ADDON-01 的第二道：**仅大小写不同**的两条覆盖路径 ⇒ **整份计划失败**（`pack_metadata`），
/// 报文点名两个变体；不是告警、也不当作「同一路径的遮蔽」。
///
/// 依据：`mods/A.jar` 与 `mods/a.jar` 在计划里是两条不同 key，NTFS / APFS 上却是同一个
/// 文件，谁覆盖谁只取决于落盘顺序；而计划在 `Staging::begin` / 解压**之前**建好，失败时
/// 目标目录零字节，所以这里拒收不会留下半解压的现场。
///
/// 变异：删掉 `plan_overrides` 里的 `reject_case_only_collisions(&overrides)?;` 那一行
/// ⇒ 本条红在 `assert!(plan_overrides(...).is_err(), …)`（变成 Ok，`expect_err` 先炸）。
#[test]
fn case_only_collisions_reject_the_whole_plan() {
    let manifest = PackManifest {
        overrides: vec![group_of(
            "overrides",
            PackSide::Both,
            &[("mods/A.jar", "aaaa"), ("mods/a.jar", "bbbb")],
        )],
        ..PackManifest::new("大小写重名样例")
    };
    let mut notes = Vec::new();
    let error = plan_overrides(&manifest, &mut notes).expect_err("仅大小写不同必须整包拒收");
    assert_eq!(error.code(), "pack_metadata", "{error:?}");
    for expected in ["mods/A.jar", "mods/a.jar", "仅大小写不同"] {
        assert!(
            error.message().contains(expected),
            "报文要同时点名两个变体与理由，缺 {expected}：{}",
            error.message()
        );
    }
    assert!(notes.is_empty(), "拒收发生在遮蔽结算之前，不该留下半份注记");
}

/// 反例两条：大小写不同但**不同目录** ⇒ 通过；**同一条路径跨层出现两次**（合法遮蔽）⇒ 也必须通过。
///
/// 变异：删掉 `reject_case_only_collisions` 里的 `if previous != entry.path.as_str()` 那一行
/// ⇒ 本用例红在 `expect("同一路径的跨层重复是遮蔽，不是碰撞")`（所有正常叠层包都会被误拒）。
#[test]
fn case_variants_under_different_directories_and_exact_repeats_are_not_collisions() {
    let manifest = PackManifest {
        overrides: vec![group_of(
            "overrides",
            PackSide::Both,
            &[("mods/A.jar", "aaaa"), ("config/a.jar", "bbbb")],
        )],
        ..PackManifest::new("不同目录样例")
    };
    let mut notes = Vec::new();
    let (overrides, _) = plan_overrides(&manifest, &mut notes).expect("不同目录不该拒");
    assert_eq!(overrides.len(), 2);

    let layered = PackManifest {
        overrides: vec![
            group_of("overrides", PackSide::Both, &[("mods/dup.jar", "aaaa")]),
            group_of(
                "client-overrides",
                PackSide::Client,
                &[("mods/dup.jar", "bbbb")],
            ),
        ],
        ..PackManifest::new("跨层同路径样例")
    };
    let (overrides, _) =
        plan_overrides(&layered, &mut notes).expect("同一路径的跨层重复是遮蔽，不是碰撞");
    assert_eq!(overrides.len(), 2);
    assert_eq!(notes.len(), 1, "遮蔽照旧产一条 NOTE_OVERRIDE_SHADOWED");
}
