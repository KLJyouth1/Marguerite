//! Harness 运行台账（SQLite，`harness.db`）
//!
//! 数据链路对齐 Codex 的 `thread → turn → item` 三级事件：
//! `session_id`（会话）→ `run_id`（一次隔离执行）→ `id/seq`（追加写入的条目）。
//!
//! 设计约束：
//! - **追加写**：`harness_items` 由 SQLite trigger 拒绝 UPDATE / DELETE，
//!   与 [`crate::audit_store`] 的 append-only 同思路（同一防线，两套数据）。
//! - **诚实迁移**：`PRAGMA user_version` 不认识的高版本直接报错，不静默降级。
//! - **无 panic**：所有公开 API 返回 `Result`；调用方一律 best-effort，
//!   台账写失败绝不能影响主流程。
//! - **确定性回放**：`replay_digest` 只串接业务字段（`seq|type|name|status|tokens_in|
//!   tokens_out|elapsed_ms`），**不含时间戳**。依据 DeepInfer 的 batch-invariant /
//!   确定性采样思想：同一输入序列必须得到同一摘要，否则「回放」只是换个名字的日志。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use anyhow::{anyhow, bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};

/// 当前 schema 版本（见模块头的迁移约定）
///
/// v3（2026-12-03，工单 #33 / 设计册 §8.1a）：`harness_runs` 增活性监管列 + 新增
/// append-only 表 `run_activity`。旧库（v1/v2）由 [`RUN_LIVENESS_COLUMNS`] 逐列补列，
/// 历史行的 `state` 按 `status/ended_at_ms` 回填，不伪造心跳时间。
pub const SCHEMA_VERSION: i64 = 3;

/// 单 run 查询时返回的 items 上限
pub const MAX_ITEMS_PER_RUN: usize = 200;

/// 合法验收结论（与「完成门禁」的四个取值一致）。
///
/// - `passed`：有可复现证据（命令输出 / 产物回查）证明达成；
/// - `failed`：证据表明未达成；
/// - `unverified`：跑完了但**没有**验证证据（默认值，绝不拿 `status=ok` 冒充通过）；
/// - `unknown`：无法判定（例如外部系统超时、证据缺失）。
pub const VERDICTS: [&str; 4] = ["passed", "failed", "unverified", "unknown"];

/// 是否合法结论
pub fn is_valid_verdict(verdict: &str) -> bool {
    VERDICTS.contains(&verdict)
}

/// 合法活性状态（§8.1b 六态）。
///
/// **状态轴与结论轴不得互相冒充**：`state` 只回答「还在不在动」，`verdict` 只回答
/// 「做没做对」。「跑完了」（`state=succeeded`）不等于「做对了」（`verdict=passed`）。
pub const RUN_STATES: [&str; 6] = [
    "queued",
    "running",
    "stalled",
    "blocked",
    "failed",
    "succeeded",
];

/// 非终态（重启清扫与活性扫描的候选集，§8.5-3）
pub const UNFINISHED_RUN_STATES: [&str; 4] = ["queued", "running", "stalled", "blocked"];

/// 是否合法活性状态
pub fn is_valid_run_state(state: &str) -> bool {
    RUN_STATES.contains(&state)
}

/// 是否非终态
pub fn is_unfinished_run_state(state: &str) -> bool {
    UNFINISHED_RUN_STATES.contains(&state)
}

/// `harness_runs` 的监管增列（**单一真源**）。
///
/// 新库由 `SCHEMA_DDL` 直接带列，旧库由 `migrate_liveness_columns` 逐列
/// `ensure_column`；`run_liveness_columns_are_in_ddl` 单测把两侧钉在一起，
/// 杜绝「DDL 加了列、迁移漏了」这种升级即崩的漂移。
const RUN_LIVENESS_COLUMNS: [(&str, &str); 15] = [
    ("run_kind", "TEXT NOT NULL DEFAULT ''"),
    ("parent_run_id", "TEXT"),
    ("state", "TEXT NOT NULL DEFAULT 'queued'"),
    ("step", "INTEGER"),
    ("steps_total", "INTEGER"),
    ("last_heartbeat_at", "INTEGER"),
    ("last_activity_at", "INTEGER"),
    ("evidence", "TEXT NOT NULL DEFAULT '{}'"),
    ("stall_reason", "TEXT"),
    ("detached_at", "INTEGER"),
    ("lease_owner", "TEXT"),
    ("resumable", "INTEGER NOT NULL DEFAULT 0"),
    ("contract_hash", "TEXT"),
    ("superseded_by_run", "TEXT"),
    ("stall_code", "TEXT"),
];

/// run 落终态时推导结论：**只有显式验证**才能把 run 标成 `passed`，
/// 这里绝不假设「跑完了 = 达成」。
fn derive_verdict(status: &str) -> &'static str {
    if status == "ok" {
        "unverified"
    } else {
        "failed"
    }
}

/// `target` 列只存任务摘要，不存全文（隐私 + 体积防线：长任务 prompt 可达数十 KB）
pub const MAX_TARGET_CHARS: usize = 160;

/// 截断任务文本为可读摘要（按字符而非字节，避免切坏 CJK）
fn clamp_target(target: &str) -> String {
    let t = target.trim();
    if t.chars().count() <= MAX_TARGET_CHARS {
        return t.to_string();
    }
    let mut s: String = t.chars().take(MAX_TARGET_CHARS).collect();
    s.push('…');
    s
}

/// 一次工具/审批/检查点条目的写入形态
#[derive(Debug, Clone, Default)]
pub struct ItemRecord {
    /// 所属 run（`Harness::run_isolated` 的 run_id；纯工具钩子可留空）
    pub run_id: String,
    /// 所属会话
    pub session_id: String,
    /// 条目类型：tool_call | approval | checkpoint | hook | error | ...
    pub item_type: String,
    /// 条目名（工具名 / 检查点名 / 钩子名）
    pub name: String,
    /// 状态（默认 ok）
    pub status: String,
    /// 耗时（毫秒）
    pub elapsed_ms: u64,
    /// 入参 token
    pub tokens_in: u64,
    /// 出参 token
    pub tokens_out: u64,
    /// 是否成功
    pub ok: bool,
    /// 失败错误码
    pub error_code: Option<String>,
}

impl ItemRecord {
    /// 构造一条最小条目（默认 `status="ok"` / `ok=true`）
    pub fn new(item_type: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            run_id: String::new(),
            session_id: String::new(),
            item_type: item_type.into(),
            name: name.into(),
            status: "ok".to_string(),
            elapsed_ms: 0,
            tokens_in: 0,
            tokens_out: 0,
            ok: true,
            error_code: None,
        }
    }

    /// 指定所属会话
    pub fn with_session(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = session_id.into();
        self
    }

    /// 指定所属 run
    pub fn with_run(mut self, run_id: impl Into<String>) -> Self {
        self.run_id = run_id.into();
        self
    }

    /// 指定耗时 / token / 成败
    pub fn with_metrics(
        mut self,
        elapsed_ms: u64,
        tokens_in: u64,
        tokens_out: u64,
        ok: bool,
    ) -> Self {
        self.elapsed_ms = elapsed_ms;
        self.tokens_in = tokens_in;
        self.tokens_out = tokens_out;
        self.ok = ok;
        self.status = if ok { "ok".into() } else { "error".into() };
        self
    }

    /// 指定失败错误码
    pub fn with_error(mut self, code: impl Into<String>) -> Self {
        self.error_code = Some(code.into());
        self
    }
}

/// 一条 item 的读回形态（`seq` 即自增主键 id）
#[derive(Debug, Clone)]
pub struct ItemRow {
    pub seq: i64,
    pub item_type: String,
    pub name: String,
    pub status: String,
    pub elapsed_ms: i64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub ok: bool,
    pub error_code: Option<String>,
}

/// 一条 run 的读回形态（含条目与截断标记）
#[derive(Debug, Clone)]
pub struct RunRow {
    pub run_id: String,
    pub session_id: String,
    pub trace_id: String,
    pub target: String,
    pub status: String,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub elapsed_ms: Option<i64>,
    pub prompt_tokens: i64,
    pub output_tokens: i64,
    pub model: String,
    pub policy: String,
    /// 验收结论：`passed | failed | unverified | unknown`（见 [`VERDICTS`]）
    pub verdict: String,
    /// 活性状态：六态之一（见 [`RUN_STATES`]）。旧库回填值见 [`backfill_legacy_run_state`]。
    pub state: String,
    /// run 类型：`chat_turn | subagent | background | plan_step`（旧行为空串 = 未知）
    pub run_kind: String,
    pub item_count: i64,
    pub items: Vec<ItemRow>,
    /// 该 run 的 items 超过 [`MAX_ITEMS_PER_RUN`]
    pub items_truncated: bool,
}

/// 一次 run 的**活性台账行**（§8.1a 增列的读回形态）。
///
/// 与 [`RunRow`] 分开：`RunRow` 是「这次执行做了什么」的验收视图（items/verdict），
/// 本结构是「它现在还在不在动」的监管视图（state/heartbeat/evidence）。
/// 两张视图共用同一行数据，但**字段语义不得互串**（状态轴 ≠ 结论轴）。
#[derive(Debug, Clone)]
pub struct LivenessRow {
    pub run_id: String,
    pub session_id: String,
    pub run_kind: String,
    pub parent_run_id: Option<String>,
    pub target: String,
    /// 六态之一（[`RUN_STATES`]）
    pub state: String,
    /// 旧执行状态轴（`running`/`ok`/`failed`），保留只为兼容既有视图
    pub status: String,
    pub verdict: String,
    pub error_code: Option<String>,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub last_heartbeat_at: Option<i64>,
    pub last_activity_at: Option<i64>,
    /// 未知 = `None`（UI 显「—」，不得填 0）
    pub step: Option<i64>,
    pub steps_total: Option<i64>,
    /// 活性证据四件套快照（JSON 原文，解析见 `harness::liveness::LivenessEvidence`）
    pub evidence: String,
    pub stall_reason: Option<String>,
    pub stall_code: Option<String>,
    pub detached_at: Option<i64>,
    pub lease_owner: Option<String>,
    pub resumable: bool,
    pub contract_hash: Option<String>,
    pub superseded_by_run: Option<String>,
}

/// 一次活性写入。**`None` 表示「不改这一列」**，不是「把它清成 NULL」——
/// 心跳只带时间戳时，已知的 step / 契约哈希必须留在原处，不能被空值冲掉。
#[derive(Debug, Clone, Default)]
pub struct LivenessUpdate<'a> {
    pub run_id: &'a str,
    pub state: Option<&'a str>,
    pub step: Option<i64>,
    pub steps_total: Option<i64>,
    pub heartbeat_at_ms: Option<i64>,
    pub activity_at_ms: Option<i64>,
    pub evidence_json: Option<&'a str>,
    pub stall_reason: Option<&'a str>,
    pub stall_code: Option<&'a str>,
    /// 恢复（黄/红解除）时置 true 清空判红依据
    pub clear_stall: bool,
    pub detached_at_ms: Option<i64>,
    pub lease_owner: Option<&'a str>,
    pub resumable: Option<bool>,
    pub contract_hash: Option<&'a str>,
}

