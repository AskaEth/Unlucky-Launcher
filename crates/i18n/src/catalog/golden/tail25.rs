//! 金表第二十五段：M740 设置页「关闭按钮 / 启动页」的文案。
//!
//! 顺序 = `catalog/settings/window_startup.rs` 的声明顺序 = [`super::rows`] 链尾（`tail24` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    ("SettingsCloseExit", "Exit", "退出"),
    ("SettingsCloseMinimize", "Minimize to taskbar", "最小化到任务栏"),
    (
        "SettingsCloseHint",
        "Exit ends the launcher. Minimize keeps it running in the taskbar; click the taskbar button to bring the window back. The title-bar close button, Alt+F4 and closing from the taskbar all follow this choice.",
        "退出会结束启动器。最小化会让它继续运行在任务栏里，点任务栏按钮即可恢复窗口。标题栏关闭键、Alt+F4 与任务栏关闭都按这一档走。",
    ),
    (
        "SettingsStartupRemember",
        "Remember the last page",
        "记住上次打开时所在的页面",
    ),
    (
        "SettingsStartupHint",
        "With remembering off, the launcher always opens on the selected page. With it on, it reopens on whichever page you left, and the selected page follows your navigation.",
        "关掉「记住」时每次都在选中的页面启动；打开后会回到上次离开的页面，选中的页面随导航自动更新。",
    ),
];
