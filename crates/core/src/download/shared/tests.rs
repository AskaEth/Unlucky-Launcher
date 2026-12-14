use super::*;

/// 每个用例一个独立数据根（登记处与调优都是进程级、按根存，键撞了会互相干扰）。
fn root(tag: &str) -> PathBuf {
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("ull-shared-{tag}-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建缓存根");
    dir
}

/// 守卫：同一个根上「多次请求」只构造一个引擎（**断言构造次数，不是只看结果**）。
///
/// 抓得住的变异：把 [`engine_for`] 里的 `engines.get` 命中分支删掉（每次现建），
/// 本用例立刻红在 `constructions == 1` 与 `Arc::ptr_eq` 两处。
#[test]
fn one_engine_per_cache_root() {
    let dir = root("one");
    let first = engine_for(&dir);
    let second = engine_for(&dir);
    assert_eq!(constructions(&dir), 1, "同一根只该构造一次引擎");
    assert!(Arc::ptr_eq(&first, &second), "两次请求必须是同一个引擎");
    // 尾部分隔符不该被当成另一个根。
    let with_sep = PathBuf::from(format!("{}/", dir.display()));
    assert!(
        Arc::ptr_eq(&first, &engine_for(&with_sep)),
        "尾部分隔符不该造成第二个引擎"
    );
    assert_eq!(constructions(&dir), 1);
    std::fs::remove_dir_all(&dir).ok();
}

/// 两个数据根**不共享**引擎：缓存 / 健康度串味比多建一个引擎严重得多。
#[test]
fn different_cache_roots_do_not_share() {
    let a = root("a");
    let b = root("b");
    let engine_a = engine_for(&a);
    let engine_b = engine_for(&b);
    assert!(!Arc::ptr_eq(&engine_a, &engine_b));
    assert_eq!(constructions(&a), 1);
    assert_eq!(constructions(&b), 1);
    assert_eq!(engine_a.cache().root(), a.as_path());
    assert_eq!(engine_b.cache().root(), b.as_path());
    std::fs::remove_dir_all(&a).ok();
    std::fs::remove_dir_all(&b).ok();
}

/// 失效后重建（设置页「重新检测地区」依赖这条语义）。
#[test]
fn forget_rebuilds_once() {
    let dir = root("forget");
    let before = engine_for(&dir);
    assert!(forget(&dir), "已存在的引擎应被淘汰");
    assert!(!forget(&dir), "淘汰后不该再有可淘汰的");
    let after = engine_for(&dir);
    assert!(!Arc::ptr_eq(&before, &after));
    assert_eq!(constructions(&dir), 2, "失效一次 = 多构造一次");
    std::fs::remove_dir_all(&dir).ok();
}

/// 离线回环 HTTP 服务：记下「接受了几条连接 / 处理了几条请求」。
///
/// 只回固定 JSON、只讲 HTTP/1.1 keep-alive，够用来判「两次下载有没有复用同一条连接」。
fn loopback_server(
    expected_requests: usize,
) -> (String, std::sync::mpsc::Receiver<(usize, usize)>) {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let addr = listener.local_addr().expect("取端口");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut conns = 0usize;
        let mut requests = 0usize;
        while requests < expected_requests {
            let Ok((mut socket, _)) = listener.accept() else {
                break;
            };
            conns += 1;
            let _ = socket.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut seen = Vec::new();
            loop {
                let mut chunk = [0u8; 1024];
                match socket.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => seen.extend_from_slice(&chunk[..read]),
                }
                if !seen.windows(4).any(|window| window == b"\r\n\r\n") {
                    continue;
                }
                requests += 1;
                let body = br#"{"ok":true}"#;
                let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    );
                if socket.write_all(head.as_bytes()).is_err() || socket.write_all(body).is_err() {
                    break;
                }
                seen.clear();
                if requests >= expected_requests {
                    let _ = tx.send((conns, requests));
                    return;
                }
            }
        }
        let _ = tx.send((conns, requests));
    });
    (format!("http://{addr}/meta.json"), rx)
}

