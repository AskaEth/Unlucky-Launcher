//! `instances` 的断言：演示数据、窄窗退化，以及**页面摆法**（源码结构断言）。
//!
//! M527：本文件只剩 `mod` 声明——原先内联的 8 条用例按主题搬进同目录，去哪找看这张表：
//!
//! | 文件 | 收什么 |
//! |---|---|
//! | `rows.rs` | 整行视口（行高 / pitch / `viewport_height` 接线） |
//! | `column.rs` | `list_column()` 的行距与内缩只能来自 `ROW_SPACING` / `LIST_BOTTOM_INSET` |
//! | `narrow.rs` | 窄窗整页切单列（`ListDetail` → `SingleColumn`） |
//! | `detail.rs` | 详情栏文案与卡片（散文走 `frame::prose` / 最窄卡装得下时戳 / 演示数据 / 正文档长度） |
//! | `subtitle.rs` | 来源角标（M656：来源独立一行、880×560 与 1180×760 两档都不丢字段） |
//!
//! 这个 `use super::*;` **不是**本文件在用：兄弟模块写 `super::view(…)`（`tests/search.rs` 与
//! `tests/view_mode.rs`）靠的就是它把 `instances::view` 落到 `tests` 的命名空间里——删了它们两个
//! 编译不过。

use super::*;

/// M120 的文案守门（中文无英文词 / 切语言真的变 / 页面里不许写死英文案·白名单）。
mod i18n;

/// M157 的门限判据（三态 chips 在版本不够时谁可点）。
mod launch_args;

/// M235 的存档区模型判据（快照 → 行 / 计数 / 失败线 / UTC 时间）。
mod mods;
mod saves;

/// M252 / P18 的**回车**接线（行内重命名：回车 = 点「改名」）。
mod rename;

/// M273 的**入口接线**（空态的「导入已有版本」⇒ `AdoptMessage::Open`）。
mod empty_entry;

/// M302 的**首屏三态**（占位 / 真空态 / 有实例：真控件树 + 文案 key 的源码断言）。
mod cold_boot;

/// M655 的**常驻重扫入口**（页头源码结构 + 三态 × 在飞判据 + Stalled 旧按钮仍在）。
mod rescan_entry;

/// M314 r1 / p2-3：状态行的**角色表**（A6 的 `launch_tone`，四档各钉一次）。
mod tone;

/// M313 的**列表增删动效接线**（键控列 / 退场钉位 / 采样口来自泵）。
mod motion;

/// M355 的**演示卡标签跟语言**（中文档里六张元信息卡不许是英文；出图通道真的递了 language）。
mod demo_lang;

/// M455 的**版式判据**（`tiles` 真按 `columns()` 分行 / `list` 不受尺寸影响 / 空快照仍是三态）。
mod view_mode;

/// M457 的**搜索判据**（两种视图都真过滤：行数 / 格子数 / 空态 / 清空回到全量）。
mod search;

/// M527 的**整行视口**（几何算术 + 真视口接线：末行不切半）。
mod rows;

/// M527 的**行距唯一真源**（`list_column()` 只许从 `ROW_SPACING` / `LIST_BOTTOM_INSET` 取）。
mod column;

/// M527 的**窄窗退化**（1180 两列 / 700 整页切单列，正文列仍 ≤ 行宽上限）。
mod narrow;

/// M527 的**详情栏文案与卡片**（散文走 `frame::prose` / 最窄卡装得下时戳 / 演示数据齐全 / 正文档够长）。
mod detail;

/// M656 的**来源角标**（来源不再挤在副标题行尾；880×560 与 1180×760 两档都不丢字段）。
mod subtitle;

/// M722 的**通知条**（注入 `NoticeView` ⇒ 控件树里出现、id 可读、每条只一次）。
mod notices;
