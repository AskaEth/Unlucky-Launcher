//! **全仓裸 `button(` 构造点的登记表**（M537）：四栏清单 + 一条「个数对得上」的机械核对。

use super::scan::{bare_button_calls, code_lines, count_calls, product_sources};

/// 一个站点文件的**登记栏**：构造点几个、取样控件几个、这一栏为什么是这个数。
pub(super) struct Site {
    /// 相对 `src/` 的路径。
    pub(super) file: &'static str,
    /// 生产代码里的裸 `button(` 构造点个数。
    pub(super) buttons: usize,
    /// 生产代码里的 `interaction::tracked(` 个数（没有取样控件的栏恒 0）。
    pub(super) samplers: usize,
    /// 为什么这一栏是这个数字（失败信息里会打印）。
    pub(super) why: &'static str,
}

const fn site(file: &'static str, buttons: usize, samplers: usize, why: &'static str) -> Site {
    Site {
        file,
        buttons,
        samplers,
        why,
    }
}

/// **全仓裸 `button(` 构造点的登记表**（M537 扫出来的四栏，M538 把栏 2/3 收进栏 1）。
///
/// 全仓一共命中 **28 处** `button(`：**25 处** `iced` 构造点（复审说的 25 就是它）+ 探针里 3 处
/// 同名本地闭包（见最后一栏的最后一条）。分栏（M538 之后只剩三栏有内容）：
///
/// 1. **有取样控件**（`samplers == buttons`）：**24** 个构造点 / **23** 个文件——M536 的 5 处、
///    M537 接的 8 处（外观互斥按钮 / 菜单项 / 列表行 / 适配候选行 / tab / 反馈两件 / 页头动作）、
///    原本就在的 6 处（`buttons/assemble`、`buttons/mod`、`drawer/item`、`shell/nav`、
///    `shell/nav/account`、`shell/nav/toggle`）、**M538 收口的最后 4 处**（`selection/chip`、
///    `buttons/fab`、`pages/frame/pieces`、`shell/mod`），以及 **M540 的 1 处**
///    （`pages/appearance/section/accent`：色块描边的换色接上时间轴）；
/// 2. ~~读了时间轴入口却没包装~~：**空**（M538 收口，只剩 `selection/chip.rs` 那一处，已接）；
/// 3. ~~走 `overlay_color` / `state_over` 的硬切~~：**空**（M538 收口，`buttons/fab.rs` 换入口到
///    `layer_color`、`pages/frame/pieces.rs` 与 `shell/mod.rs` 从 `ui.state_over` 改走 `layer_color`）；
/// 4. **本来就没有状态层**：`selection/shell.rs`（透明交互外壳，状态经 `StateSource` 交给内部
///    自绘容器），以及探针里那 3 处同名本地闭包（不是构造点）。**`accent.rs` 已移出本栏**
///    （M540 起它那枚包装管的是换色时间轴，不是状态层底色——那件东西它仍然没有）。
///
/// 这张表就是「下一个人不用再扫一遍」的那份名单；新加构造点 ⇒ 计数对不上 ⇒ 红。
///
/// ⚠️ **它是账本，不是判据**（M538 r1）：`samplers` 那一栏是**人写的**，所以「新加一处没包的站点、
/// 顺手把 `buttons` 加一」能让这一条绿。真正的判据是
/// [`super::readers::every_construct_point_carries_its_own_sampler`]——它在源码里数两个数，不查这张表。
pub(super) const SITES: &[Site] = &[
    // ---- 栏 1：有取样控件 ----
    site(
        "app/adopt/pick.rs",
        2,
        2,
        "M537：适配候选行 + M729：根选择器行（选中支 `selected_fill`；未选中行恒 `None`）",
    ),
    site(
        "app/dialog/view.rs",
        1,
        1,
        "M536：弹窗卡片路径行（`layer_color`，合成底 = 面板）",
    ),
    site(
        "components/buttons/assemble.rs",
        1,
        1,
        "按钮家族装配点（`layer_color`，`enabled` 形参就是禁用的门）",
    ),
    site(
        "components/buttons/mod.rs",
        1,
        1,
        "图标按钮（`layer_color`，与装配点共用一套口径）",
    ),
    site(
        "components/feedback/action.rs",
        2,
        2,
        "M537：Dialog 动作 / Snackbar 动作 + 关闭键（`layer_color`，底是各自的容器角色）",
    ),
    site(
        "components/inputs/menu.rs",
        1,
        1,
        "M537：菜单项（选中有底走 `selected_fill`，未选中走 `layer_color`）",
    ),
    site(
        "components/navigation/app_bar.rs",
        1,
        1,
        "M537：页头动作（`layer_color`，底 = 画布 `Surface`）",
    ),
    site(
        "components/navigation/drawer/item.rs",
        1,
        1,
        "导航项药丸（`selected_fill` + `layer_color` 双支）",
    ),
    site(
        "components/navigation/list_item.rs",
        1,
        1,
        "M537：列表行（`selected_fill` + `layer_color` 双支）",
    ),
    site(
        "components/navigation/tabs.rs",
        1,
        1,
        "M537（清单外扫出来的第 5 处同型缺口）：tab（`layer_color`，样式闭包在 `tabs/style.rs`）",
    ),
    site(
        "pages/appearance/section/mod.rs",
        1,
        1,
        "M537：外观互斥按钮（`selected_fill` + `layer_color` 双支，`forced` 是门）",
    ),
    site("pages/settings/frame.rs", 1, 1, "M536：左列分组胶囊"),
    site("pages/settings/general/language.rs", 1, 1, "M536：语言三档"),
    site("pages/settings/general/theme.rs", 1, 1, "M536：主题三档"),
    site(
        "pages/settings/logs_row.rs",
        1,
        1,
        "M536：日志行两枚描边按钮",
    ),
    site(
        "shell/nav.rs",
        1,
        1,
        "侧栏药丸（`selected_fill` + `layer_color`）",
    ),
    site("shell/nav/account.rs", 1, 1, "侧栏账号药丸（同上）"),
    site("shell/nav/toggle.rs", 1, 1, "侧栏折叠开关"),
    // ---- M538 收口的最后 4 处（M537 报告栏 2 / 栏 3）----
    site(
        "components/selection/chip.rs",
        1,
        1,
        "M538：chip（选中支 `selected_fill` + 未选中支 `layer_color`，两支都读时间轴）",
    ),
    site(
        "components/buttons/fab.rs",
        1,
        1,
        "M538：FAB（入口从 `overlay_color` 换成 `layer_color`，`forced` 是门）",
    ),
    site(
        "pages/frame/pieces.rs",
        1,
        1,
        "M538：页头带文字动作（入口从 `ui.state_over(..)` 换成 `layer_color`）",
    ),
    site(
        "shell/mod.rs",
        1,
        1,
        "M538：标题栏三键（入口从 `ui.state_over(..)` 换成 `layer_color`，`forced` 是门）",
    ),
    // ---- 本来就（或现在）没有状态层 ----
    site(
        "components/gallery/probe/bases.rs",
        3,
        0,
        "不是站点：这三处 `button(..)` 是探针里的**本地闭包** `button(base)`（取禁用容器色），\
         不是 `iced` 的构造点；同一个文件的 `field(base)` 是同一手法",
    ),
    site(
        "components/selection/shell.rs",
        1,
        0,
        "不是缺口：透明交互外壳，状态经 `StateSource` 交给内部自绘容器（不读时间轴入口）",
    ),
    site(
        "pages/appearance/section/accent.rs",
        1,
        1,
        "M540：预设色块 hover 只把**描边**换成 `OnSurface`（没有状态层底色），但那条换色现在也有\
         时间轴——描边走 `layer::current()`，包装是 `swatch` 末尾那枚 `interaction::tracked`\
         （改前这一栏是 `0`，因为换色当帧跳完、没有可采样的东西）",
    ),
];

