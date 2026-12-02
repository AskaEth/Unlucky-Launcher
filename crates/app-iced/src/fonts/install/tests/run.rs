//! M641：构造之后的「显式步骤」怎么被执行（假件，一次网络都不发）。
//!
//! 从 `install/tests.rs` 拆出来只为守 400 行硬线；判据与「抓得住/抓不住」都跟着搬过来。

use std::cell::RefCell;

use unlucky_i18n::font::{CjkFont, FetchError, Source, Strategy, NOTO_SANS_SC};

use super::super::run::{execute, Ports};
use super::super::worker;
use super::*;
use crate::fonts::cdn::CdnFetcher;

/// 一份**合法但极小**的 sfnt 头（28 B：魔数 + numTables=1 + 表目录）。
///
/// 只为了走通 `core::download::font` 的缓存复验（sha256 + 魔数），**不是**可渲染的字体。
/// 缓存路径只认 sha256 前 16 位，所以这份内容的哈希钉在 [`TEST_FONT`] 里。
const TEST_FONT_BYTES: [u8; 28] = [
    0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// 测试专用的字体 pin（URL 不可达：缓存命中的用例一旦联网就会红）。
static TEST_FONT: CjkFont = CjkFont {
    family: "ULL Test Font",
    license: "OFL-1.1",
    weights: &[400],
    source: Source::Pinned {
        urls: &["https://example.invalid/ull-test.ttf"],
        sha256: "ddeebbfd7f349c363d8b15bd41aa3993ba5509be61e6868baeb749a7b807f3e2",
        bytes: 28,
    },
};

/// 一个临时缓存根（每个用例一份，用完删）。
fn temp_root(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ull-font-{label}-{}-{}",
        std::process::id(),
        std::panic::Location::caller().line()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("临时缓存根");
    dir
}

/// 记录 `publish` 收到的状态（断言「状态可见」）。
type Published = std::rc::Rc<RefCell<Vec<CjkInstall>>>;

fn recorder() -> (Published, impl Fn(CjkInstall)) {
    let seen = std::rc::Rc::new(RefCell::new(Vec::new()));
    let sink = std::rc::Rc::clone(&seen);
    (seen, move |state: CjkInstall| sink.borrow_mut().push(state))
}

/// 判据②：**需要字体时这一步真的交给执行者**，且「只改状态」那条路把状态 publish 出去。
///
/// 抓得住：①`execute` 的 `Start` 臂退回成「什么都不做」（下载不可达）；②`Apply` 臂忘了
/// publish（设置页那一行永远停在「尚未判定」）；③执行前就去建下载器（`open` 只在 `Start`
/// 臂调用——出图通道那一条由 `the_screenshot_channel_skips_the_step_before_any_io` 另守）。
/// 抓不住：真线程里 `fetch → 哈希 → 注册` 的行为（那是 `core::download::font` 与
/// `register_into_font_system` 的事；本用例的下载器是假的，`spawn` 也是记录器）。
#[test]
fn a_missing_font_reaches_the_executor_and_an_apply_is_published() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let root = temp_root("spawn");
    let calls = AtomicUsize::new(0);
    let open = |font: &'static CjkFont| CdnFetcher::new(font, root.clone());
    let register = |_bytes: Vec<u8>| Ok("Never".to_owned());
    let spawn = |_font: &'static CjkFont, _fetcher: CdnFetcher| {
        calls.fetch_add(1, Ordering::SeqCst);
    };
    let (published, publish) = recorder();
    let ports = Ports {
        open: &open,
        register: &register,
        spawn: &spawn,
        publish: &publish,
    };

    let _ = execute(Strategy::NeedsDownload(&NOTO_SANS_SC), false, &ports);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "需要字体时必须把执行交给 spawn"
    );

    // 不需要下载的那一路：只改状态，而且**要让用户看得见**。
    let state = execute(Strategy::System { family: "SimSun" }, false, &ports);
    assert_eq!(
        state,
        CjkInstall::System {
            family: "SimSun".to_owned()
        }
    );
    assert_eq!(
        published.borrow().last().cloned(),
        Some(state),
        "状态必须经过 publish（设置页那一行读的是它）"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1, "只改状态的路不许起线程");

    let _ = std::fs::remove_dir_all(&root);
}