/// 一条监管活动（心跳 / 状态迁移 / 处置动作），append-only。
///
/// 带 `Default`：单测与调用点用 `..Default::default()` 只填关心的一两个字段，
/// 空串/`None`/0 都是合法缺省（`at_ms = 0` 由台账补当前时间，见 `append_activity`）。
#[derive(Debug, Clone, Default)]
pub struct ActivityRecord {
    pub run_id: String,
    pub session_id: String,
    /// `heartbeat` | `state_change` | `stall_suspected` | `stalled` | `recovered` |
    /// `blocked` | `detached` | `terminated` | `retried` | `reassigned` |
    /// `dispatch_audit` | `restart_sweep` | `reaped`
    pub kind: String,
    pub state: String,
    /// 动作主体：`turn` | `daemon` | `supervisor` | `user` | `ui`
    pub actor: String,
    pub reason: Option<String>,
    pub evidence_json: String,
    pub at_ms: i64,
}

/// 一条活动记录的读回形态
#[derive(Debug, Clone)]
pub struct ActivityRow {
    pub id: i64,
    pub run_id: String,
    pub kind: String,
    pub state: String,
    pub actor: String,
    pub reason: Option<String>,
    pub evidence: String,
    pub at_ms: i64,
}

/// 新 run 登记（§8.1b：`queued` 也是可观测状态，不是「还没开始所以没有行」）
#[derive(Debug, Clone, Default)]
pub struct RunRegistration<'a> {
    pub run_id: &'a str,
    pub session_id: &'a str,
    pub target: &'a str,
    /// `chat_turn` | `subagent` | `background` | `plan_step`
    pub run_kind: &'a str,
    pub parent_run_id: Option<&'a str>,
    /// `turn` | `daemon` | `ui`
    pub lease_owner: Option<&'a str>,
    pub state: &'a str,
    pub model: &'a str,
    pub policy: &'a str,
    pub contract_hash: Option<&'a str>,
}

/// 台账总览（`harness.ledger.status` 的数据源）
#[derive(Debug, Clone, Default)]
pub struct LedgerStatus {
    pub runs: i64,
    pub items: i64,
    pub bytes: u64,
    pub oldest_ts_ms: Option<i64>,
    pub newest_ts_ms: Option<i64>,
    /// 真实计数：已落终态的 run 里 `status="ok"` 的百分比（0..100）
    pub success_rate: f64,
    pub avg_elapsed_ms: f64,
    pub p95_elapsed_ms: f64,
    pub tokens_in: i64,
    pub tokens_out: i64,
    pub last_error: Option<String>,
    /// 验收结论分布（`passed / failed / unverified / unknown` 的真实计数）
    pub verdicts: std::collections::BTreeMap<String, i64>,
}

/// 回放摘要
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayDigest {
    pub digest: String,
    pub item_count: i64,
}

/// SQLite 运行台账
pub struct HarnessLedger {
    conn: Mutex<Connection>,
    path: PathBuf,
}

impl HarnessLedger {
    /// 打开（或创建）指定路径的台账库
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(&path)?;

