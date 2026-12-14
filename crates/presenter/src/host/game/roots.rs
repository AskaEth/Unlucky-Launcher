//! 游戏根的发现与去重（M274 · 多来源 M647）：**判据委托给 core**（M718）。
//!
//! 比较键的规范化、「什么算同一个根」的已知取舍、配置根 → 官方根 → 规则②③的顺序与去重，
//! 全在 [`unlucky_core::game::roots`]。本模块只剩 presenter 自己的三件事：
//!
//! 1. 把 [`HostEnv`] 的候选根（`standard_game` + `discovered_games`）与用户额外根
//!    （`game.extra_roots`，M737）喂给 [`unlucky_core::game::roots::all_from_with_extra`]；
//! 2. 把 core 的 [`RootSource`] 翻成界面的 [`InstanceSource`]（DTO 里不出现 core 类型）；
//! 3. 测试用的目录链接构造器 `make_dir_link`。
//!
//! 为什么不留第二份：id 的哈希输入就是 [`key_of`]，CLI 的显式导入（`ull instances import`）
//! 与本模块必须算出同一个键。两份实现只要有一处规范化细节漂移（verbatim 前缀、尾斜杠、
//! 折小写），同一个物理根就会算出两个 id，同一个实例在列表里变成两条、导入的档案反查不回去。
//!
//! 规则②③的扫描（每层只看哪些目录、跳过什么）在 [`unlucky_core::game::roots::sibling_minecraft_roots`]
//! 的文档里；读失败写日志由 [`super::discovery`] 负责，core 保持纯计算。

use std::path::Path;

use unlucky_core::game::roots::{self as core_roots, RootCandidate, RootSource};
use unlucky_core::game::GameLayout;

use crate::dto::InstanceSource;

use super::super::env::HostEnv;

/// 一个被发现的游戏根（[`unlucky_core::game::roots::GameRoot`] 的 presenter 包装）。
///
/// `source` 记录它**从哪来**（M646）：配置根 / 官方启动器的标准位置 / 其它根。档案绑定、
/// 新建/安装版本都只对配置根有意义（我们**从不往官方根写东西**，见 M274 的只读纪律）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::host) struct GameRoot(pub(super) core_roots::GameRoot);

impl GameRoot {
    /// 这个根的布局（`versions/` / `libraries/` / `assets/` 都在它下面）。
    pub(in crate::host) fn game(&self) -> &GameLayout {
        self.0.game()
    }

    /// 规范化后的比较键（实例 id 的哈希输入之一，见 [`super::discovered::external_instance_id`]）。
    pub(in crate::host) fn key(&self) -> &str {
        self.0.key()
    }

    /// 这个根属于哪一类来源（M646；界面上的「来源」标签与筛选读它）。
    pub(in crate::host) fn source(&self) -> InstanceSource {
        source_of(self.0.source())
    }

    /// 是不是**当前配置**的那个根（`env.game`）。
    pub(in crate::host) fn configured(&self) -> bool {
        self.0.configured()
    }

    /// 根目录本身（显示用）。
    pub(in crate::host) fn path(&self) -> &Path {
        self.0.path()
    }
}

/// core 的根分类 → 界面的三档来源（M646 的唯一翻译点）。
///
/// 规则②③命中的两个 core 档与用户额外根（M737）都落 [`InstanceSource::Extra`]：界面只需要分清
/// 「配置根 / 官方那份 / 其它启动器的」，`Sibling`、`Portable` 与 `Extra` 的区别对用户没有意义。
fn source_of(source: RootSource) -> InstanceSource {
    match source {
        RootSource::Configured => InstanceSource::Configured,
        RootSource::Official => InstanceSource::Official,
        RootSource::Sibling | RootSource::Portable | RootSource::Extra => InstanceSource::Extra,
    }
}

