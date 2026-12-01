//! 进度 / 阶段 / 运行时状态 / 实例摘要（磁贴与列表的唯一数据源）。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::super::LaunchArgsView;
use super::{InstanceId, LoaderInfo};

/// 字节进度；`total == 0` 表示总量未知（UI 转不确定态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Progress {
    /// 已完成量
    pub done: u64,
    /// 总量；0 = 未知
    pub total: u64,
}

impl Progress {
    /// 0.0~1.0；未知总量返回 0.0。
    pub fn ratio(self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }

    /// 总量是否已知。
    pub fn is_known(self) -> bool {
        self.total > 0
    }
}

/// 启动管线阶段（磁贴进度环的文案来源；D8 的 10 阶段在 P1 细化）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaunchStage {
    /// 下载资源
    Download,
    /// 校验文件
    Verify,
    /// 组装命令行并拉起进程
    Launch,
    /// 进程已起、等待游戏窗口（M28 的窗口检测阶段）
    Window,
}

impl LaunchStage {
    /// 磁贴上的阶段文案。
    pub fn label(self) -> &'static str {
        match self {
            Self::Download => "下载资源",
            Self::Verify => "校验文件",
            Self::Launch => "组装命令行",
            Self::Window => "等待窗口",
        }
    }
}

/// 实例运行时状态（磁贴的四种外观）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InstanceRuntime {
    /// 空闲
    #[default]
    Idle,
    /// 启动管线进行中
    Busy {
        /// 当前阶段
        stage: LaunchStage,
        /// 该阶段进度
        progress: Progress,
    },
    /// 游戏进程存活
    Running {
        /// 进程号（停止/诊断用）
        pid: u32,
    },
    /// 上次启动失败（磁贴显示「重试」）
    ///
    /// M161 之前这里只有一个 `reason: String`，而且里面已经写着「启动失败：…」——
    /// 界面再包一层就成了「英文前缀 + 中文句子」，中文界面则是「启动失败 · 启动失败：…」。
    /// 现在给的是结构化原因（见 [`crate::dto::LaunchFailureCause`]）：**没起来**与**起来又崩**是两种形状，
    /// 界面各说各的话（复审 P1-1：早先崩溃被说成「启动游戏进程失败」）。
    Failed {
        /// 这一场为什么是失败态
        cause: crate::dto::LaunchFailureCause,
    },
}

/// 实例来自哪个游戏根（M646）。
///
/// 为什么是这三档（不是「自建 / 其它」两档）：用户看到的列表同时混着三种来路，而三者的
/// **写入语义**各不相同，界面必须能分开说：
///
/// | 取值 | 根从哪来 | 我们能写吗 |
/// |---|---|---|
/// | [`Self::Configured`] | 用户在设置里指定的 `core.game_home`（`env.game`） | 能：档案、安装、隔离档都落在这里 |
/// | [`Self::Official`] | 官方启动器的标准位置（`paths::standard_game_home`） | **不能**：M274 的只读纪律，那是别人的目录 |
/// | [`Self::Extra`] | 既不是配置根、也不是官方标准位置的其它根 | 不能（同样只读） |
///
/// 第二个和第三个必须分开：把「第三方启动器的便携目录」说成「官方启动器留下的」是一句假话，
/// 而本枚举存在的理由就是让用户分清「哪个是官方那份」。判据落在**根的规范化比较键**上
/// （`crate::host::game` 的 `roots::key_of`），不落在「有没有档案」上——懒创建出来的档案
/// 仍属于它自己的根（`ext-` 档案可以住在官方根里）。
///
/// **今天 [`Self::Extra`] 不可达**：`HostEnv` 只带一个官方候选根（`standard_game: Option<PathBuf>`），
/// 所以 `roots::all` 最多给两个根。这一档是给「其它启动器目录根」留的分类位置，单元级判据见
/// `host::game::roots` 的用例；端到端只覆盖前两档。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstanceSource {
    /// 当前配置的那个根（`env.game`）
    Configured,
    /// 官方启动器的标准位置（`env.standard_game`）
    Official,
    /// 两者都不是的其它根（今天不可达，见类型文档）
    Extra,
}

/// 实例摘要：磁贴/列表视图唯一数据源。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceSummary {
    /// 稳定 id
    pub id: InstanceId,
    /// 显示名
    pub name: String,
    /// 游戏版本（如 1.20.4）
    pub mc_version: String,
    /// 加载器信息
    pub loader: LoaderInfo,
    /// ISO-8601 UTC 最后游玩时间；None = 从未启动
    pub last_played: Option<String>,
    /// 运行时状态
    pub runtime: InstanceRuntime,
    /// 实例图标路径（P0 直接给路径；P1 换成 core 提供的图像句柄）
    pub icon: Option<PathBuf>,
    /// 隔离档位（`isolated` / `shared` / `custom`；未知为空）
    pub isolation: String,
    /// 该实例绑定的版本 id（详情页/启动用）
    pub version_id: String,
    /// 版本本体是否在盘上（缺载荷时磁贴亮黄条）
    pub version_present: bool,
    /// 启动参数（M157：实例配置页「启动参数」区的数据；含三级回落后的生效值与版本门槛）
    pub launch: LaunchArgsView,
    /// 这个实例来自哪个游戏根（M646；理由见 [`InstanceSource`] 的表格）
    pub source: InstanceSource,
    /// 所属根的目录（M646；**只用于显示**）。
    ///
    /// 纪律：**任何逻辑分支都不许读它**——启动、删除、存档 / 模组定位都走 `host::game` 的
    /// 根反查（`game_for` / `Found`），那里用的是根对象与 `(根, 版本)` 的比较键，不是这一格。
    /// 它不是身份的来源（id 才是），改它不会改变任何行为；`host::game` 的用例
    /// `the_display_root_path_never_steers_the_instance_root` 钉着这条。
    pub root_path: PathBuf,
}
