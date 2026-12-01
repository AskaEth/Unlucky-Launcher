//! M647：规则③（exe 便携根）与**生产接线**（`at_data_root`）的用例。
//!
//! 从 `tests_discovery.rs` 拆出只为守 400 行硬线；共享夹具在
//! `tests_discovery::{temp, mkdir}`（同一份临时目录命名与建目录判据）。
//!
//! | 用例 | 抓得住什么 | 抓不住什么 |
//! |---|---|---|
//! | [`the_exe_portable_root_is_discovered_on_its_own`] | 规则③：配置根在别处时，exe 目录的 `.minecraft` 仍被单独找出 | exe 路径拿不到（`current_exe` 失败）时的降级（就是没有规则③） |
//! | [`at_root_turns_discovery_off_even_when_siblings_exist`] | 截图/用例通道即使旁边真有别的启动器也不列（发现结果被清空） | 扫描本身是否发生（只读、结果不可见） |
//! | [`at_data_root_wires_discovery_into_the_environment`] | **生产接线**：`at_data_root` 真的把发现装进 `discovered_games`，`roots::all` 出 Configured + Extra | `HostEnv::resolve` 那条（同一 `from_data`，未单独起进程） |
//! | [`a_missing_parent_is_not_an_error`] | 全新 custom / 便携根父目录不存在时静默跳过（不记日志、不因此写盘） | 真实 `record` 的建目录路径（错误为空就不会走到） |

use std::path::Path;

use crate::dto::InstanceSource;

use super::tests_discovery::{mkdir, temp};
use super::*;

// ------------------------------------------------- 规则③：exe 目录的便携 `.minecraft`

#[test]
fn the_exe_portable_root_is_discovered_on_its_own() {
    let root = temp::Root::new("ull-m647-exe");
    let configured = root.0.join("data").join(".minecraft");
    let exe = root.0.join("portable");
    mkdir(&configured);
    mkdir(&exe.join(".minecraft"));

    let finding = super::discovery::collect(&configured, Some(&exe));
    assert!(
        finding
            .roots
            .iter()
            .any(|path| roots::key_of(path) == roots::key_of(&exe.join(".minecraft"))),
        "规则③没找到 exe 目录的 `.minecraft`：{:?}",
        finding.roots
    );
}

/// `at_root` 是截图/用例通道：即使父目录里真的躺着别的启动器，也必须一个都不列。
#[test]
fn at_root_turns_discovery_off_even_when_siblings_exist() {
    let root = temp::Root::new("ull-m647-atroot");
    mkdir(&root.0.join(".minecraft"));
    mkdir(&root.0.join("HMCL").join(".minecraft"));
    let env = HostEnv::at_root(&root.0);
    assert!(
        env.discovered_games.is_empty(),
        "at_root 必须清空发现结果：{:?}",
        env.discovered_games
    );
    assert_eq!(roots::all(&env).len(), 1, "只许配置根");
}

/// **生产接线（P2-2）**：`at_data_root`（`--data-dir` 与 `HostEnv::resolve` 那条）必须带上
/// `from_data` 的发现结果，且**不做** `at_root` 的清空。
///
/// 变异证明：删掉 `env.rs::from_data` 里 `discovered_games = discovery::discover(...)` 那两行
/// （改成 `Vec::new()`）⇒ 下面的 `discovered_games` 断言先红；把 `at_data_root` 换成 `at_root`
/// 也会红同一句。
#[test]
fn at_data_root_wires_discovery_into_the_environment() {
    let root = temp::Root::new("ull-m647-wired");
    let configured = root.0.join(".minecraft");
    let hmcl = root.0.join("HMCL").join(".minecraft");
    mkdir(&configured);
    mkdir(&hmcl);

    // 生产通道是 `at_data_root`，不是会清空发现的 `at_root`。
    let env = HostEnv::at_data_root(&root.0);
    assert!(
        env.discovered_games
            .iter()
            .any(|path| roots::key_of(path) == roots::key_of(&hmcl)),
        "`at_data_root` 没把规则②的发现装进环境（from_data 的接线断了？）：{:?}",
        env.discovered_games
    );

    let roots = roots::all(&env);
    assert_eq!(roots[0].source(), InstanceSource::Configured);
    assert_eq!(roots[0].path(), configured.as_path());
    let extra = roots
        .iter()
        .find(|root| roots::key_of(root.path()) == roots::key_of(&hmcl))
        .unwrap_or_else(|| panic!("列表里没有 HMCL 根：{roots:?}"));
    assert_eq!(
        extra.source(),
        InstanceSource::Extra,
        "同级发现的根是 Extra"
    );
    // 开发机可能装着官方启动器（`standard_game` 存在且是目录）：`at_data_root` 不清它，
    // 也不清发现。清单 = 配置根 + (官方根) + HMCL。
    let expected = 2 + usize::from(env.standard_game.as_deref().is_some_and(Path::is_dir));
    assert_eq!(roots.len(), expected, "配置根 + 官方根 + HMCL：{roots:?}");
}

/// 全新 custom / 便携根第一次构造时父目录还不存在：**不是错误**，不许记日志（更不许因此写盘）。
#[test]
fn a_missing_parent_is_not_an_error() {
    let root = temp::Root::new("ull-m647-missing-parent");
    let game_home = root.0.join("not-created-yet").join(".minecraft");
    let finding = super::discovery::collect(&game_home, None);
    assert!(
        finding.errors.is_empty(),
        "父目录不存在是常态，不是错误：{:?}",
        finding.errors
    );
    assert!(finding.roots.is_empty());
}
