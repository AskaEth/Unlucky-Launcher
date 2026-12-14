//! CLI 文案语言探测（M658 / CLI-2）的**进程级**验收。
//!
//! 三档都走真 `ull` 子进程（`CARGO_BIN_EXE_ull`）+ 独立环境：
//! **未设 locale → 英文 + 一行说明 / `zh_CN.UTF-8` → 中文 / `en_US.UTF-8` → 英文**。
//!
//! 为什么必须是子进程：探测读的是**进程环境**，而 cargo 测试并行跑同一个进程；`env::set_var`
//! 会污染同进程其它用例（也与本仓「别让测试互相踩环境」的既有做法冲突）。子进程各自带一份
//! 环境，天然隔离。
//!
//! 为什么用 `pack import`：它的「结果：…」一行**必然**读目录（`PackStatus*`），
//! 不依赖本机装没装 Java / 有没有网络（最小 MultiMC 目录、`--no-register`、全部离线）。

use std::path::{Path, PathBuf};
use std::process::Command;

/// 一次性临时目录（与其它 CLI 测试同款；Drop 清理）。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "ull-language-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 写文件（自动建父目录）。
fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("建目录");
    }
    std::fs::write(path, bytes).expect("写文件");
}

/// 最小 MultiMC / Prism 实例目录（不声明加载器 ⇒ 导入不会联网）。
fn multimc_instance(root: &Path) -> PathBuf {
    let instance = root.join("mmc");
    write_file(
        &instance.join("mmc-pack.json"),
        br#"{"formatVersion": 1, "components": [
            {"uid": "net.minecraft", "version": "1.20.1"}]}"#,
    );
    write_file(
        &instance.join("instance.cfg"),
        b"InstanceType=OneSix\nname=language probe\n",
    );
    write_file(&instance.join(".minecraft/mods/a.jar"), b"jar bytes");
    instance
}

/// 语言档：`None` = 三个 locale 变量都不设。
#[derive(Clone, Copy)]
enum Locale {
    Unset,
    Zh,
    En,
}

impl Locale {
    const fn tag(self) -> &'static str {
        match self {
            Self::Unset => "unset",
            Self::Zh => "zh",
            Self::En => "en",
        }
    }
}

/// 在**独立进程**里跑一次 `ull pack import`，只给这一次调用钉 locale。
fn run_pack_import(locale: Locale) -> (i32, String, String) {
    let temp = TempDir::new(locale.tag());
    let pack = multimc_instance(temp.path());
    let target = temp.path().join("target");
    let mut command = Command::new(env!("CARGO_BIN_EXE_ull"));
    command
        .arg("pack")
        .arg("import")
        .arg(&pack)
        .arg("--target")
        .arg(&target)
        .arg("--no-register")
        .arg("--data-dir")
        .arg(temp.path())
        // 先把三个变量都摘掉，再按档位放回 `LC_ALL`（POSIX 优先级最高）。
        .env_remove("LANG")
        .env_remove("LC_ALL")
        .env_remove("LC_MESSAGES");
    match locale {
        Locale::Unset => {}
        Locale::Zh => {
            command.env("LC_ALL", "zh_CN.UTF-8");
        }
        Locale::En => {
            command.env("LC_ALL", "en_US.UTF-8");
        }
    }
    let output = command.output().expect("起 ull 子进程");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// 未设 `LANG` / `LC_ALL`：退回英文，并在 stderr **只打一行**说明（含两个变量名与可照抄的写法）。
#[test]
fn no_locale_falls_back_to_english_and_prints_one_note() {
    let (code, stdout, stderr) = run_pack_import(Locale::Unset);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    assert!(
        stdout.contains("结果：Imported"),
        "未设 locale 时目录应给英文：{stdout}"
    );
    assert!(!stdout.contains("结果：已导入"), "{stdout}");
    assert_eq!(
        stderr.matches("未探测到 LANG/LC_ALL").count(),
        1,
        "说明行只能有一次：{stderr}"
    );
    assert!(stderr.contains("LANG=zh_CN.UTF-8"), "{stderr}");
}

/// `LC_ALL=zh_CN.UTF-8`：同一份目录给中文，且不再打「未设 locale」说明。
#[test]
fn zh_locale_selects_the_chinese_catalog_without_the_note() {
    let (code, stdout, stderr) = run_pack_import(Locale::Zh);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    assert!(stdout.contains("结果：已导入"), "{stdout}");
    assert!(!stdout.contains("结果：Imported"), "{stdout}");
    assert!(!stderr.contains("未探测到 LANG/LC_ALL"), "{stderr}");
}

/// `LC_ALL=en_US.UTF-8`：英文是用户自己声明的，给英文但**不**解释（说明只属于「未设置」）。
#[test]
fn en_locale_keeps_english_without_the_note() {
    let (code, stdout, stderr) = run_pack_import(Locale::En);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    assert!(stdout.contains("结果：Imported"), "{stdout}");
    assert!(!stderr.contains("未探测到 LANG/LC_ALL"), "{stderr}");
}