/// 用户手写的额外根（`game.extra_roots`，M737）：**现读**设置文件，坏值逐条交给 core 丢掉。
///
/// 为什么每次发现都读一遍：设置页写完之后实例要**当拍**出现，而 `HostEnv` 的发现缓存只有
/// 内置规则②③（`rediscover` 也只在显式重扫时重建）。这一格是几十字节的读，不另造第二份缓存，
/// 也就不会出现「设置里删了、列表还留着」的陈旧态。
fn extra_roots(env: &HostEnv) -> Vec<std::path::PathBuf> {
    env.store()
        .doc()
        .effective(unlucky_core::setting::keys::game::KEY_EXTRA_ROOTS)
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(std::path::PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

/// 全部游戏根：**配置根永远第一位**，官方启动器的标准位置第二位，规则②③发现的其它根随后，
/// 用户额外根最后。
///
/// 顺序、`is_dir()` 复查与按 [`key_of`] 去重全在 [`core_roots::all_from_with_extra`]。这里只把
/// `HostEnv` 的两类候选转成 core 的 [`RootCandidate`]——`discovered_games` 只装了路径，
/// 不保留当初命中的规则，标成 [`core_roots::DiscoveryRule::Sibling`] 不影响分类结果
/// （两者都翻成 [`InstanceSource::Extra`]）。
pub(in crate::host) fn all(env: &HostEnv) -> Vec<GameRoot> {
    let candidates: Vec<RootCandidate> = env
        .discovered_games
        .iter()
        .map(|path| RootCandidate {
            path: path.clone(),
            rule: core_roots::DiscoveryRule::Sibling,
        })
        .collect();
    core_roots::all_from_with_extra(
        &env.game,
        env.standard_game.as_deref(),
        &candidates,
        &extra_roots(env),
    )
    .into_iter()
    .map(GameRoot)
    .collect()
}

/// 路径 → **比较键**（规范化规则与已知取舍见 [`unlucky_core::game::roots::key_of`] 的文档）。
///
/// 同一个物理目录的所有写法必须给同一个键；不同的目录必须给不同的键（大小写不敏感的平台除外，
/// 那里它们本来就是同一个目录）。
pub(in crate::host) fn key_of(path: &Path) -> String {
    core_roots::key_of(path)
}

/// 造一个目录链接：Windows 用 junction（无管理员权限也能建），Unix 用符号链接。造不出来返回 `false`。
///
/// 模块级而不是 `mod tests` 里，因为 [`super::tests_multiroot`] 的判据②也要造链接（M291）：两处
/// 各写一份一字不差的 `cmd /c mklink /J` 只是把同一个坑埋两遍，`child_quiet_guard` 也是一次抓两处。
/// 可见性只开到 `super`（`host::game`）——两个调用方都是它的直接子模块。
///
/// 走 [`unlucky_core::platform::child::quiet`]：本仓库的 exe 是 GUI 程序（PE Subsystem = 2），
/// spawn `cmd.exe` 这种控制台程序时 Windows 会新开一块控制台（桌面上「黑框闪一下」）。
/// 语义不变：只看退出码（`.status()`），不读输出，失败一律 `false`。
#[cfg(all(test, windows))]
pub(super) fn make_dir_link(link: &Path, target: &Path) -> bool {
    unlucky_core::platform::child::quiet("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(all(test, not(windows)))]
pub(super) fn make_dir_link(link: &Path, target: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("{tag}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("建临时目录");
        path
    }

    /// 斜杠方向 / 尾斜杠 / 大小写不影响比较键（`canonicalize` 之后三者本来就该相等）。
    #[test]
    fn key_ignores_separators_case_and_trailing_slash() {
        let root = temp_root("ull-roots-key");
        let nested = root.join("Minecraft/.minecraft");
        std::fs::create_dir_all(&nested).expect("建目录");
        let plain = key_of(&nested);
        assert_eq!(plain, key_of(&PathBuf::from(format!("{}/", plain))));
        let mixed = PathBuf::from(plain.replace('/', "\\"));
        assert_eq!(plain, key_of(&mixed), "反斜杠写法必须是同一个根");
        assert!(
            !plain.starts_with("//?/"),
            "verbatim 前缀没去掉，两种写法永远不相等：{plain}"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    /// **来源判据**（M646）：配置根 / 官方标准位置 / 两者都不是。
    ///
    /// 分类本身在 core（`all_from`）；这一层只钉「core 的四个来源怎么落到界面的三档」：
    /// 规则②③发现的两个档都是 `Extra`，**不许**冒充 `Official`。抓得住：`source_of`
    /// 退化成「不是配置根就是 Official」（第三方启动器的目录会被画成官方那份）。
    #[test]
    fn a_root_that_is_neither_configured_nor_official_is_extra() {
        assert_eq!(
            source_of(RootSource::Configured),
            InstanceSource::Configured,
            "配置根优先：即使它与官方位置同键也算我们自己的根"
        );
        assert_eq!(
            source_of(RootSource::Official),
            InstanceSource::Official,
            "官方标准位置必须是 Official"
        );
        assert_eq!(
            source_of(RootSource::Sibling),
            InstanceSource::Extra,
            "规则②命中的根必须落到 Extra（不许冒充 Official）"
        );
        assert_eq!(
            source_of(RootSource::Portable),
            InstanceSource::Extra,
            "规则③命中的根同样只能落 Extra"
        );
        assert_eq!(
            source_of(RootSource::Extra),
            InstanceSource::Extra,
            "用户额外根（M737）落 Extra"
        );
    }

    /// **端到端两根**（真临时目录）：配置根 + 官方位置 ⇒ `roots::all` 给两条且来源各对。
    #[test]
    fn all_marks_the_configured_and_official_roots() {
        use crate::dto::InstanceSource;
        use crate::host::env::HostEnv;
        let root = temp_root("ull-roots-source");
        let official = root.join("official").join(".minecraft");
        std::fs::create_dir_all(&official).expect("建官方根");
        let mut env = HostEnv::at_root(&root);
        env.standard_game = Some(official.clone());

        let roots = all(&env);
        assert_eq!(roots.len(), 2, "配置根 + 官方根：{roots:?}");
        assert_eq!(roots[0].source(), InstanceSource::Configured);
        assert!(roots[0].configured());
        assert_eq!(roots[1].source(), InstanceSource::Official);
        assert!(!roots[1].configured());
        assert_eq!(roots[1].path(), official.as_path());
        std::fs::remove_dir_all(&root).ok();
    }

    /// **去重判据**：`root_b` 是指向 `root_a` 的目录联接（junction）⇒ 两个写法是同一个根。
    ///
    /// 这一条是整个多根发现最容易假绿的地方：只比字面量时它必然「通过」两条，而用户看到同一批
    /// 实例列了两遍。Windows 上用 `mklink /J`（不需要管理员），其它平台用符号链接。
    #[test]
    fn junction_to_the_same_folder_is_one_root() {
        let root = temp_root("ull-roots-junction");
        // 逐段 `join`：`join("official/.minecraft")` 会留下正斜杠，而 `cmd` 把 `/` 当开关前缀，
        // `mklink` 于是报「无效语法」⇒ 这条用例一直走的是下面的「跳过」分支（M291 实测）。
        let target = root.join("official").join(".minecraft");
        std::fs::create_dir_all(target.join("versions")).expect("建目录");
        let link = root.join("linked");
        if !make_dir_link(&link, &target) {
            // 造不出链接就**不假绿**：这一条判据在没链接的盘上等于没验，如实标出来。
            eprintln!("跳过：这个环境造不出目录链接（{}）", link.display());
            std::fs::remove_dir_all(&root).ok();
            return;
        }
        assert_eq!(
            key_of(&target),
            key_of(&link),
            "联接与目标是同一个根：{} vs {}",
            key_of(&target),
            key_of(&link)
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
