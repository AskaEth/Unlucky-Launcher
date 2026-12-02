//! 行增删轨道的**按列表分账**（M313）：一套 [`Rows`] 逻辑、每张列表各自一份账。
//!
//! ## 为什么必须分账
//!
//! `Pump` 是进程内唯一的时间轴，而 M305 的 `Rows` 只有**一份**清单（`order` / `current` /
//! `tracks`）。实例页（M313）接上来之后，同一拍里两张列表都会报自己的真值清单：共用一个 `Rows`
//! 就等于「版本列表刚喂进来 12 个 id，实例列表下一拍喂进来 7 个」——两张列表互相把对方的行判成
//! 退场，整表闪跳、永远停不下来。所以清单的账**必须按列表分开**，而进 / 出 / 错位 / 到期那套
//! 算术仍然只有一份（[`super::rows`]）。
//!
//! ## 为什么不写两份 `Rows`
//!
//! 那是 M305 明确禁止的形状（「不许把动效逻辑再写一份」）：两份 `Rows` 字段 + 两套 `Pump` 方法
//! 之后，任何一处修（例如 r1 P2-1 的「退场中途回来接着当前采样走」）都要记得改两遍。
//! 这里只多一个**枚举 + 两个选择器**（[`Lists::of`] / [`Lists::of_mut`]），逻辑一行没复制。
//!
//! ## 第三张列表（M535）：内容库的搜索结果
//!
//! 加档三步就是上面那条注释写的三步：枚举加一档、[`Lists`] 加一份字段、**五个**选择器各加一支
//! （`of` / `of_mut` / `any_animating` / `clear` / `expire` —— 漏掉 `expire` 那张列表的退场腿
//! 永不到期、`needs_frames()` 一直为真）。
//! 时间轴、曲线、错位、到期删除**一行没动**——`List::Results` 走的是同一条 [`super::rows`]。
//! 唯一的另一处新代码是 [`Pump::reseed_rows`](super::Pump::reseed_rows)：过滤条件变了（整批结果
//! 换掉）时**当场对表**，那条路下文解释。
//!
//! ## `MotionScale::NONE`
//!
//! 分账不影响退化：每张列表各自走 [`super::rows::Rows`] 的同一条 `is_off()` 分支，
//! 关掉动效时三张都**立刻**是最终状态，`any_animating()` 恒假。

use super::rows::Rows;

/// 哪一张列表在用行增删轨道。
///
/// 取值点各一处：下载页 [`List::Versions`]（`pages/download/model.rs`）、实例页
/// [`List::Instances`]（`app/view.rs::model`）、内容库页 [`List::Results`]
/// （`pages/content/model/rows.rs`）。加第四张列表 = 在这里加一档 + `Lists` 加一份字段，
/// **不要**另起一套轨道。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// 下载页的版本列表（M305 接线）。
    Versions,
    /// 实例页的实例列表（M313 接线）。
    Instances,
    /// 内容库页的**搜索结果**列表（M535 接线）。
    ///
    /// 为什么它是单独一档而不是并入上面两张：三张列表在同一拍里各报自己的真值清单，共用一份账
    /// 就会互相把对方的行判成退场（本模块开头那段）。「已装列表」今天在仓里还不存在（内容库只有
    /// 检索结果这一份行），将来它落地时按同一条判据**再开一档**，不要借这一档。
    Results,
}

/// 三张列表各一份 [`Rows`]（同一套逻辑、各自的时间轴与清单）。
#[derive(Debug)]
pub(crate) struct Lists {
    versions: Rows,
    instances: Rows,
    results: Rows,
}

impl Lists {
    /// 出厂态：三张空账、没有轨道、都没对过表。
    pub(super) const fn new() -> Self {
        Self {
            versions: Rows::new(),
            instances: Rows::new(),
            results: Rows::new(),
        }
    }

    /// 某一张列表的账（只读）。
    pub(super) fn of(&self, list: List) -> &Rows {
        match list {
            List::Versions => &self.versions,
            List::Instances => &self.instances,
            List::Results => &self.results,
        }
    }

    /// 某一张列表的账（可写）。
    pub(super) fn of_mut(&mut self, list: List) -> &mut Rows {
        match list {
            List::Versions => &mut self.versions,
            List::Instances => &mut self.instances,
            List::Results => &mut self.results,
        }
    }

    /// **任意一张**列表还有轨道在跑（= 要不要订阅帧）。
    pub(super) fn any_animating(&self) -> bool {
        self.versions.is_animating() || self.instances.is_animating() || self.results.is_animating()
    }

    /// 定档 / 复位（`Pump::configure` 与测试的 `reset`）。
    pub(super) fn clear(&mut self) {
        self.versions.clear();
        self.instances.clear();
        self.results.clear();
    }

    /// 到期清理（三张都清，各自的「到期即删」出口留在 [`super::rows::Rows::expire`]）。
    pub(super) fn expire(&mut self, now_ms: f64) {
        self.versions.expire(now_ms);
        self.instances.expire(now_ms);
        self.results.expire(now_ms);
    }
}

impl super::Pump {
    /// **整批换掉**：这份清单不是逐行增删，而是「换了条件之后另一批东西」⇒ 当场对表、一条腿都不建。
    ///
    /// 判据由调用方给（内容库那张列表比的是**批次身份**，见 `pages/content/model/rows.rs`）；
    /// 本函数只管执行，判据不在这里——泵看不到检索条件，记一份就等于第二处「当前是哪一批」的真相。
    ///
    /// ## 实现为什么只有两行（不是新造一条路）
    ///
    /// 「清回出厂态（[`super::rows::Rows::clear`]）+ 喂同一份清单」走的就是 [`super::Pump::observe_rows`]
    /// 的**首次对表**那一支：`order = current = ids`、`seeded = true`、**不插轨道**、返回 `false`。
    /// 于是「第一帧」与「整批换掉」在时间轴上逐位同一条 —— 这也正是判据④要的口径：老行**当帧**
    /// 就从画的顺序里消失（不留退场幽灵），新行**也是当场落位**（它们已经是在册的行，没有进场腿）。
    /// 进场腿只发生在「同一批里追加」（翻页）：那时调用方报的是 [`super::Pump::observe_rows`]。
    ///
    /// 幂等：同一份清单再调一次还是「空账 + 对表」，落到的状态逐位相同（视图重建 / 一帧内多次
    /// 建模型都靠这条）。
    ///
    /// **只在 update 侧调**（与 [`super::Pump::observe_rows`] 同一条契约）：iced 先算订阅表后建视图。
    pub fn reseed_rows(&mut self, list: List, ids: &[&str]) {
        self.rows.of_mut(list).clear();
        self.observe_rows(list, ids);
    }
}
