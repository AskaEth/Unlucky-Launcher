//! 启动联网开关的文案（M697）：通用页的账户皮肤开关、下载组的版本清单预取开关，
//! 以及更新组「自动检查」开关的适用范围说明。
//!
//! 为什么单独一个域文件：这三组文案逻辑上分属通用 / 下载 / 更新，但**必须追加在装配链末尾**
//! （金表只追加不重排），所以不能写进各自那个已经在链中间的域文件。一个文件、一条链尾，
//! 是本仓处理「逻辑跨域、位置在尾」的既有手法（`toast_m690.rs` / `content_failure.rs` 同理）。
//!
//! 三条开关的出厂值都是 `true`，文案都只说「关掉之后停什么」——不承诺「关掉之后一条网络都不发」。

macro_rules! net_startup_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 通用页：第三方皮肤站的皮肤抓取
            SettingsGeneralSkinFetchLabel => ("Fetch account skins", "抓取账户皮肤"),
            SettingsGeneralSkinFetchHint => (
                "Fetches skins from third-party skin servers on startup and when accounts refresh. Off means no new avatar requests go out; requests already in flight may still finish, and cached skins stay visible.",
                "启动时与账户刷新时从第三方皮肤站抓取皮肤。关掉 = 不再发起新的头像请求；已在途的请求可能仍会完成，已抓到的皮肤仍照常显示。"
            ),
            // ── 下载组：启动预取版本清单
            SettingsDownloadsPrefetchLabel => ("Prefetch the version list on startup", "启动时预取版本清单"),
            SettingsDownloadsPrefetchHint => (
                "Fetches the version list once at startup (12-hour cache, so a hit sends no request). Off means it is fetched when you first open the Versions page.",
                "启动时先拉一次版本清单（12 小时缓存，命中时不发请求）。关掉 = 第一次打开版本管理页时再拉。"
            ),
            // ── 更新组：自动检查开关只管自更新
            SettingsUpdateAutoCheckScope => (
                "Turning this off stops only the silent update check on startup. The version list and account skins are still fetched, each with its own switch.",
                "关掉只停掉启动时的自更新静默检查；版本清单与账户皮肤仍会按各自的开关抓取。"
            ),
        } }
    };
}

pub(crate) use net_startup_entries;
