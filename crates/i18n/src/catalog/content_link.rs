//! 内容库详情页的两颗外链按钮（M725 `CONTENTLINK`）。
//!
//! 一个按钮一个 key：页面只做 `catalog.text(..)`，不拼「打开 + 站点名」这种片段。
//! URL 不在这里（它们在 presenter 的 `dto::content::link` 拼好），这两条只管**按钮上那几个字**。
//!
//! 域文件的形状见 `crate::catalog` 的「域装配」一节；本域挂在链尾，金表另开 `tail19`。

macro_rules! content_link_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            ContentOpenProjectPage => ("Open project page", "打开项目页"),
            // M726：英文标签缩短到站点名本身——`Search on MC Mod` 在 330px 详情栏里换两行
            // （M725 出图），加上搜索图标后「MC Mod」已经能说明点它去做什么。
            ContentMcmodSearch => ("MC Mod", "在 MC百科搜索"),
        } }
    };
}
pub(super) use content_link_entries;
