//! 设置页「通用 → 关闭按钮 / 启动页」的文案（M740）。
//!
//! 逻辑属通用页，但 `catalog/settings/general.rs` 是链中间的域；按只追加纪律挂链尾
//! （与 M737 的 `settings_roots.rs` 同一处置）。

macro_rules! settings_window_startup_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            SettingsCloseExit => ("Exit", "退出"),
            SettingsCloseMinimize => ("Minimize to taskbar", "最小化到任务栏"),
            SettingsCloseHint => (
                "Exit ends the launcher. Minimize keeps it running in the taskbar; click the taskbar button to bring the window back. The title-bar close button, Alt+F4 and closing from the taskbar all follow this choice.",
                "退出会结束启动器。最小化会让它继续运行在任务栏里，点任务栏按钮即可恢复窗口。标题栏关闭键、Alt+F4 与任务栏关闭都按这一档走。"
            ),
            SettingsStartupRemember => ("Remember the last page", "记住上次打开时所在的页面"),
            SettingsStartupHint => (
                "With remembering off, the launcher always opens on the selected page. With it on, it reopens on whichever page you left, and the selected page follows your navigation.",
                "关掉「记住」时每次都在选中的页面启动；打开后会回到上次离开的页面，选中的页面随导航自动更新。"
            ),
        }}
    };
}

pub(crate) use settings_window_startup_entries;
