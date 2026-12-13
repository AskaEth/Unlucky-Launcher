//! 两扇窗的身份、句柄与圆角指纹（M604 / PlanDoc/15 §2.2）。
//!
//! ## 为什么是「状态里的一个结构体」而不是全局
//!
//! 窗口 id 属于**这一份 App 状态**，不属于进程：daemon 的 `view_for` / `on_window` / 关闭事件
//! 都从 `&self` 里按 id 取窗口，测试里两个 `App` 可以各自拥有不同的窗口。禁止 `OnceLock<Id>` /
//! `static mut` 之类的全局（PlanDoc/15 §2.2、§6.2）。
//!
//! ## 为什么三张表用同一个下标
//!
//! `ids` / `hwnds` / `corners` 都以 [`WindowKind`] 为下标：**窗口身份、HWND、圆角指纹是同一扇窗
//! 的三件事**，分开放三处就会出现「崩溃窗的句柄落到主窗的指纹上」这种串窗（M601 §2 第 16-17 行
//! 点的正是单窗时代的那两个单值字段）。
//!
//! ## 取不到 id 时
//!
//! 一律 `Option`，调用方渲染空树 + 一行日志（`view/daemon.rs`）；这里不猜、不 `unwrap`，
//! 也不提供「第一扇窗就是主窗」这种兜底——主窗 id 只有 `boot::launch` 里 `window::open`
//! 的返回值一个生产写入点（[`super::state::App::set_main_window`]）。

use iced::window;

use crate::platform::win32::corner::CornerApplied;

/// 本进程里的两扇窗。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowKind {
    /// 主窗（启动器本体）。
    Main,
    /// 崩溃报告窗（M604：只有崩溃类结局才开）。
    Crash,
}

impl WindowKind {
    /// 两扇窗的固定顺序（日志与遍历用；与字段下标一致）。
    pub(super) const ALL: [Self; 2] = [Self::Main, Self::Crash];

    /// 日志里的稳定名字（`main=` / `crash=` 两栏共用）。
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Crash => "crash",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Main => 0,
            Self::Crash => 1,
        }
    }
}

/// 两扇窗的身份 + 句柄 + 圆角指纹。
#[derive(Debug, Clone, Default)]
pub(super) struct Windows {
    ids: [Option<window::Id>; 2],
    hwnds: [Option<isize>; 2],
    corners: [Option<CornerApplied>; 2],
}

impl Windows {
    /// 某一扇窗的 id（`None` = 这扇窗现在没开）。
    pub(super) fn id(&self, kind: WindowKind) -> Option<window::Id> {
        self.ids[kind.index()]
    }

    /// 写入 / 清掉某一扇窗的身份。
    ///
    /// 清 id 时**同时清句柄与圆角指纹**：窗口已经没了，留着那两格会让下一扇同角色的窗
    /// 跳过首次下发（`needs_redispatch` 看到指纹没变）。三张表一起动是它们的契约。
    pub(super) fn set_id(&mut self, kind: WindowKind, id: Option<window::Id>) {
        self.ids[kind.index()] = id;
        if id.is_none() {
            self.hwnds[kind.index()] = None;
            self.corners[kind.index()] = None;
        }
    }

    /// 一个 id 属于哪扇窗（`None` = 未知：已关闭的窗还在重绘 / 不是我们开的）。
    pub(super) fn kind_of(&self, id: window::Id) -> Option<WindowKind> {
        WindowKind::ALL
            .into_iter()
            .find(|kind| self.ids[kind.index()] == Some(id))
    }

    /// 这扇窗的 Win32 句柄（非 Windows 平台恒 `None`）。
    pub(super) fn hwnd(&self, kind: WindowKind) -> Option<isize> {
        self.hwnds[kind.index()]
    }

    /// 记下这扇窗的句柄（`Message::WindowHandle` 的落点）。
    pub(super) fn set_hwnd(&mut self, kind: WindowKind, hwnd: Option<isize>) {
        self.hwnds[kind.index()] = hwnd;
    }

    /// 这扇窗上一次真下发过的圆角判定指纹（M116 的去重键）。
    pub(super) fn corner(&self, kind: WindowKind) -> Option<&CornerApplied> {
        self.corners[kind.index()].as_ref()
    }

    /// 更新这扇窗的圆角指纹。
    pub(super) fn set_corner(&mut self, kind: WindowKind, corner: Option<CornerApplied>) {
        self.corners[kind.index()] = corner;
    }

    /// 一扇窗都没开（`motion_sync` 的「没有窗口就不起跑」判据）。
    pub(super) fn is_empty(&self) -> bool {
        self.ids.iter().all(Option::is_none)
    }

    /// 这一扇窗与它自己的 id 一起给出（`window::run` / 日志用）。
    pub(super) fn with_id(&self) -> impl Iterator<Item = (WindowKind, window::Id)> + '_ {
        WindowKind::ALL
            .into_iter()
            .filter_map(|kind| self.id(kind).map(|id| (kind, id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 三张表同下标：清 id 必须把句柄与圆角指纹一起清掉，否则下一扇同角色的窗会跳过首次下发。
    #[test]
    fn clearing_an_id_clears_its_handle_and_corner_fingerprint() {
        let mut windows = Windows::default();
        let id = window::Id::unique();
        windows.set_id(WindowKind::Crash, Some(id));
        windows.set_hwnd(WindowKind::Crash, Some(0x1234));
        assert_eq!(windows.kind_of(id), Some(WindowKind::Crash));
        assert_eq!(windows.hwnd(WindowKind::Crash), Some(0x1234));

        windows.set_id(WindowKind::Crash, None);
        assert_eq!(windows.kind_of(id), None);
        assert_eq!(windows.hwnd(WindowKind::Crash), None);
        assert!(windows.corner(WindowKind::Crash).is_none());
        assert!(windows.is_empty());
    }

    /// 身份互不串：主窗的 id 不会被认成崩溃窗（反之亦然）。
    #[test]
    fn the_two_windows_never_share_an_identity() {
        let mut windows = Windows::default();
        let main = window::Id::unique();
        let crash = window::Id::unique();
        windows.set_id(WindowKind::Main, Some(main));
        windows.set_id(WindowKind::Crash, Some(crash));

        assert_eq!(windows.kind_of(main), Some(WindowKind::Main));
        assert_eq!(windows.kind_of(crash), Some(WindowKind::Crash));
        assert_eq!(windows.kind_of(window::Id::unique()), None);
        assert_eq!(windows.with_id().count(), 2);
    }
}