        // WAL + NORMAL：台账是旁路观测数据，换取出入吞吐；崩溃丢最后一条可接受。
        // journal_mode 会返回一行，必须用 query_row 读，不能用 execute_batch。
        let mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            tracing::debug!(mode = %mode, "harness 台账未能切到 WAL，继续以当前模式运行");
        }
        conn.execute_batch("PRAGMA synchronous=NORMAL;")?;

        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > SCHEMA_VERSION {
            bail!(
                "unsupported schema version {version}（harness.db 由更高版本写入，本引擎仅支持 {SCHEMA_VERSION}）"
            );
        }
        // 0：全新库；1：v1 旧库（无 verdict 列）；2：v2（有 verdict、无监管列）；3：当前版本。
        // 迁移必须**先于** DDL：`idx_harness_runs_verdict` / `idx_runs_state` 引用后加的列，
        // 在旧库上先建索引会直接 SQL 报错（真机测试捕获）。
        if version == 1 {
            // v1 → v2：补 `verdict` 列。新库由 DDL 直接带列，这里只处理旧库；
            // 用 table_info 探测而不是盲目 ALTER，避免「DDL 已建好列」时重复加列报错。
            if table_exists(&conn, "harness_runs")?
                && !has_column(&conn, "harness_runs", "verdict")?
            {
                conn.execute_batch(
                    "ALTER TABLE harness_runs ADD COLUMN verdict TEXT NOT NULL DEFAULT 'unverified';",
                )?;
            }
        }
        // v1/v2 → v3：监管列 + `run_activity` 表。**每次打开都跑一遍 ensure 循环**（幂等），
        // 而不是只在 `version < 3` 时跑：历史上出现过「version 写了但列缺失」的半升级态，
        // 幂等探测比信任版本号更便宜，也更符合本模块「诚实迁移」的口径。
        // 全新库（version=0）此时表还不存在，`migrate_liveness_columns` 直接跳过，
        // 由紧随其后的 `SCHEMA_DDL` 一次建全（新库不需要补列）。
        migrate_liveness_columns(&conn)?;
        if version < 3 && table_exists(&conn, "harness_runs")? {
            backfill_legacy_run_state(&conn)?;
        }
        // 幂等 DDL（防止「version 写了但表缺失」）
        conn.execute_batch(SCHEMA_DDL)?;
        if version < SCHEMA_VERSION {
            conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
        }

        Ok(Self {
            conn: Mutex::new(conn),
            path,
        })
    }

    /// 默认路径：`Config::data_dir()/harness.db`
    ///
    /// **测试态**重定向到进程级临时文件：`run_isolated` / usage 钩子的单测会真实写入，
    /// 绝不能污染用户的 `harness.db`（与 `usage::ledger_path` 同一纪律）。
    pub fn open_default() -> Result<Self> {
        Self::open(default_path())
    }

    /// 数据库文件路径
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| anyhow!("harness 台账连接锁已中毒"))
    }

    /// 记录一次 run 开始（`status="running"`）
    pub fn record_run_start(
        &self,
        run_id: &str,
        session_id: &str,
        trace_id: &str,
        target: &str,
        model: &str,
        policy: &str,
    ) -> Result<()> {
        let conn = self.lock()?;
        let target = clamp_target(target);
        let started = now_ms();
        // 状态轴同步：`record_run_start` 只在执行体真的开始时被调用，
        // 因此落 `running`；`queued`（拿到 id 但没拿到并发许可）由
        // [`Self::register_run`] 负责，两者不互冒充。
        conn.execute(
            "INSERT INTO harness_runs
                (run_id, session_id, trace_id, target, status, started_at_ms, model, policy,
                 state, last_activity_at, last_heartbeat_at)
             VALUES (?1, ?2, ?3, ?4, 'running', ?5, ?6, ?7, 'running', ?5, ?5)",
            params![run_id, session_id, trace_id, target, started, model, policy],
        )?;
        Ok(())
    }

    /// 记录一次 run 结束：回填状态 / 耗时 / token / 模型 / 错误码。
    ///
    /// run 行不存在时**不补写幽灵行**（那会让台账伪造一次没发生的执行），直接 no-op。
    pub fn record_run_finish(
        &self,
        run_id: &str,
        status: &str,
        prompt_tokens: u64,
        output_tokens: u64,
        model: &str,
        error_code: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock()?;
        let started: Option<i64> = conn
            .query_row(
                "SELECT started_at_ms FROM harness_runs WHERE run_id = ?1",
                params![run_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(started) = started else {
            return Ok(());
        };
        let ended = now_ms();
        let elapsed = (ended - started).max(0);
        // 状态轴收口：`ok` → `succeeded`（跑完了），其余 → `failed`。
        // **达成与否仍由 verdict 表达**（`status=ok` 只给 `unverified`），两轴不互冒充。
        let state = if status == "ok" {
            "succeeded"
        } else {
            "failed"
        };
        conn.execute(
            "UPDATE harness_runs SET
                status = ?2,
                ended_at_ms = ?3,
                elapsed_ms = ?4,
                prompt_tokens = ?5,
                output_tokens = ?6,
                model = ?7,
                error_code = ?8,
                verdict = ?9,
                state = ?10,
                stall_reason = NULL,
                stall_code = NULL
             WHERE run_id = ?1",
            params![
                run_id,
                status,
                ended,
                elapsed,
                saturate(prompt_tokens),
                saturate(output_tokens),
                model,
                error_code,
                derive_verdict(status),
                state
            ],
        )?;
        Ok(())
    }

    /// 显式写入验收结论（由完成门禁 / 人工复核调用）。
    ///
    /// 返回 `Ok(false)` 表示 run 不存在 —— **不补写幽灵行**（那会伪造一次没发生的执行）。
    pub fn set_verdict(&self, run_id: &str, verdict: &str) -> Result<bool> {
        if !is_valid_verdict(verdict) {
            bail!("非法 verdict `{verdict}`，仅支持 {VERDICTS:?}");
        }
        let conn = self.lock()?;
        let changed = conn.execute(
            "UPDATE harness_runs SET verdict = ?2 WHERE run_id = ?1",
            params![run_id, verdict],
        )?;
        Ok(changed > 0)
    }

    // ==================== 监管协议（#33 · §8.1a / §8.4 / §8.5）====================

    /// 登记一条 run（含 `queued`：拿到 id 但还没拿到并发许可）。
    ///
    /// 行已存在时**只补元数据、不回卷时间**（`started_at_ms` 不在 UPDATE 列里）：
    /// 重复登记不得把一次已开始的执行伪装成刚开始。
    pub fn register_run(&self, reg: &RunRegistration<'_>) -> Result<()> {
        if !is_valid_run_state(reg.state) {
            bail!("非法 state `{}`，仅支持 {RUN_STATES:?}", reg.state);
        }
        let conn = self.lock()?;
        let now = now_ms();
        conn.execute(
            "INSERT INTO harness_runs
                (run_id, session_id, trace_id, target, status, started_at_ms, model, policy,
                 run_kind, parent_run_id, state, lease_owner, last_activity_at, contract_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(run_id) DO UPDATE SET
                run_kind = CASE WHEN harness_runs.run_kind = '' THEN excluded.run_kind
                                ELSE harness_runs.run_kind END,
                parent_run_id = COALESCE(harness_runs.parent_run_id, excluded.parent_run_id),
                lease_owner = COALESCE(excluded.lease_owner, harness_runs.lease_owner),
                contract_hash = COALESCE(excluded.contract_hash, harness_runs.contract_hash)",
            params![
                reg.run_id,
                reg.session_id,
                reg.run_id,
                clamp_target(reg.target),
                if reg.state == "queued" {
                    "queued"
                } else {
                    "running"
                },
                now,
                reg.model,
                reg.policy,
                reg.run_kind,
                reg.parent_run_id,
                reg.state,
                reg.lease_owner,
                if reg.state == "queued" {
                    None
                } else {
                    Some(now)
                },
                reg.contract_hash,
            ],
        )?;
        Ok(())
    }

    /// 并发许可到手 → `running`（心跳与活动时钟同时起算）。
    ///
    /// 返回 `Ok(false)` = 台账里没有这条 run（不补写幽灵行）。
    pub fn mark_run_running(&self, run_id: &str) -> Result<bool> {
        let conn = self.lock()?;
        let now = now_ms();
        let changed = conn.execute(
            "UPDATE harness_runs SET
                state = 'running', status = 'running',
                last_heartbeat_at = ?2, last_activity_at = ?2
             WHERE run_id = ?1 AND ended_at_ms IS NULL",
            params![run_id, now],
        )?;
        Ok(changed > 0)
    }

    /// 写一次活性观测（心跳 / 证据 / 状态迁移）。全 `None` 字段不参与 UPDATE。
    ///
    /// 状态值必须合法（六态）；终态 run 拒绝再被写活性——「已经结束的 run 突然又心跳」
    /// 是状态卡说谎的典型形态，宁可丢弃这次观测。
    pub fn set_run_liveness(&self, u: &LivenessUpdate<'_>) -> Result<bool> {
        if let Some(state) = u.state {
            if !is_valid_run_state(state) {
                bail!("非法 state `{state}`，仅支持 {RUN_STATES:?}");
            }
        }
        let mut sets: Vec<String> = Vec::new();
        let mut args: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Text(u.run_id.to_string())];
        // 占位符序号 = 该值在 args 里的下标（`?1` 恒为 run_id）。
        // 用 `args.len()` 而不是 `sets.len()+偏移`：`clear_stall` 会推入不带参数的
        // 字面量 SET（`NULL`），按 sets 计数会把后面的参数全体错位一格。
        {
            let mut push = |column: &str, value: rusqlite::types::Value| {
                args.push(value);
                sets.push(format!("{column} = ?{}", args.len()));
            };
            if let Some(v) = u.state {
                push("state", rusqlite::types::Value::Text(v.to_string()));
            }
            if let Some(v) = u.step {
                push("step", rusqlite::types::Value::Integer(v));
            }
            if let Some(v) = u.steps_total {
                push("steps_total", rusqlite::types::Value::Integer(v));
            }
            if let Some(v) = u.heartbeat_at_ms {
                push("last_heartbeat_at", rusqlite::types::Value::Integer(v));
            }
            if let Some(v) = u.activity_at_ms {
                push("last_activity_at", rusqlite::types::Value::Integer(v));
            }
            if let Some(v) = u.evidence_json {
                push("evidence", rusqlite::types::Value::Text(v.to_string()));
            }
            if !u.clear_stall {
                if let Some(v) = u.stall_reason {
                    push("stall_reason", rusqlite::types::Value::Text(v.to_string()));
                }
                if let Some(v) = u.stall_code {
                    push("stall_code", rusqlite::types::Value::Text(v.to_string()));
                }
            }
            if let Some(v) = u.detached_at_ms {
                push("detached_at", rusqlite::types::Value::Integer(v));
            }
            if let Some(v) = u.lease_owner {
                push("lease_owner", rusqlite::types::Value::Text(v.to_string()));
            }
            if let Some(v) = u.resumable {
                push(
                    "resumable",
                    rusqlite::types::Value::Integer(if v { 1 } else { 0 }),
                );
            }
            if let Some(v) = u.contract_hash {
                push("contract_hash", rusqlite::types::Value::Text(v.to_string()));
            }
        }
        // 字面量 SET 不带参数，必须放在闭包之后：闭包同时可变借用 sets/args。
        if u.clear_stall {
            sets.push("stall_reason = NULL".to_string());
            sets.push("stall_code = NULL".to_string());
        }
        if sets.is_empty() {
            return Ok(false);
        }
        let sql = format!(
            "UPDATE harness_runs SET {} WHERE run_id = ?1 AND ended_at_ms IS NULL",
            sets.join(", ")
        );
        let conn = self.lock()?;
        let changed = conn.execute(&sql, rusqlite::params_from_iter(args.iter()))?;
        Ok(changed > 0)
    }

    /// 追加一条监管活动（心跳 / 迁移 / 处置），返回自增 id（处置回执要能指回它）。
    pub fn append_activity(&self, a: &ActivityRecord) -> Result<i64> {
        if a.run_id.trim().is_empty() {
            bail!("run_activity 必须挂在具体 run 上（run_id 为空）");
        }
        if !a.state.is_empty() && !is_valid_run_state(&a.state) {
            bail!("非法 state `{}`，仅支持 {RUN_STATES:?}", a.state);
        }
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO run_activity
                (run_id, session_id, kind, state, actor, reason, evidence, at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                a.run_id,
                a.session_id,
                a.kind,
                a.state,
                a.actor,
                a.reason,
                if a.evidence_json.is_empty() {
                    "{}"
                } else {
                    a.evidence_json.as_str()
                },
                if a.at_ms > 0 { a.at_ms } else { now_ms() }
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// 读回某 run 的活动流水（按时间倒序，最多 `limit` 条，夹在 1..=200）。
    pub fn list_activity(&self, run_id: &str, limit: usize) -> Result<Vec<ActivityRow>> {
        let limit = limit.clamp(1, 200);
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, run_id, kind, state, actor, reason, evidence, at_ms
             FROM run_activity WHERE run_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![run_id, limit as i64], |r| {
            Ok(ActivityRow {
                id: r.get(0)?,
                run_id: r.get(1)?,
                kind: r.get(2)?,
                state: r.get(3)?,
                actor: r.get(4)?,
                reason: r.get(5)?,
                evidence: r.get(6)?,
                at_ms: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// 单条 run 的活性行（`runs.liveness.get` 的数据源）。
    pub fn get_run_liveness(&self, run_id: &str) -> Result<Option<LivenessRow>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                &format!("{} WHERE run_id = ?1", liveness_select()),
                params![run_id],
                map_liveness_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 按状态集合过滤的活性行（`runs.liveness.list` / 重启清扫的数据源）。
    ///
    /// `states` 为空表示不过滤；非法状态名直接报错（而不是静默返回空表——
    /// 「查不到」和「查询写错」必须能区分）。
    pub fn list_runs_by_states(
        &self,
        states: &[&str],
        session: Option<&str>,
        limit: usize,
    ) -> Result<Vec<LivenessRow>> {
        for s in states {
            if !is_valid_run_state(s) {
                bail!("非法 state `{s}`，仅支持 {RUN_STATES:?}");
            }
        }
        let limit = limit.clamp(1, 200);
        let conn = self.lock()?;
        let mut sql = liveness_select();
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        let mut preds: Vec<String> = Vec::new();
        if !states.is_empty() {
            let marks = states.iter().map(|_| "?").collect::<Vec<_>>().join(",");
            preds.push(format!("state IN ({marks})"));
            for s in states {
                args.push(rusqlite::types::Value::Text(s.to_string()));
            }
        }
        if let Some(s) = session {
            preds.push("session_id = ?".to_string());
            args.push(rusqlite::types::Value::Text(s.to_string()));
        }
        if !preds.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&preds.join(" AND "));
        }
        // 扫描序：非终态优先、其次按最后活动升序（最久没动的排在最前，供自检先处理）。
        sql.push_str(" ORDER BY started_at_ms DESC LIMIT ?");
        args.push(rusqlite::types::Value::Integer(limit as i64));
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), map_liveness_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// 数某 run 的 item 条数（E4 工具回执证据 / 重试副作用红线的取数点）。
    ///
    /// `run_id=None` 统计全表、`item_type=None` 不限类型 —— 自检要用「全表是否为空」
    /// 判断 E4 证据面是否根本不存在，不能只数某一个 run。
    pub fn count_run_items(&self, run_id: Option<&str>, item_type: Option<&str>) -> Result<i64> {
        let conn = self.lock()?;
        let mut sql = String::from("SELECT COUNT(*) FROM harness_items WHERE 1 = 1");
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(id) = run_id {
            sql.push_str(" AND run_id = ?");
            args.push(rusqlite::types::Value::Text(id.to_string()));
        }
        if let Some(t) = item_type {
            sql.push_str(" AND item_type = ?");
            args.push(rusqlite::types::Value::Text(t.to_string()));
        }
        let n: i64 = conn.query_row(&sql, rusqlite::params_from_iter(args.iter()), |r| r.get(0))?;
        Ok(n)
    }

    /// 该 run 最后一条 item 的状态（E4 的 `last_state`，回答「停在成功还是错误上」）。
    pub fn latest_run_item_state(&self, run_id: &str) -> Result<Option<String>> {
        let conn = self.lock()?;
        let state: Option<String> = conn
            .query_row(
                "SELECT status FROM harness_items WHERE run_id = ?1 ORDER BY id DESC LIMIT 1",
                params![run_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(state)
    }

    /// **先占终态位再动手**（§8.4 终止纪律）：只有把 `running` 翻成终态的那一个调用者
    /// 赢，返回 `false` 表示已经收口过（或行不存在），调用方必须停止后续的 kill/记账。
    ///
    /// `verdict='unknown'`：被外部终止不等于「做错了」，达成与否无从判定。
    pub fn claim_terminal_run(&self, run_id: &str, error_code: &str) -> Result<bool> {
        let conn = self.lock()?;
        let started: Option<i64> = conn
            .query_row(
                "SELECT started_at_ms FROM harness_runs WHERE run_id = ?1",
                params![run_id],
                |r| r.get(0),
            )
            .optional()?;
        if started.is_none() {
            return Ok(false);
        }
        let ended = now_ms();
        let elapsed = (ended - started.unwrap_or(ended)).max(0);
        let changed = conn.execute(
            "UPDATE harness_runs SET
                state = 'failed', status = 'failed', ended_at_ms = ?2,
                elapsed_ms = ?3, error_code = ?4, verdict = 'unknown',
                stall_reason = NULL, stall_code = NULL
             WHERE run_id = ?1 AND ended_at_ms IS NULL",
            params![run_id, ended, elapsed, error_code],
        )?;
        Ok(changed > 0)
    }

    /// 重启清扫：把一条「台账说在跑、进程里已无执行体」的 run 收口。
    ///
    /// 六态表里没有 `interrupted`（§8.1b），本册按「failed 子因走 error_code」的映射
    /// 纪律落成 `failed` + `error_code='orphaned'`，并把「能不能续跑」如实留在
    /// `resumable` 上，由 UI 决定是否给出「断点续跑」按钮。
    pub fn mark_run_orphaned(&self, run_id: &str, note: &str) -> Result<bool> {
        let conn = self.lock()?;
        let ended = now_ms();
        let started: Option<i64> = conn
            .query_row(
                "SELECT started_at_ms FROM harness_runs WHERE run_id = ?1",
                params![run_id],
                |r| r.get(0),
            )
            .optional()?;
        if started.is_none() {
            return Ok(false);
        }
        let elapsed = ended - started.unwrap_or(ended);
        // 终态单发布者（§8.4）：`ended_at_ms IS NULL` 就是 CAS 的比较位。
        // 返回值必须来自**实际改写行数**，否则第二次清扫会拿着 `true` 再发一遍
        // 「孤儿回执」事件，UI 与台账各收到两条互相打脸的收口记录。
        let changed = conn.execute(
            "UPDATE harness_runs SET
                state = 'failed', status = 'failed', ended_at_ms = ?2,
                elapsed_ms = ?3, error_code = 'orphaned', verdict = 'unknown',
                stall_reason = ?4, stall_code = 'RUN_ORPHANED'
             WHERE run_id = ?1 AND ended_at_ms IS NULL",
            params![run_id, ended, elapsed.max(0), note],
        )?;
        Ok(changed > 0)
    }

    /// 重试：旧 run 收口为 `failed(error_code='retried')` 并留下新 run 的血缘。
    ///
    /// 与 [`Self::supersede_run`] 的区别只在一个字：`retried` 是「同一个人重做」，
    /// `superseded` 是「换人重做」，§11.1 的返工率要把两者分开数。
    pub fn mark_run_retried(&self, old_run_id: &str, new_run_id: &str) -> Result<bool> {
        let conn = self.lock()?;
        let ended = now_ms();
        let started: Option<i64> = conn
            .query_row(
                "SELECT started_at_ms FROM harness_runs WHERE run_id = ?1",
                params![old_run_id],
                |r| r.get(0),
            )
            .optional()?;
        if started.is_none() {
            return Ok(false);
        }
        let elapsed = (ended - started.unwrap_or(ended)).max(0);
        let changed = conn.execute(
            "UPDATE harness_runs SET
                state = 'failed', status = 'failed', ended_at_ms = ?2,
                elapsed_ms = ?3, error_code = 'retried', verdict = 'unknown',
                superseded_by_run = ?4, stall_reason = NULL, stall_code = NULL
             WHERE run_id = ?1 AND ended_at_ms IS NULL",
            params![old_run_id, ended, elapsed, new_run_id],
        )?;
        Ok(changed > 0)
    }

    /// 改派：旧 run 记 `superseded_by_run` 并收口为 `failed(error_code='superseded')`。
    ///
    /// `verdict` 落成 `unknown`（不是 `failed`）：被改派不代表它做错了，只代表换人重做。
    pub fn supersede_run(&self, old_run_id: &str, new_run_id: &str) -> Result<bool> {
        let conn = self.lock()?;
        let ended = now_ms();
        let changed = conn.execute(
            "UPDATE harness_runs SET
                state = 'failed', status = 'failed', ended_at_ms = ?3,
                error_code = 'superseded', verdict = 'unknown', superseded_by_run = ?2
             WHERE run_id = ?1 AND ended_at_ms IS NULL",
            params![old_run_id, new_run_id, ended],
        )?;
        Ok(changed > 0)
    }

    /// 追加一条 item，返回其 `seq`（全局单调自增 id）
    pub fn record_item(&self, item: ItemRecord) -> Result<i64> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO harness_items
                (run_id, session_id, item_type, name, status, elapsed_ms,
                 tokens_in, tokens_out, ok, error_code)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                item.run_id,
                item.session_id,
                item.item_type,
                item.name,
                item.status,
                saturate(item.elapsed_ms),
                saturate(item.tokens_in),
                saturate(item.tokens_out),
                if item.ok { 1i64 } else { 0i64 },
                item.error_code
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// 总览：真实计数 + 文件体积 + 真实耗时统计
    pub fn status(&self) -> Result<LedgerStatus> {
        let conn = self.lock()?;
        let runs: i64 = conn.query_row("SELECT COUNT(*) FROM harness_runs", [], |r| r.get(0))?;
        let items: i64 = conn.query_row("SELECT COUNT(*) FROM harness_items", [], |r| r.get(0))?;
        let oldest: Option<i64> = conn
            .query_row("SELECT MIN(started_at_ms) FROM harness_runs", [], |r| {
                r.get(0)
            })
            .optional()?
            .flatten();
        let newest: Option<i64> = conn
            .query_row("SELECT MAX(started_at_ms) FROM harness_runs", [], |r| {
                r.get(0)
            })
            .optional()?
            .flatten();

        let finished: i64 = conn.query_row(
            "SELECT COUNT(*) FROM harness_runs WHERE ended_at_ms IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        let ok_runs: i64 = conn.query_row(
            "SELECT COUNT(*) FROM harness_runs WHERE ended_at_ms IS NOT NULL AND status = 'ok'",
            [],
            |r| r.get(0),
        )?;
        let success_rate = if finished > 0 {
            ok_runs as f64 * 100.0 / finished as f64
        } else {
            0.0
        };

        let mut elapsed: Vec<i64> = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT elapsed_ms FROM harness_runs WHERE elapsed_ms IS NOT NULL ORDER BY elapsed_ms ASC",
            )?;
            let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
            for v in rows {
                elapsed.push(v?);
            }
        }
        let avg_elapsed_ms = if elapsed.is_empty() {
            0.0
        } else {
            elapsed.iter().sum::<i64>() as f64 / elapsed.len() as f64
        };
        let p95_elapsed_ms = percentile95(&elapsed);

        let tokens_in: i64 = conn.query_row(
            "SELECT COALESCE(SUM(prompt_tokens), 0) FROM harness_runs",
            [],
            |r| r.get(0),
        )?;
        let tokens_out: i64 = conn.query_row(
            "SELECT COALESCE(SUM(output_tokens), 0) FROM harness_runs",
            [],
            |r| r.get(0),
        )?;

        // 最近一次错误：先看 run 级，再退到 item 级（工具调用失败）
        let last_error: Option<String> = conn
            .query_row(
                "SELECT error_code FROM harness_runs
                 WHERE error_code IS NOT NULL AND error_code <> ''
                 ORDER BY started_at_ms DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?
            .or_else(|| {
                conn.query_row(
                    "SELECT error_code FROM harness_items
                     WHERE error_code IS NOT NULL AND error_code <> ''
                     ORDER BY id DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten()
            });

        let bytes = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);

        // 验收结论分布：四个取值都建键（缺的报 0），前端不必自己补默认值。
        let mut verdicts: std::collections::BTreeMap<String, i64> =
            VERDICTS.iter().map(|v| (v.to_string(), 0)).collect();
        {
            let mut stmt =
                conn.prepare("SELECT verdict, COUNT(*) FROM harness_runs GROUP BY verdict")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            for row in rows {
                let (k, v) = row?;
                verdicts.insert(k, v);
            }
        }

        Ok(LedgerStatus {
            runs,
            items,
            bytes,
            oldest_ts_ms: oldest,
            newest_ts_ms: newest,
            success_rate,
            avg_elapsed_ms,
            p95_elapsed_ms,
            tokens_in,
            tokens_out,
            last_error,
            verdicts,
        })
    }

    /// 查询 run（可按 session / run_id 过滤），每个 run 附带最多
    /// [`MAX_ITEMS_PER_RUN`] 条 items。
    ///
    /// `limit` 会被夹到 `1..=100`；返回值的 `truncated` 同时覆盖
    /// 「run 列表被 limit 截断」与「某 run 的 items 被截断」。
    pub fn query(
        &self,
        session_key: Option<&str>,
        run_id: Option<&str>,
        limit: usize,
    ) -> Result<(Vec<RunRow>, bool)> {
        self.query_filtered(session_key, run_id, None, limit)
    }

    /// 同 [`Self::query`]，额外支持按验收结论过滤（`verdict=None` 表示不过滤）。
    ///
    /// SQL 用动态拼接 + `Value` 参数，避免「固定占位符 + 空串占位」那种易错写法。
    pub fn query_filtered(
        &self,
        session_key: Option<&str>,
        run_id: Option<&str>,
        verdict: Option<&str>,
        limit: usize,
    ) -> Result<(Vec<RunRow>, bool)> {
        let limit = limit.clamp(1, 100);
        let conn = self.lock()?;

        // 动态 WHERE：只拼固定片段，值一律走参数绑定。
        let mut sql = String::from(
            "SELECT run_id, session_id, trace_id, target, status, started_at_ms,
                    ended_at_ms, elapsed_ms, prompt_tokens, output_tokens, model, policy,
                    verdict, state, run_kind
             FROM harness_runs WHERE 1 = 1",
        );
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(rid) = run_id {
            sql.push_str(" AND run_id = ?");
            args.push(rusqlite::types::Value::Text(rid.to_string()));
        }
        if let Some(sk) = session_key {
            sql.push_str(" AND session_id = ?");
            args.push(rusqlite::types::Value::Text(sk.to_string()));
        }
        if let Some(v) = verdict {
            if !is_valid_verdict(v) {
                bail!("非法 verdict `{v}`，仅支持 {VERDICTS:?}");
            }
            sql.push_str(" AND verdict = ?");
            args.push(rusqlite::types::Value::Text(v.to_string()));
        }
        sql.push_str(" ORDER BY started_at_ms DESC LIMIT ?");
        args.push(rusqlite::types::Value::Integer(limit as i64));

        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(args.iter()))?;

        let mut runs = Vec::new();
        let mut truncated = false;
        while let Some(row) = rows.next()? {
            let run_id: String = row.get(0)?;
            let item_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM harness_items WHERE run_id = ?1",
                params![run_id],
                |r| r.get(0),
            )?;
            let mut items = Vec::new();
            {
                let mut istmt = conn.prepare(
                    "SELECT id, item_type, name, status, elapsed_ms, tokens_in, tokens_out, ok, error_code
                     FROM harness_items WHERE run_id = ?1 ORDER BY id ASC LIMIT ?2",
                )?;
                let irows = istmt.query_map(params![run_id, MAX_ITEMS_PER_RUN as i64], |r| {
                    Ok(ItemRow {
                        seq: r.get(0)?,
                        item_type: r.get(1)?,
                        name: r.get(2)?,
                        status: r.get(3)?,
                        elapsed_ms: r.get(4)?,
                        tokens_in: r.get(5)?,
                        tokens_out: r.get(6)?,
                        ok: r.get::<_, i64>(7)? != 0,
                        error_code: r.get(8)?,
                    })
                })?;
                for it in irows {
                    items.push(it?);
                }
            }
            let items_truncated = item_count > items.len() as i64;
            truncated |= items_truncated;
            runs.push(RunRow {
                run_id,
                session_id: row.get(1)?,
                trace_id: row.get(2)?,
                target: row.get(3)?,
                status: row.get(4)?,
                started_at_ms: row.get(5)?,
                ended_at_ms: row.get(6)?,
                elapsed_ms: row.get(7)?,
                prompt_tokens: row.get(8)?,
                output_tokens: row.get(9)?,
                model: row.get(10)?,
                policy: row.get(11)?,
                verdict: row.get(12)?,
                state: row
                    .get::<_, Option<String>>(13)?
                    .unwrap_or_else(|| "queued".to_string()),
                run_kind: row.get::<_, Option<String>>(14)?.unwrap_or_default(),
                item_count,
                items,
                items_truncated,
            });
        }

        // run 列表是否被 limit 截断（比总命中数更严格的「恰好等于上限」也算潜在截断）
        if !truncated && runs.len() == limit {
            truncated = true;
        }

        Ok((runs, truncated))
    }

    /// 查询 run 是否存在
    pub fn run_exists(&self, run_id: &str) -> Result<bool> {
        let conn = self.lock()?;
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM harness_runs WHERE run_id = ?1",
            params![run_id],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// 读取某 run 的全部 items（按 `id` 升序，最多 [`MAX_ITEMS_PER_RUN`] 条）。
    ///
    /// 与 [`Self::query`] 的区别：**不要求 `harness_runs` 行存在**。计划步骤检查点
    /// 是独立 append 的 `plan_checkpoint` 条目（run 行可能由别的路径写入或尚未写入），
    /// 续跑恢复只需要「哪些步骤已提交」，不应该因为缺 run 行就丢掉这些证据。
    pub fn items_for_run(&self, run_id: &str) -> Result<Vec<ItemRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, item_type, name, status, elapsed_ms, tokens_in, tokens_out, ok, error_code
             FROM harness_items WHERE run_id = ?1 ORDER BY id ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![run_id, MAX_ITEMS_PER_RUN as i64], |r| {
            Ok(ItemRow {
                seq: r.get(0)?,
                item_type: r.get(1)?,
                name: r.get(2)?,
                status: r.get(3)?,
                elapsed_ms: r.get(4)?,
                tokens_in: r.get(5)?,
                tokens_out: r.get(6)?,
                ok: r.get::<_, i64>(7)? != 0,
                error_code: r.get(8)?,
            })
        })?;
        let mut items = Vec::new();
        for item in rows {
            items.push(item?);
        }
        Ok(items)
    }

    /// 确定性回放摘要：SHA-256 over 按 `id` 升序的
    /// `seq|type|name|status|tokens_in|tokens_out|elapsed_ms\n` 串接。
    ///
    /// 时间戳**不入摘要**（否则同一输入序列每次重放都不同，摘要就失去意义）。
    /// 依据 DeepInfer 的 batch-invariant / 确定性采样思想：同一输入序列 ⇒ 同一摘要。
    pub fn replay_digest(&self, run_id: &str) -> Result<ReplayDigest> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, item_type, name, status, tokens_in, tokens_out, elapsed_ms
             FROM harness_items WHERE run_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![run_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
            ))
        })?;

        let mut hasher = Sha256::new();
        let mut count = 0i64;
        for row in rows {
            let (seq, item_type, name, status, tokens_in, tokens_out, elapsed_ms) = row?;
            hasher.update(
                format!(
                    "{seq}|{item_type}|{name}|{status}|{tokens_in}|{tokens_out}|{elapsed_ms}\n"
                )
                .as_bytes(),
            );
            count += 1;
        }
        Ok(ReplayDigest {
            digest: format!("{:x}", hasher.finalize()),
            item_count: count,
        })
    }
}