/// **复用真的落到连接上**：同一个引擎跨两次 `block_on` 取同一个 host，只应该拨号一次。
///
/// 这条钉住的是「引擎复用」与「运行时常驻」必须成对出现的那半个承诺：只复用引擎、
/// 每次 `block_on` 新起运行时的话，连接池里的空闲连接属于已销毁的运行时，
/// 第二次请求会重新 TCP 握手——`conns` 就是 2 而不是 1。
///
/// 离线可跑：服务端是 127.0.0.1 的回环监听器，不碰任何外网站点。
#[test]
fn pooled_connection_survives_across_block_on_calls() {
    use super::super::blocking::block_on;
    use super::super::types::{DownloadRequest, ResourceKind};

    let dir = root("pool");
    let (url, counts) = loopback_server(2);
    let engine = engine_for(&dir);
    for seq in 0..2 {
        let request = DownloadRequest::new(
            ResourceKind::Other,
            url.clone(),
            dir.join(format!("meta-{seq}.json")),
        );
        let bytes = block_on(engine.download_bytes(request)).expect("回环请求应成功");
        assert_eq!(bytes, br#"{"ok":true}"#.to_vec());
    }
    let (conns, requests) = counts
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("服务端应报告计数");
    assert_eq!(requests, 2, "两次下载 = 两条请求");
    assert_eq!(conns, 1, "两次下载应复用同一条连接");
    std::fs::remove_dir_all(&dir).ok();
}

/// **守门①②**：设置说 2 ⇒ 引擎**真实的并发闸门**就是 2（探针读 `Semaphore` 而非配置）；gh-proxy
/// 三档也真的改变 `plan()` 的候选链；`retry_limit = 0` 落成「只试一次」。
///
/// 变异证明（只改实现侧）：① `build` 换回裸 `EngineConfig::default()` ⇒ 探针 8 红；②
/// `apply_gh_proxy(region)` 换回 `region` ⇒ `off` 档仍有候选，红；③ 删 `set_tuning` 的
/// `remove` ⇒ 换参数后交回旧引擎，红。gh-proxy 的端到端（schema 键 → 调优）等 M197 登记该键。
#[test]
fn the_setting_and_the_gh_proxy_override_reach_the_engine() {
    use super::super::types::{DownloadRequest, ResourceKind};
    use super::super::{config, RegionProfile};

    let dir = root("tune");
    // 镜像优先的档案：gh-proxy 只在这个模式下才生成候选。
    store_cached(
        &dir.join("region.json"),
        &RegionProfile::mirror_first(now_ms()),
    )
    .expect("地区档案");
    let req = DownloadRequest::new(
        ResourceKind::Other,
        "https://github.com/o/r/releases/download/v1/a.jar",
        dir.join("a.jar"),
    );
    let chain = |dir: &Path| -> Vec<String> {
        engine_for(dir)
            .plan(&req, 0)
            .into_iter()
            .map(|c| c.url)
            .collect()
    };
    let set = |c: Option<i64>, a: Option<i64>, g: &str| {
        set_tuning(&dir, DownloadTuning::from_settings(c, a, Some(g)))
    };

    set(Some(2), Some(1), "off");
    let engine = engine_for(&dir);
    assert_eq!(engine.concurrency_probe(), 2, "闸门必须真是 2 张许可");
    let off = chain(&dir);
    assert!(!off.iter().any(|u| u.contains("gh-proxy")), "{off:?}");

    set(Some(5), None, "https://gh.example/");
    let rebuilt = engine_for(&dir);
    assert!(!Arc::ptr_eq(&engine, &rebuilt), "参数变了必须换引擎");
    assert_eq!(rebuilt.concurrency_probe(), 5, "新闸门吃新值");
    let over = chain(&dir);
    assert!(
        over.iter().any(|u| u.starts_with("https://gh.example/")),
        "{over:?}"
    );

    // P2-1：`retry_limit = 0`（旧配置里真有）不许回落出厂 3。硬上限：塞 9999 也只开 64。
    set(Some(8), Some(0), "");
    let zero = engine_for(&dir);
    assert_eq!(zero.config().max_attempts_per_source, 1);
    assert_eq!(
        zero.attempts_for("official", ResourceKind::Other, now_ms()),
        1
    );
    let wild = DownloadTuning {
        max_concurrency: 9_999,
        ..Default::default()
    };
    set_tuning(&dir, wild);
    assert_eq!(
        engine_for(&dir).concurrency_probe(),
        config::MAX_CONCURRENCY
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 守卫（M553 r1 复审 P2-1）：**在飞的旧调优构造不许被插回登记处**。
///
/// 交错是**确定性**造出来的，不靠机器负载：装闸让 A 停在「读完旧调优、还没返回引擎」那一刻，主线程
/// 这时调 `set_tuning`（`publish` + 清登记项），再放行 A。
///
/// 抓得住（变异：`engine_for` 里那句 epoch 复核换回「无条件落位」，本用例红在第一句）：A 落位前在
/// 同一把锁里复核 `epoch`，发现这一格被改过 ⇒ 丢弃自己那份、重来 ⇒ 交出的是**新调优**的引擎。
/// 抓不住：`build` 里读调优的那句本身写错（那由 `the_setting_and_the_gh_proxy_override_reach_the_engine` 守）。
#[test]
fn a_build_in_flight_never_inserts_the_old_tuning() {
    let dir = root("race");
    // 旧调优：闸门 2。
    set_tuning(
        &dir,
        DownloadTuning::from_settings(Some(2), None, Some("off")),
    );
    super::test_hooks::arm_build_gate(&dir);
    let for_builder = dir.clone();
    let builder = std::thread::spawn(move || engine_for(&for_builder));
    assert!(
        super::test_hooks::wait_until_build_paused(std::time::Duration::from_secs(30)),
        "构造必须真的卡在闸上（否则这条用例什么也没证明）"
    );
    // A 已经读过旧调优、正卡在闸上：这时改设置。
    set_tuning(
        &dir,
        DownloadTuning::from_settings(Some(5), None, Some("off")),
    );
    super::test_hooks::release_build_gate();
    let in_flight = builder.join().expect("构造线程不该 panic");
    assert_eq!(
        in_flight.concurrency_probe(),
        5,
        "在飞的那次必须丢弃重来，不许把旧调优的引擎交出去"
    );
    assert_eq!(
        engine_for(&dir).concurrency_probe(),
        5,
        "登记处里必须是新调优的引擎"
    );
    std::fs::remove_dir_all(&dir).ok();
}
