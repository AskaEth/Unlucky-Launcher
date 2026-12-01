//! `download::http` 的单测（M598 从 `http.rs` 内联块搬来：那边加连接阶段标记后踩了 400 行硬线）。
//!
//! 搬移范围逐字未改；`fake_clock` 仍是本模块的子模块（同目录 `http/tests/fake_clock.rs`）。

mod fake_clock;

use reqwest::header::{HeaderMap, HeaderValue, CONTENT_LENGTH, CONTENT_TYPE};

use super::{html_mirror_reason, MAX_REDIRECTS, USER_AGENT};

fn headers(content_type: Option<&str>, length: Option<u64>) -> HeaderMap {
    let mut map = HeaderMap::new();
    if let Some(value) = content_type {
        map.insert(CONTENT_TYPE, HeaderValue::from_str(value).expect("头值"));
    }
    if let Some(value) = length {
        map.insert(CONTENT_LENGTH, HeaderValue::from(value));
    }
    map
}

#[test]
fn html_portal_page_is_rejected_even_with_200() {
    // 华为云实测：任意不存在的路径 → 200 + text/html + 12434 字节。
    let map = headers(Some("text/html;charset=UTF-8"), Some(12_434));
    assert_eq!(
        html_mirror_reason(&map, Some(201_328_186), 0),
        Some("源返回 HTML（镜像门户兜底页，假阳性：该路径没有真实归档）")
    );
    // 只有 Content-Type 也能判（没有期望大小时）。
    assert!(html_mirror_reason(&map, None, 0).is_some());
}

#[test]
fn real_archive_matching_the_expected_size_passes() {
    let map = headers(Some("application/zip"), Some(201_328_186));
    assert_eq!(html_mirror_reason(&map, Some(201_328_186), 0), None);
    // 镜像没给 Content-Type 也照放行（有 sha256 兜底）。
    let bare = headers(None, Some(201_328_186));
    assert_eq!(html_mirror_reason(&bare, Some(201_328_186), 0), None);
}

#[test]
fn mismatched_length_is_rejected_but_resumed_reads_are_left_alone() {
    let map = headers(Some("application/octet-stream"), Some(973_920));
    assert!(html_mirror_reason(&map, Some(205_421_281), 0).is_some());
    // 续传片段当然比全量小：不能按整文件口径对拍。
    assert_eq!(html_mirror_reason(&map, Some(205_421_281), 973_920), None);
    // 未知期望大小 → 不做长度判定。
    assert_eq!(html_mirror_reason(&map, None, 0), None);
}

#[test]
fn redirect_cap_is_still_twenty() {
    assert_eq!(MAX_REDIRECTS, 20);
}

/// UA 的三段都得对：产品名连字符写法、版本 == `CARGO_PKG_VERSION`、联系方式是仓库 URL 且不是邮箱。
///
/// 为什么不是「编译过就行」：`concat!` 只保证拼得起来——版本写回字面量、`(+…)` 那一段被顺手删掉、
/// 产品名改回无连字符写法，都照样编得过。而这条 UA 会真的发到 Modrinth（M207 之前发的不是它）。
///
/// 抓得住：版本写死（`0.1` / `0.2` / 与 `CARGO_PKG_VERSION` 不等的任何值）⇒ 红；产品名回到
/// `UnluckyLauncher`（无连字符）⇒ 红；联系方式段被删、被改或换成邮箱 ⇒ 红。
/// 抓不住：真实 Modrinth / CurseForge 收到这条 UA 之后怎么限流（单测不出网），也抓不住
/// 「仓库 URL 那个仓库还在不在」——这里钉的是字符串形状，不是站点的接受度。
#[test]
fn the_user_agent_carries_the_package_version_and_the_repo_url() {
    let ua = USER_AGENT;
    let rest = ua
        .strip_prefix("Unlucky-Launcher/")
        .expect("产品名是连字符写法（与仓库名一致）");
    let (version, contact) = rest.split_once(' ').expect("版本之后是联系方式段");
    assert_eq!(version, env!("CARGO_PKG_VERSION"), "UA: {ua}");
    assert_eq!(
        contact, "(+https://github.com/AskaEth/Unlucky-Launcher)",
        "联系方式那一段是 Modrinth 的 UA 政策要求，不许顺手删：{ua}"
    );
    assert!(
        !ua.contains('@'),
        "联系方式用仓库 URL、不用邮箱（公开流量里不放个人联系方式）：{ua}"
    );
}
