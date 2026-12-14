//! M734：CurseForge 详情 + 版本列表接线（四档夹具，全程离线）。
//!
//! 传输层是 [`curseforge_detail_with`] 的参数：每条用例喂一个内存 `CfTransport`，
//! **一个字节都不出网**，也不需要真 Key（`x-api-key` 只是夹具里的一个字符串）。
//!
//! 四档对应任务书：
//!
//! | 档 | 断言 |
//! |---|---|
//! | 有 Key 正常返回 | 字段映射 / 站点顺序 / 两次 GET 都带 `x-api-key` |
//! | 无 Key | `cf_not_configured` 且**零请求**（不是「端点未实现」） |
//! | 404 | `cf_not_found`，且不再发第二次请求 |
//! | 字段缺失 | 空字段原样保留，不 panic、不编造 |

use std::sync::Mutex;

use crate::dto::{
    ContentDetailRequest, ContentFailureKind, ContentKind, ContentSource, CF_NOT_CONFIGURED_CODE,
    CF_NOT_FOUND_CODE,
};
use crate::host::addon::sources::curseforge_detail_with;
use unlucky_core::addon::curseforge::{ApiKey, CfError, CfFuture, CfResponse, CfTransport};

use super::retired_curseforge::SeenRequest;

const MOD_DETAIL: &str =
    include_str!("../../../../../core/src/addon/curseforge/fixtures/mod_detail.json");
const MOD_FILES: &str =
    include_str!("../../../../../core/src/addon/curseforge/fixtures/mod_files.json");

/// 用例里的「用户自带 Key」（不是任何真实凭据）。
const TEST_KEY: &str = "cf-detail-test-key";

const MOD_ROOT: &str = "https://api.curseforge.com/v1/mods/394468";

/// 按 URL 前缀回放的内存传输层：记下每次请求（URL + 请求头）。
///
/// 与 `retired_curseforge::Recorded` 的区别：详情一次要打**两个不同端点**，固定正文的桩
/// 会让第二跳读到第一跳的 JSON。这里按最长前缀选路由，`/mods/394468/files` 优先于
/// `/mods/394468`。
struct Canned {
    routes: Vec<(&'static str, u16, &'static str)>,
    seen: Mutex<Vec<SeenRequest>>,
}

impl Canned {
    fn new() -> Self {
        Self {
            routes: Vec::new(),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn route(mut self, prefix: &'static str, status: u16, body: &'static str) -> Self {
        self.routes.push((prefix, status, body));
        self
    }

    fn requests(&self) -> Vec<SeenRequest> {
        self.seen.lock().expect("seen 锁").clone()
    }
}

impl CfTransport for Canned {
    fn get<'a>(
        &'a self,
        url: &'a str,
        headers: &'a [(String, String)],
    ) -> CfFuture<'a, Result<CfResponse, CfError>> {
        Box::pin(async move {
            self.seen
                .lock()
                .expect("seen 锁")
                .push((url.to_string(), headers.to_vec()));
            let hit = self
                .routes
                .iter()
                .filter(|(prefix, _, _)| url.starts_with(prefix))
                .max_by_key(|(prefix, _, _)| prefix.len())
                .map(|(_, status, body)| (*status, *body));
            match hit {
                Some((status, body)) => Ok(CfResponse::new(status, None, body.to_string())),
                // 没挂路由是用例的错：给 Malformed，而不是「缺 Key」这种会假绿的类别。
                None => Err(CfError::malformed(format!("测试没为 {url} 挂路由"))),
            }
        })
    }
}

fn request() -> ContentDetailRequest {
    ContentDetailRequest {
        project: "394468".to_string(),
        source: ContentSource::Curseforge,
        kind: ContentKind::Mod,
        game_version: None,
        loader: None,
    }
}

fn key() -> ApiKey {
    ApiKey::new(TEST_KEY).expect("非空 Key")
}

