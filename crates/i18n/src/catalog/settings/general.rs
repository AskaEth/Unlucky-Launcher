//! 设置页「General」分组文案：语言（Theme / Startup page / Close button 的 key 还没建）。
//!
//! 域文件的形状见 [`crate::catalog`] 的「域装配」一节。

macro_rules! settings_general_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 设置
            SettingsLanguage => ("Language", "界面语言"),
            SettingsLanguageHint => (
                "Switches the interface language. Chinese text needs a Chinese font.",
                "切换界面语言。显示中文需要中文字体。"
            ),
            // ── 日志文件夹（M188：用户投诉「找不到崩溃日志」的直接落点）
            SettingsLogsFolder => ("Log folder", "日志文件夹"),
            SettingsLogsFolderHint => (
                "What explains a crash lives here: the launcher's own runtime log (launcher.log, rolled over at 1 MiB with one old copy kept) and one jsonl per game session under logs/game/. Sessions from older versions (data/agent/sessions) are still read, not moved.",
                "解释一次崩溃要看的东西都在这：启动器自己的运行日志（launcher.log，满 1 MiB 滚动一次、只留一份旧档）与每次游戏会话的 jsonl（logs/game/）。旧版本留下的会话（data/agent/sessions）仍然读得出来，不会被搬动。"
            ),
            SettingsLogsCopy => ("Copy path", "复制路径"),
            SettingsLogsUnknown => (
                "Data directory not resolved — restart the launcher from its own folder",
                "数据根没解析出来——从启动器所在目录重新启动试试"
            ),
            // ── M479：「数据目录」分组的行文案（原本是 presenter 快照里的 `data` 组）。
            //
            // **M488 起这批 key 的消费者是自绘页**：设置页「通用」组自己画了一节「数据目录」
            // （`pages/settings/general/data.rs`），走 `SettingStore` 直读直写，**不**接
            // `SettingGroupView` 快照。
            //
            // **M520**：presenter 那半边（`host/settings/data.rs` 的 `data` 组生产者）已删——它没有
            // 任何渲染器，只有退役的 Slint 树画过。所以这 9 条 key 今天**只有一个**消费者，就是上面
            // 那个自绘页；别因为「presenter 的码表里没有它们」以为它们是死键。
            //
            // 为什么落在本文件（General）而不是新建 `data.rs`：新建域要往 `catalog.rs`（398 行）的
            // 装配链里加一行，那条禁令在任务书上；而「通用」这一段就是数据目录 / 语言 / 日志同属的
            // 那一栏，放这里语义也站得住。
            SettingsDataRowTitle => ("Data folder", "数据目录"),
            SettingsDataRowModeLabel => ("Storage mode", "存储模式"),
            SettingsDataRowModeHint => (
                "Portable (next to the launcher) / standard (system app data) / custom",
                "便携（运行目录）/ 标准（系统应用数据目录）/ 自定义"
            ),
            SettingsDataRowCustomRootLabel => ("Custom root folder", "自定义根目录"),
            SettingsDataRowCustomRootHint => (
                "Only used in custom mode (absolute path)",
                "只在「自定义」模式生效（绝对路径）"
            ),
            // 这两行是**只读行**：它们的「说明」就是值本身（路径，数据不是散文）⇒ 只挂标题 key，
            // 值继续走 `description` / `value_text`（M479 的口径：会说话的值走 args，路径是数据）。
            SettingsDataRowLauncherHomeLabel => ("Launcher data folder", "启动器数据目录"),
            SettingsDataRowGameHomeLabel => ("Game folder", "游戏目录"),
            SettingsDataRowEffectiveModeLabel => ("Mode in effect", "生效模式"),
            SettingsDataRowEffectiveModeHint => (
                "{mode} (changing the data root needs a launcher restart)",
                "{mode}（改数据根需重启启动器）"
            ),
            // ── M488：上面那 9 条从「没有渲染器」变成**真的画出来了**（设置页「通用」→ 数据目录一节）。
            //
            // 以下 11 条是那一节**自己**才要的：三档选项名、输入框占位符、保存回执与被拒原因。
            // M479 那批 key 是行模型（标题 / 说明），这一批是控件与回执，两者不重叠。
            //
            // **保存 / 未保存 / 「未保存：{reason}」/ 三条 SkipReason 这几句故意复用
            // `SettingsJava*` 那几条**：它们说的是同一个文件层面的同一件事，M479 已把「两个页面共用
            // 一套 skip 文案」定成口径（见 `java.rs` 里那一块注释），各抄一份迟早说两种话。
            SettingsDataModePortable => ("Portable", "便携"),
            SettingsDataModeStandard => ("Standard", "标准"),
            SettingsDataModeCustom => ("Custom", "自定义"),
            SettingsDataRootPlaceholder => ("D:\\ULL-data", "例：D:\\ULL-data"),
            SettingsDataSavedRestart => (
                "Saved. The new data folder takes effect on the next launch — this window keeps using the current one.",
                "已保存。新的数据目录下次启动才生效——这个窗口仍旧用当前目录。"
            ),
            // M488 复审 P2-1：换根之后**旧目录里的东西不会跟过去**。没有这一句，用户下次启动看到
            // 一个空数据根，会以为实例与账号丢了（它们仍在 `{old}` 里；`dir_migration` 今天没有
            // 产品调用点，接上它是独立 mission）。`{old}` 是本进程解析出来的启动器数据目录。
            SettingsDataSavedOldRoot => (
                "Instances and other settings are not moved: they stay in {old}.",
                "旧目录里的实例与其它配置不会自动搬过去，仍旧在 {old}。"
            ),
            SettingsDataUnsaved => ("There are unsaved changes.", "有未保存的改动。"),
            // 四条拒绝原因各说一件事：用户照着改就能过（不说「非法路径」这种等于没说的话）。
            SettingsDataReasonRootEmpty => (
                "custom mode needs a root folder",
                "custom 模式要填一个根目录"
            ),
            SettingsDataReasonRootRelative => (
                "the root folder must be an absolute path",
                "根目录必须写成绝对路径"
            ),
            SettingsDataReasonRootMissing => (
                "nothing exists at that path",
                "那个路径上什么都没有"
            ),
            SettingsDataReasonRootNotDir => (
                "that path is a file, not a folder",
                "那个路径是个文件，不是目录"
            ),
            SettingsDataNoStorage => (
                "This run has no settings file, so the data folder cannot be changed here.",
                "这一次运行没有可用的设置文件，所以这里改不了数据目录。"
            ),
            // ── M490：「把旧目录的资料搬过来」那一块（19 条）。
            //
            // 上一段那条 `SettingsDataSavedOldRoot`（「旧目录里的实例与其它配置不会自动搬过去」）
            // 是**警告**，这 19 条是它的**下一步动作**：出计划（只读）→ 用户确认 → 复制 → 收据。
            // 每一句都说清「旧根怎么样了」——那是用户唯一真正关心的事；收据四行里「失败多少」
            // 那一句即使恒为 0 也照样写（全有全无 ⇒ 0 也是结论，不是废话）。
            SettingsDataMigrateTitle => ("Move the old folder's data", "把旧目录的资料搬过来"),
            SettingsDataMigrateHint => (
                "A new data folder starts out empty. This copies the old folder's contents into it and leaves the old folder exactly as it is — nothing runs until you ask.",
                "新的数据目录一开始是空的。这里把旧目录里的内容复制过去，旧目录原样保留——你不点就不跑。"
            ),
            SettingsDataMigrateNeedsSave => (
                "Change and save a different data folder first: until the launcher would start on another folder there is nothing to move.",
                "先把上面的数据目录改到别处并保存：在启动器下次会落到另一个目录之前，没东西可搬。"
            ),
            SettingsDataMigrateCheck => ("Check what would be copied", "看一下要复制什么"),
            SettingsDataMigratePlanFrom => ("From: {path}", "从：{path}"),
            SettingsDataMigratePlanTo => ("To: {path}", "到：{path}"),
            SettingsDataMigratePlanSummary => (
                "{files} files · {size} · folders: {folders}",
                "{files} 个文件 · {size} · 分区：{folders}"
            ),
            SettingsDataMigratePlanSkipped => (
                "{skipped} entries will not be copied (links and special files).",
                "{skipped} 个条目不会被复制（符号链接与特殊文件）。"
            ),
            SettingsDataMigrateRun => ("Copy these files", "复制这些文件"),
            SettingsDataMigrateCancel => ("Cancel", "取消"),
            SettingsDataMigrateUnresolved => (
                "The data folders cannot be resolved, so there is nothing to copy from or to.",
                "数据根没解析出来，所以没有可复制的来源与目标。"
            ),
            SettingsDataMigrateSameRoot => (
                "The new data folder is the same as the current one — nothing to move.",
                "新的数据目录与当前那个是同一个——没东西可搬。"
            ),
            SettingsDataMigrateRefused => (
                "Nothing was copied: the folders changed since the check (the new folder is no longer empty, or the old one is gone). Check again.",
                "什么都没复制：检查之后目录变了（新目录不再是空的，或者旧目录不见了）。再检查一次。"
            ),
            SettingsDataMigrateRunning => (
                "Copying {files} files… the window stays usable; the receipt appears here when it finishes.",
                "正在复制 {files} 个文件…这个窗口照常可用，复制完在这里出收据。"
            ),
            // r2 复审 P2-1：这两句的 `{path}` 是**旧根**的游戏目录（存档真的在那里），下一句才是
            // 新根那一半。写成新根等于给用户一个具体但错的落点（他去看，是空的）。
            SettingsDataMigrateGameHome => (
                "The game folder (saves and mods) is not copied — your worlds stay at {path}.",
                "游戏目录（存档与模组）不搬——存档仍在 {path}。"
            ),
            SettingsDataMigrateGameHomeNew => (
                "The game folder under the new root ({path}) will be empty after the switch.",
                "新根下的游戏目录（{path}）在切换后是空的。"
            ),
            SettingsDataMigrateDoneGameHome => (
                "The game folder (saves, mods) was not touched — your worlds are still at {path}.",
                "游戏目录（存档、模组）没有动过——存档仍在 {path}。"
            ),
            SettingsDataMigrateDone => (
                "Copied {files} files ({size}) to {to}. The old folder is untouched.",
                "已复制 {files} 个文件（{size}）到 {to}。旧目录原样保留。"
            ),
            SettingsDataMigrateDoneFailed => (
                "Failed: {failed} files. This step is all-or-nothing: on any failure the copies are removed again.",
                "失败：{failed} 个文件。这一步是全有全无：任何一步失败都会把复制出来的副本撤掉。"
            ),
            SettingsDataMigrateDoneRecords => (
                "Receipt: {receipt}. Old-folder pointer: {pointer}.",
                "收据：{receipt}。旧目录指针：{pointer}。"
            ),
            SettingsDataMigrateDoneRestart => (
                "The new folder is used from the next launch — this window keeps using the old one.",
                "新的数据目录下次启动才生效——这个窗口仍旧用旧的。"
            ),
            SettingsDataMigrateRolledBack => (
                "Copy failed and was rolled back: {files} files had been copied and were removed again. Both folders are as they were — no receipt, no redirect.json.",
                "复制失败并已回滚：{files} 个文件复制过，又被撤掉了。两个目录都回到原样——没有收据，也没有 redirect.json。"
            ),
            SettingsDataMigrateStuck => (
                "Copy failed, and removing the partial copy failed too. Your old folder is complete — delete the leftovers under {to} by hand, then try again.",
                "复制失败，撤掉副本也失败了。旧目录是完整的——先手动删掉 {to} 下面残留的那份，再试一次。"
            ),
            // ── M501：钉根（`--data-dir`）下这一节为什么只读。
            //
            // 钉根是**命令行参数**，运行期改不了；而钉根时启动解析走 `portable_data(X)`——模式硬写
            // `Portable`、根只认 `X`，于是 `core.data_mode` / `core.data_custom_root` 在钉根下**永远
            // 不生效**。给一个按了也不会生效的 chip + 一句恒假的「下次启动生效」，比不提供更坏：所以
            // 这一节在钉根下变只读，并由这一句说明原因（全仓只此一处使用）。
            SettingsDataPinnedNote => (
                "This launch was started with --data-dir, so the data folder is fixed: the storage mode, the custom root and Save are read-only here — only a restart without that flag can change it.",
                "这一次运行的数据目录由命令行参数 --data-dir 固定：存储模式、自定义根与「保存」在这里都是只读的——只有不带这个参数重启才能改。"
            ),
            // M501 r1 复审 P2-1：钉根下「搬旧目录的资料」那一块原来还在说「先把上面的数据目录改到别处
            // 并保存」——同一张卡片上半句刚说那三样是只读的，这条指令在钉根下**做不到**。
            SettingsDataMigratePinned => (
                "This launch's data folder is pinned by --data-dir, so there is no other folder to move anything into.",
                "这一次运行的数据目录由 --data-dir 固定，所以没有「另一个目录」可搬。"
            ),
        } }
    };
}