/// 活性行的投影列清单 —— 数组下标即 [`map_liveness_row`] 的读取下标。
///
/// 列名与顺序由这一个数组定义（`SELECT` 由它拼出），所以「加列漏读」不可能静默发生：
/// 数组长度写在类型里（`[&str; 23]`），加列不改长度就编译不过，改顺序就由单测钉住。
const LIVENESS_COLUMNS: [&str; 23] = [
    "run_id",
    "session_id",
    "run_kind",
    "parent_run_id",
    "target",
    "state",
    "status",
    "verdict",
    "error_code",
    "started_at_ms",
    "ended_at_ms",
    "last_heartbeat_at",
    "last_activity_at",
    "step",
    "steps_total",
    "evidence",
    "stall_reason",
    "stall_code",
    "detached_at",
    "lease_owner",
    "resumable",
    "contract_hash",
    "superseded_by_run",
];

fn liveness_select() -> String {
    format!("SELECT {} FROM harness_runs", LIVENESS_COLUMNS.join(", "))
}

fn map_liveness_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<LivenessRow> {
    Ok(LivenessRow {
        run_id: row.get(0)?,
        session_id: row.get(1)?,
        run_kind: row.get(2)?,
        parent_run_id: row.get(3)?,
        target: row.get(4)?,
        state: row
            .get::<_, Option<String>>(5)?
            .unwrap_or_else(|| "queued".to_string()),
        status: row.get(6)?,
        verdict: row.get(7)?,
        error_code: row.get(8)?,
        started_at_ms: row.get(9)?,
        ended_at_ms: row.get(10)?,
        last_heartbeat_at: row.get(11)?,
        last_activity_at: row.get(12)?,
        step: row.get(13)?,
        steps_total: row.get(14)?,
        evidence: row
            .get::<_, Option<String>>(15)?
            .unwrap_or_else(|| "{}".to_string()),
        stall_reason: row.get(16)?,
        stall_code: row.get(17)?,
        detached_at: row.get(18)?,
        lease_owner: row.get(19)?,
        resumable: row.get::<_, Option<i64>>(20)?.unwrap_or(0) != 0,
        contract_hash: row.get(21)?,
        superseded_by_run: row.get(22)?,
    })
}

