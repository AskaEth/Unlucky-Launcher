//! 内容库详情页的两条外链（M725）：站点项目页 + MC百科搜索。
//!
//! 这一层是**唯一的拼装点**：页面不做 `format!("https://...")`、不判 scheme、不做百分号编码。
//!
//! | 链接 | 谁给 URL | 页面怎么用 |
//! |---|---|---|
//! | 打开项目页 | [`project_page_url`]（先拼站点页，再过白名单） | 有值才画按钮 |
//! | 在 MC百科搜索 | [`mcmod_search_url`]（编码在这里） | 有选中项就画 |
//!
//! 白名单只放两个站点的站点主机（`modrinth.com` / `curseforge.com`）：`open_url` 的 scheme
//! 闸门放行**任意** http(s) 主机，而项目页 URL 在这里生成 ⇒ 先把主机钉死，站点数据里的坏链接
//! 到不了按钮。CDN 主机（`cdn.modrinth.com` / `media.forgecdn.net`）不在白名单里。
//!
//! 判据边界：这里只证明「拼出来的串是站点页 / 搜索页、主机在白名单里」。
//! **抓不住**站点页面长期有效（项目被删 / 改 slug 就是 404），也抓不住 MC百科是否搜得到条目。

use super::ContentKind;

/// Modrinth 站点主机（精确匹配；`www.` 也放行）。
const MODRINTH_HOSTS: &[&str] = &["modrinth.com", "www.modrinth.com"];

/// CurseForge 站点主机（精确匹配；`www.` 也放行）。
const CURSEFORGE_HOSTS: &[&str] = &["curseforge.com", "www.curseforge.com"];

/// Modrinth 站点的四类项目路径（与 [`super::ContentKind::modrinth_type`] 同值）。
const MODRINTH_TYPES: &[&str] = &["mod", "modpack", "resourcepack", "shader"];

/// MC百科搜索页的固定前缀（主机只在这里出现一次）。
const MCMOD_SEARCH_PREFIX: &str = "https://search.mcmod.cn/s?key=";

/// 站点点此项目的主页（`https://modrinth.com/{type}/{slug-or-id}`）。
///
/// `None` = 类型认不出 / 关键字为空或含 URL 不安全字符 / 结果没过主机白名单。
/// 关键字优先 slug（人读），没有才退到项目 id（base62）。
#[must_use]
pub fn project_page_url(project_type: &str, slug: &str, id: &str) -> Option<String> {
    let kind = MODRINTH_TYPES
        .iter()
        .copied()
        .find(|known| known.eq_ignore_ascii_case(project_type.trim()))?;
    let key = usable_key(slug, id)?;
    trusted_link(
        &format!("https://modrinth.com/{kind}/{key}"),
        MODRINTH_HOSTS,
    )
}

/// CurseForge 站点点此项目的主页（`https://www.curseforge.com/minecraft/{section}/{slug}`）。
///
/// `kind` 决定路径段（站点把四类内容放在四个目录里）；`slug` 为空时退到数字 id。
/// `None` = 关键字为空或含 URL 不安全字符 / 结果没过主机白名单。
#[must_use]
pub fn curseforge_page_url(kind: ContentKind, slug: &str, id: &str) -> Option<String> {
    let section = match kind {
        ContentKind::Modpack => "modpacks",
        ContentKind::Mod => "mc-mods",
        ContentKind::Resourcepack => "texture-packs",
        ContentKind::Shader => "shaders",
    };
    let key = usable_key(slug, id)?;
    trusted_link(
        &format!("https://www.curseforge.com/minecraft/{section}/{key}"),
        CURSEFORGE_HOSTS,
    )
}

/// 项目页路径里那一段人读关键字：优先 slug，没有才退到项目 id；空或含 URL 不安全字符 ⇒ `None`。
fn usable_key<'a>(slug: &'a str, id: &'a str) -> Option<&'a str> {
    let key = if slug.trim().is_empty() {
        id.trim()
    } else {
        slug.trim()
    };
    if key.is_empty()
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return None;
    }
    Some(key)
}

/// MC百科搜索页（`https://search.mcmod.cn/s?key=<百分号编码的 mod 名>`）。
///
/// 空名也给出一个合法 URL（`key=`）：「始终渲染」是调用方的决定，本函数不做取舍。
#[must_use]
pub fn mcmod_search_url(name: &str) -> String {
    format!("{MCMOD_SEARCH_PREFIX}{}", encode_query_value(name.trim()))
}

/// `raw` 是 http(s) 且主机在白名单里 ⇒ 原样返回；否则 `None`。
///
/// 只做两件事：scheme 闸门（与 `host::opener::open_url` 同一条）与主机精确匹配。
/// 端口不参与比较（`modrinth.com:443` 仍是同一个站点），子域名不自动放行。
fn trusted_link(raw: &str, hosts: &[&str]) -> Option<String> {
    let rest = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.split(':').next()?;
    hosts
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(host))
        .then(|| raw.to_string())
}