/// 判据③（M641 r1 P2-3）：**已核验的缓存 ⇒ 就地注册、不 spawn 线程**，而且状态先写
/// `Downloading` 再写 `Ready{from_cache:true}`。
///
/// 抓得住：
/// - 把 `cached_verified` 那一支删掉／改回只看 `has_cached` 就 spawn —— 命中也会起下载线程；
/// - **把 `publish(Downloading)` 删掉或挪到注册之后** —— 下面那条顺序断言当场红（这是 r1 要的
///   变异点：用户会在整段注册期间看到旧状态）；
/// - 把 `from_cache` 写死成 `false`（用户会以为每次启动都在重新下载）；
/// - 注册器没被喂到真实字节。
///
/// 抓不住：真 iced 字体系统里注册之后出字的样子（这里注册器是记录器）；也抓不住真机缓存
/// 文件的大小/哈希（内容是我们造的 28 B sfnt 头）。
#[test]
fn a_cached_font_is_registered_inline_without_spawning_a_thread() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let root = temp_root("cached");
    let probe = CdnFetcher::new(&TEST_FONT, root.clone()).expect("测试 pin 应自洽");
    let path = probe.cache_file();
    std::fs::create_dir_all(path.parent().expect("缓存文件有父目录")).expect("缓存目录");
    std::fs::write(&path, TEST_FONT_BYTES).expect("写缓存");

    let registered = std::rc::Rc::new(RefCell::new(Vec::new()));
    let sink = std::rc::Rc::clone(&registered);
    let open = |_font: &'static CjkFont| CdnFetcher::new(&TEST_FONT, root.clone());
    let register = move |bytes: Vec<u8>| {
        sink.borrow_mut().push(bytes.len());
        Ok("ULL Test Font".to_owned())
    };
    let spawns = AtomicUsize::new(0);
    let spawn = |_font: &'static CjkFont, _fetcher: CdnFetcher| {
        spawns.fetch_add(1, Ordering::SeqCst);
    };
    let (published, publish) = recorder();
    let ports = Ports {
        open: &open,
        register: &register,
        spawn: &spawn,
        publish: &publish,
    };

    let state = execute(Strategy::NeedsDownload(&TEST_FONT), false, &ports);
    assert_eq!(
        state,
        CjkInstall::Ready {
            family: "ULL Test Font".to_owned(),
            from_cache: true
        }
    );
    assert_eq!(spawns.load(Ordering::SeqCst), 0, "缓存命中不许起下载线程");
    assert_eq!(*registered.borrow(), vec![TEST_FONT_BYTES.len()]);
    assert_eq!(
        *published.borrow(),
        vec![
            CjkInstall::Downloading {
                bytes: TEST_FONT_BYTES.len() as u64
            },
            state
        ],
        "命中路径必须**先**写 Downloading（锁内）再写终态（锁外）：否则用户看不到「正在获取」"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// M641 r1 P2-3：**坏缓存不走就地注册**（`has_cached` 说在、`cached_verified` 核验不过），而是
/// 交给下载线程；`Downloading` 仍然先写出去（用户看得见接下来的重下）。
///
/// 抓得住：①把 `cached_verified` 换成 `has_cached` 当判据（坏缓存会在执行器线程上同步重下
/// 16.9 MiB，且注册器会收到不是字体的字节）；②`Downloading` 只在 `start_with` 里写、执行者
/// 自己不写（并发 Task 与「坏缓存核验期间」都没有可见状态）。
/// 抓不住：下载线程真的删掉坏缓存并重下（那是 `core::download::font` 的自愈；本用例的 spawn 是
/// 记录器，`register` 只记账）。
#[test]
fn a_broken_cache_takes_the_thread_lane_with_a_visible_downloading_state() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let root = temp_root("broken-cache");
    let probe = CdnFetcher::new(&TEST_FONT, root.clone()).expect("测试 pin 应自洽");
    let path = probe.cache_file();
    std::fs::create_dir_all(path.parent().expect("缓存文件有父目录")).expect("缓存目录");
    // 长度/魔数都不对：`has_cached()` 为真，`cached_verified()` 为假。
    std::fs::write(&path, [0xde, 0xad, 0xbe, 0xef]).expect("写坏缓存");

    let registered = AtomicUsize::new(0);
    let open = |_font: &'static CjkFont| CdnFetcher::new(&TEST_FONT, root.clone());
    let register = |_bytes: Vec<u8>| {
        registered.fetch_add(1, Ordering::SeqCst);
        Ok("Should not happen".to_owned())
    };
    let spawns = AtomicUsize::new(0);
    let spawn = |_font: &'static CjkFont, _fetcher: CdnFetcher| {
        spawns.fetch_add(1, Ordering::SeqCst);
    };
    let (published, publish) = recorder();
    let ports = Ports {
        open: &open,
        register: &register,
        spawn: &spawn,
        publish: &publish,
    };

    let _ = execute(Strategy::NeedsDownload(&TEST_FONT), false, &ports);
    assert_eq!(spawns.load(Ordering::SeqCst), 1, "坏缓存必须交给下载线程");
    assert_eq!(
        registered.load(Ordering::SeqCst),
        0,
        "坏缓存不许就地注册（那会把非字体字节喂给 iced）"
    );
    assert_eq!(
        *published.borrow(),
        vec![CjkInstall::Downloading {
            bytes: TEST_FONT_BYTES.len() as u64
        }],
        "进线程之前就要写 Downloading：坏缓存的自愈重下同样要可见"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// M641 r1 P2-2：`start_with` 之前的那一句「先落 `Downloading`」本身要被钉住。
///
/// 抓得住：删掉/挪走 [`worker::mark_downloading`] 里的 `publish(Downloading)` —— 记录器收到空
/// 序列，本用例当场红（此前 `spawn` 记录器只数调用次数，删掉那句全套仍绿）。
/// 抓不住：真正写进程级状态槽的那一行（生产里是 `start_with` 传的 `&update`）——同一句被
/// 记录器版本覆盖；全局槽的写法由 `app/update/clock.rs` 的快照比对与 `font/tests.rs` 的
/// 「切语言后不是 Downloading」断言间接守着。
#[test]
fn marking_a_download_publishes_the_visible_state_without_spawning() {
    let root = temp_root("mark-downloading");
    let fetcher = CdnFetcher::new(&NOTO_SANS_SC, root).expect("内置 pin 应自洽");
    let (published, publish) = recorder();

    worker::mark_downloading(&NOTO_SANS_SC, &fetcher, &publish);

    assert_eq!(
        *published.borrow(),
        vec![CjkInstall::Downloading { bytes: 17_772_300 }],
        "用户看到的「正在获取中文字体…（16.9 MB）」就是这一句写出来的"
    );
}

/// 出图通道回归：`offline` 的 `Skip` 走到执行者这一步时**一个端口都不碰**。
///
/// 抓得住：把 `plan_with_offline` 的 `offline` 臂删掉（出图时真的建下载器 / 起线程 /
/// 改状态）；也抓得住 `execute` 给 `Skip` 加了副作用。
/// 抓不住：真出图进程有没有发请求（那要跑 `--screenshot`；`set_offline(true)` 的接线由
/// `construct.rs` 的首屏路径与这条判据共同守着）。
#[test]
fn the_screenshot_channel_skips_the_step_before_any_io() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let calls = AtomicUsize::new(0);
    let open = |_font: &'static CjkFont| -> Result<CdnFetcher, FetchError> {
        calls.fetch_add(1, Ordering::SeqCst);
        panic!("出图通道不许建下载器")
    };
    let register = |_bytes: Vec<u8>| {
        calls.fetch_add(1, Ordering::SeqCst);
        Ok("Never".to_owned())
    };
    let spawn = |_font: &'static CjkFont, _fetcher: CdnFetcher| {
        calls.fetch_add(1, Ordering::SeqCst);
    };
    let (published, publish) = recorder();
    let ports = Ports {
        open: &open,
        register: &register,
        spawn: &spawn,
        publish: &publish,
    };

    let _ = execute(Strategy::NeedsDownload(&NOTO_SANS_SC), true, &ports);
    assert_eq!(calls.load(Ordering::SeqCst), 0, "Skip 不许碰任何端口");
    assert!(published.borrow().is_empty(), "Skip 不许改状态");
}
