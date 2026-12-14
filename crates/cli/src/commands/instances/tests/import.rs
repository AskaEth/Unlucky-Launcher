//! [`super`] 的路径推导单测：`versions/<id>` 直接推根 + 版本；游戏根不猜版本。

use std::path::Path;

use super::resolve_source;

/// `versions/<id>` ⇒ 根是 `versions` 的父目录，版本从目录名推出（`--version` 可省）。
///
/// 抓得住：把 `<id>` 当成根（游戏根会变成 `.../versions/1.20.4`，随后 core 报版本不存在）；
/// 把根推成 `.../versions`（同一个症状）。抓不住：路径里 `versions` 大小写不同（Windows 上
/// 是同一个目录；判据按字面量，见 core 的 `key_of` 负责规范化——这里只决定「哪一段是版本」）。
#[test]
fn a_version_directory_derives_root_and_version() {
    let (game, version) =
        resolve_source(Path::new("/d/hmcl/.minecraft/versions/1.20.4"), None).expect("推导");
    assert_eq!(version, "1.20.4");
    assert_eq!(game.root(), Path::new("/d/hmcl/.minecraft"));

    let (game, version) = resolve_source(
        Path::new("/d/hmcl/.minecraft/versions/1.20.4"),
        Some("1.20.4"),
    )
    .expect("一致的 --version 可以省");
    assert_eq!(version, "1.20.4");
    assert_eq!(game.root(), Path::new("/d/hmcl/.minecraft"));
}

/// 游戏根**不猜**版本：没给 `--version` 就是用法错误（退出码 1，`code = usage`）。
///
/// 抓得住：从游戏根里随便挑一个版本（猜错会给用户登错实例）。抓不住：用户在 `--version`
/// 里写了一个不存在的版本（那是命令期 `adopt_version_not_found`，e2e 覆盖）。
#[test]
fn a_game_root_requires_an_explicit_version() {
    let error =
        resolve_source(Path::new("/d/hmcl/.minecraft"), None).expect_err("必须要求 --version");
    assert_eq!(error.code(), "usage");
    assert!(error.message().contains("--version"), "{}", error.message());

    let (game, version) = resolve_source(Path::new("/d/hmcl/.minecraft"), Some("1.20.4"))
        .expect("给了 --version 就能导入游戏根");
    assert_eq!(version, "1.20.4");
    assert_eq!(game.root(), Path::new("/d/hmcl/.minecraft"));
}

/// `--version` 与路径推出的版本不一致 ⇒ 用法错误，不静默选一边。
#[test]
fn a_conflicting_version_is_a_usage_error() {
    let error = resolve_source(
        Path::new("/d/hmcl/.minecraft/versions/1.20.4"),
        Some("1.20.1"),
    )
    .expect_err("不一致必须报错");
    assert_eq!(error.code(), "usage");
    assert!(error.message().contains("1.20.1"), "{}", error.message());
    assert!(error.message().contains("1.20.4"), "{}", error.message());
}
