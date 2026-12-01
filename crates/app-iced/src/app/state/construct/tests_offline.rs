//! M641 判据①：构造 App（正常模式，非 screenshot）**一次网络都不发、一条线程都不起**。
//!
//! 从 `construct.rs` 拆出来只为守 400 行硬线；判据与「换进程」的理由跟着搬过来。

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::cli::Options;
use crate::theme::Families;

use super::App;

/// 字体族（构造参数；与 `app/tests.rs` 同值）。
const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// **M641 判据①**：构造 App（正常模式，非 screenshot）**一次网络都不发、一条线程都不起**。
///
/// 债务台账 P18 的原症状：`Options::default()` ⇒ `set_offline(false)` ⇒ 构造里
/// `log_cjk` → `cjk_for` → `after_probe` → `worker::start` 真去拉 16.9 MiB。这条用例把
/// 「构造期」钉成零网络：需要下载的那一路**状态槽不动**、`start_with` 的调用计数不动。
/// （零网络的那几路——英文 / 系统已有 / 探测不出——仍会在探测这一拍落状态，那是出图可复现性
/// （D30）要的，见 `fonts::install::apply_probe`。）
///
/// ## 为什么换进程
///
/// 尺子（`fonts::set_test_faces` / `install::status` / `install::spawn_attempts`）都是**进程级**
/// 的：同一棵 test binary 里并行用例会抢（M262 修 ubuntu CI 红时的原话）。子进程里槽的初值就是
/// `Unknown`，没有谁跟它抢，判据因此是确定性的。
///
/// 抓得住：把 `fonts::cjk_for` 里的发起加回去（`install::prepare(report.strategy)`）——
/// 子进程里状态从 `Unknown` 变成 `Downloading` / `Failed`（或 `spawn_attempts` 从 0 变 1），
/// **在构造返回之前**就红。
/// 抓不住：`Task` 真的被执行时会不会联网（单测不跑 iced 执行器；执行体由
/// `fonts/install/tests/run.rs` 用假件守）；也抓不住别处（非构造路径）的隐式联网。
#[test]
fn constructing_the_app_starts_no_font_download() {
    if std::env::var_os(CONSTRUCT_CHILD_ENV).is_some() {
        construction_starts_no_download();
        return;
    }
    rerun_construct_in_own_process();
}

/// 子进程标记（防递归）。
const CONSTRUCT_CHILD_ENV: &str = "ULL_CONSTRUCT_OFFLINE_CHILD";

/// 判据本体（只在没有并行用例抢全局尺子的进程里跑）。
fn construction_starts_no_download() {
    use unlucky_i18n::font::{Strategy, NOTO_SANS_SC};

    use crate::fonts::install;

    // 一台「中文 + 只有拉丁族」的机器：没有这张假脸表，开发机（装了中文字体）走不到 Start。
    crate::fonts::set_test_faces(Some(&["Segoe UI", "Consolas"]));

    let dir = std::env::temp_dir().join(format!("ull-m641-construct-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("config")).expect("临时目录");
    let path = dir.join("config/launcher.json");
    let _ = std::fs::remove_file(&path);
    assert!(
        SettingsBridge::with_path(&path).persist_ui_language(Some("zh_cn")),
        "手选中文要能落盘"
    );

    let before = install::status();
    let attempts_before = install::spawn_attempts();
    let app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(MockBackend::new()),
        SettingsBridge::with_path(&path),
    );
    assert!(!app.has_screenshot(), "这条用例是正常模式（非 screenshot）");
    assert_eq!(
        install::status(),
        before,
        "构造 App 在需要下载这一路不许写状态槽（写 = 发起过下载）"
    );
    assert_eq!(
        install::spawn_attempts(),
        attempts_before,
        "构造 App 不许起字体下载线程"
    );

    // 敏感度：同一张脸表 + zh_cn 必须真的判出 needs-download，否则上面两条是假绿。
    let report = crate::fonts::cjk_for(Some("zh_cn"));
    assert_eq!(
        report.strategy,
        Strategy::NeedsDownload(&NOTO_SANS_SC),
        "这张脸表必须判出「需要下载」"
    );
    assert_eq!(
        install::status(),
        before,
        "cjk_for 在需要下载这一路只许探测（Start 留给显式步骤）"
    );
    assert_eq!(
        install::spawn_attempts(),
        attempts_before,
        "cjk_for 不许起线程"
    );

    // 零网络那几路仍要在探测这一拍落状态（D30：出图第 3 帧不能随机器快慢漂）。
    let english = crate::fonts::cjk_for(Some("en_us"));
    assert_eq!(english.strategy, Strategy::NotNeeded);
    assert_eq!(
        install::status(),
        install::CjkInstall::NotNeeded,
        "英文环境要在探测这一拍落成 NotNeeded（零网络）"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// 用 `current_exe()` 把本 test binary 再起一次，只跑
/// [`constructing_the_app_starts_no_font_download`]（照 `fonts/tests.rs` 的既有做法）。
fn rerun_construct_in_own_process() {
    let exe = std::env::current_exe().expect("取本 test binary 的路径");
    let name = "app::state::construct::tests_offline::constructing_the_app_starts_no_font_download";
    let output = unlucky_core::platform::child::quiet(&exe)
        .args(["--exact", "--nocapture", "--test-threads=1", name])
        .env(CONSTRUCT_CHILD_ENV, "1")
        // `ULL_LANG` 会压过配置里的 `zh_cn`（LangState::boot 的第一级）；截图钉子会替换状态读数。
        .env_remove(crate::ui::lang::LANG_ENV)
        .env_remove(crate::fonts::install::CAPTURE_ENV)
        .output()
        .unwrap_or_else(|error| panic!("起不了隔离子进程 {}：{error}", exe.display()));

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "隔离子进程里的判据红了（退出码 {:?}）\n--- stdout ---\n{stdout}\n--- stderr ---\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("1 passed"),
        "子进程里必须**真**跑了一条用例（`--exact` 名字对不上会 0 passed 退出 0，那是假绿）：\n{stdout}"
    );
}
