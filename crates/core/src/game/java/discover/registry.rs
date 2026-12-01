//! `discover` 的「注册表」这一支：从 `HKLM` 里读出 JDK 的安装根。
//!
//! 两条来源，都按 64 位 + 32 位视图各查一遍（`reg query <键> /s /reg:64|32`）：
//!
//! | 键 | 值 | 谁写的 |
//! | --- | --- | --- |
//! | `HKLM\SOFTWARE\JavaSoft\JDK\*` | `JavaHome`（`REG_SZ`） | 老 Oracle 安装器；新发行版通常不写 |
//! | `HKLM\SOFTWARE\Microsoft\JDK\<ver>\<flavor>\MSI` | `Path`（`REG_SZ`） | Microsoft OpenJDK 的 MSI |
//!
//! 第二条是本模块存在的理由：MS JDK 装到**自定义目录**（不在 Program Files 下）时，
//! 扫目录那支看不见它，只有注册表知道它在哪。
//!
//! 键不存在是常态（本机实测 `JavaSoft\JDK` 就没有）→ 静默跳过，绝不报错。
//! 读注册表走真 `reg.exe`（Win10+ 恒定存在），但**解析与合并都是纯函数 + [`RegSource`]
//! 注入**：单测喂真实 `reg query` 的输出样本，不依赖本机到底装了什么。

use std::path::PathBuf;

use crate::platform::child::quiet;

/// 老 Oracle 安装器登记 `JavaHome` 的键。
const JAVASOFT_KEY: &str = r"HKLM\SOFTWARE\JavaSoft\JDK";

/// Microsoft OpenJDK 的 MSI 登记安装路径的键（`<ver>\<flavor>\MSI` 下面才是 `Path`）。
const MICROSOFT_KEY: &str = r"HKLM\SOFTWARE\Microsoft\JDK";

/// 注册表视图，两个都要试：32 位 JDK 的 MSI 只写 32 位视图。
const VIEWS: [&str; 2] = ["64", "32"];

/// 一次 `reg query /s` 的原始输出来源。
///
/// `None` 与「键不存在」同义——调用方一律当「这一支没有东西」，不区分「查不到」与「查不了」。
pub trait RegSource {
    /// 查 `key` 在 `view`（`"64"` / `"32"`）视图下的递归输出。
    fn key_output(&self, key: &str, view: &str) -> Option<String>;
}

/// 真 `reg.exe`（生产路径）。
pub struct ProcessReg;

impl RegSource for ProcessReg {
    fn key_output(&self, key: &str, view: &str) -> Option<String> {
        let output = quiet("reg")
            .args(["query", key, "/s", "/reg:"])
            .arg(view)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

/// 注册表里登记的 JDK 根目录（两条来源合并，稳定排序去重；查不到返回空）。
#[must_use]
pub fn registry_homes() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    registry_homes_from(&ProcessReg)
}

/// 同 [`registry_homes`]，但注册表可注入（测试喂假输出，不碰本机）。
#[must_use]
pub fn registry_homes_from(reg: &dyn RegSource) -> Vec<PathBuf> {
    let mut homes = query_views(reg, JAVASOFT_KEY, parse_java_home);
    homes.extend(query_views(reg, MICROSOFT_KEY, parse_msi_paths));
    homes.sort();
    homes.dedup();
    homes
}

/// 一个键在两个视图下各查一次，解析结果拼接（单个视图失败不影响另一个）。
fn query_views(reg: &dyn RegSource, key: &str, parse: fn(&str) -> Vec<PathBuf>) -> Vec<PathBuf> {
    let mut homes = Vec::new();
    for view in VIEWS {
        if let Some(output) = reg.key_output(key, view) {
            homes.extend(parse(&output));
        }
    }
    homes
}

/// 从 `reg query /s` 的输出里抠出 `JavaHome` 的值（纯函数，便于用真实输出做单测）。
#[must_use]
pub fn parse_java_home(output: &str) -> Vec<PathBuf> {
    output
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("JavaHome")?;
            let (_, value) = rest.split_once("REG_SZ")?;
            let home = value.trim();
            (!home.is_empty()).then(|| PathBuf::from(home))
        })
        .collect()
}

/// 末尾分隔符**纯文本**归一（`\` 只在 Windows 上是分隔符：借 `Path` 语义会让 Linux 得出另一条路径，M380）。
fn trim_trailing_separators(value: &str) -> &str {
    let trimmed = value.trim_end_matches(['\\', '/']);
    if trimmed.len() == 2 && trimmed.ends_with(':') {
        value
    } else {
        trimmed
    }
}

/// 从 `reg query /s` 的输出里抠出 MS JDK 的 `Path` 值。
///
/// 判据是**当前键的最后一段叫 `MSI`**（大小写不限），不是数层数——`<ver>\<flavor>\MSI`
/// 是标准层深，而安装器版本不同时会多一层（`<flavor>\x64\MSI`）或某一层为空，
/// 只要键尾还是 `MSI` 就照收。同层里别的值（`Main`/`EnvironmentPath` 这些 `REG_DWORD`）
/// 以及非 `MSI` 键下的 `Path` 都不认。
///
/// 值里的末尾分隔符在这一层就归一（安装器写不写 `\` 都有）⇒ 同一个 home 的两种写法在**任何平台**上都是同一个 `PathBuf`。
#[must_use]
pub fn parse_msi_paths(output: &str) -> Vec<PathBuf> {
    let mut in_msi = false;
    let mut paths = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("HKEY_") {
            in_msi = trimmed
                .rsplit('\\')
                .next()
                .is_some_and(|last| last.eq_ignore_ascii_case("MSI"));
            continue;
        }
        if !in_msi {
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("Path") else {
            continue;
        };
        // 值名得整段叫 `Path`（`PathFoo REG_SZ ...` 不算）：名、类型、数据之间是空白。
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((_, value)) = rest.split_once("REG_SZ") else {
            continue;
        };
        let path = trim_trailing_separators(value.trim());
        if !path.is_empty() {
            paths.push(PathBuf::from(path));
        }
    }
    paths
}

#[cfg(test)]
mod tests;
