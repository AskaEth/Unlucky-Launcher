//! `mods enable|disable` 的端到端用例（M695）。
//!
//! 真入口 [`crate::run`] + 真磁盘：每条用例都铺 `<run_dir>/mods/` 夹具，断言三件事——
//! ① 只动指定的那个文件（目录快照逐键比对）；② `--json` 的 `changed` / 人读行；③ 失败路径的
//! 退出码与稳定错误码。最后一条用例是**反例判据**：落点必须是 `<run_dir>/mods/`，不是父目录。

use std::path::PathBuf;

use super::test_support::{
    parse_json, run_cli, tree, write_custom_instance, write_profile, TempDir,
};

/// 铺一个 custom 运行目录 + `mods/` 夹具，返回（临时根守卫, 运行目录）。
fn fixture(tag: &str, files: &[(&str, &[u8])]) -> (TempDir, PathBuf) {
    let temp = TempDir::new(tag);
    write_profile(temp.path(), "生存", "1.20.1");
    let run_dir = temp.path().join("run");
    write_custom_instance(temp.path(), &run_dir);
    let mods = run_dir.join("mods");
    std::fs::create_dir_all(&mods).expect("建 mods");
    for (name, body) in files {
        std::fs::write(mods.join(name), body).expect("写 mod");
    }
    (temp, run_dir)
}

#[test]
fn disable_and_enable_rename_only_the_named_file() {
    let (temp, run_dir) = fixture(
        "toggle",
        &[
            ("sodium.jar", b"sodium"),
            ("iris.jar", b"iris"),
            ("notes.txt", b"notes"),
        ],
    );
    let data_dir = temp.arg();
    let before = tree(&run_dir);

    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "sodium.jar",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let data = &parse_json(&stdout)["data"];
    assert_eq!(data["file"], "sodium.jar");
    assert_eq!(data["from"], "sodium.jar");
    assert_eq!(data["to"], "sodium.jar.disabled");
    assert_eq!(data["enabled"], false);
    assert_eq!(data["changed"], true);
    assert_eq!(data["dry_run"], false);
    assert_eq!(data["instance"], super::test_support::INSTANCE_ID);
    assert!(
        data["dir"].as_str().unwrap_or_default().ends_with("mods"),
        "{data}"
    );

    // 只动目标文件：其余文件的名字与字节数逐键不变。
    let mut expected = before.clone();
    let removed = expected
        .remove("mods/sodium.jar")
        .expect("快照里应有 sodium.jar");
    expected.insert("mods/sodium.jar.disabled".to_string(), (false, removed.1));
    assert_eq!(tree(&run_dir), expected, "其它文件被碰了");
    assert_eq!(
        std::fs::read(run_dir.join("mods/sodium.jar.disabled")).expect("读回"),
        b"sodium"
    );

    // 反例：落点不许是父目录。
    assert!(
        !run_dir.join("sodium.jar.disabled").exists(),
        "改名落到了 <run_dir>/ 而不是 <run_dir>/mods/"
    );

    // 启用回来：名字与字节回到原样。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "enable",
        "生存",
        "sodium.jar.disabled",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let data = &parse_json(&stdout)["data"];
    assert_eq!(data["to"], "sodium.jar");
    assert_eq!(data["enabled"], true);
    assert_eq!(data["changed"], true);
    assert_eq!(tree(&run_dir), before, "启用回滚后目录应与初始快照一致");

    // 人读：同一事实的另一副面孔。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "sodium.jar",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(
        stdout.contains("已禁用：sodium.jar → sodium.jar.disabled"),
        "{stdout}"
    );
}

#[test]
fn toggling_twice_is_a_zero_exit_no_op_with_changed_false() {
    let (temp, run_dir) = fixture("toggle-noop", &[("sodium.jar", b"sodium")]);
    let data_dir = temp.arg();

    let (code, _, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "sodium.jar",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stderr={stderr}");
    let after_first = tree(&run_dir);

    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "sodium.jar.disabled",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let data = &parse_json(&stdout)["data"];
    assert_eq!(data["changed"], false, "{data}");
    assert_eq!(data["already"], true, "{data}");
    assert_eq!(data["from"], "sodium.jar.disabled", "{data}");
    assert_eq!(data["to"], "sodium.jar.disabled", "{data}");
    assert_eq!(tree(&run_dir), after_first, "幂等调用不该动磁盘");

    // 人读要明说「未改动」，而不是假装改了一次。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "sodium.jar.disabled",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(stdout.contains("已是禁用状态，未改动"), "人读：{stdout}");
}

#[test]
fn dry_run_reports_the_plan_and_writes_nothing() {
    let (temp, run_dir) = fixture(
        "toggle-dry",
        &[("sodium.jar", b"sodium"), ("iris.jar.disabled", b"iris")],
    );
    let data_dir = temp.arg();
    let before = tree(&run_dir);

    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "sodium.jar",
        "--dry-run",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let data = &parse_json(&stdout)["data"];
    assert_eq!(data["dry_run"], true, "{data}");
    assert_eq!(data["changed"], false, "预演没有改文件");
    assert_eq!(data["would_change"], true, "{data}");
    assert_eq!(data["to"], "sodium.jar.disabled", "{data}");
    assert_eq!(tree(&run_dir), before, "预演不许落盘");

    // 已是目标状态的预演：would_change=false。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "iris.jar.disabled",
        "--dry-run",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let data = &parse_json(&stdout)["data"];
    assert_eq!(data["would_change"], false, "{data}");
    assert_eq!(data["already"], true, "{data}");
    assert_eq!(tree(&run_dir), before);

    // 人读预演行。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "sodium.jar",
        "--dry-run",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(
        stdout.contains("将禁用：sodium.jar → sodium.jar.disabled（--dry-run：未改动）"),
        "{stdout}"
    );
}

#[test]
fn failures_exit_one_with_named_codes_and_messages() {
    let (temp, run_dir) = fixture(
        "toggle-errors",
        &[("x.jar", b"one"), ("x.jar.disabled", b"two")],
    );
    let data_dir = temp.arg();
    let before = tree(&run_dir);

    // 找不到文件 → mod_not_found。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "nope.jar",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 1, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["error"]["code"], "mod_not_found", "{value}");
    assert_eq!(value["error"]["detail"]["reason"], "not_found", "{value}");
    assert!(
        value["error"]["hint"]
            .as_str()
            .unwrap_or_default()
            .contains("mods list"),
        "{value}"
    );

    // 同名冲突 → mod_toggle_failed + reason=collision，两个文件都不动。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "x.jar",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 1, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["error"]["code"], "mod_toggle_failed", "{value}");
    assert_eq!(value["error"]["detail"]["reason"], "collision", "{value}");
    assert!(value["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .contains("同名文件已存在"));

    // 路径名 → 失败原因 unsafe_name（不是「找不到」）。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "../x.jar",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 1, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["error"]["code"], "mod_toggle_failed", "{value}");
    assert_eq!(value["error"]["detail"]["reason"], "unsafe_name", "{value}");

    // 三次失败都没有改动磁盘。
    assert_eq!(tree(&run_dir), before);

    // 人类模式：错误进 stderr，带「错误:」与可照抄的 hint。
    let (code, stdout, stderr) = run_cli(&[
        "mods",
        "disable",
        "生存",
        "nope.jar",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.contains("错误:"), "{stderr}");
    assert!(stderr.contains("mods list"), "{stderr}");
}
