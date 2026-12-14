//! M734：CF 详情接通后的渲染（判据 A）与安装闸门（判据 3 的「仍禁用」）。
//!
//! 作者 / 下载量 / 摘要来自命中项（`hit_of_cf` 的映射），版本列表来自详情通道；两者拼在
//! 同一个详情面板里。安装仍被 `SourceNotWired` 挡住——本单只接详情，不接装入。
//!
//! 变异证明：把 presenter 的 CF 详情改回 `Unsupported` ⇒ 详情通道没有版本 → 这里的
//! `available_versions` 断言 red；把 `SourceNotWired` 删掉 ⇒ `can_install()` 断言 red。

use super::super::{blockers_of, Blocker, Content, HitFacts, PageState, Target};
use super::{hit, results, state_with};

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    ContentDetail, ContentKind, ContentSource, ContentVersionView, LoaderKind,
};

#[test]
fn a_curseforge_detail_renders_its_versions_while_install_stays_blocked() {
    let mut cf = hit(&["1.21.1"], &["neoforge"]);
    cf.id = "394468".to_string();
    cf.source = ContentSource::Curseforge;
    cf.author = "jellysquid3".to_string();
    cf.downloads = 42_123_456;
    cf.summary = "Modern rendering engine".to_string();

    let mut state = state_with(Some(results(vec![cf], 0)), false);
    let page = PageState {
        selected: Some("394468".to_string()),
        ..PageState::default()
    };
    state.content.request_detail("394468");
    state.content.apply_detail(
        "394468",
        ContentDetail {
            project: "394468".to_string(),
            title: "Sodium".to_string(),
            description: "Modern rendering engine".to_string(),
            body: String::new(),
            source_url: Some("https://www.curseforge.com/minecraft/mc-mods/sodium".to_string()),
            versions: vec![
                ContentVersionView {
                    id: "4455668".to_string(),
                    name: "jei-1.21.1-neoforge-19.0.0.1.jar".to_string(),
                    number: String::new(),
                    kind: "beta".to_string(),
                    game_versions: vec!["1.21.1".to_string()],
                    loaders: vec!["neoforge".to_string()],
                    published: "2024-09-10".to_string(),
                    file_name: Some("jei-1.21.1-neoforge-19.0.0.1.jar".to_string()),
                    file_size: Some(1_300_000),
                },
                ContentVersionView {
                    id: "4455667".to_string(),
                    name: "jei-1.20.1-forge-15.2.0.27".to_string(),
                    number: "15.2.0.27".to_string(),
                    kind: "release".to_string(),
                    game_versions: vec!["1.20.1".to_string()],
                    loaders: vec!["forge".to_string()],
                    published: "2024-05-01".to_string(),
                    file_name: Some("jei-1.20.1-forge-15.2.0.27.jar".to_string()),
                    file_size: Some(1_234_567),
                },
            ],
        },
    );

    let model = Content::from_snapshot(&state, &page, Lang::En.catalog());
    let selected = model.selected_hit().expect("选中项还在");
    assert_eq!(selected.summary, "Modern rendering engine");
    assert!(selected.supporting.contains("CurseForge"));
    assert!(selected.supporting.contains("jellysquid3"));
    assert!(selected.downloads.contains("42,123,456"));
    assert_eq!(model.available_versions.len(), 2);
    assert!(model.available_versions[0]
        .line
        .starts_with("no version number"));
    assert!(model.available_versions[1].line.contains("15.2.0.27"));
    // 详情接通不等于装入接通：同一个 CF 命中项在可装入目标前仍然带 `SourceNotWired`
    let targets = vec![Target {
        id: "t1".to_string(),
        name: "Survival".to_string(),
        mc_version: "1.21.1".to_string(),
        loader: LoaderKind::NeoForge,
    }];
    let blockers = blockers_of(
        Some(HitFacts {
            versions: &["1.21.1".to_string()],
            loaders: &["neoforge".to_string()],
            source: ContentSource::Curseforge,
        }),
        ContentKind::Mod,
        &targets,
        Some("t1"),
    );
    assert!(blockers.contains(&Blocker::SourceNotWired));
}