/// 表是否存在（全新库 `user_version=0` 时 `harness_runs` 还没建，DDL 紧随其后建带列的新表）
fn table_exists(conn: &Connection, table: &str) -> Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name = ?1",
        params![table],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// 列是否存在。`PRAGMA` 不支持参数绑定，表名只能来自本模块常量（不接外部输入）。
fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    if !table_exists(conn, table)? {
        return Ok(false);
    }
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let found = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .any(|name| name == column);
    Ok(found)
}

/// 幂等补列：表不存在（新库由 DDL 直接建全）、列已存在、或表存在但列缺失时才动手。
///
/// 表不存在必须是 **no-op 而不是 ALTER 失败**：全新库 `user_version=0` 时 `harness_runs`
/// 还没建，迁移循环跑在 DDL 之前，盲发 `ALTER TABLE` 会让 `open()` 直接以
/// 「no such table: harness_runs」红掉——新库一条都建不出来（真机测试捕获）。
fn ensure_column(conn: &Connection, table: &str, column: &str, decl: &str) -> Result<()> {
    if !table_exists(conn, table)? || has_column(conn, table, column)? {
        return Ok(());
    }
    conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl};"))?;
    Ok(())
}

/// v1/v2 旧库 → v3：把 [`RUN_LIVENESS_COLUMNS`] 逐列补齐（幂等，新库直接跳过）。
///
/// 拆成具名函数有两个理由：① 它是 §8.1a「六态轴 + 监管列」在存储侧的**唯一迁移入口**，
/// 与 `SCHEMA_DDL` 由 `run_liveness_columns_are_in_ddl` 单测钉在一起，漏一侧即红；
/// ② 迁移必须跑在 DDL 之前——`idx_runs_state` 索引引用后加的 `state` 列，
/// 旧库上先建索引会直接 SQL 报错。
fn migrate_liveness_columns(conn: &Connection) -> Result<()> {
    for (column, decl) in RUN_LIVENESS_COLUMNS {
        ensure_column(conn, "harness_runs", column, decl)?;
    }
    Ok(())
}

/// v1/v2 旧行的状态回填：**只按已有事实映射，不伪造心跳与证据时间**。
///
/// 老引擎没有状态轴，能证明的只有 `status/ended_at_ms`：
/// 已收尾且 `status=ok` → `succeeded`；已收尾其余 → `failed`；
/// 未收尾 → 保持 `queued`（下次启动的重启清扫会把它收成 `failed(orphaned)`，
/// 而不是假装它还在跑）。`last_activity_at` 用 `started_at_ms` 兜底：
/// 那是旧库唯一能证明的活动时刻。
fn backfill_legacy_run_state(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "UPDATE harness_runs SET state = CASE
              WHEN ended_at_ms IS NOT NULL AND status = 'ok' THEN 'succeeded'
              WHEN ended_at_ms IS NOT NULL THEN 'failed'
              ELSE 'queued' END
         WHERE state = 'queued';
         UPDATE harness_runs SET last_activity_at = started_at_ms
          WHERE last_activity_at IS NULL;",
    )?;
    Ok(())
}

/// 建表 / 索引 / append-only trigger（幂等）
const SCHEMA_DDL: &str = "
CREATE TABLE IF NOT EXISTS harness_runs (
  run_id TEXT PRIMARY KEY,
  session_id TEXT NOT NULL DEFAULT '',
  trace_id TEXT NOT NULL DEFAULT '',
  target TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'running',
  started_at_ms INTEGER NOT NULL,
  ended_at_ms INTEGER,
  elapsed_ms INTEGER,
  prompt_tokens INTEGER NOT NULL DEFAULT 0,
  output_tokens INTEGER NOT NULL DEFAULT 0,
  model TEXT NOT NULL DEFAULT '',
  policy TEXT NOT NULL DEFAULT '',
  error_code TEXT,
  verdict TEXT NOT NULL DEFAULT 'unverified',
  run_kind TEXT NOT NULL DEFAULT '',
  parent_run_id TEXT,
  state TEXT NOT NULL DEFAULT 'queued',
  step INTEGER,
  steps_total INTEGER,
  last_heartbeat_at INTEGER,
  last_activity_at INTEGER,
  evidence TEXT NOT NULL DEFAULT '{}',
  stall_reason TEXT,
  stall_code TEXT,
  detached_at INTEGER,
  lease_owner TEXT,
  resumable INTEGER NOT NULL DEFAULT 0,
  contract_hash TEXT,
  superseded_by_run TEXT
);
CREATE INDEX IF NOT EXISTS idx_harness_runs_session ON harness_runs(session_id, started_at_ms DESC);
CREATE INDEX IF NOT EXISTS idx_harness_runs_started ON harness_runs(started_at_ms DESC);
CREATE INDEX IF NOT EXISTS idx_harness_runs_verdict ON harness_runs(verdict, started_at_ms DESC);
CREATE INDEX IF NOT EXISTS idx_runs_state ON harness_runs(state, last_activity_at);
CREATE TABLE IF NOT EXISTS harness_items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id TEXT NOT NULL DEFAULT '',
  session_id TEXT NOT NULL DEFAULT '',
  item_type TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'ok',
  elapsed_ms INTEGER NOT NULL DEFAULT 0,
  tokens_in INTEGER NOT NULL DEFAULT 0,
  tokens_out INTEGER NOT NULL DEFAULT 0,
  ok INTEGER NOT NULL DEFAULT 1,
  error_code TEXT
);
CREATE INDEX IF NOT EXISTS idx_harness_items_run ON harness_items(run_id, id);
CREATE INDEX IF NOT EXISTS idx_harness_items_session ON harness_items(session_id, id);
CREATE TRIGGER IF NOT EXISTS harness_items_no_update
BEFORE UPDATE ON harness_items BEGIN
  SELECT RAISE(ABORT, 'harness items are append-only');
