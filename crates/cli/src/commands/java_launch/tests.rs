use std::path::PathBuf;

use unlucky_core::game::java::{JavaOrigin, RequirementSource};

use super::{plan_java, JavaRequirement, JavaRuntime};

fn runtime(major: u32, origin: JavaOrigin) -> JavaRuntime {
    JavaRuntime {
        binary: PathBuf::from(format!("/jdks/{}/{major}/bin/java", origin.as_str())),
        origin,
        version: Some(format!("openjdk version \"{major}.0.1\"")),
        major: Some(major),
        bits: 64,
        vendor: None,
    }
}

/// 五种来源都必须把选中项的路径钉住（M220 的核心不变量）。
///
/// 抓得住：退回「只有 `managed` 才钉路径」——那时 `JAVA_HOME` / `PATH` / `system` /
/// `instance` 四种来源的 `override_path` 会变成 `None`，装配期按环境再挑一遍，
/// D4 校验过的那个就不是真启动的那个了。
#[test]
fn every_origin_pins_the_selected_binary() {
    for origin in [
        JavaOrigin::Instance,
        JavaOrigin::Managed,
        JavaOrigin::JavaHome,
        JavaOrigin::Path,
        JavaOrigin::System,
    ] {
        let chosen = runtime(21, origin);
        let planned = plan_java(
            std::slice::from_ref(&chosen),
            &JavaRequirement::new(17, None, RequirementSource::Table),
        );
        assert_eq!(planned.runtime.as_ref(), Some(&chosen), "{origin:?}");
        assert_eq!(
            planned.override_path,
            Some(chosen.binary.clone()),
            "{origin:?} 的命中必须钉成路径，不能留给装配期重选"
        );
    }
}

/// 钉的是**选中那个**，不是候选里第一个/来源排名最高的那个。
///
/// 抓得住：把 `override_path` 写成 `candidates.first()`，或者钉住一个与
/// `runtime` 不同的运行时（D4 判 A 却启动 B）。
#[test]
fn the_pinned_binary_is_the_one_that_satisfies_the_requirement() {
    let legacy = runtime(8, JavaOrigin::JavaHome);
    let modern = runtime(21, JavaOrigin::Managed);
    let planned = plan_java(
        &[modern, legacy.clone()],
        &JavaRequirement::new(8, Some(8), RequirementSource::Table),
    );
    assert_eq!(planned.runtime.map(|runtime| runtime.major), Some(Some(8)));
    assert_eq!(planned.override_path, Some(legacy.binary));
    assert!(planned.mismatch.is_none());
}

/// 一个候选都没有时不编造路径（`None` = 让装配期按环境兜底），也不误报不符。
#[test]
fn no_candidate_pins_nothing() {
    let planned = plan_java(
        &[],
        &JavaRequirement::new(21, None, RequirementSource::Table),
    );
    assert!(planned.runtime.is_none());
    assert_eq!(planned.override_path, None);
    assert!(planned.mismatch.is_none());
}

use unlucky_core::game::java::{
    legacy_advisory_facts, requirement_for, LegacyAdvisoryTier, MEASURED_LEGACY_JAVA,
    MEASURED_LEGACY_VERSION,
};
use unlucky_i18n::Key;

use super::{advisory_text, LaunchJava};
/// 目录里那句建议，用 core 给的五个数字渲染（**期望**的那一句）。
fn expected(key: Key, facts: &unlucky_core::game::java::LegacyAdvisory) -> String {
    let min = facts.minimum.to_string();
    let actual = facts.actual.to_string();
    let measured_java = facts.measured_java.to_string();
    crate::catalog::CATALOG.render(
        key,
        &[
            ("version", &facts.version_id),
            ("min", &min),
            ("actual", &actual),
            ("measured_version", facts.measured_version),
            ("measured_java", &measured_java),
        ],
    )
}

/// **复审 r3 P3-1**：`advisory_tier` 两档都真的进 `--json`（`tests/java_test.rs` 已贴线，
/// 判据放这里）。
#[test]
fn the_json_carries_the_tier_for_both_kinds_of_advice() {
    let path = std::path::Path::new("/jdks/unused/bin/java");
    let with =
        |required: unlucky_core::game::java::JavaRequirement,
         facts: Option<&unlucky_core::game::java::LegacyAdvisory>| LaunchJava {
            override_path: None,
            runtime: None,
            requirement: required,
            mismatch: None,
            advisory: facts.map(advisory_text),
            advisory_tier: facts.map(|facts| facts.tier.as_str()),
        };
    for (version, major, tier) in [
        (MEASURED_LEGACY_VERSION, MEASURED_LEGACY_JAVA, "measured"),
        ("1.7.10", 21, "unmeasured"),
    ] {
        let required = requirement_for(version);
        let facts = legacy_advisory_facts(version, &required, major).expect("有建议");
        let json = with(required, Some(&facts)).to_json(path);
        assert_eq!(json["advisory_tier"], tier, "{json}");
        assert_eq!(json["advisory"], advisory_text(&facts), "{json}");
    }
    let json = with(requirement_for("1.20.1"), None).to_json(path);
    assert!(
        json["advisory"].is_null() && json["advisory_tier"].is_null(),
        "{json}"
    );
}

/// **复审 r2 P2-2 的判据**：命令行那句**就是目录里那条 key**（两档各一条）。抓得住：把
/// `advisory_text` 换回 `format!` 自己拼——两处 `assert_eq!` 立刻红。
#[test]
fn the_advisory_sentence_comes_from_the_catalog_key() {
    let measured = legacy_advisory_facts(
        MEASURED_LEGACY_VERSION,
        &requirement_for(MEASURED_LEGACY_VERSION),
        MEASURED_LEGACY_JAVA,
    )
    .expect("实测那一档");
    assert_eq!(measured.tier, LegacyAdvisoryTier::Measured);
    assert_eq!(
        advisory_text(&measured),
        expected(Key::JavaAdvisoryMeasured, &measured)
    );

    let unmeasured =
        legacy_advisory_facts("1.7.10", &requirement_for("1.7.10"), 21).expect("没测过那一档");
    assert_eq!(unmeasured.tier, LegacyAdvisoryTier::Unmeasured);
    assert_eq!(
        advisory_text(&unmeasured),
        expected(Key::JavaAdvisoryUnmeasured, &unmeasured)
    );
    let texts = [advisory_text(&measured), advisory_text(&unmeasured)];
    assert_ne!(texts[0], texts[1], "两档必须说两句不同的话");
    let measured_java = format!("Java {MEASURED_LEGACY_JAVA}");
    for text in &texts {
        assert!(text.contains(MEASURED_LEGACY_VERSION), "{text}");
        assert!(text.contains(&measured_java), "{text}");
        assert!(!text.contains("已支持"), "{text}");
    }
}
