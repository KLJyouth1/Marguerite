//! 运行时模式的持久化与启动恢复。
//!
//! 背景（本轮修复的根因）：`mode.switch` 过去只把
//! `bloom.parallel_enabled` 一个布尔写进 `config.yaml`，而运行时模式默认
//! `Agent` 且启动时**没有恢复逻辑**。于是用户切到 Plan / Ensemble / Omni
//! 后，重启就静默回落到 Agent —— 用户以为切了，实际没切。
//!
//! 单一事实源：[`ModeKind`] 的模式名（即 `modes/*.yaml` 的文件名）写入
//! `config.yaml` 的 `mode.current`；同时继续镜像 `bloom.parallel_enabled`，
//! 让老消费端（`gateway::chat` 的 Bloom 入口判定）语义不变。
//!
//! 兼容策略（旧配置不得崩）：
//! - 没有 `mode` 段 / `current` 为空 ⇒ 沿用历史语义：`bloom.parallel_enabled`
//!   true 恢复为 Bloom，否则 Agent。
//! - `current` 是已删除的模式名 ⇒ 记 `warn` 日志并回落默认 Agent。

use crate::mode::ModeKind;
use crate::persistence::config::Config;

/// 把「当前模式选择」写成**整份** mode 状态（而不是只写单个布尔）。
///
/// 两个字段必须原子地一起写：
/// - `mode.current`：权威模式名，启动恢复读它；
/// - `bloom.parallel_enabled`：向后兼容镜像，老消费端仍读这一位。
pub fn apply_mode_to_config(cfg: &mut Config, kind: ModeKind) {
    cfg.mode.current = kind.as_str().to_string();
    cfg.bloom.parallel_enabled = kind == ModeKind::Bloom;
}

/// 纯函数：从配置解析应当恢复为哪个运行时模式。
///
/// 坏数据只降级、绝不 panic —— 调用方拿到的一定是合法 [`ModeKind`]。
pub fn resolve_mode_from_config(cfg: &Config) -> ModeKind {
    let raw = cfg.mode.current.trim();
    if raw.is_empty() {
        // 旧配置（升级前没有 mode 段）：沿用历史语义，只认那一个布尔。
        if cfg.bloom.parallel_enabled {
            tracing::info!(
                "[mode] 配置未记录模式名（旧配置），按 bloom.parallel_enabled=true 恢复为 bloom"
            );
            return ModeKind::Bloom;
        }
        return ModeKind::Agent;
    }
    match ModeKind::from_name(raw) {
        Some(kind) => kind,
        None => {
            // 模式被删除 / YAML 改名 / 手改配置写错：明确降级，日志里带上原始值。
            tracing::warn!(
                persisted = raw,
                fallback = ModeKind::Agent.as_str(),
                "[mode] 磁盘上持久化的模式名已不存在（模式被删除或改名？），回落默认模式；请重新选择"
            );
            ModeKind::Agent
        }
    }
}

