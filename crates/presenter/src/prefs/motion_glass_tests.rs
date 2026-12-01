//! [`super::motion_glass`] 的用例：出厂值同源、往返（= 重启）、单键写入不碰别人、坏值回落。
//!
//! 口径与 `ui_keys_tests.rs` 一致：**往返用例**才是「已落盘」的判据——写入 → 新建一份桥（= 重启）
//! → 读回仍是新值，且 `launcher.json` 里真的出现这个键。

use super::{keys, MotionGlass};
use crate::settings_bridge::SettingsBridge;

/// 一份**本次运行唯一**的临时配置目录，`Drop` 时无条件删掉（panic 展开也走 `Drop`）。
///
/// **M497 为什么换掉 `ull-m466-{pid}-{label}`**：那个名字只在「同一进程内不同用例」之间隔离，
/// 跨运行只靠 pid 区分；而 pid 会被复用（本机 20 轮里撞了 2 轮），且旧目录不删 ⇒ 上一次运行
/// 写下的 `launcher.json` 原样留在原地，里面的值正好**等于**本用例要写的值。于是
/// `SettingsBridge::persist_ui_key`（`prefs/ui_keys.rs:265`）把「盘上已经是这个值」判成
/// `Edit::Unchanged` 返回 `false`，「第一次写必须真的落盘」就成了**假红**——判据没松，
/// 是前置条件被上一次运行的残留污染了。
///
/// 现在三重隔离 + 收尾清理，缺一不可：
/// - **pid**：同一台机器上多个测试二进制并行时互不干扰；
/// - **进程内原子计数**：同一二进制里同 label 的用例（或将来有人复制一份）也不撞；
/// - **纳秒**：连「pid 与计数都重演」的极端情形也不撞。
///
/// 清理是**根因**那一半：唯一名字保证「不会读到别人的旧值」，`Drop` 保证「不会留下自己的旧值」
/// ——只做前者的话，`%TEMP%` 还会继续堆 pid 目录（M497 开工实测：`%TEMP%` 下已积 **551 个**
/// `ull-m466-*` 残留目录），只做后者的话，并行跑同一份用例的两次运行仍会互删。名字前缀用
/// `ull-m497-` 以便和旧残留区分。
struct TempConfigDir {
    dir: std::path::PathBuf,
}

impl TempConfigDir {
    fn new(label: &str) -> Self {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "ull-m497-{}-{seq}-{nanos}-{label}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        Self { dir }
    }

    /// 这份目录里的 `launcher.json`（**不存在**：新目录刚建出来是空的，这正是「第一次写」的前提）。
    fn config(&self) -> std::path::PathBuf {
        self.dir.join("launcher.json")
    }
}

