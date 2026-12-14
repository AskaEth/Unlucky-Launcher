//! **M725 `CONTENTLINK`**：详情页两颗外链按钮的渲染条件（DTO → 视图模型）。
//!
//! | 判据 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | A：DTO 有 URL ⇒ 项目页按钮出现；没有 ⇒ 不出现 | `external_links()` 的组成 | 像素位置/观感（出图） |
//! | B：MC百科按钮的 URL 是 presenter 编码后的搜索页 | URL 逐字节（打开器收到的串见 `app/update/content/tests.rs`） | 搜索结果是否命中 |
//! | C：非法 URL 到不了按钮 | presenter 白名单 + 这里的 `None` 分支 | 站点未来的 bad data（白名单在 presenter 侧单测） |
//!
//! 视图（`parts/detail.rs`）按 `external_links()` 逐条画，不再自己判 URL 有没有——
//! 删掉 `Content::external_links` 里的条件，本文件第一条用例红。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    ContentDetail, ContentHit, ContentKind, ContentQuery, ContentResults, ContentSource,
};
use unlucky_presenter::state::AppState;

use super::super::model::{Content, ExternalLink, PageState};

fn hit() -> ContentHit {
    ContentHit {
        id: "p1".to_string(),
        slug: "sodium".to_string(),
        title: "Sodium".to_string(),
        summary: String::new(),
        author: String::new(),
        downloads: 0,
        updated: String::new(),
        source: ContentSource::Modrinth,
        game_versions: Vec::new(),
        loaders: Vec::new(),
        icon: None,
    }
}

/// 一条命中项 + 选中它 + 一份详情（`source_url` 由用例给）。
fn state_with_detail(project: &str, source_url: Option<&str>) -> AppState {
    let mut state = AppState::new();
    let query = ContentQuery::first(ContentKind::Mod);
    state.content.query = query.clone();
    state.content.results = Some(ContentResults {
        query,
        hits: vec![hit()],
        total: 1,
        curseforge: false,
    });
    state.content.detail = Some(Box::new(ContentDetail {
        project: project.to_string(),
        title: "Sodium".to_string(),
        description: String::new(),
        body: String::new(),
        source_url: source_url.map(str::to_string),
        versions: Vec::new(),
    }));
    state
}

fn page() -> PageState {
    PageState {
        selected: Some("p1".to_string()),
        ..PageState::default()
    }
}

/// **A**：URL 是按钮的唯一开关；没有 URL 时只剩 MC百科搜索。
#[test]
fn the_project_link_exists_only_when_the_detail_carries_a_url() {
    let with_url = Content::from_snapshot(
        &state_with_detail("p1", Some("https://modrinth.com/mod/sodium")),
        &page(),
        Lang::En.catalog(),
    );
    assert_eq!(
        with_url.external_links(),
        vec![
            ExternalLink::Project("https://modrinth.com/mod/sodium"),
            ExternalLink::Mcmod("https://search.mcmod.cn/s?key=Sodium"),
        ],
        "DTO 给了 URL ⇒ 项目页 + MC百科两颗按钮"
    );

    // CF 的详情通道返回 `Unsupported` ⇒ 产品路径拿到的 `source_url` 是 `None`，
    // 这一条与它同形：**没有**「打开项目页」。
    let without_url =
        Content::from_snapshot(&state_with_detail("p1", None), &page(), Lang::En.catalog());
    assert_eq!(
        without_url.external_links(),
        vec![ExternalLink::Mcmod("https://search.mcmod.cn/s?key=Sodium")],
        "没有 URL ⇒ 只画 MC百科，不许画一个点了没反应的按钮"
    );
}

/// 迟到的 / 别的项目的详情不许点亮按钮（presenter 有闸门，页面这层再钉一次）。
#[test]
fn another_projects_detail_does_not_light_up_the_button() {
    let model = Content::from_snapshot(
        &state_with_detail("p2", Some("https://modrinth.com/mod/sodium")),
        &page(),
        Lang::En.catalog(),
    );
    assert_eq!(
        model.external_links(),
        vec![ExternalLink::Mcmod("https://search.mcmod.cn/s?key=Sodium")]
    );
}

/// **B**：MC百科的串是 presenter 编码出来的搜索页（标题里的 `:` / 空格不裸奔）。
#[test]
fn the_mcmod_link_is_the_encoded_search_page() {
    let mut state = state_with_detail("p1", None);
    if let Some(results) = state.content.results.as_mut() {
        results.hits[0].title = "Create: Above and Beyond".to_string();
    }
    let model = Content::from_snapshot(&state, &page(), Lang::En.catalog());
    assert_eq!(
        model.external_links(),
        vec![ExternalLink::Mcmod(
            "https://search.mcmod.cn/s?key=Create%3A%20Above%20and%20Beyond"
        )]
    );
}

/// 没有选中项 ⇒ 详情面板是空态，两颗按钮都不画。
#[test]
fn no_selection_means_no_links() {
    let page = PageState::default();
    let model = Content::from_snapshot(&state_with_detail("p1", None), &page, Lang::En.catalog());
    assert!(model.external_links().is_empty());
}
