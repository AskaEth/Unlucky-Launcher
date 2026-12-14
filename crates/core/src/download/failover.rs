//! 本次会话内的「源不可达」封禁（M598）。
//!
//! # 为什么不是 [`super::health`] 的冷却
//!
//! 健康度的冷却是**持久化**的（`cache/health.json`，10 分钟）且**仍把冷却中的源排在候选里**
//! （`HealthRegistry::rank` 只给它一个大惩罚）。这两条对「偶尔 502」是对的，对「域名根本连不上」
//! 是灾难：bmclapi2 在某台机器上 TCP 连接超时（E2E-09）时，每个文件都会先撞它一次——冷却只把
//! 它排到镜像末尾，而镜像优先模式下官方源在所有镜像之后，于是「冷却」等于没冷却。
//!
//! 这里的封禁是**进程内**（不落盘，新一次安装从干净状态开始）、**有期限**、且按
//! **（源 id, origin）** 记的：
//!
//! * 只按源 id 记会把「同一个 official 源下另一台 CDN 主机」一起封掉——官方清单、
//!   库、资源分布在不同 host 上，一个 host 连不上不代表另一个也连不上；
//! * 只按 origin 记又会把「同一个镜像换 CDN 域名」当成新源。两者一起才是「这个源的这台主机」。
//!
//! 期限存在只为「用户只是临时断了一下网」：到期后该源回到候选里，试一次就是恢复探测；
//! 成功即清零。**别把它做成进程级静态表**：作用域就是当前 [`DownloadEngine`](super::engine::DownloadEngine)
//! （一个数据根一个引擎），跟着进程走、随新安装重建。

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use super::types::Candidate;

/// 源级不可达的封禁时长（毫秒）。
///
/// 取 5 分钟而不是永久：TCP 连不上常常是**临时**的（换网络、代理还没起来、对方重启）。
/// 到期后的第一次尝试就是恢复探测；也正因为它有期限，这一层不落盘——跨进程黑名单会让
/// 「昨天坏过的源」在今天仍然被跳过。
pub const FAILOVER_COOLDOWN_MS: u64 = 5 * 60 * 1000;

/// 封禁身份：（源 id, origin）。`origin` 是 `scheme://authority`（含端口），见 [`origin_of`]。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct BlockKey {
    source: String,
    origin: String,
}

impl BlockKey {
    fn of(source: &str, url: &str) -> Self {
        Self {
            source: source.to_string(),
            origin: origin_of(url).to_string(),
        }
    }
}

/// 取 URL 的 `scheme://authority`（含端口；畸形 URL 原样返回）。
fn origin_of(url: &str) -> &str {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let end = (scheme.len() + 3 + authority.len()).min(url.len());
    &url[..end]
}

/// 进程内（一次安装 / 一个引擎实例）的源不可达登记处。
#[derive(Debug, Default)]
pub(crate) struct SourceFailover {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    /// （源, origin）→ 封禁截止（unix 毫秒）。
    blocked: HashMap<BlockKey, u64>,
    /// 本次会话内成功过的（源, origin）。
    healthy: HashSet<BlockKey>,
}

impl SourceFailover {
    /// 空登记处（新引擎 = 新会话）。
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// 封禁剩余毫秒数（未封禁 / 已到期 = 0）。
    pub(crate) fn remaining_ms(&self, source: &str, url: &str, now_ms: u64) -> u64 {
        self.lock()
            .blocked
            .get(&BlockKey::of(source, url))
            .map_or(0, |until| until.saturating_sub(now_ms))
    }

    /// 封禁「这个源的这台主机」，返回截止时刻（unix 毫秒）。
    pub(crate) fn block(&self, source: &str, url: &str, now_ms: u64) -> u64 {
        let until = now_ms.saturating_add(FAILOVER_COOLDOWN_MS);
        let key = BlockKey::of(source, url);
        let mut inner = self.lock();
        inner.healthy.remove(&key);
        inner.blocked.insert(key, until);
        until
    }

    /// 该源的这台主机在本次会话内成功过（之后不再用探测窗口衡量它）。
    pub(crate) fn is_trusted(&self, source: &str, url: &str) -> bool {
        self.lock().healthy.contains(&BlockKey::of(source, url))
    }

    /// 记一次成功：信任该主机，并清掉可能残留的封禁（到期后的恢复探测成功就是走这里）。
    pub(crate) fn mark_healthy(&self, source: &str, url: &str) {
        let key = BlockKey::of(source, url);
        let mut inner = self.lock();
        inner.blocked.remove(&key);
        inner.healthy.insert(key);
    }