/// **每个裸 `button(` 构造点都登记在册，且那一栏的取样控件个数对得上。**
///
/// 变异证明（M537 报告里贴了红句）：把任一站点的 `interaction::tracked(..)` 摘掉 ⇒ `samplers`
/// 对不上 ⇒ 红；在某处再复制一份 `tracked` ⇒ 也红（**正好**这个数）；新开一个文件写了裸
/// `button` 而不登记 ⇒ 「清单与实际集合相等」那条红。
///
/// 抓不住：见 `hover_coverage` 的模块文档「抓不住什么」。
#[test]
fn every_bare_button_site_carries_its_sampler() {
    let mut offenders = Vec::new();
    let mut registered: Vec<String> = Vec::new();

    for (file, product) in product_sources() {
        let buttons: usize = code_lines(&product)
            .map(|(_, line)| bare_button_calls(line))
            .sum();
        if buttons == 0 {
            continue;
        }
        registered.push(file.clone());
        let samplers = count_calls(&product, "interaction::tracked(");
        match SITES.iter().find(|site| site.file == file) {
            None => offenders.push(format!(
                "{file}：有 {buttons} 个裸 `button(` 构造点，但**没登记**在 `SITES` 里 —— \
                 新站点必须自己说清楚「有没有取样控件、为什么」，别让它悄悄落在清单外"
            )),
            Some(site) => {
                if site.buttons != buttons {
                    offenders.push(format!(
                        "{file}：登记 {} 个构造点，源码里有 {buttons} 个（{}）—— \
                         新加 / 删掉构造点都要同步登记栏",
                        site.buttons, site.why
                    ));
                }
                if site.samplers != samplers {
                    offenders.push(format!(
                        "{file}：登记 {} 个 `interaction::tracked(`，源码里有 {samplers} 个 —— \
                         {}（摘掉包装 / 多包一层 ⇒ 这里红）",
                        site.samplers, site.why
                    ));
                }
            }
        }
    }

    for site in SITES {
        if !registered.iter().any(|file| file == site.file) {
            offenders.push(format!(
                "{}：登记在 `SITES` 里，但源码里已经找不到裸 `button(` 构造点 —— \
                 站点搬家 / 删掉了就要把这一栏一起改掉",
                site.file
            ));
        }
    }

    assert!(
        offenders.is_empty(),
        "A8 取样覆盖（全仓 {} 个构造点）：\n{}",
        SITES.iter().map(|site| site.buttons).sum::<usize>(),
        offenders.join("\n")
    );
}