END;
CREATE TRIGGER IF NOT EXISTS harness_items_no_delete
BEFORE DELETE ON harness_items BEGIN
  SELECT RAISE(ABORT, 'harness items are append-only');
END;
-- §8.1a：每次心跳 / 状态迁移 / 处置动作都追加一条，卡片不许说谎。
-- 与 harness_items 同纪律：trigger 拒绝 UPDATE/DELETE，「谁在什么时候对它做了什么」可回放。
CREATE TABLE IF NOT EXISTS run_activity (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  run_id TEXT NOT NULL,
  session_id TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL,
  state TEXT NOT NULL DEFAULT '',
  actor TEXT NOT NULL DEFAULT '',
  reason TEXT,
  evidence TEXT NOT NULL DEFAULT '{}',
  at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_run_activity_run ON run_activity(run_id, id);
CREATE INDEX IF NOT EXISTS idx_run_activity_at ON run_activity(at_ms DESC);
CREATE TRIGGER IF NOT EXISTS run_activity_no_update
BEFORE UPDATE ON run_activity BEGIN
  SELECT RAISE(ABORT, 'run activity is append-only');
END;
CREATE TRIGGER IF NOT EXISTS run_activity_no_delete
BEFORE DELETE ON run_activity BEGIN
  SELECT RAISE(ABORT, 'run activity is append-only');
END;
";

/// 全局 lazy 台账（`MARGUERITE_HARNESS_LEDGER=0` 时禁用）
static GLOBAL: OnceLock<Option<HarnessLedger>> = OnceLock::new();

/// 进程级台账实例；禁用或打开失败时返回 `None`（**不 panic**）。
///
/// 打开失败只降级为「无台账」，绝不阻断 harness 主流程；失败原因记一条 warn。
pub fn global() -> Option<&'static HarnessLedger> {
    GLOBAL
        .get_or_init(|| {
            if std::env::var("MARGUERITE_HARNESS_LEDGER").ok().as_deref() == Some("0") {
                return None;
            }
            match HarnessLedger::open_default() {
                Ok(l) => Some(l),
                Err(e) => {
                    tracing::warn!(err = %e, "harness 台账打开失败，已降级为不记录");
                    None
                }
            }
        })
        .as_ref()
}

/// 默认库路径（`cfg(test)` 下重定向到进程级临时文件，绝不碰用户真实数据）
#[cfg(test)]
fn default_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "marguerite-harness-ledger-test-{}.db",
        std::process::id()
    ))
}