pub(crate) use settings_general_entries;

/// M479：`data` 段（「通用」栏的一半）的两条目录侧守卫。
///
/// ## 为什么守的是这两条
///
/// 本段这批 key 的消费者是 iced 自绘的一节（M488：`pages/settings/general/data.rs`，**不**走快照
/// 渲染器；presenter 那份 `data` 组行模型 M520 已删）⇒ 「渲染器真的用了这条 key」那一半
/// 由页面自己的用例守：`general/data/tests.rs` 的 `the_three_choices_are_named_from_the_catalog`
/// （三档选项名在两套目录里都有词）与 `the_receipt_says_exactly_one_thing`
/// （回执/拒绝的每一句都从目录取）。目录侧能守的是译文的**形状**：
///
/// 1. **英文侧零 CJK、中文侧有汉字**：抓得住「某条漏翻」「中英抄串」（`chinese_catalog_is_actually_chinese`
///    只判两侧不同，一句中英混排也能过）。抓不住译文地不地道（人看）。
/// 2. **两侧占位符一致**：抓得住 `{mode}` 只写在一边（那边会画出一个没人替换的花括号）。
///    抓不住页面有没有把 `mode` 填上——那一半在 `general/data.rs` 的渲染用例里。
#[cfg(test)]
mod tests {
    use crate::catalog::{placeholders, Catalog, Key};
    use crate::lang::Lang;

