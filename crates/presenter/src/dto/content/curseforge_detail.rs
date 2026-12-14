//! CurseForge 的详情响应 → [`ContentDetail`]（M734：详情/版本列表接线）。
//!
//! # 为什么不塞进 `curseforge.rs`
//!
//! `dto/content/curseforge.rs` 已经是检索命中项 / 文件行 / 失败映射的落点（接近 400 行硬线）；
//! 详情映射是另一条入口，拆成独立文件后每一半都能单独读。两半共用同一个 [`super::curseforge::cf_version`]：
//! 文件行的字段口径（`number` 空串、`file_size` 0 变 `None`）只写一次。
//!
//! # 与 Modrinth 的形状差异（survey §3.1）
//!
//! | 语义 | Modrinth | CurseForge | 这里怎么填 |
//! |---|---|---|---|
//! | 标题 / 简介 | `title` / `description` | `name` / `summary` | 直接搬 |
//! | 长文 | `body`（markdown） | 无（`/mods/{id}` 不带长描述） | `body = ""` |
//! | 项目页 | `modrinth.com/{type}/{slug}` | `curseforge.com/minecraft/{section}/{slug}` | [`curseforge_page_url`] |
//! | 版本号 | `version_number` | **无此字段** | 文件行 `number` 留空，由 UI 兜底 |
//!
//! 「来源」在 DTO 里的体现是 [`ContentDetail::source_url`]（CurseForge 站点页，主机过白名单）
//! 与版本行里的 CF 文件 id；`ContentDetail` 本身不新增 `source` 字段——survey §3.4 的结论是
//! 现有形状够用，而它唯一的构造点（`state/content_tests.rs`）在本次 scope 之外。
//!
//! 作者 / 下载量 / 摘要属于**命中项**（`ContentHit`，由 [`super::curseforge::hit_of_cf`] 映射），详情面板同时画
//! 选中命中项与这份详情；因此这里不复制那几个字段，避免两份数据漂移。

use unlucky_core::addon::curseforge::{Mod, ModFile};

use super::curseforge::cf_version_list;
use super::link::curseforge_page_url;
use super::{ContentDetail, ContentKind};

impl ContentDetail {
    /// 详情响应 + 文件列表 → [`ContentDetail`]。
    ///
    /// - `request_project` 是页面发出去的项目 id：站点响应里缺 `id`（`0`）时用它兜底，避免详情
    ///   落地后 `ContentState::apply_detail` 因为 id 不相等把结果丢掉；
    /// - `kind` 决定站点页的路径段（`mc-mods` / `texture-packs` / `shaders` / `modpacks`）；
    /// - 版本列表顺序 = 文件列表顺序（站点给的是最新在前），**不排序**。
    #[must_use]
    pub fn from_curseforge(
        request_project: &str,
        kind: ContentKind,
        project: &Mod,
        files: &[ModFile],
    ) -> Self {
        let project_id = if project.id == 0 {
            request_project.trim().to_string()
        } else {
            project.id.to_string()
        };
        let slug = project.slug.trim();
        let source_url = if slug.is_empty() {
            None
        } else {
            curseforge_page_url(kind, slug, &project_id)
        };
        Self {
            project: project_id,
            title: project.name.clone(),
            description: project.summary.clone(),
            // 站点详情端点不带长描述；不编一段。
            body: String::new(),
            source_url,
            versions: cf_version_list(files),
        }
    }
}
