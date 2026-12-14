//! M634：复制实例的 presenter 侧判据（从 `tests.rs` / `tests_sharing.rs` 之外单列，守 400 行）。
//!
//! | 用例 | 抓得住 | 变异 |
//! |---|---|---|
//! | `duplicating_an_instance_copies_the_version_dir_and_registers_a_new_profile` | 两套目录都在、清单 / jar 已改名、新档案在快照里、原实例不变 | 复制后不改新 id（`upsert` 会覆盖原档案 ⇒ 档案数 / 原名断言红）；只复制目录不写档案（快照里没有它） |
//! | `duplicating_an_isolated_instance_copies_its_run_directories` | isolated 的运行目录（mods / saves / config）跟着复制、设置文件跟随原档 | 只复制清单 / jar（哨兵文件缺失）；设置文件不换 version_id（启动会回到原目录） |
//! | `a_second_duplicate_of_the_same_instance_is_suffixed_copy2` | 确定性递增（第二次 = `-copy2` / `(副本2)` / `-copy2`） | 用随机 id（`-copy2` 断言红） |
//! | `an_interrupted_copy_rolls_back_without_touching_the_original` | 写盘失败注入 ⇒ 无半成品目录 / 无新档案 / 原实例与清单不变 | 不做回滚（残留半份目录）；先写档案后复制（档案断言红） |
//! | `duplicating_a_shared_instance_never_touches_the_shared_root` | 共享根的哨兵文件原样未动、也没被复制进副本 | 顺手复制 / 改动共享根（哨兵断言红） |
//! | `an_existing_directory_at_the_candidate_name_forces_the_next_suffix` | 「先检查目标不存在再写」 | 直接往已有目录里写（占位目录被填、`-copy2` 不存在） |
//! | `a_discovered_instance_is_refused_instead_of_writing_a_broken_profile` | `ext-` 实例拒绝（新 id 反查不到根） | 照旧复制（清单多一条坏档案） |
//!
//! 抓不住：真实鼠标点击（`Button::on_press`）；真 host 的扫描线程时序（判据落在**快照回程**上，
//! 由 `wait_for_snapshot` 轮询）。

use std::path::Path;

use unlucky_core::game::install::instance::{
    read_instance_config, read_profiles, write_instance_config, InstanceConfig, Isolation,
};

use crate::dto::{
    AppCommand, AppEvent, Backend, Reason, DUPLICATE_COPY_FILE_FAILED_CODE,
    DUPLICATE_DISCOVERED_CODE, DUPLICATE_ROLLED_BACK_CODE,
};
use crate::toast::ToastKind;

use super::super::env::HostEnv;
use super::duplicate::{duplicate, no_injection, Rollback};
use super::gates::gated_new_child;
use super::tests::{env_with_profile, temp_root, wait_for_snapshot};
use super::CoreHost;

/// 给实例写一个显式隔离档（`config/instances/<id>.json`）。
fn set_isolation(env: &HostEnv, id: &str, isolation: Isolation) {
    let mut config = InstanceConfig::new(id, "1.20.1");
    config.isolation = Some(isolation);
    write_instance_config(&env.layout, &config).expect("写实例设置");
}

/// 哨兵：写一个带内容的文件，父目录不存在就建。
fn sentinel(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("父目录")).expect("目录");
    std::fs::write(path, bytes).expect("哨兵");
}

// ------------------------------------------------------------ ① 普通实例

