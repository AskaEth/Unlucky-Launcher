use std::path::Path;
use std::process::Command;

use crate::support::{parse_json, run_cli, write_version, TempDir};
use crate::VERSION;

/// 用**独立进程**跑一次 `ull launch`，只给这一次调用钉目录语言（`LC_ALL` 优先于 LANG）。
///
/// 不碰本进程环境：`cargo test` 并行跑同一个进程，`env::set_var` 会污染其它用例。
fn run_cli_pinned_locale(data_dir: &Path, locale: &str, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ull"))
        .env("LC_ALL", locale)
        .env_remove("LANG")
        .env_remove("LC_MESSAGES")
        .arg("--data-dir")
        .arg(data_dir)
        .args(args)
        .output()
        .expect("起 ull 子进程");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn launch_dry_run_reports_the_java_requirement_of_the_version() {
    let dir = TempDir::new("java-launch");
    write_version(dir.path(), VERSION);
    let (code, stdout, stderr) = run_cli(&[
        "--json",
        "--data-dir",
        &dir.arg(),
        "launch",
        VERSION,
        "--dry-run",
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let envelope = parse_json(&stdout);
    let json = &envelope["data"];
    let java = &json["java"];
    // 1.20.1 的清单没写 javaVersion → 静态表兜底 17。
    assert_eq!(java["required_major"], 17, "{json}");
    assert_eq!(java["requirement_source"], "table", "{json}");
    assert_eq!(json["version_id"], VERSION);
    // `source` 只可能是探测到的来源之一（本机未必装了 Java）。
    let source = java["source"].as_str().unwrap_or("none");
    assert!(
        ["instance", "managed", "JAVA_HOME", "PATH", "none"].contains(&source),
        "意外的来源：{source}"
    );
    // M220：`binary` 是 D4 校验过的那个，`launch_binary` 是装配落地的那个——两者都得给出来。
    assert!(
        java["launch_binary"].as_str().is_some(),
        "`--json` 的 java 块要写明实际装配的 java 路径：{json}"
    );
}

#[test]
fn instance_java_override_wins_over_the_system_java() {
    let dir = TempDir::new("java-override");
    write_version(dir.path(), VERSION);
    // 故意给一个不存在的路径：只要能进 `source=instance` 就说明覆盖优先级生效
    // （探测失败只影响 major，不该把用户指定的路径换成系统 Java）。
    let fake = dir.path().join("some-jdk").join("bin").join("java");
    let (code, stdout, stderr) = run_cli(&[
        "--json",
        "--data-dir",
        &dir.arg(),
        "launch",
        VERSION,
        "--dry-run",
        "--java",
        &fake.display().to_string(),
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let envelope = parse_json(&stdout);
    let json = &envelope["data"];
    assert_eq!(json["java"]["source"], "instance", "{json}");
    assert_eq!(
        json["java"]["binary"].as_str(),
        Some(fake.display().to_string().as_str())
    );
}

/// **M348 判据①**：原版 1.12.2 + 高版本 Java ⇒ **不再判不符**，改为一条建议句。
///
/// 抓得住：把 `<1.13` 的上限又写回静态表（`maximum = Some(8)`）——那时 `mismatch.code` 会是
/// `java_too_new`、`required` 会退回 `Java 8`、`advisory` 会是 `null`，三条断言一起红。
///
/// 判据的证据强度（M347）：原版 1.12.2 在 Java 17 上**只验到主菜单**，所以文案必须带
/// 「进世界未验证」，不许写成「已支持 Java 17」。
#[test]
fn a_vanilla_legacy_version_no_longer_blocks_a_modern_java() {
    let dir = TempDir::new("java-legacy-vanilla");
    write_version(dir.path(), "1.12.2");
    let (code, stdout, stderr) = run_cli(&[
        "--json",
        "--data-dir",
        &dir.arg(),
        "launch",
        "1.12.2",
        "--dry-run",
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let envelope = parse_json(&stdout);
    let json = &envelope["data"];
    assert_eq!(json["java"]["required_major"], 8, "{json}");
    assert_eq!(json["java"]["required"], "Java 8+", "{json}");
    assert!(
        json["java"]["required_max_major"].is_null(),
        "原版 <1.13 没有上限：{json}"
    );
    assert!(
        json["java"]["mismatch"].is_null(),
        "原版 1.12.2 + 任何 Java 都不再是「不符」：{json}"
    );

    // 本机挑中的那份 Java 比 8 新时，必须给出建议；「与界面同 key」的逐字相等由
    // `commands::java_launch` 的单测守，这里守两个出口（JSON + 人读行）说同一句。
    //
    // 语言**钉在子进程的 `LC_ALL` 上**（M658）：本进程不改环境，否则并行用例会串。
    // 同一份夹具再跑一遍 `en_US.UTF-8`，证明探测两侧都通、不是只认识中文。
    let major = json["java"]["major"].as_u64().unwrap_or(0);
    if major > 8 {
        let (code, zh_stdout, zh_stderr) = run_cli_pinned_locale(
            dir.path(),
            "zh_CN.UTF-8",
            &["--json", "launch", "1.12.2", "--dry-run"],
        );
        assert_eq!(code, 0, "stderr: {zh_stderr}");
        let zh = parse_json(&zh_stdout);
        let advisory = zh["data"]["java"]["advisory"]
            .as_str()
            .unwrap_or_else(|| panic!("老版本 + 高版本 Java 必须给建议：{zh}"));
        assert!(
            advisory.contains("进世界未验证") && !advisory.contains("已支持"),
            "{advisory}"
        );
        // 稳定档位 id 也进 JSON（P3-1：`as_str` 真被接上了，不再是零调用者）。
        assert_eq!(zh["data"]["java"]["advisory_tier"], "measured", "{zh}");

        let (code, human, stderr) = run_cli_pinned_locale(
            dir.path(),
            "zh_CN.UTF-8",
            &["launch", "1.12.2", "--dry-run"],
        );
        assert_eq!(code, 0, "stderr: {stderr}");
        assert!(
            human.contains("建议:") && human.contains(advisory),
            "人读输出缺建议行，或与 JSON 那条文案不一致：{human}"
        );

        let (code, en_stdout, en_stderr) = run_cli_pinned_locale(
            dir.path(),
            "en_US.UTF-8",
            &["--json", "launch", "1.12.2", "--dry-run"],
        );
        assert_eq!(code, 0, "stderr: {en_stderr}");
        let en = parse_json(&en_stdout);
        let en_advisory = en["data"]["java"]["advisory"]
            .as_str()
            .unwrap_or_else(|| panic!("英文目录同样要有建议：{en}"));
        assert!(
            en_advisory.contains("entering a world is unverified")
                && !en_advisory.contains("supported"),
            "{en_advisory}"
        );
        assert_ne!(en_advisory, advisory, "两侧目录必须给出不同语言的原文");
    } else {
        let none = json["java"]["advisory"].is_null() && json["java"]["advisory_tier"].is_null();
        assert!(none, "没建议时两个字段都该是 null：{json}");
    }
}

/// **M348 判据②**：带 **LaunchWrapper 系加载器**的 1.12.2 仍然锁 `maximum = 8`。
///
/// 抓得住：把 LaunchWrapper 那个上限删掉（`with_launch_wrapper_bound` 不再写 `Some(8)`）——
/// 那时 `required` 变 `Java 8+`、`mismatch` 在装了 17+ 的机器上变 `null`，本用例红。
#[test]
fn a_launch_wrapper_legacy_version_still_caps_at_java_8() {
    let dir = TempDir::new("java-legacy-forge");
    write_version_with_main_class(
        dir.path(),
        "1.12.2-forge-14.23.5.2860",
        "net.minecraft.launchwrapper.Launch",
    );
    let (code, stdout, stderr) = run_cli(&[
        "--json",
        "--data-dir",
        &dir.arg(),
        "launch",
        "1.12.2-forge-14.23.5.2860",
        "--dry-run",
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let envelope = parse_json(&stdout);
    let json = &envelope["data"];
    assert_eq!(json["java"]["required_major"], 8, "{json}");
    assert_eq!(json["java"]["required"], "Java 8", "{json}");
    assert_eq!(json["java"]["required_max_major"], 8, "{json}");
    assert!(
        json["java"]["advisory"].is_null(),
        "加载器那一档走的是不符/告警，不再给「原版可能能跑」的建议：{json}"
    );
    // 本机挑中的 Java 比 8 新 ⇒ 必须判「太新」，并进 warnings。
    if json["java"]["major"]
        .as_u64()
        .is_some_and(|major| major > 8)
    {
        assert_eq!(
            json["java"]["mismatch"]["code"], "java_too_new",
            "LaunchWrapper 系加载器仍然锁 8：{json}"
        );
        assert!(
            json["warnings"]
                .as_array()
                .is_some_and(|warnings| !warnings.is_empty()),
            "不符时必须进 warnings：{json}"
        );
    }
}

/// 写一份**主类可指定**的版本 JSON（M348：`<1.13` 的上限只属于 LaunchWrapper 系加载器，
/// 判据就在主类上，夹具必须能把主类写出来）。
fn write_version_with_main_class(root: &std::path::Path, id: &str, main_class: &str) {
    let dir = root.join(".minecraft").join("versions").join(id);
    std::fs::create_dir_all(&dir).expect("创建版本目录");
    let version = serde_json::json!({
        "id": id,
        "type": "release",
        "mainClass": main_class,
        "javaVersion": { "majorVersion": 8 },
        "assets": "5",
        "assetIndex": { "id": "5" },
        "arguments": {
            "game": ["--username", "${auth_player_name}", "--version", "${version_name}"],
            "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
        },
        "libraries": [],
        "downloads": { "client": { "size": 4, "url": "http://example.invalid/client.jar" } }
    });
    std::fs::write(
        dir.join(format!("{id}.json")),
        serde_json::to_vec_pretty(&version).expect("序列化版本 JSON"),
    )
    .expect("写版本 JSON");
    std::fs::write(dir.join(format!("{id}.jar")), b"junk").expect("写 client jar");
}
