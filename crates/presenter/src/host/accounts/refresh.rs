//! 账户列表的刷新与皮肤抓取（`impl CoreHost` 的这一段，从 `host/mod.rs` 拆出来守 400 行）。
//!
//! 为什么在这里：`host/mod.rs` 在 M109/M113 之后已经贴着 400 行硬线，而这三段是**账户专属**
//! 的编排（读账户库 → 盖皮肤 → 起抓取线程）。放回 `host/accounts.rs` 也不行——那个文件同样
//! 380 行。归属仍是 accounts（`mod accounts { mod refresh; }`），只是按功能再分一层。

use unlucky_core::setting::keys::account::KEY_SKIN_FETCH;

use crate::dto::{AccountKind, CoreEvent};

use super::super::{accounts, job, CoreHost, HostTask};

impl CoreHost {
    pub(in crate::host) fn refresh_accounts(&mut self) {
        self.accounts = accounts::accounts(&self.env, self.active_account.as_deref());
        if self.active_account.is_none() {
            // 默认选中第一个账户（没有账户时保持 None = 离线占位）
            self.active_account = self.accounts.first().map(|account| account.id.clone());
            self.accounts = accounts::accounts(&self.env, self.active_account.as_deref());
        }
        self.attach_skins();
        self.request_skins();
        self.send(CoreEvent::AccountsChanged(self.accounts.clone()));
    }

    /// 把已抓到的皮肤盖到账户视图上。
    ///
    /// 只盖第三方轨：离线档案没有皮肤，微软轨不做真头像（M114 口径）——
    /// 「没有皮肤就画首字母块」，绝不给假皮肤/白块。
    pub(in crate::host) fn attach_skins(&mut self) {
        for account in &mut self.accounts {
            if account.kind != AccountKind::Authlib {
                account.skin = None;
                continue;
            }
            if let Some(skin) = self.skins.get(&account.id) {
                account.skin = skin.clone();
            }
        }
    }

    /// 给还没抓过皮肤的第三方轨账户起后台抓取（每个账户只抓一次）。
    ///
    /// M653：启动这一条**不在构造期 / 账户段同步发**——`RefreshAll` 只记账，首个 `tick`
    /// （首帧之后）由 `startup_net` 调本方法。抓不到就记 `None`：错误在面板上不显示
    /// （皮肤是装饰，不是业务失败），但也不会重试刷屏。失败**不计入**启动联网的聚合提示：
    /// `HostTask::Avatar` 把「没皮肤」与「网络失败」折成同一个 `None`，为装饰性数据扩
    /// `HostTask` / `handle.rs` 不值得；缺头像时界面仍然完整。
    pub(in crate::host) fn request_skins(&mut self) {
        if self.startup_net.skins_deferred() {
            return;
        }
        // M697：开关关掉时不发起头像请求，也**不写** `skin_requested`——写了就等于把账户记成
        // 「已抓过」。这里同时把它清空：用户在本次运行里重新打开开关时，先前抓过的账户才会再抓
        // 一次；否则它们永远留在集合里，本进程不会再发请求（内存里已有的皮肤仍由 `attach_skins`
        // 画出来，界面不会突然秃掉）。
        if !super::super::settings::flag(&self.env, KEY_SKIN_FETCH, true) {
            self.skin_requested.clear();
            return;
        }
        super::super::startup_net::note_skin(&self.env);
        let mut pending = Vec::new();
        for account in &self.accounts {
            if account.kind != AccountKind::Authlib || account.server_url.trim().is_empty() {
                continue;
            }
            if self.skin_requested.insert(account.id.clone()) {
                pending.push((
                    account.id.clone(),
                    account.server_url.clone(),
                    account.profile_id.clone(),
                ));
            }
        }
        for (id, server, profile) in pending {
            let tx = self.tx.clone();
            let env = self.env.clone();
            job::spawn("account-skin", move || {
                let skin = accounts::fetch_skin(&env, &server, &profile).ok();
                let _ = tx.send(HostTask::Avatar { id, skin });
            });
        }
    }
}