#[test]
fn duplicating_an_instance_copies_the_version_dir_and_registers_a_new_profile() {
    let root = temp_root("dup-basic");
    let env = env_with_profile(&root, "orig", true);
    let source = root.join(".minecraft/versions/1.20.1");
    sentinel(&source.join("1.20.1.jar"), b"jar");
    sentinel(&source.join("options.txt"), b"lang:zh_cn");
    let mut host = CoreHost::new(env);

    host.dispatch(AppCommand::DuplicateInstance("orig".to_string()));
    let events = host.drain_events();
    assert!(
        events.iter().any(|event| matches!(
            event,
            AppEvent::Toast(toast) if toast.kind == ToastKind::Success
        )),
        "复制成功要有回执（静默成功等于点了没反应）：{events:?}"
    );

    let copy = root.join(".minecraft/versions/1.20.1-copy");
    assert!(copy.is_dir(), "新版本目录必须存在");
    assert!(
        copy.join("1.20.1-copy.json").is_file(),
        "清单要改成新版本 id 的名字"
    );
    assert!(
        copy.join("1.20.1-copy.jar").is_file(),
        "jar 要跟着改名（启动按 <version_id>.jar 找）"
    );
    assert!(
        !copy.join("1.20.1.json").exists(),
        "旧名字的清单不许留在副本里"
    );
    assert!(copy.join("options.txt").is_file(), "普通文件照原样复制");
    let manifest = std::fs::read_to_string(copy.join("1.20.1-copy.json")).expect("读清单");
    assert!(
        manifest.contains("\"id\": \"1.20.1-copy\""),
        "清单里的 id 要改成新版本 id：{manifest}"
    );

    // 原实例一个字节都不动。
    assert!(source.join("1.20.1.json").is_file(), "原清单必须还在");
    assert!(source.join("1.20.1.jar").is_file(), "原 jar 必须还在");
    assert!(source.join("options.txt").is_file(), "原文件必须还在");

    let list = read_profiles(&HostEnv::at_root(&root).layout).expect("读清单");
    assert_eq!(list.profiles.len(), 2, "原档案 + 新档案：{list:?}");
    let original = list
        .profiles
        .iter()
        .find(|profile| profile.id.as_str() == "orig")
        .expect("原档案");
    assert_eq!(original.name, "One", "原档案的名字不许被改");
    assert_eq!(original.version_id, "1.20.1", "原档案的版本不许被改");
    let copy_profile = list
        .profiles
        .iter()
        .find(|profile| profile.id.as_str() == "orig-copy")
        .expect("新档案（id 必须换，否则就是覆盖原档案）");
    assert_eq!(copy_profile.name, "One (副本)");
    assert_eq!(
        copy_profile.version_id, "1.20.1-copy",
        "版本 id 必须换，否则新实例只是原实例的别名"
    );

    assert!(
        wait_for_snapshot(&mut host, |list| list
            .iter()
            .any(|instance| instance.id == "orig-copy")),
        "新档案要出现在快照里（只写盘不刷新等于用户看不见）"
    );
}

// ------------------------------------------------------------ ② isolated 的运行目录

#[test]
fn duplicating_an_isolated_instance_copies_its_run_directories() {
    let root = temp_root("dup-isolated");
    let env = env_with_profile(&root, "iso", true);
    super::super::settings::set(&env, "instances.mode", "isolated").expect("切到 isolated");
    set_isolation(&env, "iso", Isolation::Isolated);
    let source = root.join(".minecraft/versions/1.20.1");
    let run_files = [
        ("mods/sentinel.jar", b"mod".as_slice()),
        ("saves/World/level.dat", b"world".as_slice()),
        ("config/sentinel.toml", b"cfg".as_slice()),
    ];
    for (name, bytes) in run_files {
        sentinel(&source.join(name), bytes);
    }
    let mut host = CoreHost::new(env);

    host.dispatch(AppCommand::DuplicateInstance("iso".to_string()));
    let copy = root.join(".minecraft/versions/1.20.1-copy");
    for (name, bytes) in run_files {
        assert!(
            copy.join(name).is_file(),
            "isolated 的运行目录要跟着复制：{name}"
        );
        assert_eq!(
            std::fs::read(copy.join(name)).expect("读回"),
            bytes,
            "副本里的内容要与原文件一致：{name}"
        );
        assert!(
            source.join(name).is_file(),
            "原实例的数据不许被搬走：{name}"
        );
    }
    let config = read_instance_config(&HostEnv::at_root(&root).layout, "iso-copy")
        .expect("读设置")
        .expect("新实例要有自己的设置文件（否则隔离档会退回全局）");
    assert_eq!(
        config.isolation,
        Some(Isolation::Isolated),
        "隔离档要跟着复制"
    );
    assert_eq!(config.version_id, "1.20.1-copy", "设置文件里的版本也要换");
}

// ------------------------------------------------------------ ③ 第二次复制

