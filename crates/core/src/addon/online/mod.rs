//! 在线内容源（M162）：**只做匿名可用的那半**——Modrinth v2。
//!
//! # 为什么形状是 Modrinth 的，而不是「内容源通用抽象」
//!
//! CurseForge 的检索/文件端点要 `x-api-key`（客户端在 [`super::curseforge`]，M316 才落地），而它的 JSON 方言与
//! Modrinth 几乎没有一处同名（`project_id` vs `id`、`description` vs `summary`、
//! `downloads` vs `downloadCount`、版本列表还要再套一层 `latestFilesIndexes`）。为了让两者
//! 共用而发明一套谁都不像的抽象，代价是两边都得翻译两次、错一处两边都错。
//!
//! 所以本模块**按 Modrinth 的真实形状建模**（`/v2/search` 的 facets、`/v2/project/{id}`、
//! `/v2/project/{id}/version`、`/v2/version_file/{hash}`），把「平台差异」留到将来真要加第二个
//! 源时再抽。留的缝只有两处：
//!
//! | 缝 | 在哪 | 换源时要动什么 |
//! |----|------|----------------|
//! | [`Transport`] | 唯一的 HTTP 出口（trait） | 换/加一个实现；测试注入录制 JSON |
//! | [`Modrinth::new`] | `Modrinth<'a, T: Transport + ?Sized>` | 传 `&dyn Transport` 就能换站点客户端，一行业务代码不改 |
//!
//! # 网络层（零新依赖）
//!
//! `Cargo.lock` 里已有的 `reqwest` 0.12 + `tokio` + `serde_json` 就是全部。生产实现
//! [`EngineTransport`] 走 `DownloadEngine::download_bytes`，于是**信号量限流、源健康度、
//! 指数退避、错误分类**全由 `core::download` 提供，本模块不写第二个重试循环，也不持有第二个
//! `reqwest::Client`（与 `addon::import::fetch` 同一条纪律）。那个引擎是宿主侧的进程级共享实例
//! （M165：`download::shared::engine_for`），所以元数据请求与文件下载共用同一条连接池与限流。
//!
//! 没有 POST：Modrinth 的批量接口（`POST /v2/version_files`）需要 POST 请求体，而引擎的
//! `DownloadRequest` 没有请求体字段。补全路径因此按**单摘要 GET** 逐条查（循环在
//! `crate::addon::import::complete`，本模块只用 [`identity_of`] 认文件），
//! mrpack 里缺 `sha1` 的条目本来就是少数，不值得为它引入第二条 HTTP 路径。
//!
//! # 离线不是「空结果」
//!
//! 无网时上层必须能说清「未联网」而不是「没有匹配的内容」，所以错误是枚举不是字符串：
//! 引擎把叶子成因（404 / 5xx / 网络）放在 `DownloadError::leaf` 上，[`OnlineError`] 按它映射
//! 成 `NotFound` / `Server` / `NotConnected`（见 `transport::From<DownloadError>` 的映射表），
//! presenter 再翻成 DTO 的 `ContentFailureKind::{Offline,NotFound,Server}`。
//! 没有叶子时保守归到 `NotConnected`——宁可说「检查网络」，也不声称「没有匹配的内容」。
//!
//! 分类之外，引擎的**逐源摘要**（`DownloadError::suppressed`：`HTTP 404` / `校验不符：期望 …`）
//! 会接在 `message` 后面（`；各源：…`）：本类型是这条链路唯一的出口，上层（导入补全、CLI、
//! 诊断页）都只搬 `message`，漏在这里就等于谁都读不到「为什么」。只搬分类、把摘要丢了的话，
//! 用户看到的是「N 个候选源全部失败：`<url>`」——一句话里没有一个字能帮他决定下一步。
//!
//! # 模块
//!
//! | 文件 | 职责 |
//! |------|------|
//! | [`model`] | Modrinth 的响应形状 + 检索请求（facets / 排序 / 分页） |
//! | [`transport`] | HTTP 出口 trait + 生产实现（走下载引擎）+ 错误分类 |
//! | [`modrinth`] | 端点拼装与响应解析（纯逻辑，测试直接喂录制 JSON） |
//! | [`download`] | 取下载地址之后那一步：引擎下载 + **sha1/sha512 复核** + 重试 + 不留半截文件 |
//! | [`complete`] | 按摘要认文件（[`identity_of`]）：站点返回的版本里哪条才是我们要的那个 |
//! | [`dependency`] | 依赖图谱的形状（请求 / 计划 / **两档失败**） |
//! | [`mod@resolve`] | BFS 解析（只跟 `required`）：去重、按项目缓存、深度上限、确定性顺序 |
//!
//! # 一次「装一个模组」到底发几个请求
//!
//! M186 之前的实测口径（也是现在仍然成立的基座）：`GET /v2/project/{id}/version` 一次
//! （带 `game_versions` / `loaders` 两个数组参数）＋ 文件下载一次 = **2 个请求**，
//! 其中**没有任何**依赖解析——`dependencies` 字段根本没进模型，所以「装了模组但进游戏崩」
//! 这条路只能靠用户自己发现缺前置。
//!
//! M186 之后：根项目同样是 2 个请求（版本 + 下载），每个 `required` 前置再各加 1 次版本
//! 请求 + 1 次下载。与参考实现相比省掉了「每个前置再查一次 `/v2/project/{id}` 换 slug」，
//! 因为依赖里给的就是项目 id，而 `/project/{id}/version` 认 id。

pub mod complete;
pub mod dependency;
pub mod download;
pub mod model;
pub mod modrinth;
pub mod resolve;
pub mod transport;

pub use complete::identity_of;
pub use dependency::{
    present_key, DependencyFailure, DependencyPlan, FailureKind, PlannedNode, PresentFile,
    ResolveRequest, SkipReason, SkippedNode, UnresolvedRequired, DEFAULT_MAX_DEPTH,
};
pub use download::{
    digest_file, download_verified, ArtifactFetcher, Digest, Downloaded, EngineArtifactFetcher,
    FetchArgs, RETRY_ATTEMPTS,
};
pub use model::{
    ContentType, Dependency, DependencyType, FileHashes, ProjectDetail, ProjectHit, SearchPage,
    SearchQuery, SortIndex, Version, VersionFile, VersionQuery, VersionType,
};
pub use modrinth::{HashAlgorithm, Modrinth, MODRINTH_API};
pub use resolve::resolve;
pub use transport::{
    EngineTransport, OnlineError, OnlineErrorKind, OnlineFuture, Transport,
    CONTENT_FAILURE_INTEGRITY_CODE, CONTENT_FAILURE_IO_CODE, CONTENT_FAILURE_MALFORMED_CODE,
    CONTENT_FAILURE_NOT_FOUND_CODE, CONTENT_FAILURE_OFFLINE_CODE, CONTENT_FAILURE_SERVER_CODE,
    CONTENT_FAILURE_UNSUPPORTED_CODE,
};

#[cfg(test)]
mod tests;