#[cfg(not(test))]
fn default_path() -> PathBuf {
    crate::persistence::config::Config::data_dir().join("harness.db")
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// u64 → i64 饱和转换（SQLite INTEGER 是 i64；越界宁可截顶也不 panic）
fn saturate(v: u64) -> i64 {
    v.min(i64::MAX as u64) as i64
}

/// 升序切片上的 nearest-rank p95
fn percentile95(sorted_asc: &[i64]) -> f64 {
    if sorted_asc.is_empty() {
        return 0.0;
    }
    let rank = ((sorted_asc.len() as f64) * 0.95).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted_asc.len() - 1);
    sorted_asc[idx] as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp_db() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("marguerite_ledger_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("harness.db");
        (dir, db)
    }

    fn seed_run(l: &HarnessLedger, run_id: &str, session: &str) {
        l.record_run_start(run_id, session, "t-1", "task", "m-1", "balanced")
            .unwrap();
    }

    /// 隐私/体积守卫：`target` 只落摘要，不得把整段任务 prompt 写进台账。
    #[test]
    fn run_target_is_clamped_to_summary() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        let long = "任".repeat(MAX_TARGET_CHARS * 3);
        l.record_run_start("r-clamp", "s-1", "t-1", &long, "m-1", "balanced")
            .unwrap();
        let (runs, _) = l.query(None, Some("r-clamp"), 10).unwrap();
        let t = &runs[0].target;
        assert_eq!(
            t.chars().count(),
            MAX_TARGET_CHARS + 1,
            "长任务必须被截断为 MAX_TARGET_CHARS + 省略号"
        );
        assert!(t.ends_with('…'), "截断后应有可读省略号");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn open_creates_schema_and_sets_version() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        let conn = l.lock().unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'
                 AND name IN ('harness_runs','harness_items')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 2);
        drop(conn);
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reopen_is_idempotent_and_keeps_rows() {
        let (dir, db) = temp_db();
        {
            let l = HarnessLedger::open(&db).unwrap();
            seed_run(&l, "r1", "s1");
        }
        let l = HarnessLedger::open(&db).unwrap();
        let st = l.status().unwrap();
        assert_eq!(st.runs, 1);
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_start_then_finish_backfills_metrics() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        l.record_run_finish("r1", "ok", 120, 45, "m-2", None)
            .unwrap();
        let (runs, _) = l.query(None, Some("r1"), 10).unwrap();
        assert_eq!(runs.len(), 1);
        let r = &runs[0];
        assert_eq!(r.status, "ok");
        assert_eq!(r.prompt_tokens, 120);
        assert_eq!(r.output_tokens, 45);
        assert_eq!(r.model, "m-2");
        assert!(r.ended_at_ms.is_some());
        assert!(r.elapsed_ms.unwrap() >= 0);
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finish_for_unknown_run_writes_nothing() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        l.record_run_finish("ghost", "ok", 1, 1, "m", None).unwrap();
        assert_eq!(l.status().unwrap().runs, 0, "不得补写幽灵 run");
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn items_append_with_monotonic_seq() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        let a = l
            .record_item(ItemRecord::new("tool_call", "file_read").with_run("r1"))
            .unwrap();
        let b = l
            .record_item(ItemRecord::new("tool_call", "terminal_exec").with_run("r1"))
            .unwrap();
        assert!(b > a, "seq 必须全局单调：{a} -> {b}");
        assert_eq!(l.status().unwrap().items, 2);
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn query_filters_by_session() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        seed_run(&l, "r2", "s2");
        let (runs, _) = l.query(Some("s1"), None, 20).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].run_id, "r1");
        let (all, _) = l.query(None, None, 20).unwrap();
        assert_eq!(all.len(), 2);
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn query_by_run_returns_items_in_seq_order() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        for name in ["a", "b", "c"] {
            l.record_item(ItemRecord::new("hook", name).with_run("r1"))
                .unwrap();
        }
        let (runs, truncated) = l.query(None, Some("r1"), 10).unwrap();
        assert!(!truncated);
        assert_eq!(runs[0].item_count, 3);
        let names: Vec<&str> = runs[0].items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["a", "b", "c"]);
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn query_truncates_items_at_cap() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        for i in 0..(MAX_ITEMS_PER_RUN + 5) {
            l.record_item(ItemRecord::new("tool_call", format!("t{i}")).with_run("r1"))
                .unwrap();
        }
        let (runs, truncated) = l.query(None, Some("r1"), 10).unwrap();
        assert!(truncated, "超过 200 条必须置 truncated");
        assert_eq!(runs[0].items.len(), MAX_ITEMS_PER_RUN);
        assert_eq!(
            runs[0].item_count,
            (MAX_ITEMS_PER_RUN + 5) as i64,
            "itemCount 必须是真实总数"
        );
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn items_are_append_only_for_update_and_delete() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        let seq = l
            .record_item(ItemRecord::new("tool_call", "x").with_run("r1"))
            .unwrap();
        {
            let conn = l.lock().unwrap();
            let upd = conn.execute(
                "UPDATE harness_items SET name = 'mutated' WHERE id = ?1",
                params![seq],
            );
            assert!(upd.is_err(), "UPDATE 必须被 trigger 拒绝");
            let del = conn.execute("DELETE FROM harness_items WHERE id = ?1", params![seq]);
            assert!(del.is_err(), "DELETE 必须被 trigger 拒绝");
        }
        assert_eq!(l.status().unwrap().items, 1, "被拒绝后条目仍在");
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replay_digest_is_deterministic() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        l.record_item(
            ItemRecord::new("tool_call", "a")
                .with_run("r1")
                .with_metrics(10, 3, 5, true),
        )
        .unwrap();
        l.record_item(
            ItemRecord::new("tool_call", "b")
                .with_run("r1")
                .with_metrics(20, 0, 0, false)
                .with_error("E_B"),
        )
        .unwrap();
        let d1 = l.replay_digest("r1").unwrap();
        let d2 = l.replay_digest("r1").unwrap();
        assert_eq!(d1, d2, "同一输入序列必须得到同一摘要");
        assert_eq!(d1.item_count, 2);
        assert_eq!(d1.digest.len(), 64, "SHA-256 hex 应为 64 字符");

        // 仅时间无关的业务字段变化 ⇒ 摘要必须变化
        l.record_item(
            ItemRecord::new("tool_call", "c")
                .with_run("r1")
                .with_metrics(0, 9, 9, true),
        )
        .unwrap();
        let d3 = l.replay_digest("r1").unwrap();
        assert_ne!(d1.digest, d3.digest, "不同 tokens 必须得到不同摘要");
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_path_does_not_panic_and_reports_error() {
        let (dir, _db) = temp_db();
        let blocker = dir.join("not_a_dir");
        std::fs::write(&blocker, b"x").unwrap();
        // 以「文件」为父目录：create_dir_all 必然失败 → Err，而不是 panic
        let res = HarnessLedger::open(blocker.join("harness.db"));
        assert!(res.is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_schema_version_is_rejected() {
        let (dir, db) = temp_db();
        {
            let l = HarnessLedger::open(&db).unwrap();
            let conn = l.lock().unwrap();
            conn.execute_batch(&format!("PRAGMA user_version = {};", SCHEMA_VERSION + 1))
                .unwrap();
        }
        let err = match HarnessLedger::open(&db) {
            Ok(_) => panic!("更高版本必须被拒绝"),
            Err(e) => e.to_string(),
        };
        assert!(
            err.contains("unsupported schema version"),
            "错误应如实说明版本不受支持：{err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_path_is_never_the_real_user_database_under_test() {
        let p = default_path();
        assert!(
            p.to_string_lossy()
                .contains("marguerite-harness-ledger-test-"),
            "测试态台账必须落在可辨识的临时文件上，实际是 {}",
            p.display()
        );
    }

    #[test]
    fn status_reports_real_counts_and_rate() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        l.record_run_finish("r1", "ok", 10, 20, "m", None).unwrap();
        seed_run(&l, "r2", "s1");
        l.record_run_finish("r2", "failed", 5, 0, "m", Some("E2"))
            .unwrap();
        let st = l.status().unwrap();
        assert_eq!(st.runs, 2);
        assert_eq!(st.tokens_in, 15);
        assert_eq!(st.tokens_out, 20);
        assert!((st.success_rate - 50.0).abs() < 1e-9, "1/2 成功 = 50%");
        assert_eq!(st.last_error.as_deref(), Some("E2"));
        assert!(st.oldest_ts_ms.is_some() && st.newest_ts_ms.is_some());
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 结论默认值必须诚实：跑成功 ≠ 验收通过。
    #[test]
    fn verdict_defaults_never_claim_passed() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r-ok", "s1");
        l.record_run_finish("r-ok", "ok", 1, 1, "m", None).unwrap();
        seed_run(&l, "r-bad", "s1");
        l.record_run_finish("r-bad", "failed", 1, 0, "m", Some("E1"))
            .unwrap();

        let (runs, _) = l.query(None, None, 10).unwrap();
        let ok = runs.iter().find(|r| r.run_id == "r-ok").unwrap();
        let bad = runs.iter().find(|r| r.run_id == "r-bad").unwrap();
        assert_eq!(ok.verdict, "unverified", "没有验证证据不得标 passed");
        assert_eq!(bad.verdict, "failed");

        // 分布四项都必须在，缺的报 0
        let st = l.status().unwrap();
        assert_eq!(st.verdicts.get("unverified"), Some(&1));
        assert_eq!(st.verdicts.get("failed"), Some(&1));
        assert_eq!(st.verdicts.get("passed"), Some(&0));
        assert_eq!(st.verdicts.get("unknown"), Some(&0));
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 显式写结论 + 按结论过滤；非法取值与不存在的 run 都必须被拒绝。
    #[test]
    fn set_verdict_and_filter_by_verdict() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r1", "s1");
        seed_run(&l, "r2", "s1");
        l.record_run_finish("r1", "ok", 0, 0, "m", None).unwrap();
        l.record_run_finish("r2", "ok", 0, 0, "m", None).unwrap();

        assert!(l.set_verdict("r1", "passed").unwrap(), "存在则返回 true");
        assert!(
            !l.set_verdict("r-missing", "passed").unwrap(),
            "不存在时不得补写"
        );
        assert!(l.set_verdict("r2", "bogus").is_err(), "非法结论必须报错");

        let (passed, _) = l.query_filtered(None, None, Some("passed"), 10).unwrap();
        assert_eq!(passed.len(), 1);
        assert_eq!(passed[0].run_id, "r1");
        let (unverified, _) = l
            .query_filtered(None, None, Some("unverified"), 10)
            .unwrap();
        assert_eq!(unverified.len(), 1);
        assert_eq!(unverified[0].run_id, "r2");
        assert!(l
            .query_filtered(None, None, Some("not-a-verdict"), 10)
            .is_err());
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// v1 旧库升级：没有 verdict 列时自动补列，且历史行落到 `unverified`。
    #[test]
    fn migrates_v1_database_to_verdict_column() {
        let (dir, db) = temp_db();
        {
            // 手工建一个 v1 库（无 verdict 列，user_version=1）
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE harness_runs (
                    run_id TEXT PRIMARY KEY, session_id TEXT NOT NULL DEFAULT '',
                    trace_id TEXT NOT NULL DEFAULT '', target TEXT NOT NULL DEFAULT '',
                    status TEXT NOT NULL DEFAULT 'running', started_at_ms INTEGER NOT NULL,
                    ended_at_ms INTEGER, elapsed_ms INTEGER,
                    prompt_tokens INTEGER NOT NULL DEFAULT 0,
                    output_tokens INTEGER NOT NULL DEFAULT 0,
                    model TEXT NOT NULL DEFAULT '', policy TEXT NOT NULL DEFAULT '',
                    error_code TEXT);
                 CREATE TABLE harness_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT NOT NULL DEFAULT '',
                    session_id TEXT NOT NULL DEFAULT '', item_type TEXT NOT NULL,
                    name TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'ok',
                    elapsed_ms INTEGER NOT NULL DEFAULT 0, tokens_in INTEGER NOT NULL DEFAULT 0,
                    tokens_out INTEGER NOT NULL DEFAULT 0, ok INTEGER NOT NULL DEFAULT 1,
                    error_code TEXT);
                 INSERT INTO harness_runs (run_id, session_id, status, started_at_ms)
                    VALUES ('legacy', 's-old', 'ok', 1);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }
        let l = HarnessLedger::open(&db).unwrap();
        let (runs, _) = l.query(None, Some("legacy"), 10).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].verdict, "unverified", "历史行必须落到未验证");
        let version: i64 = l
            .lock()
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// v3 单一真源守卫：`RUN_LIVENESS_COLUMNS` 里每一列都必须出现在建表 DDL 中。
    /// 漏一侧的后果是「新库有列、旧库没列」或反之，都属于升级即崩。
    #[test]
    fn run_liveness_columns_are_in_ddl() {
        for (column, decl) in RUN_LIVENESS_COLUMNS {
            assert!(
                SCHEMA_DDL.contains(&format!("  {column} {decl}")),
                "SCHEMA_DDL 缺列 `{column} {decl}`（与 RUN_LIVENESS_COLUMNS 漂移）"
            );
        }
    }

    /// 投影列顺序是 mapper 下标的唯一依据：既要钉住列序，也要用一次真实读写
    /// 证明「第 15 列确实是 evidence」（换序会让证据串到 step 上而不报错）。
    #[test]
    fn liveness_projection_column_order_is_pinned() {
        assert_eq!(
            LIVENESS_COLUMNS,
            [
                "run_id",
                "session_id",
                "run_kind",
                "parent_run_id",
                "target",
                "state",
                "status",
                "verdict",
                "error_code",
                "started_at_ms",
                "ended_at_ms",
                "last_heartbeat_at",
                "last_activity_at",
                "step",
                "steps_total",
                "evidence",
                "stall_reason",
                "stall_code",
                "detached_at",
                "lease_owner",
                "resumable",
                "contract_hash",
                "superseded_by_run",
            ]
        );
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        l.register_run(&RunRegistration {
            run_id: "r-order",
            session_id: "s1",
            target: "列序对齐",
            run_kind: "background",
            parent_run_id: Some("p1"),
            lease_owner: Some("daemon"),
            state: "running",
            ..Default::default()
        })
        .unwrap();
        l.set_run_liveness(&LivenessUpdate {
            run_id: "r-order",
            state: Some("stalled"),
            step: Some(7),
            steps_total: Some(9),
            heartbeat_at_ms: Some(11),
            activity_at_ms: Some(12),
            evidence_json: Some("{\"proc\":\"gone\"}"),
            stall_reason: Some("四件静默"),
            stall_code: Some("RUN_STALLED"),
            detached_at_ms: Some(13),
            resumable: Some(true),
            contract_hash: Some("h1"),
            ..Default::default()
        })
        .unwrap();
        let row = l.get_run_liveness("r-order").unwrap().unwrap();
        assert_eq!(row.state, "stalled");
        assert_eq!(row.step, Some(7));
        assert_eq!(row.steps_total, Some(9));
        assert_eq!(row.evidence, "{\"proc\":\"gone\"}");
        assert_eq!(row.stall_code.as_deref(), Some("RUN_STALLED"));
        assert_eq!(row.last_heartbeat_at, Some(11));
        assert_eq!(row.last_activity_at, Some(12));
        assert_eq!(row.detached_at, Some(13));
        assert!(row.resumable);
        assert_eq!(row.contract_hash.as_deref(), Some("h1"));
        assert_eq!(row.lease_owner.as_deref(), Some("daemon"));
        assert_eq!(row.parent_run_id.as_deref(), Some("p1"));
        assert_eq!(row.run_kind, "background");
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// v2 旧库升级：补齐全 15 列，并按已有事实回填状态，不伪造心跳时间。
    #[test]
    fn migrates_v2_database_to_liveness_columns() {
        let (dir, db) = temp_db();
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE harness_runs (
                    run_id TEXT PRIMARY KEY, session_id TEXT NOT NULL DEFAULT '',
                    trace_id TEXT NOT NULL DEFAULT '', target TEXT NOT NULL DEFAULT '',
                    status TEXT NOT NULL DEFAULT 'running', started_at_ms INTEGER NOT NULL,
                    ended_at_ms INTEGER, elapsed_ms INTEGER,
                    prompt_tokens INTEGER NOT NULL DEFAULT 0,
                    output_tokens INTEGER NOT NULL DEFAULT 0,
                    model TEXT NOT NULL DEFAULT '', policy TEXT NOT NULL DEFAULT '',
                    error_code TEXT, verdict TEXT NOT NULL DEFAULT 'unverified');
                 CREATE TABLE harness_items (
                    id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT NOT NULL DEFAULT '',
                    session_id TEXT NOT NULL DEFAULT '', item_type TEXT NOT NULL,
                    name TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'ok',
                    elapsed_ms INTEGER NOT NULL DEFAULT 0, tokens_in INTEGER NOT NULL DEFAULT 0,
                    tokens_out INTEGER NOT NULL DEFAULT 0, ok INTEGER NOT NULL DEFAULT 1,
                    error_code TEXT);
                 INSERT INTO harness_runs (run_id, status, started_at_ms, ended_at_ms)
                    VALUES ('done-ok','ok',10,20), ('done-bad','failed',30,40), ('inflight','running',50,NULL);
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        }
        let l = HarnessLedger::open(&db).unwrap();
        let conn = l.lock().unwrap();
        for (column, _) in RUN_LIVENESS_COLUMNS {
            assert!(
                has_column(&conn, "harness_runs", column).unwrap(),
                "升级后仍缺列 `{column}`"
            );
        }
        drop(conn);

        let done_ok = l.get_run_liveness("done-ok").unwrap().unwrap();
        assert_eq!(
            done_ok.state, "succeeded",
            "旧库 status=ok 且已收尾 → succeeded"
        );
        let done_bad = l.get_run_liveness("done-bad").unwrap().unwrap();
        assert_eq!(done_bad.state, "failed");
        let inflight = l.get_run_liveness("inflight").unwrap().unwrap();
        assert_eq!(
            inflight.state, "queued",
            "在飞旧行不得被回填成 running（没有心跳证据）"
        );
        assert!(
            inflight.last_heartbeat_at.is_none(),
            "旧库没有心跳，不得凭空造"
        );
        assert_eq!(
            inflight.last_activity_at,
            Some(50),
            "最后活动只能兜底到开始时刻"
        );

        // 幂等：再开一次不报错、不重复加列、已收口的状态不被回卷
        drop(l);
        let l2 = HarnessLedger::open(&db).unwrap();
        assert_eq!(
            l2.get_run_liveness("done-ok").unwrap().unwrap().state,
            "succeeded"
        );
        drop(l2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// queued → running 的两段式登记；重复登记不得回卷开始时间。
    #[test]
    fn register_run_queued_then_running_keeps_started_clock() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        l.register_run(&RunRegistration {
            run_id: "r-q",
            session_id: "s1",
            target: "跑一段长任务",
            run_kind: "subagent",
            parent_run_id: Some("parent-1"),
            lease_owner: Some("turn"),
            state: "queued",
            ..Default::default()
        })
        .unwrap();
        let queued = l.get_run_liveness("r-q").unwrap().unwrap();
        assert_eq!(queued.state, "queued");
        assert_eq!(queued.run_kind, "subagent");
        assert_eq!(queued.parent_run_id.as_deref(), Some("parent-1"));
        assert!(
            queued.last_activity_at.is_none(),
            "还没开跑就没有活动，不得用开始时间冒充"
        );

        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(l.mark_run_running("r-q").unwrap());
        let running = l.get_run_liveness("r-q").unwrap().unwrap();
        assert_eq!(running.state, "running");
        assert!(running.last_activity_at.unwrap() >= running.started_at_ms);

        // 重复登记：run_kind 不被空串冲掉，started_at_ms 不回卷
        let started = running.started_at_ms;
        l.register_run(&RunRegistration {
            run_id: "r-q",
            session_id: "s1",
            target: "同一任务重复登记",
            run_kind: "",
            parent_run_id: None,
            lease_owner: Some("daemon"),
            state: "queued",
            ..Default::default()
        })
        .unwrap();
        let again = l.get_run_liveness("r-q").unwrap().unwrap();
        assert_eq!(again.started_at_ms, started, "重复登记不得改写开始时间");
        assert_eq!(again.run_kind, "subagent", "空 run_kind 不得覆盖已登记值");
        assert_eq!(again.lease_owner.as_deref(), Some("daemon"));

        assert!(l
            .register_run(&RunRegistration {
                run_id: "r-bad",
                state: "not-a-state",
                ..Default::default()
            })
            .is_err());
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 活性写入：`None` 字段不参与 UPDATE（心跳不得把 step/证据冲成 NULL）；
    /// 非法状态名报错；终态行拒绝再写活性。
    #[test]
    fn set_run_liveness_is_partial_and_state_checked() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        l.register_run(&RunRegistration {
            run_id: "r-l",
            session_id: "s1",
            target: "任务",
            run_kind: "subagent",
            state: "running",
            ..Default::default()
        })
        .unwrap();
        l.set_run_liveness(&LivenessUpdate {
            run_id: "r-l",
            step: Some(3),
            steps_total: Some(8),
            evidence_json: Some("{\"proc\":\"alive\"}"),
            contract_hash: Some("hash-1"),
            ..Default::default()
        })
        .unwrap();
        // 只发心跳：step / evidence / contract_hash 必须原样留下
        l.set_run_liveness(&LivenessUpdate {
            run_id: "r-l",
            heartbeat_at_ms: Some(1234),
            ..Default::default()
        })
        .unwrap();
        let row = l.get_run_liveness("r-l").unwrap().unwrap();
        assert_eq!(row.step, Some(3), "心跳不得把已知步骤冲成 NULL");
        assert_eq!(row.steps_total, Some(8));
        assert_eq!(row.evidence, "{\"proc\":\"alive\"}");
        assert_eq!(row.contract_hash.as_deref(), Some("hash-1"));
        assert_eq!(row.last_heartbeat_at, Some(1234));

        // 判红 + 恢复清位
        l.set_run_liveness(&LivenessUpdate {
            run_id: "r-l",
            state: Some("stalled"),
            stall_code: Some("RUN_STALLED"),
            stall_reason: Some("四件证据静默 240s"),
            ..Default::default()
        })
        .unwrap();
        let stalled = l.get_run_liveness("r-l").unwrap().unwrap();
        assert_eq!(stalled.state, "stalled");
        assert_eq!(stalled.stall_code.as_deref(), Some("RUN_STALLED"));
        l.set_run_liveness(&LivenessUpdate {
            run_id: "r-l",
            state: Some("running"),
            activity_at_ms: Some(2000),
            clear_stall: true,
            ..Default::default()
        })
        .unwrap();
        let recovered = l.get_run_liveness("r-l").unwrap().unwrap();
        assert_eq!(recovered.state, "running");
        assert!(recovered.stall_code.is_none() && recovered.stall_reason.is_none());

        assert!(l
            .set_run_liveness(&LivenessUpdate {
                run_id: "r-l",
                state: Some("bogus"),
                ..Default::default()
            })
            .is_err());
        assert!(
            !l.set_run_liveness(&LivenessUpdate {
                run_id: "r-nothing",
                ..Default::default()
            })
            .unwrap(),
            "空写入不得算作更新"
        );

        // 落终态后拒绝再写活性（卡片不许「已结束的 run 又活了」）
        l.record_run_finish("r-l", "ok", 1, 1, "m", None).unwrap();
        let after = l.get_run_liveness("r-l").unwrap().unwrap();
        assert_eq!(after.state, "succeeded");
        assert!(
            !l.set_run_liveness(&LivenessUpdate {
                run_id: "r-l",
                heartbeat_at_ms: Some(9999),
                ..Default::default()
            })
            .unwrap(),
            "终态行不得再被心跳复活"
        );
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 活动流水 append-only + 状态过滤 + 孤儿/改派收口。
    #[test]
    fn run_activity_is_append_only_and_dispositions_close_rows() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        for id in ["r-a", "r-b", "r-c"] {
            l.register_run(&RunRegistration {
                run_id: id,
                session_id: "s1",
                target: "任务",
                run_kind: "subagent",
                state: "running",
                ..Default::default()
            })
            .unwrap();
        }
        let aid = l
            .append_activity(&ActivityRecord {
                run_id: "r-a".into(),
                session_id: "s1".into(),
                kind: "terminated".into(),
                state: "failed".into(),
                actor: "user".into(),
                reason: Some("kill+ledger".into()),
                evidence_json: "{\"kill\":\"ok\"}".into(),
                at_ms: 0,
            })
            .unwrap();
        assert!(aid > 0, "处置回执必须能指回台账行");
        let rows = l.list_activity("r-a", 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, "terminated");
        assert_eq!(rows[0].actor, "user");
        assert!(rows[0].at_ms > 0, "at_ms=0 时由台账补当前时间，不得留 0");
        assert!(l
            .append_activity(&ActivityRecord {
                run_id: "  ".into(),
                kind: "heartbeat".into(),
                ..Default::default()
            })
            .is_err());
        assert!(l
            .append_activity(&ActivityRecord {
                run_id: "r-a".into(),
                kind: "x".into(),
                state: "nope".into(),
                ..Default::default()
            })
            .is_err());

        {
            let conn = l.lock().unwrap();
            assert!(
                conn.execute("UPDATE run_activity SET kind='x' WHERE id=1", [])
                    .is_err(),
                "run_activity 必须拒绝 UPDATE"
            );
            assert!(
                conn.execute("DELETE FROM run_activity WHERE id=1", [])
                    .is_err(),
                "run_activity 必须拒绝 DELETE"
            );
        }

        assert!(l
            .mark_run_orphaned("r-b", "重启清扫：引擎内已无执行体")
            .unwrap());
        let orphaned = l.get_run_liveness("r-b").unwrap().unwrap();
        assert_eq!(
            (orphaned.state.as_str(), orphaned.error_code.as_deref()),
            ("failed", Some("orphaned"))
        );
        assert_eq!(
            orphaned.verdict, "unknown",
            "孤儿不是「做错了」，是「无从判定」"
        );
        assert!(
            !l.mark_run_orphaned("r-b", "重复清扫").unwrap(),
            "已收口的行不得被二次清扫"
        );
        assert!(
            !l.mark_run_orphaned("r-missing", "x").unwrap(),
            "不补写幽灵行"
        );

        assert!(l.supersede_run("r-c", "r-a").unwrap());
        let superseded = l.get_run_liveness("r-c").unwrap().unwrap();
        assert_eq!(superseded.error_code.as_deref(), Some("superseded"));
        assert_eq!(superseded.superseded_by_run.as_deref(), Some("r-a"));

        let running = l.list_runs_by_states(&["running"], Some("s1"), 10).unwrap();
        assert_eq!(running.len(), 1, "只剩 r-a 还在跑");
        assert_eq!(running[0].run_id, "r-a");
        let unfinished = l
            .list_runs_by_states(&UNFINISHED_RUN_STATES, None, 50)
            .unwrap();
        assert_eq!(unfinished.len(), 1, "孤儿与改派都已收口");
        assert!(l.list_runs_by_states(&["bogus"], None, 10).is_err());
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 旧行为兼容：`record_run_start` / `record_run_finish` 的既有语义不变，
    /// 且状态轴同步（running → succeeded / failed）。
    #[test]
    fn legacy_run_recording_syncs_state_axis() {
        let (dir, db) = temp_db();
        let l = HarnessLedger::open(&db).unwrap();
        seed_run(&l, "r-legacy", "s1");
        let (rows, _) = l.query(None, Some("r-legacy"), 10).unwrap();
        assert_eq!(rows[0].state, "running");
        let live = l.get_run_liveness("r-legacy").unwrap().unwrap();
        assert!(live.last_activity_at.is_some(), "开始即是一次活动");
        l.record_run_finish("r-legacy", "ok", 0, 0, "m", None)
            .unwrap();
        let (rows, _) = l.query(None, Some("r-legacy"), 10).unwrap();
        assert_eq!(rows[0].state, "succeeded");
        assert_eq!(rows[0].verdict, "unverified", "跑完 ≠ 做对");
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