#[test]
fn a_second_duplicate_of_the_same_instance_is_suffixed_copy2() {
    let root = temp_root("dup-second");
    let env = env_with_profile(&root, "orig", true);

    let mut pass = no_injection;
    let first = duplicate(&env, "orig", &mut pass).expect("第一份副本");
    assert_eq!(first.id, "orig-copy");
    assert_eq!(first.name, "One (副本)");
    assert_eq!(first.version_id, "1.20.1-copy");

    let second = duplicate(&env, "orig", &mut pass).expect("第二份副本");
    assert_eq!(second.id, "orig-copy2", "第二次必须是确定性递增的 -copy2");
    assert_eq!(second.name, "One (副本2)");
    assert_eq!(second.version_id, "1.20.1-copy2");

    let list = read_profiles(&HostEnv::at_root(&root).layout).expect("读清单");
    let ids: Vec<&str> = list
        .profiles
        .iter()
        .map(|profile| profile.id.as_str())
        .collect();
    assert!(
        ids.contains(&"orig-copy") && ids.contains(&"orig-copy2"),
        "两份副本都要在档案里：{ids:?}"
    );
    assert!(
        root.join(".minecraft/versions/1.20.1-copy2/1.20.1-copy2.json")
            .is_file(),
        "第二份的版本目录也要落盘"
    );
}

// ------------------------------------------------------------ ④ 写盘失败 ⇒ 回滚