    /// 本段的 key 名前缀（`SettingsData*`；前 9 条与 presenter 的 `settings.data.row.…` 码一一对应，
    /// 后 11 条是 M488 那一节自己的控件与回执）。
    const PREFIX: &str = "SettingsData";

    /// 本段的 key 条数：M479 的 9 条行文案 + M488 的 12 条控件/回执文案（含复审 P2-1 补的
    /// 「旧目录不会自动搬过去」）+ M490 的 23 条「搬旧目录」文案（计划 / 收据 / 复制中 / 游戏目录
    /// 不搬的三条 / 四条失败原因）+ M501 的 2 条（钉根下单节只读的说明 + 钉根下没东西可搬）。
    ///
    /// 写成常数而不是 `keys().len()` 自证：漏一条声明时这里当场红（否则「一条新译文没进金表」
    /// 只有 `catalog/tests.rs` 那侧的条数断言会红，报的是总数差 1，看不出是哪一段少的）。
    const COUNT: usize = 46;

    /// 本段的 key（顺序 = `Key::ALL`）。
    fn keys() -> Vec<Key> {
        Key::ALL
            .iter()
            .copied()
            .filter(|key| key.name().starts_with(PREFIX))
            .collect()
    }

    /// 英文侧零 CJK、中文侧有汉字。
    ///
    /// 变异证明：把 `SettingsDataRowModeLabel` 的英文抄成中文 ⇒ 本用例红；把中文侧换成英文 ⇒ 也红。
    #[test]
    fn the_data_rows_are_english_on_one_side_only() {
        let en = Catalog::of(Lang::En);
        let zh = Catalog::of(Lang::ZhCn);
        let keys = keys();
        assert_eq!(keys.len(), COUNT, "本段 {COUNT} 条");
        for key in keys {
            let english = en.text(key);
            assert!(
                !english.chars().any(is_cjk),
                "{} 的英文里还有 CJK：{english}",
                key.name()
            );
            assert!(
                zh.text(key).chars().any(is_cjk),
                "{} 的中文里一个汉字都没有（大概率是抄串了）：{}",
                key.name(),
                zh.text(key)
            );
        }
    }

    /// 两侧占位符必须一致（`{mode}` 只写一边的话，那一侧会留一个没人替换的花括号）。
    #[test]
    fn the_data_row_placeholders_match_across_languages() {
        let en = Catalog::of(Lang::En);
        let zh = Catalog::of(Lang::ZhCn);
        for key in keys() {
            let mut left = placeholders(en.text(key));
            let mut right = placeholders(zh.text(key));
            left.sort_unstable();
            right.sort_unstable();
            assert_eq!(left, right, "{}", key.name());
        }
    }

    /// CJK 判据（与 `crate::bridge::is_cjk` 同一口径的测试副本）。
    fn is_cjk(ch: char) -> bool {
        matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
    }
}