    /// 把候选拆成（可用, 被封禁），两边都保持原顺序。
    pub(crate) fn split(
        &self,
        plan: &[Candidate],
        now_ms: u64,
    ) -> (Vec<Candidate>, Vec<Candidate>) {
        let inner = self.lock();
        let mut usable = Vec::with_capacity(plan.len());
        let mut blocked = Vec::new();
        for candidate in plan {
            let is_blocked = inner
                .blocked
                .get(&BlockKey::of(&candidate.source, &candidate.url))
                .is_some_and(|until| *until > now_ms);
            if is_blocked {
                blocked.push(candidate.clone());
            } else {
                usable.push(candidate.clone());
            }
        }
        (usable, blocked)
    }

    /// 此刻仍被封禁的**源 id**（诊断 / 用例用；同一源的多个 origin 去重，按名排序）。
    pub(crate) fn blocked_sources(&self, now_ms: u64) -> Vec<String> {
        let inner = self.lock();
        let mut sources: Vec<String> = inner
            .blocked
            .iter()
            .filter(|(_, until)| **until > now_ms)
            .map(|(key, _)| key.source.clone())
            .collect();
        sources.sort();
        sources.dedup();
        sources
    }
}

#[cfg(test)]
mod tests {
    use super::{origin_of, SourceFailover};
    use crate::download::types::Candidate;

    /// 封禁是**有期限**的：到期后该源自动回到候选里（「临时断一下」不会变成永久黑名单）。
    ///
    /// 抓得住：删掉 `remaining_ms` / `split` 里的 `until > now_ms` 比较（写成「存在即封禁」）⇒
    /// 到期后的断言红。抓不住：真实网络恢复需要多久（这里只钉本地登记处的期限语义）。
    #[test]
    fn a_block_expires_and_the_source_returns_to_candidates() {
        let failover = SourceFailover::new();
        let url = "https://bmclapi2.bangbang93.com/version_manifest.json";
        let until = failover.block("bmclapi", url, 1_000);
        assert_eq!(until, 1_000 + super::FAILOVER_COOLDOWN_MS);
        assert!(failover.remaining_ms("bmclapi", url, 1_000) > 0);
        assert_eq!(failover.remaining_ms("bmclapi", url, until), 0);
        assert_eq!(
            failover.remaining_ms("bmclapi", url, 1_000),
            super::FAILOVER_COOLDOWN_MS
        );
    }

    /// `split` 只按**（源, origin）**拆、保持原顺序；同源不同主机（官方 CDN 有多台）不受牵连。
    ///
    /// 抓得住：把键改回只看 `source`（封 `mirror.example` ⇒ `mirror2.example` 一起被剔）⇒
    /// 本条红；改成只看 origin ⇒ 另一个源的同一 origin 被误伤（下面 `official` 那条）。
    #[test]
    fn split_moves_only_the_blocked_origin_out_and_keeps_the_rest_in_order() {
        let failover = SourceFailover::new();
        failover.block("mirror", "http://mirror.example/a.jar", 0);
        let plan = vec![
            Candidate::new("mirror", "http://mirror.example/a.jar"),
            Candidate::new("mirror", "http://mirror2.example/b.jar"),
            Candidate::new("official", "http://official.example/a.jar"),
        ];
        let (usable, blocked) = failover.split(&plan, 0);
        assert_eq!(
            usable.iter().map(|c| c.url.as_str()).collect::<Vec<_>>(),
            [
                "http://mirror2.example/b.jar",
                "http://official.example/a.jar"
            ]
        );
        assert_eq!(
            blocked.iter().map(|c| c.url.as_str()).collect::<Vec<_>>(),
            ["http://mirror.example/a.jar"]
        );
        assert_eq!(failover.blocked_sources(0), vec!["mirror".to_string()]);
    }

    /// 成功一次即「信任」这台主机：之后的尝试不再用探测窗口；残留封禁一并清掉。
    #[test]
    fn a_success_trusts_the_origin_and_clears_a_stale_block() {
        let failover = SourceFailover::new();
        let url = "https://mirror.example/a.jar";
        failover.block("mirror", url, 0);
        assert!(!failover.is_trusted("mirror", url));
        failover.mark_healthy("mirror", url);
        assert!(failover.is_trusted("mirror", url));
        assert_eq!(
            failover.remaining_ms("mirror", url, 0),
            0,
            "成功后不许还留着封禁"
        );
        assert!(
            !failover.is_trusted("mirror", "https://mirror2.example/a.jar"),
            "信任也是按主机记的"
        );
    }

    /// `origin_of` 保留端口（同一 host 的不同端口是两个夹具服务器，不能互相封）。
    #[test]
    fn origin_keeps_the_port_and_drops_the_path() {
        assert_eq!(
            origin_of("http://127.0.0.1:8080/a.jar?x=1"),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            origin_of("https://mirror.example/a/b"),
            "https://mirror.example"
        );
        assert_eq!(origin_of("not a url"), "not a url");
    }
}