#[test]
fn an_interrupted_copy_rolls_back_without_touching_the_original() {
    let root = temp_root("dup-rollback");
    let env = env_with_profile(&root, "orig", true);
    let mut calls = 0;
    let mut fail = |path: &Path| {
        calls += 1;
        Err(Reason::keyed(
            DUPLICATE_COPY_FILE_FAILED_CODE,
            DUPLICATE_COPY_FILE_FAILED_CODE,
            vec![
                ("path".to_string(), path.display().to_string()),
                ("reason".to_string(), "injected write failure".to_string()),
            ],
        ))
    };
    let failure = duplicate(&env, "orig", &mut fail).expect_err("注入失败必须报错");

    assert!(calls > 0, "检查点要真的被调用过（否则测的不是复制中途）");
    assert_eq!(
        failure.primary.code.as_deref(),
        Some(DUPLICATE_COPY_FILE_FAILED_CODE),
        "复制步骤失败必须交稳定码，不是中文原句"
    );
    assert!(
        failure.primary.args.iter().any(|(name, _)| name == "path"),
        "参数要带出错的文件：{:?}",
        failure.primary.args
    );
    match failure.rollback.as_deref() {
        Some(Rollback::Done(reason)) => assert_eq!(
            reason.code.as_deref(),
            Some(DUPLICATE_ROLLED_BACK_CODE),
            "回滚成功要单独一条稳定码（不塞进主因的 args）"
        ),
        other => panic!("回滚应当成功，实际 {other:?}"),
    }
    assert!(
        !root.join(".minecraft/versions/1.20.1-copy").exists(),
        "半份副本必须被删掉"
    );
    let entries: Vec<String> = std::fs::read_dir(root.join(".minecraft/versions"))
        .expect("读 versions")
        .map(|entry| {
            entry
                .expect("条目")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(entries, vec!["1.20.1"], "versions/ 下不许留下任何副本残渣");
    assert!(
        root.join(".minecraft/versions/1.20.1/1.20.1.json")
            .is_file(),
        "原实例的清单必须完好"
    );
    let list = read_profiles(&HostEnv::at_root(&root).layout).expect("读清单");
    assert_eq!(list.profiles.len(), 1, "失败不该登记新档案：{list:?}");
    assert_eq!(list.profiles[0].id.as_str(), "orig");
    assert!(
        !root.join(".ULL/config/instances/orig-copy.json").exists(),
        "失败不该留下设置文件"
    );
}

// ------------------------------------------------------------ ⑤ shared 的哨兵

#[test]
fn duplicating_a_shared_instance_never_touches_the_shared_root() {
    let root = temp_root("dup-shared");
    let env = env_with_profile(&root, "shared", true);
    super::super::settings::set(&env, "instances.mode", "shared").expect("切到 shared");
    let sentinels = [
        "saves/Sentinel/level.dat",
        "mods/sentinel.jar",
        "config/sentinel.toml",
    ];
    for name in sentinels {
        sentinel(&root.join(".minecraft").join(name), b"keep");
    }
    let mut host = CoreHost::new(env);

    host.dispatch(AppCommand::DuplicateInstance("shared".to_string()));
    for name in sentinels {
        let path = root.join(".minecraft").join(name);
        assert!(path.is_file(), "共享根的数据必须原样保留：{name}");
        assert_eq!(
            std::fs::read(&path).expect("读回"),
            b"keep",
            "共享根的数据不许被改写：{name}"
        );
    }
    let copy = root.join(".minecraft/versions/1.20.1-copy");
    for name in ["saves", "mods", "config"] {
        assert!(
            !copy.join(name).exists(),
            "共享根的内容不许被复制进副本：{name}"
        );
    }
    assert!(
        wait_for_snapshot(&mut host, |list| list.iter().any(|instance| instance.id
            == "shared-copy"
            && instance.isolation == "shared")),
        "shared 实例的副本仍按 shared 出现在快照里"
    );
}

// ------------------------------------------------------------ ⑥ 目标已存在

#[test]
fn an_existing_directory_at_the_candidate_name_forces_the_next_suffix() {
    let root = temp_root("dup-leftover");
    let env = env_with_profile(&root, "orig", true);
    let leftover = root.join(".minecraft/versions/1.20.1-copy");
    std::fs::create_dir_all(&leftover).expect("占位目录");
    let mut host = CoreHost::new(env);

    host.dispatch(AppCommand::DuplicateInstance("orig".to_string()));
    assert!(
        std::fs::read_dir(&leftover)
            .expect("读占位目录")
            .next()
            .is_none(),
        "已存在的目标目录不许被写入（先检查再写）"
    );
    assert!(
        root.join(".minecraft/versions/1.20.1-copy2/1.20.1-copy2.json")
            .is_file(),
        "撞上已有目录要顺延到 -copy2"
    );
    let list = read_profiles(&HostEnv::at_root(&root).layout).expect("读清单");
    assert!(
        list.profiles
            .iter()
            .any(|profile| profile.id.as_str() == "orig-copy2"),
        "档案 id 与目录序号必须同一份 n：{list:?}"
    );
}

// ------------------------------------------------------------ ⑦ 不支持 / 闸门

#[test]
fn a_discovered_instance_is_refused_instead_of_writing_a_broken_profile() {
    let root = temp_root("dup-discovered");
    let env = env_with_profile(&root, "orig", true);
    let mut pass = no_injection;
    let failure = duplicate(&env, "ext-0123456789abcdef", &mut pass)
        .expect_err("盘上发现的实例没有档案，复制会丢根");
    assert_eq!(
        failure.primary.code.as_deref(),
        Some(DUPLICATE_DISCOVERED_CODE),
        "拒绝理由必须走稳定码（不是中文原句，也不是手拼的码）"
    );
    assert!(failure.primary.args.is_empty(), "这句没有参数");
    assert!(failure.rollback.is_none(), "还没动盘就没有回滚结论");
    let list = read_profiles(&HostEnv::at_root(&root).layout).expect("读清单");
    assert_eq!(list.profiles.len(), 1, "拒绝时一个字节都不动：{list:?}");
}

#[test]
fn the_pending_target_gate_refuses_existing_names_and_path_escapes() {
    let root = temp_root("dup-gate");
    let versions = root.join("versions");
    std::fs::create_dir_all(versions.join("taken")).expect("versions");
    for name in ["taken", "..", "a/b", "C:\\evil", ""] {
        assert!(
            gated_new_child(&versions, name).is_err(),
            "{name:?} 必须被待建闸门拒绝"
        );
    }
    let target = gated_new_child(&versions, "fresh").expect("没占用的单段名要放行");
    assert_eq!(
        target.file_name().and_then(|name| name.to_str()),
        Some("fresh")
    );
    assert!(!target.exists(), "闸门只给路径，不替调用方建目录");
}