/// 有 Key：两次 GET（detail → files），字段逐条映射，站点顺序保持。
#[test]
fn a_keyed_detail_maps_the_project_and_keeps_the_site_file_order() {
    let transport = Canned::new().route(MOD_ROOT, 200, MOD_DETAIL).route(
        "https://api.curseforge.com/v1/mods/394468/files",
        200,
        MOD_FILES,
    );
    let detail = curseforge_detail_with(&transport, Some(&key()), &request()).expect("详情");

    assert_eq!(detail.project, "394468");
    assert_eq!(detail.title, "Sodium");
    assert_eq!(
        detail.description,
        "Modern rendering engine and client-side optimization mod"
    );
    assert!(detail.body.is_empty(), "CF 详情端点不带长描述");
    assert_eq!(
        detail.source_url.as_deref(),
        Some("https://www.curseforge.com/minecraft/mc-mods/sodium")
    );
    assert_eq!(detail.versions.len(), 2, "站点顺序：两条文件");
    assert_eq!(detail.versions[0].id, "4455667");
    assert_eq!(detail.versions[0].name, "jei-1.20.1-forge-15.2.0.27");
    assert_eq!(detail.versions[0].number, "", "CF 没有独立版本号：不猜");
    assert_eq!(detail.versions[0].kind, "release");
    assert_eq!(detail.versions[0].published, "2024-05-01");
    assert_eq!(detail.versions[0].file_size, Some(1_234_567));
    assert_eq!(
        detail.versions[1].name, "jei-1.21.1-neoforge-19.0.0.1.jar",
        "displayName 为空时用 fileName"
    );
    assert_eq!(detail.versions[1].kind, "beta");

    let seen = transport.requests();
    assert_eq!(seen.len(), 2, "project + files 各一次");
    assert!(seen[0].0.ends_with("/mods/394468"), "先取项目详情");
    assert!(
        seen[1].0.contains("/mods/394468/files"),
        "再取文件列表：{}",
        seen[1].0
    );
    assert!(
        seen.iter().all(|(_, headers)| headers
            .iter()
            .any(|(name, value)| name == "x-api-key" && value == TEST_KEY)),
        "两跳都要带 x-api-key"
    );
}

/// 无 Key：`cf_not_configured`，且**一个请求都不发**（core 的闸门在网络之前）。
///
/// 变异证明：把 `CurseForge::new` 换成 `with_key`（或让 `detail` 直接回「未实现」）⇒
/// 码 / 请求数为 0 的断言 red。
#[test]
fn without_a_key_the_failure_is_keyed_and_no_request_is_sent() {
    let transport = Canned::new();
    let failure =
        curseforge_detail_with(&transport, None, &request()).expect_err("缺 Key 必须失败");

    assert_eq!(failure.kind, ContentFailureKind::Unsupported);
    let reason = failure.reason.as_deref().expect("要挂 reason");
    assert_eq!(reason.code.as_deref(), Some(CF_NOT_CONFIGURED_CODE));
    assert!(
        failure.detail.contains("API Key"),
        "detail 要说清缺的是 Key：{}",
        failure.detail
    );
    assert!(transport.requests().is_empty(), "缺 Key 不许出网");
}

/// 404：`cf_not_found`，项目详情失败后不再要文件列表。
#[test]
fn a_missing_project_stops_after_the_first_request() {
    let transport = Canned::new().route(MOD_ROOT, 404, "{}");
    let failure =
        curseforge_detail_with(&transport, Some(&key()), &request()).expect_err("404 必须失败");

    assert_eq!(failure.kind, ContentFailureKind::NotFound);
    let reason = failure.reason.as_deref().expect("要挂 reason");
    assert_eq!(reason.code.as_deref(), Some(CF_NOT_FOUND_CODE));
    assert_eq!(transport.requests().len(), 1, "首页失败就不再翻文件列表");
}

/// 字段缺失：`data` 里只有 id 也能映射，空字段保持空，不 panic。
#[test]
fn sparse_fields_stay_empty_instead_of_being_invented() {
    let transport = Canned::new()
        .route(MOD_ROOT, 200, r#"{"data":{"id":394468}}"#)
        .route(
            "https://api.curseforge.com/v1/mods/394468/files",
            200,
            r#"{"data":[{"id":7}]}"#,
        );
    let detail = curseforge_detail_with(&transport, Some(&key()), &request()).expect("详情");

    assert_eq!(detail.project, "394468");
    assert!(detail.title.is_empty());
    assert!(detail.description.is_empty());
    assert!(detail.body.is_empty());
    assert!(detail.source_url.is_none(), "没有 slug 就不编站点页");
    assert_eq!(detail.versions.len(), 1);
    assert_eq!(detail.versions[0].id, "7");
    assert!(detail.versions[0].name.is_empty());
    assert!(detail.versions[0].number.is_empty());
    assert!(detail.versions[0].file_name.is_none());
    assert!(detail.versions[0].file_size.is_none());
    assert!(detail.versions[0].published.is_empty());
}