impl Drop for TempConfigDir {
    fn drop(&mut self) {
        // 清不掉（被别的进程占用 / 权限）不该让用例红：判据在断言里，不在这里。
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// **出厂值只有一处真相**：`MotionGlass::default()` 与 core 的 schema 登记项逐项相同，且默认值
/// **过自己的校验**。
///
/// 抓得住：有人只改 schema 的默认值（或只改 `Default`）——两边分叉 ⇒ 首帧与 `ull config set` 说的
/// 不是一个值，本条红。
/// 抓不住：默认值**该不该**是这个（那是实测结论，写在 core 常量文档里）。
#[test]
fn the_defaults_are_the_schema_defaults() {
    let schema = unlucky_core::setting::keys::launcher_schema();
    let factory = MotionGlass::default();
    for (key, want) in [
        (keys::BG_BLUR, factory.bg_blur),
        (keys::PAGE_SPRING, factory.page_spring),
        (keys::DECOR_BLOBS, factory.decor_blobs),
    ] {
        let spec = schema
            .spec(key)
            .unwrap_or_else(|| panic!("{key} 没进 launcher schema"));
        assert_eq!(
            spec.default,
            serde_json::Value::from(want),
            "{key} 的 schema 出厂值与 `MotionGlass::default()` 分叉"
        );
        assert!(
            spec.kind.check(&spec.default).is_ok(),
            "{key} 的出厂值必须过自己的校验"
        );
    }
}

/// **M466 判据 ①（决策本体）**：两个开关的出厂值就是**这一版决定的开**。
///
/// 这条用例里刻意**写字面量**（而不是再引一次常量）：它守的不是「两处一致」（那是上一条），而是
/// 「那个决定没有被悄悄改掉」。改了常量就得连着改这一行，并在提交信息里说明依据（release 档的启动
/// 代价实测见 `DevDocs/artifacts/m466/README.md`）。
///
/// 抓得住：把 `DEFAULT_BG_BLUR` / `DEFAULT_PAGE_SPRING` 任一个翻成 `false` ⇒ 本条红。
/// 抓不住：默认值该不该是「开」——那是实测结论，不是算术。
#[test]
fn the_factory_is_on_for_every_switch() {
    let factory = MotionGlass::default();
    assert!(factory.bg_blur, "M466 的决定：预模糊默认开（可关）");
    assert!(
        factory.page_spring,
        "M466 的决定：页面进场弹簧默认开（可关）"
    );
    assert!(
        factory.decor_blobs,
        "M603 的决定：背景修饰色块默认开（可关）"
    );
}

/// **重启后保持**：写入 → 新建一份桥（= 重启）→ 读回仍是新值，且文件里真的出现了这两个键。
///
/// 抓得住：写入口只改内存（`store.set` 后没 `save`）、或读入口根本没看文档（永远回出厂值）。
/// 抓不住：GUI 那一头有没有真的调写入口（那由 `app-iced` 的接线用例守）。
#[test]
fn every_switch_round_trips_through_a_restart() {
    let tmp = TempConfigDir::new("round-trip");
    let path = tmp.config();

    let mut writer = SettingsBridge::with_path(&path);
    assert!(writer.persist_bg_blur(false), "第一次写必须真的落盘");
    assert!(writer.persist_page_spring(false), "第一次写必须真的落盘");
    assert!(writer.persist_decor_blobs(false), "第一次写必须真的落盘");
    // 值没变 ⇒ 不产生写盘（M174 的幂等口径）
    assert!(!writer.persist_bg_blur(false), "同一个值不该再写一次");

    let reader = SettingsBridge::with_path(&path);
    let after = reader.load_motion_glass();
    assert!(!after.bg_blur, "重启后 `appearance.bg_blur` 必须还是关");
    assert!(
        !after.page_spring,
        "重启后 `ui.motion.page_spring` 必须还是关"
    );
    assert!(
        !after.decor_blobs,
        "重启后 `appearance.decor_blobs` 必须还是关（M603：拨了就落盘）"
    );

    let text = std::fs::read_to_string(&path).expect("读配置");
    assert!(text.contains("bg_blur"), "文件里没有 bg_blur：{text}");
    assert!(
        text.contains("page_spring"),
        "文件里没有 page_spring：{text}"
    );
    assert!(
        text.contains("decor_blobs"),
        "文件里没有 decor_blobs：{text}"
    );
}

/// **单键写入不碰别人**：先写别人的键（`ui.instances.tile_size`），再拨这两个开关中的一个，
/// 前者的值必须原样留在盘上。
///
/// 抓得住：有人图省事改用 `persist_ui_keys(UiKeys { .. })`（四键的合并值）——那个入口会把
/// `tile_size` 抹回 `medium`，本条红（与 M455 `view_mode.rs` 的守卫同一条口径）。
#[test]
fn writing_one_switch_leaves_the_other_keys_alone() {
    let tmp = TempConfigDir::new("single-key");
    let path = tmp.config();

    let mut writer = SettingsBridge::with_path(&path);
    writer.persist_ui_keys(&crate::prefs::UiKeys {
        ai_collapsed: false,
        tile_size: crate::prefs::TileSize::Large,
        instance_view: crate::prefs::InstanceView::List,
        download_category: crate::dto::VersionCategory::Snapshot,
    });
    assert!(writer.persist_bg_blur(true));

    let reader = SettingsBridge::with_path(&path);
    let ui = reader.load_ui_keys();
    assert_eq!(
        ui.tile_size,
        crate::prefs::TileSize::Large,
        "拨 bg_blur 把别人的键抹回出厂了"
    );
    assert_eq!(ui.instance_view, crate::prefs::InstanceView::List);
    assert_eq!(ui.download_category, crate::dto::VersionCategory::Snapshot);
    assert!(reader.load_motion_glass().bg_blur);
}

/// **坏值回落**：被手改成非布尔 / 相关键被删 ⇒ 出厂值，不 panic。
///
/// 抓得住：读侧直接 `as_bool().unwrap()`（坏配置会让启动 panic——那是「手改配置就开不了机」）。
#[test]
fn a_hand_edited_value_falls_back_to_the_factory() {
    let tmp = TempConfigDir::new("bad-value");
    let path = tmp.config();
    std::fs::write(&path, r#"{"appearance":{"bg_blur":"on"}}"#).expect("写坏配置");

    let bridge = SettingsBridge::with_path(&path);
    let loaded = bridge.load_motion_glass();
    assert_eq!(
        loaded.bg_blur,
        MotionGlass::default().bg_blur,
        "非布尔值必须回落到出厂值"
    );
    assert_eq!(
        loaded.page_spring,
        MotionGlass::default().page_spring,
        "缺键必须回落到出厂值"
    );
}

/// 内存态桥（数据根解析不出来）→ 出厂值，不 panic、不写盘。
#[test]
fn a_memory_only_bridge_reports_the_factory() {
    let bridge = SettingsBridge::memory_only();
    assert_eq!(bridge.load_motion_glass(), MotionGlass::default());
    assert!(bridge.path().is_none());
}
