//! 游戏根的发现与去重（M274 · 多来源 M647）：**当前配置的根** + **官方启动器的标准位置** +
//! **规则②③发现的其它启动器根**。
//!
//! 用户原话：「其他第三方启动器甚至能自动读到官方启动器的版本和存档」。官方启动器用的是
//! `%APPDATA%\.minecraft` / `~/Library/Application Support/minecraft` / `~/.minecraft`，
//! 而便携模式下的 ULL 用的是 `<exe>/.minecraft`——**两个根，不是一回事**。M647 再补两条只读
//! 发现规则（见 [`super::discovery`]）：配置根同级目录里的 `.minecraft`、exe 目录的 `.minecraft`。
//!
//! # 只有一件事不是显然的：什么算「同一个根」
//!
//! 同一个目录可以有四种写法：大小写不同、`\` 与 `/` 混用、8.3 短名（`PROGRA~1`）、
//! 符号链接 / 目录联接（Windows 的 junction）。按字面量比较会让**同一批实例列两遍**，
//! 所以判据落在 [`key_of`] 的**规范化真实路径**上：
//!
//! 1. `canonicalize`（Windows 上是 `GetFinalPathNameByHandle`：短名展开成长名，联接解析到目标）；
//! 2. `\` → `/`；
//! 3. **去掉 `\\?\` 前缀**——Windows 的 `canonicalize` 一律返回 verbatim 形式（`\\?\C:\…`），
//!    不去掉的话「同一路径的两种写法」永远不相等（这是个已知坑，用例
//!    `junction_to_the_same_folder_is_one_root` 钉住）；
//! 4. Windows / macOS 折成小写。
//!
//! # 已知取舍（这是**我们**的选择，不是文件系统性质）
//!
//! 第 4 步折小写是为了让 `C:\Mc` 与 `c:\mc`（Windows 上同一个目录）算同一个根。代价在 macOS：
//! **APFS 可以按卷选择区分大小写**，那种卷上 `/a` 与 `/A` 是两个真实不同的目录，折小写会把它们
//! 并成一个键 ⇒ 第二个根（官方位置）被**静默跳过**（不报错、不列它的实例）。触发条件只有
//! 「用户在区分大小写的 APFS 卷上，且两个根只差大小写」——那种布局几乎不可能是真实安装，
//! 所以接受这个代价：宁可漏一个根，也不要把同一批实例列两遍（后者是更常见的错）。
//!
//! 另外三条边界（都不是缺陷，记在这里免得下次重新推一遍）：
//! - `\\?\UNC\server\share` 剥前缀后成 `unc/server/share`：仍然**唯一**、不会误合并，
//!   只是丢了 UNC 语义（键只用于相等比较，不再当路径用）；
//! - `\\?\C:\` 去掉尾斜杠之后是 `c:`：与 `c:/foo` 这类前缀不相同，不会撞；
//! - Linux 的 `/`：去尾斜杠会得到空串，有兜底写回 `"/"`。
//!
//! `canonicalize` 失败（根还不存在）时退化成「字面量归一」：`\`→`/`、去尾斜杠、折小写。
//! 尚不存在的目录没有短名/链接可解析，这一步够用；代价是那个目录**创建之后**键可能变一次
//! （短名 → 长名、大小写归到真实名字），于是该根下已发现的实例 id 会变一次。
//!
//! # 只读
//!
//! 本模块只 `is_dir()` / `canonicalize()`（规则②③的 `read_dir` / `metadata` 在
//! [`super::discovery`]）：不建目录、不写一个字节。官方启动器那个根上尤其要紧
//! ——那是**别人的**目录。（唯一的例外是 `#[cfg(test)]` 的 [`make_dir_link`]：它只在用例自己的
//! 临时目录里造链接，不属于任何产品路径。）

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use unlucky_core::game::GameLayout;

use crate::dto::InstanceSource;

use super::super::env::HostEnv;

/// 一个被发现的游戏根。
///
/// `source` 记录它**从哪来**（M646）：配置根 / 官方启动器的标准位置 / 其它根。档案绑定、
/// 新建/安装版本都只对配置根有意义（我们**从不往官方根写东西**，见 M274 的只读纪律）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::host) struct GameRoot {
    key: String,
    game: GameLayout,
    source: InstanceSource,
}

impl GameRoot {
    /// 这个根的布局（`versions/` / `libraries/` / `assets/` 都在它下面）。
    pub(in crate::host) fn game(&self) -> &GameLayout {
        &self.game
    }

    /// 规范化后的比较键（实例 id 的哈希输入之一，见 [`super::discovered::external_instance_id`]）。
    pub(in crate::host) fn key(&self) -> &str {
        &self.key
    }

    /// 这个根属于哪一类来源（M646；界面上的「来源」标签与筛选读它）。
    pub(in crate::host) fn source(&self) -> InstanceSource {
        self.source
    }

