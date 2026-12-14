//! 内容库详情页版本行的兜底文案（M734）。
//!
//! CurseForge 没有独立的版本号字段（只有 `displayName` / `fileName`）：`ContentVersionView.number`
//! 是空串。版本行模板是 `{number} · {kind} · {date}`（中文 `{number}（{kind}）· {date}`），
//! 直接把空串塞进去会露出 ` · Release · …` / `（Release）· …` 这种空段。页面在 number 为空时
//! 画这一句，版本行仍有兜底显示。**不**从文件名里猜一个版本号出来。
//!
//! 域文件的形状见 `crate::catalog` 的「域装配」一节；本域挂在链尾，金表另开 `tail22`。

macro_rules! content_detail_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // M734：CF 版本行没有版本号时的兜底（用一句话明说，不猜）。
            ContentDetailNoVersionNumber => ("no version number", "无版本号"),
        } }
    };
}
pub(super) use content_detail_entries;