/// 启动恢复：从磁盘读取上一次选择的模式。
///
/// 这是运行时状态初始化的唯一入口（`runtime_mode_slot` 首次访问时调用）。
/// 读盘失败（权限 / 损坏 YAML）同样只降级 + 日志，不 panic。
pub fn restore_runtime_mode_from_disk() -> ModeKind {
    match Config::load() {
        Ok(cfg) => {
            let kind = resolve_mode_from_config(&cfg);
            tracing::info!(mode = kind.as_str(), "[mode] 已恢复上次选择的运行时模式");
            kind
        }
        Err(error) => {
            tracing::warn!(
                error = %error,
                "[mode] 读取配置失败，运行时模式回落默认 agent"
            );
            ModeKind::Agent
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 注入隔离配置目录（线程局部），返回 (临时目录, 原覆盖值) 供用例收尾还原。
    fn isolate_config_dir(label: &str) -> (PathBuf, Option<PathBuf>) {
        let tmp = crate::tests::test_serialization::unique_temp_path(label);
        std::fs::create_dir_all(&tmp).expect("创建隔离配置目录");
        let old = Config::current_config_dir_override();
        Config::set_config_dir_override(tmp.clone());
        (tmp, old)
    }

    fn restore_config_dir(tmp: &PathBuf, old: Option<PathBuf>) {
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = old);
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// 验收 1：切到 Plan → 持久化 → 重新构造状态（模拟重启）→ 仍是 Plan。
    ///
    /// 「不修就红」：修复前只写 `bloom.parallel_enabled`（Plan 与 Agent 都是
    /// false），恢复逻辑缺失 → 重新构造后拿到 Agent，本断言失败。
    #[test]
    fn switched_plan_mode_survives_persist_and_restore() {
        let (tmp, old) = isolate_config_dir("mode-persist-plan");

        let mut cfg = Config::default();
        apply_mode_to_config(&mut cfg, ModeKind::Plan);
        cfg.save().expect("模式状态应能落盘");

        // 真源（文件）：整份 mode 状态已写入，且旧布尔镜像一致。
        let on_disk = Config::load().expect("落盘后应可读回");
        assert_eq!(
            on_disk.mode.current, "plan",
            "模式名必须持久化到 mode.current"
        );
        assert!(
            !on_disk.bloom.parallel_enabled,
            "Plan 不是 Bloom，镜像位应为 false"
        );

        // 重新构造状态：等价于重启后首次 runtime_mode() 的恢复路径。
        let restored = restore_runtime_mode_from_disk();
        assert_eq!(
            restored,
            ModeKind::Plan,
            "重启后必须仍是 Plan，而不是静默回落 Agent"
        );

        restore_config_dir(&tmp, old);
    }

    /// 验收 2：磁盘上是已删除的模式名 → 回落默认且不 panic（坏数据只降级）。
    #[test]
    fn deleted_mode_name_falls_back_to_default_without_panic() {
        let (tmp, old) = isolate_config_dir("mode-persist-ghost");
        std::fs::create_dir_all(Config::config_dir()).expect("创建配置目录");
        std::fs::write(
            Config::config_path(),
            "model:\n  provider: deepseek\nmode:\n  current: ghost-mode-deleted\n",
        )
        .expect("写入含已删除模式名的配置");

        // 不 panic、返回合法默认值。
        let restored = restore_runtime_mode_from_disk();
        assert_eq!(
            restored,
            ModeKind::Agent,
            "磁盘上的模式名不存在时必须回落默认 Agent"
        );

        // 纯函数口径一致（同一份判定，避免两条路径漂移）。
        let cfg = Config::load().expect("坏模式名不应让整份配置解析失败");
        assert_eq!(resolve_mode_from_config(&cfg), ModeKind::Agent);

        restore_config_dir(&tmp, old);
    }

    /// 向后兼容：旧配置没有 mode 段时，只按历史布尔恢复，不得崩。
    #[test]
    fn legacy_config_without_mode_section_still_restores() {
        let legacy_bloom: Config =
            serde_yaml::from_str("bloom:\n  parallel_enabled: true\n").expect("旧配置必须可读");
        assert_eq!(resolve_mode_from_config(&legacy_bloom), ModeKind::Bloom);

        let legacy_plain: Config =
            serde_yaml::from_str("model:\n  provider: deepseek\n").expect("旧配置必须可读");
        assert_eq!(resolve_mode_from_config(&legacy_plain), ModeKind::Agent);
        assert_eq!(
            legacy_plain.mode.current, "",
            "缺 mode 段时 current 应为空（未选择）"
        );
    }

    /// 逐一确认：`modes/*.yaml` 的每一个真实模式都能写入并原样恢复。
    #[test]
    fn every_switchable_mode_roundtrips_through_config() {
        for kind in ModeKind::ALL {
            let mut cfg = Config::default();
            apply_mode_to_config(&mut cfg, *kind);
            assert_eq!(
                cfg.mode.current,
                kind.as_str(),
                "{} 的模式名应写入 mode.current",
                kind.as_str()
            );
            assert_eq!(
                cfg.bloom.parallel_enabled,
                *kind == ModeKind::Bloom,
                "{} 的 Bloom 镜像位不符",
                kind.as_str()
            );
            assert_eq!(
                resolve_mode_from_config(&cfg),
                *kind,
                "{} 未能从配置恢复",
                kind.as_str()
            );
            // YAML 往返（真实落盘格式，而不是只信内存）。
            let yaml = serde_yaml::to_string(&cfg).expect("序列化");
            let back: Config = serde_yaml::from_str(&yaml).expect("反序列化");
            assert_eq!(resolve_mode_from_config(&back), *kind);
        }
    }
}