    /// 是不是**当前配置**的那个根（`env.game`）。
    pub(in crate::host) fn configured(&self) -> bool {
        self.source == InstanceSource::Configured
    }

    /// 根目录本身（显示用）。
    pub(in crate::host) fn path(&self) -> &Path {
        self.game.root()
    }
}

/// 一个根属于哪一类来源（M646 的唯一判据）。
///
/// `configured` 是「这是 `env.game`」；`official` 是官方标准位置的比较键。两者都不是 ⇒
/// [`InstanceSource::Extra`]——规则②③发现的「其它启动器目录」都落这一档。判据只看**规范化
/// 比较键**，不看它来自哪条发现规则：同一个物理目录被两条规则同时命中时，去重后仍算同一个根。
fn source_of(configured: bool, key: &str, official: Option<&str>) -> InstanceSource {
    if configured {
        InstanceSource::Configured
    } else if official == Some(key) {
        InstanceSource::Official
    } else {
        InstanceSource::Extra
    }
}

/// 全部游戏根：**配置根永远第一位**，官方启动器的标准位置第二位，规则②③发现的其它根随后。
///
/// 不存在的根一律不列（「没装 / 没这个目录」不该在列表上留一个空根——那是「这里本来就没有」，
/// 与「有个空目录」是两件事）。三个来源合流后按 [`key_of`] 的**规范化真实路径**去重：
/// 同一个物理目录被两条规则命中（或与配置 / 官方根重合）时只留最先出现的那一条，
/// 因此 ②③ 不会把同一批实例列两遍。
pub(in crate::host) fn all(env: &HostEnv) -> Vec<GameRoot> {
    let mut roots = vec![GameRoot {
        key: key_of(env.game.root()),
        game: env.game.clone(),
        source: InstanceSource::Configured,
    }];
    let official = env.standard_game.as_deref().map(key_of);
    let mut seen: BTreeSet<String> = roots.iter().map(|root| root.key.clone()).collect();
    // 官方根在前、发现的额外根在后：同一条路径被两者同时命中时归 Official（先到先得），
    // 这正是分类想要的——规则②③命中的官方目录仍是「官方那份」。
    for candidate in env.standard_game.iter().chain(env.discovered_games.iter()) {
        if !candidate.is_dir() {
            continue;
        }
        let key = key_of(candidate);
        // 同一个物理目录（符号链接 / 目录联接 / 大小写 / 短名）⇒ 只留先出现的那一条。
        if !seen.insert(key.clone()) {
            continue;
        }
        let source = source_of(false, &key, official.as_deref());
        roots.push(GameRoot {
            key,
            game: GameLayout::new(candidate.clone()),
            source,
        });
    }
    roots
}

/// 路径 → **比较键**（判据的完整理由见模块文档）。
///
/// 同一个物理目录的所有写法必须给同一个键；不同的目录必须给不同的键（大小写不敏感的平台除外，
/// 那里它们本来就是同一个目录）。
pub(in crate::host) fn key_of(path: &Path) -> String {
    let resolved: PathBuf = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = resolved.to_string_lossy().replace('\\', "/");
    // verbatim 前缀（`\\?\C:\…` 在上一步已经变成 `//?/C:/…`）：不去掉就与普通写法永不相等。
    // UNC 会因此变成 `unc/server/share`（仍唯一，见模块文档的「已知取舍」）。
    let text = text
        .strip_prefix("//?/")
        .or_else(|| text.strip_prefix("//./"))
        .unwrap_or(text.as_str());
    let text = text.trim_end_matches('/');
    let text = if text.is_empty() { "/" } else { text };
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text.to_string()
    }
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
    /// `Extra` 的分类判据在这一层单独钉死（M647 起规则②③让它端到端可达，见
    /// `tests_discovery`）：喂一个既不是配置根也不是官方键的根 ⇒ `Extra`。抓得住：`source_of`
    /// 退化成「configured ? Configured : Official」（官方标签会冒充到别的目录头上）。
    #[test]
    fn a_root_that_is_neither_configured_nor_official_is_extra() {
        use crate::dto::InstanceSource;
        assert_eq!(
            source_of(true, "c:/ull/.minecraft", Some("c:/ull/.minecraft")),
            InstanceSource::Configured,
            "配置根优先：即使它与官方位置同键也算我们自己的根"
        );
        assert_eq!(
            source_of(
                false,
                "c:/users/me/appdata/.minecraft",
                Some("c:/users/me/appdata/.minecraft")
            ),
            InstanceSource::Official,
            "官方标准位置必须是 Official"
        );
        assert_eq!(
            source_of(
                false,
                "d:/hmcl/.minecraft",
                Some("c:/users/me/appdata/.minecraft")
            ),
            InstanceSource::Extra,
            "既不是配置根也不是官方键的根必须落到 Extra（不许冒充 Official）"
        );
        assert_eq!(
            source_of(false, "d:/hmcl/.minecraft", None),
            InstanceSource::Extra,
            "没有官方候选根时，非配置根也只能是 Extra"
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
