//! CLI 人读输出取哪一份文案：用的 key 与 GUI 同一套，**语言按进程环境探测**（M658 / CLI-2）。
//!
//! 探测本身不在本文件重写：走 [`unlucky_i18n::lang`] 的 [`detect_env`]（`LC_ALL` > `LC_MESSAGES` >
//! `LANG`，空串按未设置；`zh*` → 中文，其余 → 英文）。这正是 GUI `font::cjk_for` 用的
//! `EnvLocale` 那一档。**没有 `LANG` / `LC_ALL` 时退回英文**，并在 stderr 打一行说明——否则
//! 用户会以为「这台机器是中文环境，怎么冒出英文」而找不到原因。
//!
//! ## 两处仍然没有接
//!
//! - `ui.language` 显式值（GUI 的第一级）：CLI 的目录是进程级静态量，读它需要先解析数据根，
//!   而 `--help` / `--version` 这类命令根本不解析。留给设置层接线，不在本轮；
//! - Windows 注册表（GUI 的 `app-iced::platform::locale`）：那条路要 spawn `reg.exe`，CLI 不碰
//!   外部进程（`i18n` 的零依赖纪律）。所以 Windows 上通常落到「未设置 → 英文 + 一行说明」。
//!
//! ## 测试为什么固定中文
//!
//! 既有用例钉的是**中文文案的字节**（`wording` / `rollback` / `java list` 的来源列）。
//! 目录在测试构建里固定 [`Lang::ZhCn`]，探测本身由本文件末尾的三档用例直接断言
//! （zh / en / 未设），不让「跑测试那台机器的 locale」决定断言结果。
//!
//! 本模块只放**两处以上共用**的东西：`pack import` 的处理器汇总行与 `java list` 的来源列
//! 说的是同一件事实（这份 Java 是哪来的），所以取文案的映射只有一份。只有 `pack` 自己用的
//! 映射仍留在 `pack/lines.rs`。

use std::sync::LazyLock;

use unlucky_core::game::java::JavaOrigin;
#[cfg(not(test))]
use unlucky_i18n::lang::detect_env;
use unlucky_i18n::lang::{Detection, ORIGIN_DEFAULT};
use unlucky_i18n::{Catalog, Key, Lang};

/// CLI 人读输出用的目录。
///
/// 生产：进程环境探测（见模块文档）；一个 locale 源都没有 → 英文。
/// 测试：固定中文（既有断言钉的是中文文案的字节）。
pub(crate) static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    #[cfg(test)]
    {
        Catalog::of(Lang::ZhCn)
    }
    #[cfg(not(test))]
    {
        Catalog::of(detected_lang())
    }
});

/// 生产路径：探测一次并解释「为什么是英文」。
#[cfg(not(test))]
fn detected_lang() -> Lang {
    let detection = detect_env();
    if let Some(note) = missing_locale_note(&detection) {
        eprintln!("{note}");
    }
    detection.lang
}

/// 一个 locale 源都没取到时的说明行（`None` = 环境里有值，不必解释）。
///
/// 只在 `origin == default` 时给话：`LANG=en_US.UTF-8` 也是英文，但那是用户自己声明的，
/// 不该再教育一遍。
#[must_use]
pub(crate) fn missing_locale_note(detection: &Detection) -> Option<String> {
    (detection.origin == ORIGIN_DEFAULT).then(|| {
        "提示：未探测到 LANG/LC_ALL，CLI 人读文案按英文取（`LANG=zh_CN.UTF-8` 可指定中文）。"
            .to_string()
    })
}

/// Java 来源 → 目录 key。**穷尽匹配**：core 的 `JavaOrigin` 多一档来源，这里编译不过。
///
/// 五条各说一件不同的事（实例指定的 / 启动器装的 / 环境变量指的 / 系统路径上找到的 / 系统默认
/// 装的），措辞在 `crates/i18n/src/catalog/pack_java.rs`（M325，逐条审过）；`--json` 的
/// `source` / `java_origin` 仍印稳定 id（脚本要它）。
const fn java_origin_key(origin: JavaOrigin) -> Key {
    match origin {
        JavaOrigin::Instance => Key::PackProcessorJavaFromInstance,
        JavaOrigin::Managed => Key::PackProcessorJavaFromLauncher,
        JavaOrigin::JavaHome => Key::PackProcessorJavaFromEnvVar,
        JavaOrigin::Path => Key::PackProcessorJavaFromPath,
        JavaOrigin::System => Key::PackProcessorJavaFromSystem,
    }
}

/// Java 来源 → 人读那一句（`pack import` 的处理器汇总行与 `java list` 的来源列共用）。
///
/// 两处落点共用同一个穷尽匹配，所以以后 core 多一档来源是**两边一起编译不过**，
/// 不会像分头写 match 那样漏出一侧、把一个 slug 放回用户眼前。
pub(crate) fn java_origin_text(origin: JavaOrigin) -> &'static str {
    CATALOG.text(java_origin_key(origin))
}

#[cfg(test)]
mod tests {
    use unlucky_i18n::lang::{detect, LocaleSource};

    use super::*;

    struct Fixed(Option<&'static str>);

    impl LocaleSource for Fixed {
        fn locale(&self) -> Option<String> {
            self.0.map(str::to_owned)
        }
    }

    /// 三档里的一档：探测结论 + 目录里那句 Java 来源。
    fn language_for(locale: Option<&'static str>) -> (Lang, &'static str, Option<String>) {
        let detection = detect(&Fixed(locale));
        let catalog = Catalog::of(detection.lang);
        (
            detection.lang,
            catalog.text(Key::PackProcessorJavaFromLauncher),
            missing_locale_note(&detection),
        )
    }

    /// zh：`zh_CN.UTF-8` → 中文目录（不是只看 `Lang`，要看到那句人话）。
    #[test]
    fn zh_locale_renders_the_chinese_catalog() {
        let (lang, text, note) = language_for(Some("zh_CN.UTF-8"));
        assert_eq!(lang, Lang::ZhCn);
        assert_eq!(text, "启动器自己装的");
        assert!(note.is_none(), "有 locale 值就不该再解释");
    }

    /// en：`en_US.UTF-8` → 英文目录（同一 key 的英文那一句）。
    #[test]
    fn en_locale_renders_the_english_catalog() {
        let (lang, text, note) = language_for(Some("en_US.UTF-8"));
        assert_eq!(lang, Lang::En);
        assert_eq!(text, "installed by the launcher");
        assert!(note.is_none(), "英文是用户自己声明的，不该提示");
    }

    /// 未设：一个变量都没有 → 英文 + 一行可解释的说明（含两个变量名）。
    #[test]
    fn missing_locale_falls_back_to_english_and_explains_why() {
        let (lang, text, note) = language_for(None);
        assert_eq!(lang, Lang::En);
        assert_eq!(text, "installed by the launcher");
        let note = note.expect("未设置 locale 时必须留一行说明");
        assert!(note.contains("LANG"), "{note}");
        assert!(note.contains("LC_ALL"), "{note}");
        assert!(note.contains("zh_CN"), "要给出可照抄的中文写法：{note}");
    }
}