/// 查询值的百分号编码：RFC 3986 的 unreserved 之外一律 `%XX`，空格是 `%20` 而不是 `+`。
fn encode_query_value(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::{curseforge_page_url, encode_query_value, mcmod_search_url, project_page_url};
    use crate::dto::ContentKind;

    /// 站点页：类型 + slug（缺 slug 用 id），主机是 Modrinth。
    #[test]
    fn a_site_page_is_built_from_type_and_slug_or_id() {
        assert_eq!(
            project_page_url("mod", "sodium", "AANobbMI").as_deref(),
            Some("https://modrinth.com/mod/sodium")
        );
        assert_eq!(
            project_page_url("modpack", "", "AANobbMI").as_deref(),
            Some("https://modrinth.com/modpack/AANobbMI")
        );
        // 站点给的是小写 type；大小写不该让链接消失
        assert_eq!(
            project_page_url("Shader", "complementary", "").as_deref(),
            Some("https://modrinth.com/shader/complementary")
        );
    }

    /// 认不出的类型 / 空关键字 / 不安全字符 / 非 http(s) 一律 `None`。
    ///
    /// 变异证明：把 `trusted_link` 的 scheme 闸门删掉 ⇒ 空串与 `javascript:` 两条 red；
    /// 把主机白名单删掉 ⇒ 换任意类型时拼出的仍是 modrinth，但 `trusted_link` 的单测 red
    /// （见下一条：外站 URL 必须被拒）。
    #[test]
    fn unusable_project_pages_are_dropped() {
        assert_eq!(project_page_url("plugin", "x", "y"), None);
        assert_eq!(project_page_url("mod", "", ""), None);
        assert_eq!(project_page_url("mod", "a b", ""), None);
        assert_eq!(project_page_url("mod", "a/b", ""), None);
    }

    /// **白名单在 presenter**：外站主机与非 http(s) 串都过不去。
    ///
    /// 抓得住：把白名单写成「任何主机」、或只判 `starts_with("http")`。
    /// 抓不住：白名单主机自己挂掉的站点内容（那是站点的事）。
    #[test]
    fn only_whitelisted_https_hosts_pass() {
        use super::trusted_link;
        let hosts = super::MODRINTH_HOSTS;
        assert_eq!(
            trusted_link("https://modrinth.com/mod/sodium", hosts).as_deref(),
            Some("https://modrinth.com/mod/sodium")
        );
        assert_eq!(
            trusted_link("http://www.modrinth.com/mod/sodium", hosts).as_deref(),
            Some("http://www.modrinth.com/mod/sodium")
        );
        assert_eq!(
            trusted_link(
                "https://www.curseforge.com/minecraft/mc-mods/sodium",
                super::CURSEFORGE_HOSTS
            )
            .as_deref(),
            Some("https://www.curseforge.com/minecraft/mc-mods/sodium")
        );
        for bad in [
            "",
            "javascript:alert(1)",
            "file:///C:/Windows/System32",
            "https://evil.example/mod/sodium",
            "https://modrinth.com.evil.example/mod/sodium",
            "https://cdn.modrinth.com/data/x.jar",
            "https://media.forgecdn.net/avatars/sodium.png",
        ] {
            assert_eq!(trusted_link(bad, hosts), None, "{bad} 不该过白名单");
            assert_eq!(
                trusted_link(bad, super::CURSEFORGE_HOSTS),
                None,
                "{bad} 不该过 CF 白名单"
            );
        }
    }

    /// CurseForge 站点页：四类内容的路径段各不相同；主机是 `www.curseforge.com`。
    ///
    /// 抓得住：把四类都拼成 `mc-mods`（资源包 / 光影的链接会 404）、漏掉 `www.`、或让
    /// slug 里的斜杠穿透路径。
    #[test]
    fn a_curseforge_page_uses_the_section_that_matches_the_content_kind() {
        let cases = [
            (ContentKind::Mod, "mc-mods"),
            (ContentKind::Modpack, "modpacks"),
            (ContentKind::Resourcepack, "texture-packs"),
            (ContentKind::Shader, "shaders"),
        ];
        for (kind, section) in cases {
            let expected = format!("https://www.curseforge.com/minecraft/{section}/sodium");
            assert_eq!(
                curseforge_page_url(kind, "sodium", "394468").as_deref(),
                Some(expected.as_str()),
                "{kind:?} 的站点路径段不对"
            );
        }
        // 没 slug 时退到数字 id（CF 的 id 本来就是数字）
        assert_eq!(
            curseforge_page_url(ContentKind::Mod, "", "394468").as_deref(),
            Some("https://www.curseforge.com/minecraft/mc-mods/394468")
        );
        // 不安全字符 / 空串 / 外站主机一律 None
        assert_eq!(curseforge_page_url(ContentKind::Mod, "a/b", ""), None);
        assert_eq!(curseforge_page_url(ContentKind::Mod, "", ""), None);
    }

    /// MC百科搜索：mod 名做百分号编码（冒号 / 空格 / 中文都在这里收口）。
    ///
    /// 抓得住：漏编码（URL 里直接出现空格）、把空格编成 `+`、或换错主机。
    /// 抓不住：搜索结果的准确性。
    #[test]
    fn the_mcmod_search_url_is_percent_encoded() {
        assert_eq!(
            mcmod_search_url("Sodium"),
            "https://search.mcmod.cn/s?key=Sodium"
        );
        assert_eq!(
            mcmod_search_url("Create: Above and Beyond"),
            "https://search.mcmod.cn/s?key=Create%3A%20Above%20and%20Beyond"
        );
        assert_eq!(
            mcmod_search_url("钠 & 锂"),
            "https://search.mcmod.cn/s?key=%E9%92%A0%20%26%20%E9%94%82"
        );
        // 前导 / 尾随空白不进 URL（站点标题里不会有意义的空白）
        assert_eq!(mcmod_search_url("  Sodium  "), mcmod_search_url("Sodium"));
        // 空名仍是一个合法 URL（按钮始终渲染）
        assert_eq!(mcmod_search_url(""), "https://search.mcmod.cn/s?key=");
    }

    /// unreserved 原样保留，其余逐字节 `%XX`（大小写十六进制都是规范写法，这里固定大写）。
    #[test]
    fn unreserved_bytes_stay_literal() {
        assert_eq!(encode_query_value("aA0-._~"), "aA0-._~");
        assert_eq!(encode_query_value("#?&=/"), "%23%3F%26%3D%2F");
    }
}
