//! 加载时的问题清单（M640 从 `document.rs` 拆出：那边贴着 400 行硬线，而 M640 要加一条
//! 「值是备份里抹掉的」）。

use std::fmt;

use crate::setting::schema::{SchemaCompat, SCHEMA_URL_PREFIX};

/// 加载时发现的问题（都不致命，配置照常用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadProblem {
    /// 文件里有、schema 不认识的键（整棵子树原样保留）。
    UnknownKey {
        /// 点分键；陌生子树按**最上层**节点报一次（不做逐叶展开）。
        key: String,
    },
    /// 已知键但值不合法（原样保留，等用户/AI 修）。
    InvalidValue {
        /// 点分键。
        key: String,
        /// 原因。
        reason: String,
    },
    /// 已知键的父路径类型不符（如 `download` 本该是对象却是字符串）。
    InvalidShape {
        /// 点分键。
        key: String,
        /// 原因。
        reason: String,
    },
    /// 值是备份里被抹掉的占位符：**已按未设置处理**（回到默认值），等用户重填。
    ///
    /// 与 [`Self::InvalidValue`] 分开的理由：那条说「原样保留」，而这里恰恰**不留**——占位符
    /// 冒充真值会让 UI / CurseForge 判「已配置」，然后请求 401/403（M640 复审 p2-2）。
    RedactedSecret {
        /// 点分键。
        key: String,
    },
    /// `schemaVersion` 镜像与 `$schema` 尾部不一致（以 `$schema` 为准）。
    SchemaVersionMismatch {
        /// 文件里写的整数。
        declared: u64,
        /// `$schema` 推出的 major。
        expected: u32,
    },
    /// 文件用的是已废弃键：值已按映射带到替代键，下次保存只写替代键。
    DeprecatedKey {
        /// 已废弃的键。
        key: String,
        /// 替代键。
        replaced_by: &'static str,
    },
    /// `$schema` 本身的状态（缺失 / 非法 / 更高版本等）。
    Schema(SchemaCompat),
    /// 有 `$schema` 字符串但认不出前缀（M40：值照读、文件按只读，不再静默回落默认值）。
    UnknownSchema {
        /// 文件里写的原串。
        url: String,
    },
}

impl fmt::Display for LoadProblem {
    /// 人读一行（CLI 的 `problems` 通道、日志与设置页共用一份文案）。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKey { key } => write!(f, "{key}：schema 不认识的键（已原样保留）"),
            Self::InvalidValue { key, reason } => write!(f, "{key}：值不合法（{reason}），已保留"),
            Self::InvalidShape { key, reason } => write!(f, "{key}：结构不符（{reason}）"),
            Self::RedactedSecret { key } => {
                write!(f, "{key}：值是备份里抹掉的占位符（已按未设置处理，请重填）")
            }
            Self::SchemaVersionMismatch { declared, expected } => {
                write!(
                    f,
                    "schemaVersion={declared} 不是 $schema 的 major {expected}"
                )
            }
            Self::DeprecatedKey { key, replaced_by } => write!(f, "{key}：改用 {replaced_by}"),
            Self::Schema(compat) => write!(f, "$schema 状态：{}", compat.as_str()),
            Self::UnknownSchema { url } => {
                write!(f, "$schema 认不出「{url}」，前缀需为 {SCHEMA_URL_PREFIX}")
            }
        }
    }
}
