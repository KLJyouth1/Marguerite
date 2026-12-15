//! 会话持久化
//!
//! 会话快照的保存、恢复、列表管理。

use std::path::{Path, PathBuf};

use anyhow::Result;
use chrono::Utc;
use rusqlite::Connection;

use crate::types::Message;

/// 会话信息
#[derive(Debug, Clone)]
pub struct SessionInfo {
    /// 会话 ID
    pub session_id: String,
    /// 摘要内容
    pub summary: String,
    /// 消息数量
    pub message_count: usize,
    /// 状态
    pub state: String,
    /// 创建时间
    pub created_at: String,
    /// 更新时间
    pub updated_at: String,
    /// 使用的 Token 数
    pub tokens_used: u32,
    /// 关联的项目路径（None = 未关联到具体项目）
    pub project_path: Option<String>,
    /// 会话级思考强度覆盖（off/normal/deep/max；None = 回退全局模型配置）
    pub reasoning_effort: Option<String>,
    /// 会话级上下文窗口覆盖（token 数；None = 回退全局模型配置）
    pub context_window: Option<u32>,
    /// 归档时间（RFC3339；None = 未归档）。归档会话从默认列表隐藏、可恢复。
    pub archived_at: Option<String>,
    /// 软删除时间（RFC3339；None = 未删除）。软删除进回收站，保留期后物理清理。
    pub deleted_at: Option<String>,
}

/// `sessions.list` 的视图口径：默认 / 已归档 / 回收站（P1 会话架构）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionListView {
    /// 默认视图：归档与软删除一律排除（侧栏口径）。
    Active,
    /// 已归档：`archived_at` 非空且未软删除。
    Archived,
    /// 回收站：`deleted_at` 非空（30 天保留期，到期物理清理）。
    Trash,
}

/// 行 → [`SessionInfo`]（列序 = `SESSION_INFO_COLUMNS`；读取方 SQL 必须按此顺序取列）。
pub(crate) fn session_info_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionInfo> {
    Ok(SessionInfo {
        session_id: row.get(0)?,
        summary: row.get(1)?,
        message_count: row.get::<_, i32>(2)? as usize,
        state: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        tokens_used: row.get::<_, i32>(6)? as u32,
        project_path: row.get(7)?,
        reasoning_effort: row.get(8)?,
        context_window: row.get::<_, Option<i64>>(9)?.map(|v| v as u32),
        archived_at: row.get(10)?,
        deleted_at: row.get(11)?,
    })
}

/// [`session_info_from_row`] 消费的列清单（与 `sessions` 表列名一致）。
pub(crate) const SESSION_INFO_COLUMNS: &str = "session_id, summary, message_count, state, created_at, updated_at, tokens_used, project_path, reasoning_effort, context_window, archived_at, deleted_at";

/// `sessions.search` 的单条对话命中。
#[derive(Debug, Clone)]
pub struct MessageSearchHit {
    /// 命中消息所属的会话（前端据此跳转）
    pub session_id: String,
    /// 会话标题（摘要）
    pub title: String,
    /// 消息角色（user / assistant / system / tool）
    pub role: String,
    /// 命中片段（`>>>`/`<<<` 包裹命中处）
    pub snippet: String,
    /// 消息时间（毫秒）
    pub created_at_ms: i64,
}

/// 一次回合尝试（`chat.send` 第 1 次 / `chat.retry` 第 N 次）。
///
/// 为什么落库而不是只写日志：用户点「重试」后需要能查到「第几次、何时、结果、
/// 错误码、provider request_id」，日志会被轮转；回合尝试表是会话级可查询的审计。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnAttempt {
    pub session_id: String,
    pub client_request_id: Option<String>,
    pub attempt: u32,
    pub task_id: String,
    /// running / succeeded / failed
    pub status: String,
    pub error_code: Option<String>,
    pub error_class: Option<String>,
    pub request_id: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    /// 上游原始错误原文（归因用；成功/取消时为 None）。
    ///
    /// 只加字段不改既有查询语义：`failed` 时它是「为什么失败」的唯一痕迹，
    /// 任务总览要直接展示它，而不是让用户自己翻日志。
    pub error_message: Option<String>,
}

/// `LIKE` 模式里的元字符转义（查询里有 `%`/`_` 时不能当通配符）。
fn like_escape(query: &str) -> String {
    query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// 把命中处截成短片段并用 `>>>`/`<<<` 标记（前端高亮约定）。
///
/// 按**字符**而非字节定位：小写化会改变字节长度，用字节下标切片可能落在
/// 字符边界中间直接 panic。
fn search_snippet(content: &str, query: &str) -> String {
    const LEAD: usize = 40;
    const TAIL: usize = 80;
    let chars: Vec<char> = content.chars().collect();
    let hay: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let needle: Vec<char> = query
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    let hit = if needle.is_empty() || needle.len() > hay.len() {
        None
    } else {
        hay.windows(needle.len())
            .position(|window| window == needle.as_slice())
    };
    let Some(start) = hit else {
        let mut plain: String = chars.iter().take(160).collect();
        if chars.len() > 160 {
            plain.push('…');
        }
        return plain;
    };
    let end = (start + needle.len()).min(chars.len());
    let from = start.saturating_sub(LEAD);
    let to = (end + TAIL).min(chars.len());
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    out.extend(&chars[from..start]);
    out.push_str(">>>");
    out.extend(&chars[start..end]);
    out.push_str("<<<");
    out.extend(&chars[end..to]);
    if to < chars.len() {
        out.push('…');
    }
    out
}

/// 会话快照
#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    /// 会话 ID
    pub session_id: String,
    /// 状态
    pub state: String,
    /// 消息列表
    pub messages: Vec<Message>,
    /// 使用的 Token 数
    pub tokens_used: u32,
    /// 创建时间
    pub created_at: String,
    /// 更新时间
    pub updated_at: String,
}

/// 当前会话库 schema 版本。
///
/// 版本 1 表示已具备 2026-12-12 前通过幂等迁移加入的全部列与索引。历史库的
/// `user_version` 可能仍为 0；`init` 会在幂等迁移成功后把它提升到 1。
const SESSION_SCHEMA_VERSION: i64 = 1;

/// 会话管理器
///
/// 负责会话快照的保存、恢复、列表管理。
pub struct SessionManager {
    db_path: PathBuf,
    db: Option<Connection>,
}

impl SessionManager {
    /// 创建会话管理器
    pub fn new(path: &Path) -> Self {
        Self {
            db_path: path.to_path_buf(),
            db: None,
        }
    }

    /// 初始化数据库
    pub fn init(&mut self) -> Result<()> {
        let mut connection = Connection::open(&self.db_path)?;
        // 未知高版本必须在任何可能写数据库头的 PRAGMA、DDL/ALTER/数据修复之前拒绝：
        // 旧程序不认识新列，继续写入可能让新版本的数据丢失或产生混合 schema。
        // 尤其 `journal_mode=WAL` 会持久修改数据库模式，不能放到版本检查之前。
        let schema_version: i64 =
            connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if schema_version > SESSION_SCHEMA_VERSION {
            return Err(anyhow::anyhow!(
                "unsupported schema version {schema_version}（sessions.db 由更高版本写入，本引擎仅支持 {SESSION_SCHEMA_VERSION}）"
            ));
        }
        // W3（2026-10-30）：这个库每轮至少写 2 条（会话快照 + 消息行），工具回合再各加
        // 1–2 条，全部走 autocommit。默认的 DELETE+FULL 意味着每条语句一次 fsync ——
        // 与 long_running 当年「8279 条后全量重写 49.5 s」同一类病灶，只是这里单次更小、
        // 次数更多，用户感知从「卡住」变成「SSD 一直在写」。
        crate::persistence::apply_sqlite_write_pragmas(&connection, "sessions.db", "NORMAL");
        // 先取得写锁再查列，避免并发连接同时判断缺列后重复 ALTER。
        let db = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                session_id TEXT PRIMARY KEY,
                summary TEXT NOT NULL,
                state TEXT NOT NULL DEFAULT 'Ready',
                message_count INTEGER DEFAULT 0,
                tokens_used INTEGER DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                thinking TEXT,
                tool_name TEXT,
                tool_input TEXT,
                tool_output TEXT,
                elapsed_ms INTEGER,
                timestamp TEXT NOT NULL,
                FOREIGN KEY (session_id) REFERENCES sessions(session_id)
            );
            CREATE TABLE IF NOT EXISTS turn_attempts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                session_id TEXT NOT NULL,
                client_request_id TEXT,
                attempt INTEGER NOT NULL,
                task_id TEXT NOT NULL,
                status TEXT NOT NULL,
                error_code TEXT,
                error_class TEXT,
                request_id TEXT,
                started_at TEXT NOT NULL,
                finished_at TEXT
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_turn_attempts_task
                ON turn_attempts(task_id);
            CREATE INDEX IF NOT EXISTS idx_turn_attempts_session
                ON turn_attempts(session_id, id);",
        )?;
        // 迁移：为旧库补充 project_path 列（幂等：先查列是否存在）
        let has_project_col: bool = db
            .prepare("PRAGMA table_info(sessions)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "project_path"); // 幂等迁移范本（本文件后续迁移照此）
        if !has_project_col {
            db.execute_batch("ALTER TABLE sessions ADD COLUMN project_path TEXT;")?;
        }
        // 迁移（P2-9 多根）：会话可绑定多个项目目录。`project_paths` 存 JSON
        // 数组字符串，`project_path` 仍是**主根**（= 数组首项），旧读取方无需改动。
        // 幂等：只增列；旧库该列为 NULL → 回退 `project_path` 单值（诚实降级）。
        let has_paths_col: bool = db
            .prepare("PRAGMA table_info(sessions)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "project_paths");
        if !has_paths_col {
            db.execute_batch("ALTER TABLE sessions ADD COLUMN project_paths TEXT;")?;
        }
        // 迁移（P2-10/T14）：为旧库补充工具耗时列。**只增列**，旧快照该列为 NULL
        // → 历史工具卡不显示耗时（诚实降级）。
        let has_elapsed_col: bool = db
            .prepare("PRAGMA table_info(session_messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "elapsed_ms");
        if !has_elapsed_col {
            db.execute_batch("ALTER TABLE session_messages ADD COLUMN elapsed_ms INTEGER;")?;
        }
        // 迁移（成本治理）：会话级「思考强度 + 上下文窗口」持久化。会话可独立
        // 于全局模型配置指定 reasoning_effort（off/normal/deep/max）与 context_window，
        // 重启后按会话恢复，避免长程任务被全局默认档位拖垮成本或质量。
        // 幂等：只增列，旧库 NULL → 回退全局配置（诚实降级）。
        let has_effort_col: bool = db
            .prepare("PRAGMA table_info(sessions)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "reasoning_effort");
        if !has_effort_col {
            db.execute_batch("ALTER TABLE sessions ADD COLUMN reasoning_effort TEXT;")?;
        }
        let has_ctx_col: bool = db
            .prepare("PRAGMA table_info(sessions)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "context_window");
        if !has_ctx_col {
            db.execute_batch("ALTER TABLE sessions ADD COLUMN context_window INTEGER;")?;
        }
        // 迁移（任务复盘）：工具行的成功/失败标记。只增列；旧行的工具结果没有
        // 这个信号 → NULL（复盘时按「未知」统计，不臆测成功）。
        let has_tool_ok_col: bool = db
            .prepare("PRAGMA table_info(session_messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "tool_ok");
        if !has_tool_ok_col {
            db.execute_batch("ALTER TABLE session_messages ADD COLUMN tool_ok INTEGER;")?;
        }
        // 迁移（失败可归因）：工具行必须能回答「失败属于哪一轮、从何时开始」。
        // `timestamp` 是**结束**时间；`started_at` 与之配对给出耗时区间；
        // `turn_id` 是网关发起的回合标识（`turn-<uuid>`），复盘时据此串起整轮证据。
        // 旧库只增列：历史行这两列为 NULL（诚实降级，不伪造归属）。
        let has_turn_id_col: bool = db
            .prepare("PRAGMA table_info(session_messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "turn_id");
        if !has_turn_id_col {
            db.execute_batch("ALTER TABLE session_messages ADD COLUMN turn_id TEXT;")?;
        }
        let has_started_at_col: bool = db
            .prepare("PRAGMA table_info(session_messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "started_at");
        if !has_started_at_col {
            db.execute_batch("ALTER TABLE session_messages ADD COLUMN started_at TEXT;")?;
        }
        // 迁移（失败可归因）：回合尝试行保留**原始错误原文**。`error_code` /
        // `error_class` 是给人看的分类，追根因必须能看到上游原话（401/402 正文、
        // 超时文案等）。旧库只增列，历史行 NULL。
        let has_error_msg_col: bool = db
            .prepare("PRAGMA table_info(turn_attempts)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "error_message");
        if !has_error_msg_col {
            db.execute_batch("ALTER TABLE turn_attempts ADD COLUMN error_message TEXT;")?;
        }
        // 迁移（2026-11-02 发送侧幂等）：客户端消息 id。同一 (session, client_message_id)
        // 只允许一行 —— 丢响应重试 / 前端重发同一请求时，DB 从结构上拒绝第二条。
        // 旧库该列为 NULL，不影响既有行；partial unique index 只约束非空值。
        let has_client_msg_col: bool = db
            .prepare("PRAGMA table_info(session_messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "client_message_id");
        if !has_client_msg_col {
            db.execute_batch("ALTER TABLE session_messages ADD COLUMN client_message_id TEXT;")?;
        }
        // 附件元数据（JSON 数组：name/mime/size/id）。历史回填凭它重建 chip，
        // 不把文件内容写进消息正文（正文仍是用户原话）。
        let has_attachments_col: bool = db
            .prepare("PRAGMA table_info(session_messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "attachments");
        if !has_attachments_col {
            db.execute_batch("ALTER TABLE session_messages ADD COLUMN attachments TEXT;")?;
        }
        // 迁移（P1 会话架构）：归档与软删除时间戳。只增列：旧库 NULL = 未归档/
        // 未删除（诚实降级，行为与迁移前完全一致）。
        // - `archived_at`：`sessions.archive` 写入；默认列表与侧栏排除已归档行；
        // - `deleted_at`：`sessions.delete` 默认软删除写入，回收站 30 天保留期
        //   到期后由 `purge_deleted_expired` 物理清理。
        let has_archived_col: bool = db
            .prepare("PRAGMA table_info(sessions)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "archived_at");
        if !has_archived_col {
            db.execute_batch("ALTER TABLE sessions ADD COLUMN archived_at TEXT;")?;
        }
        let has_deleted_col: bool = db
            .prepare("PRAGMA table_info(sessions)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .any(|name| name == "deleted_at");
        if !has_deleted_col {
            db.execute_batch("ALTER TABLE sessions ADD COLUMN deleted_at TEXT;")?;
        }
        db.execute_batch(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_session_messages_client_id
             ON session_messages(session_id, client_message_id)
             WHERE client_message_id IS NOT NULL;",
        )?;
        // 热点查询索引：上面那条是 `client_message_id IS NOT NULL` 的**部分索引**，
        // 只按 `session_id` 过滤的读取（打开会话/搜索/计数）用不上它，会退化成
        // 全表扫描且随历史线性变慢。这里补一条普通复合索引；`IF NOT EXISTS`
        // 让存量库在下次打开时幂等补齐。
        db.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_session_messages_session
             ON session_messages(session_id, id);",
        )?;
        // 数据修复（幂等）：旧版本会把「有内容但行先由 touch_session / 空快照
        // 创建」的会话标题永久留在占位符上（真机库实测 3 个真实 webchat 会话
        // 顶着 "Empty session"）。运行时回填只在追加消息时触发，这里补一次
        // 存量修复：标题仍等于占位符时，取首条用户消息（没有则首条真实消息）
        // 的前 100 字。用户重命名过的标题不等于占位符，不会被覆盖。
        db.execute(
            "UPDATE sessions SET summary = COALESCE(
                (SELECT substr(trim(m.content), 1, 100) FROM session_messages m
                  WHERE m.session_id = sessions.session_id AND m.role = 'user'
                    AND trim(m.content) <> '' ORDER BY m.id LIMIT 1),
                (SELECT substr(trim(m.content), 1, 100) FROM session_messages m
                  WHERE m.session_id = sessions.session_id AND m.role IN ('user','assistant')
                    AND trim(m.content) <> '' ORDER BY m.id LIMIT 1),
                summary)
             WHERE summary = ?1 AND message_count > 0",
            rusqlite::params![PLACEHOLDER_SUMMARY],
        )?;
        // 归属迁移（2026-11-03，bot 作为一等实体）：只增列，NULL = 无 bot 的旧会话。
        // 幂等由 `ensure_column` 保证；旧数据不重写、不清库、不塞给默认 bot。
        // 状态（migrated/skipped）由迁移函数写进启动日志。
        crate::bot::migration::ensure_column(&db, "sessions.db", "sessions", "agent_id", "TEXT")
            .map_err(|e| anyhow::anyhow!(e))?;
        db.execute_batch("CREATE INDEX IF NOT EXISTS idx_sessions_agent ON sessions(agent_id);")?;
        if schema_version < SESSION_SCHEMA_VERSION {
            db.execute_batch(&format!("PRAGMA user_version = {SESSION_SCHEMA_VERSION};"))?;
        }
        db.commit()?;
        self.db = Some(connection);
        Ok(())
    }

    /// 获取数据库连接引用
    fn db(&self) -> Result<&Connection> {
        self.db
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Database not initialized"))
    }

    /// 保存快照
    pub fn save_snapshot(
        &self,
        session_id: &str,
        state: &str,
        messages: &[Message],
        tokens: u32,
    ) -> Result<()> {
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        let message_count = messages.len();
        let summary = Self::generate_summary(messages);

        let tx = db.unchecked_transaction()?;
        {
            // INSERT OR REPLACE 会重置未列出的列；项目归属与会话级预算必须沿用旧行。
            tx.execute(
                "INSERT OR REPLACE INTO sessions (session_id, summary, state, message_count, tokens_used, created_at, updated_at, project_path, project_paths, agent_id, reasoning_effort, context_window, archived_at, deleted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5,
                         COALESCE((SELECT created_at FROM sessions WHERE session_id = ?1), ?6), ?6,
                         COALESCE((SELECT project_path FROM sessions WHERE session_id = ?1), NULL),
                         COALESCE((SELECT project_paths FROM sessions WHERE session_id = ?1), NULL),
                         COALESCE((SELECT agent_id FROM sessions WHERE session_id = ?1), NULL),
                         COALESCE((SELECT reasoning_effort FROM sessions WHERE session_id = ?1), NULL),
                         COALESCE((SELECT context_window FROM sessions WHERE session_id = ?1), NULL),
                         (SELECT archived_at FROM sessions WHERE session_id = ?1),
                         (SELECT deleted_at FROM sessions WHERE session_id = ?1))",
                rusqlite::params![session_id, summary, state, message_count as i32, tokens, now],
            )?;

            // 删除该会话的旧消息
            tx.execute(
                "DELETE FROM session_messages WHERE session_id = ?1",
                rusqlite::params![session_id],
            )?;

            let mut stmt = tx.prepare(
                "INSERT INTO session_messages (session_id, role, content, thinking, tool_name, tool_input, tool_output, elapsed_ms, timestamp)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for msg in messages {
                let (role, content, thinking, tool_name, tool_input, tool_output, elapsed_ms) =
                    extract_message_fields(msg);
                stmt.execute(rusqlite::params![
                    session_id,
                    role,
                    content,
                    thinking,
                    tool_name,
                    tool_input,
                    tool_output,
                    elapsed_ms,
                    msg.timestamp().to_rfc3339(),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// 保存快照（关联到具体项目路径）
    ///
    /// 与 [`save_snapshot`] 等价，但额外写入 `project_path`，
    /// 供桌面端「任务列表 → 新建会话」按项目归类与恢复。
    pub fn save_snapshot_for_project(
        &self,
        session_id: &str,
        project_path: &str,
        state: &str,
        messages: &[Message],
        tokens: u32,
    ) -> Result<()> {
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        let message_count = messages.len();
        let summary = Self::generate_summary(messages);

        let tx = db.unchecked_transaction()?;
        {
            tx.execute(
                "INSERT OR REPLACE INTO sessions (session_id, summary, state, message_count, tokens_used, created_at, updated_at, project_path, project_paths, agent_id, reasoning_effort, context_window, archived_at, deleted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5,
                         COALESCE((SELECT created_at FROM sessions WHERE session_id = ?1), ?6), ?6, ?7,
                         COALESCE((SELECT project_paths FROM sessions WHERE session_id = ?1), NULL),
                         COALESCE((SELECT agent_id FROM sessions WHERE session_id = ?1), NULL),
                         COALESCE((SELECT reasoning_effort FROM sessions WHERE session_id = ?1), NULL),
                         COALESCE((SELECT context_window FROM sessions WHERE session_id = ?1), NULL),
                         (SELECT archived_at FROM sessions WHERE session_id = ?1),
                         (SELECT deleted_at FROM sessions WHERE session_id = ?1))",
                rusqlite::params![session_id, summary, state, message_count as i32, tokens, now, project_path],
            )?;

            tx.execute(
                "DELETE FROM session_messages WHERE session_id = ?1",
                rusqlite::params![session_id],
            )?;

            let mut stmt = tx.prepare(
                "INSERT INTO session_messages (session_id, role, content, thinking, tool_name, tool_input, tool_output, elapsed_ms, timestamp)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for msg in messages {
                let (role, content, thinking, tool_name, tool_input, tool_output, elapsed_ms) =
                    extract_message_fields(msg);
                stmt.execute(rusqlite::params![
                    session_id,
                    role,
                    content,
                    thinking,
                    tool_name,
                    tool_input,
                    tool_output,
                    elapsed_ms,
                    msg.timestamp().to_rfc3339(),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// 按项目路径列出会话（任务列表按项目归类）。
    ///
    /// P2-9：这里按**主根索引** `project_path` 精确匹配（主根 = `project_paths`
    /// 首项）。多根场景下「命中任一子根」的统计等后续再扩，避免本轮改变既有语义。
    pub fn list_sessions_by_project(
        &self,
        project_path: &str,
        limit: usize,
    ) -> Result<Vec<SessionInfo>> {
        let db = self.db()?;
        let mut stmt = db.prepare(&format!(
            "SELECT {SESSION_INFO_COLUMNS} FROM sessions WHERE project_path = ?1 ORDER BY updated_at DESC LIMIT ?2"
        ))?;

        let results = stmt
            .query_map(
                rusqlite::params![project_path, limit as i64],
                session_info_from_row,
            )?
            .filter_map(|r| r.ok())
            .collect();

        Ok(results)
    }

    /// 按「多根归属」列出会话：`project_path` 精确命中 **或** `project_paths`
    /// 数组包含该路径（P2-9 多项目工作区统计 / 历史删除共用）。
    ///
    /// SQL 先按 `project_path = ?` 或 `project_paths LIKE %"path"%` 粗筛，
    /// 再在 Rust 侧解析 JSON 做精确二次过滤——避免路径里的 `%`/`_` 被 LIKE
    /// 当通配符造成误命中。
    pub fn list_sessions_by_any_project(
        &self,
        project_path: &str,
        limit: usize,
    ) -> Result<Vec<SessionInfo>> {
        let db = self.db()?;
        // JSON 序列化得到 `"D:\\proj"`（含引号与转义），正好用作 LIKE 锚点。
        let needle = serde_json::to_string(project_path)?;
        let pattern = format!("%{needle}%");
        let mut stmt = db.prepare(&format!(
            "SELECT {SESSION_INFO_COLUMNS}, project_paths FROM sessions WHERE project_path = ?1 OR project_paths LIKE ?2 ORDER BY updated_at DESC LIMIT ?3"
        ))?;
        let rows = stmt.query_map(
            rusqlite::params![project_path, pattern, limit as i64],
            |row| {
                // 共享列（0..=11）复用同一映射；`project_paths` 紧随其后（第 12 列）。
                let info = session_info_from_row(row)?;
                let raw: Option<String> = row.get(12)?;
                Ok((info, raw))
            },
        )?;
        let mut results = Vec::new();
        for row in rows.filter_map(Result::ok) {
            let (info, raw) = row;
            let matched = info.project_path.as_deref() == Some(project_path)
                || raw
                    .as_deref()
                    .and_then(|r| serde_json::from_str::<Vec<String>>(r).ok())
                    .map(|paths| paths.iter().any(|p| p == project_path))
                    .unwrap_or(false);
            if matched {
                results.push(info);
            }
        }
        Ok(results)
    }

    /// 读取会话级「思考强度 + 上下文窗口」覆盖（成本治理）。
    /// 返回 `(reasoning_effort, context_window)`；两者均可为 None = 未覆盖，
    /// 调用方应回退全局模型配置（诚实降级，不撒谎说"已设置"）。
    pub fn get_reasoning_settings(
        &self,
        session_id: &str,
    ) -> Result<(Option<String>, Option<u32>)> {
        let db = self.db()?;
        let row = db.query_row(
            "SELECT reasoning_effort, context_window FROM sessions WHERE session_id = ?1",
            rusqlite::params![session_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<i64>>(1)?.map(|v| v as u32),
                ))
            },
        );
        match row {
            Ok(v) => Ok(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok((None, None)),
            Err(e) => Err(e.into()),
        }
    }

    /// 写入会话级「思考强度 + 上下文窗口」覆盖（成本治理）。
    /// 传 `None` 表示清除覆盖、回退全局配置；`context_window` 传 `Some(0)` 同样视为清除
    /// （0 不是合法上下文长度）。
    pub fn set_reasoning_settings(
        &self,
        session_id: &str,
        reasoning_effort: Option<&str>,
        context_window: Option<u32>,
    ) -> Result<()> {
        let db = self.db()?;
        // 归一化：空串 / 0 一律视作"清除覆盖"，避免存入语义模糊的哨兵值。
        let effort = reasoning_effort
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let ctx = context_window.filter(|v| *v > 0).map(|v| v as i64);
        let n = db.execute(
            "UPDATE sessions SET reasoning_effort = ?2, context_window = ?3 WHERE session_id = ?1",
            rusqlite::params![session_id, effort, ctx],
        )?;
        if n == 0 {
            anyhow::bail!("会话不存在: {session_id}");
        }
        Ok(())
    }

    /// 加载快照
    pub fn load_snapshot(&self, session_id: &str) -> Result<SessionSnapshot> {
        let db = self.db()?;

        let session = db.query_row(
            "SELECT session_id, state, tokens_used, created_at, updated_at
             FROM sessions WHERE session_id = ?1",
            rusqlite::params![session_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i32>(2)? as u32,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )?;

        let messages = self.restore_session(session_id)?;

        Ok(SessionSnapshot {
            session_id: session.0,
            state: session.1,
            messages,
            tokens_used: session.2,
            created_at: session.3,
            updated_at: session.4,
        })
    }

    /// 该 key 是否已在 `sessions` 表落库。
    ///
    /// 只回答「存在与否」，不伪造快照成功：`load_snapshot` 的
    /// `QueryReturnedNoRows` 仍如实返回 Err，由上层决定它是「键未落库」还是
    /// 「读库真失败」。查询本身失败（锁超时、库损坏等）也照常返回 Err。
    pub fn session_exists(&self, session_id: &str) -> Result<bool> {
        let db = self.db()?;
        match db.query_row(
            "SELECT 1 FROM sessions WHERE session_id = ?1 LIMIT 1",
            rusqlite::params![session_id],
            |_| Ok(()),
        ) {
            Ok(()) => Ok(true),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    fn query_sessions_view(
        &self,
        limit: Option<usize>,
        view: SessionListView,
    ) -> Result<Vec<SessionInfo>> {
        let db = self.db()?;
        // SQLite 的 `LIMIT -1` 表示不限量。
        let limit_param: i64 = limit.map(|l| l as i64).unwrap_or(-1);
        // 视图口径只在 WHERE 层切换：同一套列、同一套排序，三种视图零复制。
        let view_filter = match view {
            SessionListView::Active => "archived_at IS NULL AND deleted_at IS NULL",
            SessionListView::Archived => "archived_at IS NOT NULL AND deleted_at IS NULL",
            SessionListView::Trash => "deleted_at IS NOT NULL",
        };
        let sql = format!(
            "SELECT {SESSION_INFO_COLUMNS} FROM sessions WHERE {view_filter} ORDER BY updated_at DESC LIMIT ?1"
        );
        let mut stmt = db.prepare(&sql)?;
        let results = stmt
            .query_map(rusqlite::params![limit_param], session_info_from_row)?
            .filter_map(|r| r.ok())
            .collect();

        Ok(results)
    }

    /// 列出会话（默认视图：不含已归档与软删除）
    pub fn list_sessions(&self, limit: usize) -> Result<Vec<SessionInfo>> {
        self.query_sessions(Some(limit))
    }

    /// 列出**全部**会话（新的在前，无上限，默认视图）。
    ///
    /// `sessions.list` 必须**先按 key 契约过滤再截断**：先 `LIMIT` 再过滤会让
    /// 历史探针残留（真机库 196/325 行是 `ws.*` / `qa*` 这类裸键）挤掉真实
    /// 会话。截断由调用方负责。
    pub fn list_all_sessions(&self) -> Result<Vec<SessionInfo>> {
        self.query_sessions(None)
    }

    fn query_sessions(&self, limit: Option<usize>) -> Result<Vec<SessionInfo>> {
        self.query_sessions_view(limit, SessionListView::Active)
    }

    /// 列出已归档会话（新的在前；不含已软删除的）。
    pub fn list_archived_sessions(&self) -> Result<Vec<SessionInfo>> {
        self.query_sessions_view(None, SessionListView::Archived)
    }

    /// 列出回收站会话（软删除未到期的；新的在前）。
    pub fn list_deleted_sessions(&self) -> Result<Vec<SessionInfo>> {
        self.query_sessions_view(None, SessionListView::Trash)
    }

    /// 每个会话最后一条消息的时间戳（RFC3339），供 `sessions.list` 计算闲置时长。
    ///
    /// 一次 `GROUP BY` 取全量，避免在列表循环里按会话各开一次连接。没有消息的
    /// 会话不出现在结果里，调用方回退 `updated_at`（历史占位行）。
    pub fn last_message_times(&self) -> Result<std::collections::HashMap<String, String>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT session_id, MAX(timestamp) FROM session_messages GROUP BY session_id",
        )?;
        let mut out = std::collections::HashMap::new();
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?;
        for row in rows.filter_map(|r| r.ok()) {
            if let Some(ts) = row.1 {
                out.insert(row.0, ts);
            }
        }
        Ok(out)
    }

    /// 会话消息的全文子串搜索（`sessions.search` 的对话面）。
    ///
    /// 只做 `LIKE` 子串匹配（本仓没有 FTS 索引），按消息 id 倒序取 `limit` 条；
    /// 工具行的正文在 `tool_input` / `tool_output` 两列（`content` 为空），
    /// 所以三列都要搜，否则「搜工具输出」永远是空。命中片段用 `>>>`/`<<<` 包裹
    /// —— 前端 `highlightFtsSnippet` 按该约定高亮。
    pub fn search_messages(&self, query: &str, limit: usize) -> Result<Vec<MessageSearchHit>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT m.session_id, m.role, m.content, m.tool_input, m.tool_output, m.timestamp,
                    COALESCE(s.summary, '')
             FROM session_messages m
             LEFT JOIN sessions s ON s.session_id = m.session_id
             WHERE m.content LIKE ?1 ESCAPE '\\'
                OR m.tool_input LIKE ?1 ESCAPE '\\'
                OR m.tool_output LIKE ?1 ESCAPE '\\'
             ORDER BY m.id DESC LIMIT ?2",
        )?;
        let pattern = format!("%{}%", like_escape(query));
        let rows = stmt
            .query_map(
                rusqlite::params![pattern, limit.clamp(1, 50) as i64],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                    ))
                },
            )?
            .filter_map(|r| r.ok())
            .map(
                |(session_id, role, content, tool_input, tool_output, timestamp, title)| {
                    let mut snippet = search_snippet(&content, query);
                    for field in [tool_input.as_deref(), tool_output.as_deref()]
                        .into_iter()
                        .flatten()
                    {
                        if !snippet.contains(">>>") {
                            snippet = search_snippet(field, query);
                        }
                    }
                    MessageSearchHit {
                        created_at_ms: chrono::DateTime::parse_from_rfc3339(&timestamp)
                            .map(|d| d.timestamp_millis())
                            .unwrap_or(0),
                        snippet,
                        session_id,
                        role,
                        title,
                    }
                },
            )
            .collect();
        Ok(rows)
    }

    /// 删除会话
    pub fn delete_session(&self, session_id: &str) -> Result<()> {
        let db = self.db()?;
        let tx = db.unchecked_transaction()?;
        {
            tx.execute(
                "DELETE FROM session_messages WHERE session_id = ?1",
                rusqlite::params![session_id],
            )?;
            tx.execute(
                "DELETE FROM sessions WHERE session_id = ?1",
                rusqlite::params![session_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// 归档 / 取消归档（P1 会话架构）。
    ///
    /// 写 `archived_at`（归档）或置 NULL（恢复）。行不存在返回 `Ok(false)`，
    /// 由调用方决定如何向用户报告「会话不存在」，不在这一层伪造成功。
    pub fn set_archived(&self, session_id: &str, archived: bool) -> Result<bool> {
        let db = self.db()?;
        let stamp = archived.then(|| Utc::now().to_rfc3339());
        let updated = db.execute(
            "UPDATE sessions SET archived_at = ?2 WHERE session_id = ?1",
            rusqlite::params![session_id, stamp],
        )?;
        Ok(updated > 0)
    }

    /// 软删除 / 从回收站恢复（P1 会话架构）。
    ///
    /// 写 `deleted_at`（软删）或置 NULL（恢复）。行不存在返回 `Ok(false)`。
    /// 30 天保留期由调用方经 [`Self::purge_deleted_expired`] 物理清理。
    pub fn set_deleted(&self, session_id: &str, deleted: bool) -> Result<bool> {
        let db = self.db()?;
        let stamp = deleted.then(|| Utc::now().to_rfc3339());
        let updated = db.execute(
            "UPDATE sessions SET deleted_at = ?2 WHERE session_id = ?1",
            rusqlite::params![session_id, stamp],
        )?;
        Ok(updated > 0)
    }

    /// 物理清理保留期已满的回收站会话，返回被清理的会话键。
    ///
    /// 每个键走 [`Self::delete_session`]（级联消息行），与旧的硬删除同一数据面。
    pub fn purge_deleted_expired(&self, retention_days: i64) -> Result<Vec<String>> {
        let db = self.db()?;
        let cutoff = (Utc::now() - chrono::Duration::days(retention_days)).to_rfc3339();
        let mut stmt = db.prepare(
            "SELECT session_id FROM sessions WHERE deleted_at IS NOT NULL AND deleted_at < ?1",
        )?;
        let expired: Vec<String> = stmt
            .query_map(rusqlite::params![cutoff], |row| row.get::<_, String>(0))?
            .filter_map(|r| r.ok())
            .collect();
        for key in &expired {
            self.delete_session(key)?;
        }
        Ok(expired)
    }

    /// 已落盘的用户消息条数（稳定回合序号的唯一来源）。
    ///
    /// 只统计 `role='user'`：一次用户输入 = 一个回合；工具/assistant 行不改变序号。
    /// 该值来自 SQLite，进程重启后仍可复现；消息被删除/会话清空时归零，属于新对话。
    pub fn user_message_count(&self, session_id: &str) -> Result<usize> {
        let db = self.db()?;
        let count: i64 = db.query_row(
            "SELECT COUNT(*) FROM session_messages WHERE session_id = ?1 AND role = 'user'",
            rusqlite::params![session_id],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as usize)
    }

    /// 获取单个会话信息
    pub fn get_session(&self, session_id: &str) -> Result<Option<SessionInfo>> {
        let db = self.db()?;
        let result = db.query_row(
            &format!("SELECT {SESSION_INFO_COLUMNS} FROM sessions WHERE session_id = ?1"),
            rusqlite::params![session_id],
            session_info_from_row,
        );

        match result {
            Ok(info) => Ok(Some(info)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 更新会话摘要/标题（sessions.patch RPC 后端实现）。
    ///
    /// 行不存在（affected rows = 0）必须报错：旧实现忽略受影响行数直接
    /// `Ok(())`，调用方据此回 `ok:true`，而 `sessions.get/list` 仍是旧标题。
    pub fn update_summary(&self, session_id: &str, title: Option<&str>) -> Result<()> {
        let db = self.db()?;
        match title {
            Some(t) if !t.is_empty() => {
                let updated = db.execute(
                    "UPDATE sessions SET summary = ?1, updated_at = ?2 WHERE session_id = ?3",
                    rusqlite::params![t, Utc::now().to_rfc3339(), session_id],
                )?;
                if updated == 0 {
                    anyhow::bail!("会话不存在: {session_id}");
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// 绑定会话到项目根目录（R70：从 `save_snapshot_for_project` 拆出）。
    ///
    /// 消息已改为逐条追加（[`Self::append_message`]），项目归属不再需要随整段
    /// 快照重写——本方法只更新归属列，行不存在时先创建（与 `touch_session` 同口径）。
    ///
    /// P2-9：本方法只写**主根索引**（`project_path`，供精确匹配用）；一个会话的
    /// 完整多根集合由 [`Self::bind_projects`] 写入 `project_paths`。
    pub fn bind_project(&self, session_id: &str, project_path: &str) -> Result<()> {
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        db.execute(
            "INSERT OR IGNORE INTO sessions
                (session_id, summary, state, message_count, tokens_used, created_at, updated_at, project_path)
             VALUES (?1, 'Empty session', 'idle', 0, 0, ?2, ?2, ?3)",
            rusqlite::params![session_id, now, project_path],
        )?;
        db.execute(
            "UPDATE sessions SET
                project_path = ?2,
                message_count = (SELECT COUNT(*) FROM session_messages WHERE session_id = ?1),
                updated_at = ?3
             WHERE session_id = ?1",
            rusqlite::params![session_id, project_path, now],
        )?;
        Ok(())
    }

    /// 绑定会话到多个项目目录（P2-9）。
    ///
    /// 双写：`project_path` = 第一个（主根索引，旧读取方不变），
    /// `project_paths` = 去重保序后的 JSON 数组字符串。
    /// 空列表为无操作（不得把已有归属清空）。
    pub fn bind_projects(&mut self, session_id: &str, projects: &[String]) -> Result<()> {
        let normalized = normalize_projects(projects);
        let Some(primary) = normalized.first() else {
            return Ok(());
        };
        let raw = serde_json::to_string(&normalized)?;
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        db.execute(
            "INSERT OR IGNORE INTO sessions
                (session_id, summary, state, message_count, tokens_used, created_at, updated_at, project_path, project_paths)
             VALUES (?1, 'Empty session', 'idle', 0, 0, ?2, ?2, ?3, ?4)",
            rusqlite::params![session_id, now, primary, raw],
        )?;
        db.execute(
            "UPDATE sessions SET
                project_path = ?2,
                project_paths = ?3,
                message_count = (SELECT COUNT(*) FROM session_messages WHERE session_id = ?1),
                updated_at = ?4
             WHERE session_id = ?1",
            rusqlite::params![session_id, primary, raw, now],
        )?;
        Ok(())
    }

    /// 读取会话绑定的全部项目目录（P2-9）。
    ///
    /// `project_paths` JSON 有效且非空 → 原样返回（去重保序）；空/损坏 → 回退
    /// `project_path` 单值；都空 → 空 Vec。
    pub fn project_paths_of(&self, session_id: &str) -> Result<Vec<String>> {
        let db = self.db()?;
        let row = db.query_row(
            "SELECT project_paths, project_path FROM sessions WHERE session_id = ?1",
            rusqlite::params![session_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                ))
            },
        );
        let (raw_paths, legacy) = match row {
            Ok(v) => v,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        if let Some(raw) = raw_paths {
            if let Ok(parsed) = serde_json::from_str::<Vec<String>>(&raw) {
                let parsed = normalize_projects(&parsed);
                if !parsed.is_empty() {
                    return Ok(parsed);
                }
            }
        }
        Ok(legacy
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .map(|p| vec![p])
            .unwrap_or_default())
    }

    /// 清除会话所有消息（保留会话记录本身，sessions.reset RPC 后端实现）
    pub fn clear_messages(&self, session_id: &str) -> Result<()> {
        let db = self.db()?;
        db.execute(
            "DELETE FROM session_messages WHERE session_id = ?1",
            rusqlite::params![session_id],
        )?;
        db.execute(
            "UPDATE sessions SET message_count = 0, updated_at = ?1 WHERE session_id = ?2",
            rusqlite::params![Utc::now().to_rfc3339(), session_id],
        )?;
        Ok(())
    }

    /// **只追加**一条会话消息（R70：`sessions.db` 为只追加的会话记录）。
    ///
    /// # 与 [`Self::save_snapshot`] 的区别是本方法的全部意义
    ///
    /// `save_snapshot` 是「整段重写」（先 DELETE 该会话全部消息再重插）。它的输入
    /// 是 context 台账的当前内容，而台账会因**上下文压缩**折叠成「摘要 + 最近几条」
    /// —— 压缩本是**模型侧**的优化，一旦用它重写 DB，用户翻回去的历史就没了。
    ///
    /// 本方法供逐条落盘使用：每条对话消息到达时追加一行，**绝不删除已有行**。
    /// 上下文压缩从此只影响台账（模型上下文），不再影响展示历史。
    ///
    /// `summary` 只在**首次创建**会话行时使用（取首条用户消息前缀，与
    /// `generate_summary` 口径一致）；已存在的行保持用户/系统设置过的标题不被覆盖。
    pub fn append_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        timestamp_rfc3339: &str,
        summary_seed: Option<&str>,
    ) -> Result<()> {
        self.append_message_with(
            session_id,
            role,
            content,
            timestamp_rfc3339,
            summary_seed,
            None,
        )
    }

    /// 追加一条消息，并可带上**思考正文**（`thinking`）。
    ///
    /// 网关 `chat.send` 此前只落 `content`，于是 `session_messages.thinking`
    /// 在会话页历史里永远为空，复盘也拿不到「智能体思路」。本方法供网关路径使用。
    pub fn append_message_with(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        timestamp_rfc3339: &str,
        summary_seed: Option<&str>,
        thinking: Option<&str>,
    ) -> Result<()> {
        self.append_message_with_client_id(
            session_id,
            role,
            content,
            timestamp_rfc3339,
            summary_seed,
            thinking,
            None,
        )
        .map(|_| ())
    }

    /// 追加一条消息，并带**客户端消息 id**（发送侧幂等键）。
    ///
    /// 返回 `Ok(true)` = 真实插入；`Ok(false)` = 同 `(session, client_message_id)`
    /// 已存在，本次被幂等跳过（**不**产生第二条）。
    ///
    /// 为什么要落到 DB 而不是只靠进程内 HashMap：丢响应重试可能跨越网关重启，
    /// 内存幂等表随进程消失；唯一索引让「同一次请求重放」在数据层就不可能写两行。
    #[allow(clippy::too_many_arguments)]
    pub fn append_message_with_client_id(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        timestamp_rfc3339: &str,
        summary_seed: Option<&str>,
        thinking: Option<&str>,
        client_message_id: Option<&str>,
    ) -> Result<bool> {
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        let client_message_id = client_message_id.map(str::trim).filter(|s| !s.is_empty());
        let tx = db.unchecked_transaction()?;
        // 幂等前置检查：同一会话的同一客户端消息 id 已在库中 → 不插入。
        if let Some(cmid) = client_message_id {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM session_messages
                 WHERE session_id = ?1 AND client_message_id = ?2)",
                rusqlite::params![session_id, cmid],
                |row| row.get(0),
            )?;
            if exists {
                return Ok(false);
            }
        }
        // 先确保会话行存在：session_messages 有指向 sessions 的外键，
        // 消息行必须后插（否则 FOREIGN KEY constraint failed）。
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO sessions
                (session_id, summary, state, message_count, tokens_used, created_at, updated_at)
             VALUES (?1, ?2, 'idle', 0, 0, ?3, ?3)",
            rusqlite::params![session_id, summary_seed.unwrap_or(PLACEHOLDER_SUMMARY), now],
        )?;
        // 行已存在时 INSERT OR IGNORE 不生效（inserted==0）→ 既有 summary 保持不变
        // （尊重用户重命名）；两分支的计数/时间刷新相同，合并为一条 UPDATE。
        //
        // 但「占位标题」不是用户选择：会话行可能先由 `touch_session` /
        // `sessions.create` 的空快照 / 工具行创建（'Empty session'），随后才有
        // 真实消息。不回填的话，这些有内容的会话永远顶着一个空标题（真机 DB
        // 实测有带完整回复的 `agent:main:webchat:*` 会话仍叫 "Empty session"，
        // 侧栏看上去像重复的空行）。回填只在标题**仍是占位符**时发生，用户
        // 重命名过的会话不受影响。
        let _ = inserted;
        backfill_placeholder_summary(&tx, session_id, role, content, summary_seed)?;
        tx.execute(
            "INSERT INTO session_messages
                (session_id, role, content, thinking, timestamp, client_message_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                session_id,
                role,
                content,
                thinking
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| truncate_chars(s, MAX_STORED_THINKING_CHARS)),
                timestamp_rfc3339,
                client_message_id,
            ],
        )?;
        tx.execute(
            "UPDATE sessions SET
                message_count = (SELECT COUNT(*) FROM session_messages WHERE session_id = ?1),
                updated_at = ?2
             WHERE session_id = ?1",
            rusqlite::params![session_id, now],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// 给刚写入的用户消息补附件元数据（JSON 数组文本）。
    ///
    /// 为什么是「补写」而不是「随消息一起插」：附件落盘（materialize）在用户消息
    /// 落盘之后，失败要整轮报错；先插后补能保持既有的失败语义不变。返回受影响
    /// 行数，0 表示没匹配到（重试去重/无 client id 的旧调用），调用方只记日志。
    pub fn set_message_attachments(
        &self,
        session_id: &str,
        client_message_id: Option<&str>,
        attachments_json: &str,
    ) -> Result<usize> {
        let db = self.db()?;
        let cmid = client_message_id.map(str::trim).filter(|s| !s.is_empty());
        let affected = match cmid {
            Some(cmid) => db.execute(
                "UPDATE session_messages SET attachments = ?1
                 WHERE session_id = ?2 AND client_message_id = ?3 AND role = 'user'",
                rusqlite::params![attachments_json, session_id, cmid],
            )?,
            // 无 client id（CLI/TUI 旧调用）：认最后一条用户行。
            None => db.execute(
                "UPDATE session_messages SET attachments = ?1
                 WHERE id = (SELECT id FROM session_messages
                             WHERE session_id = ?2 AND role = 'user'
                             ORDER BY id DESC LIMIT 1)",
                rusqlite::params![attachments_json, session_id],
            )?,
        };
        Ok(affected)
    }

    /// 该会话是否已落盘过这个客户端消息 id（发送侧幂等预检）。
    pub fn has_client_message(&self, session_id: &str, client_message_id: &str) -> Result<bool> {
        let db = self.db()?;
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM session_messages
             WHERE session_id = ?1 AND client_message_id = ?2)",
            rusqlite::params![session_id, client_message_id],
            |row| row.get(0),
        )?;
        Ok(exists)
    }

    /// 最后一行是否是**同一条未被回答的用户消息**（发送侧「重试去重」判据）。
    ///
    /// 真机现场：第一轮失败（provider 402）→ 前端「重试」把同一句「你好」作为**新**
    /// 请求再发（新 client_message_id）→ 落库第二条同样的 user 行。这里按
    /// 「最后一行是内容完全相同的 user，且其后没有 assistant/tool 行」判定为重试：
    /// 调用方应跳过追加，直接重跑这一轮（模型上下文里那条用户消息本来就在）。
    ///
    /// 只认**最后一行**：一旦已有回复（assistant）或工具行，同一句话再次出现就是
    /// 用户真的又发了一次，不得吞掉。
    pub fn last_message_is_unanswered_user(&self, session_id: &str, content: &str) -> Result<bool> {
        let db = self.db()?;
        let row = db.query_row(
            "SELECT role, content FROM session_messages
             WHERE session_id = ?1 ORDER BY id DESC LIMIT 1",
            rusqlite::params![session_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        );
        match row {
            Ok((role, last)) => Ok(role == "user" && last == content),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// 返回最后一条**未被回答**的用户消息 `(content, client_message_id)`。
    ///
    /// `chat.retry` 用它确定「要重跑哪条用户消息」：内容以 DB 为准，绝不接受前端
    /// 用重试接口注入新文本；`client_message_id` 作为重试幂等身份的一部分。
    pub fn last_unanswered_user_message(
        &self,
        session_id: &str,
    ) -> Result<Option<(String, Option<String>)>> {
        let db = self.db()?;
        let row = db.query_row(
            "SELECT role, content, client_message_id FROM session_messages
             WHERE session_id = ?1 ORDER BY id DESC LIMIT 1",
            rusqlite::params![session_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        );
        match row {
            Ok((role, content, client_message_id)) if role == "user" => {
                Ok(Some((content, client_message_id)))
            }
            Ok(_) => Ok(None),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 开始一次回合尝试（`status=running`）。同一 `task_id` 只允许一行。
    pub fn begin_turn_attempt(
        &self,
        session_id: &str,
        client_request_id: Option<&str>,
        attempt: u32,
        task_id: &str,
        started_at: &str,
    ) -> Result<()> {
        let db = self.db()?;
        db.execute(
            "INSERT OR IGNORE INTO turn_attempts
                (session_id, client_request_id, attempt, task_id, status, started_at)
             VALUES (?1, ?2, ?3, ?4, 'running', ?5)",
            rusqlite::params![
                session_id,
                client_request_id.map(str::trim).filter(|s| !s.is_empty()),
                attempt as i64,
                task_id,
                started_at
            ],
        )?;
        Ok(())
    }

    /// 收口一次回合尝试（成功 / 失败），写入错误分类、provider request_id
    /// 与**原始错误原文**（`error_message`）。
    ///
    /// `error_message` 是归因的最低要求：只有分类码（`HTTP_402`）时，复盘只能
    /// 知道「发生过」，看不到上游到底说了什么（余额不足 / 模型不存在 / 限流）。
    // 8 个参数与 `turn_attempts` 表的列一一对应；拆成 struct 会让所有调用点
    // 多一层包装而收益有限，这里显式豁免并保留逐列语义。
    #[allow(clippy::too_many_arguments)]
    pub fn finish_turn_attempt(
        &self,
        task_id: &str,
        status: &str,
        error_code: Option<&str>,
        error_class: Option<&str>,
        request_id: Option<&str>,
        error_message: Option<&str>,
        finished_at: &str,
    ) -> Result<()> {
        let db = self.db()?;
        db.execute(
            "UPDATE turn_attempts SET
                status = ?2, error_code = ?3, error_class = ?4,
                request_id = ?5, error_message = ?6, finished_at = ?7
             WHERE task_id = ?1",
            rusqlite::params![
                task_id,
                status,
                error_code,
                error_class,
                request_id,
                error_message,
                finished_at
            ],
        )?;
        Ok(())
    }

    /// 把一条仍在 `running` 的回合尝试收口为终态；已收口则**不动**。
    ///
    /// 取消路径需要它：`sessions.abort` 只 abort 运行句柄，若直接 `UPDATE` 会把
    /// 同时完成的成功回合覆盖成 `cancelled`（把成功说成取消，同样是不实状态）。
    /// 返回 `true` = 本次真的把 running 行收口了。
    pub fn finish_turn_attempt_if_running(
        &self,
        task_id: &str,
        status: &str,
        error_code: Option<&str>,
        error_class: Option<&str>,
        error_message: Option<&str>,
        finished_at: &str,
    ) -> Result<bool> {
        let db = self.db()?;
        let changed = db.execute(
            "UPDATE turn_attempts SET
                status = ?2, error_code = ?3, error_class = ?4,
                error_message = ?5, finished_at = ?6
             WHERE task_id = ?1 AND status = 'running'",
            rusqlite::params![
                task_id,
                status,
                error_code,
                error_class,
                error_message,
                finished_at
            ],
        )?;
        Ok(changed > 0)
    }

    /// 回合仍在 running 时标注失败原因（不改 status / finished_at）。
    ///
    /// 计划子步骤失败（如预算硬顶）发生在回合中途：若不在此落库，回合收口的
    /// partial 分支只能写 null，复盘与 UI 都拿不到原因。只动 running 行的错误三列。
    pub fn annotate_running_turn_attempt(
        &self,
        session_id: &str,
        error_code: &str,
        error_class: &str,
        error_message: &str,
    ) -> Result<bool> {
        let db = self.db()?;
        let changed = db.execute(
            "UPDATE turn_attempts SET error_code = ?2, error_class = ?3, error_message = ?4
             WHERE id = (
                 SELECT id FROM turn_attempts
                 WHERE session_id = ?1 AND status = 'running'
                 ORDER BY id DESC LIMIT 1
             )",
            rusqlite::params![session_id, error_code, error_class, error_message],
        )?;
        Ok(changed > 0)
    }

    /// 会话最近一次尝试（按写入顺序）。`chat.retry` 据此判断「是否有正在跑的尝试」
    /// 并计算下一次 attempt 序号。
    pub fn latest_turn_attempt(&self, session_id: &str) -> Result<Option<TurnAttempt>> {
        let db = self.db()?;
        let row = db.query_row(
            "SELECT session_id, client_request_id, attempt, task_id, status,
                    error_code, error_class, request_id, started_at, finished_at,
                    error_message
             FROM turn_attempts WHERE session_id = ?1 ORDER BY id DESC LIMIT 1",
            rusqlite::params![session_id],
            row_to_turn_attempt,
        );
        match row {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 一次查询取回**每个会话最近一次**回合尝试（任务总览用）。
    ///
    /// 为什么不逐会话调 [`Self::latest_turn_attempt`]：`sessions.list` 单次可返回
    /// 200 行，逐行查询就是 200 次 SQLite 往返（每次还带 prepare）。这里用一条
    /// `MAX(id) GROUP BY session_id` 的关联子查询换一次往返，语义完全一致。
    pub fn latest_turn_attempts(&self) -> Result<std::collections::HashMap<String, TurnAttempt>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT a.session_id, a.client_request_id, a.attempt, a.task_id, a.status,
                    a.error_code, a.error_class, a.request_id, a.started_at, a.finished_at,
                    a.error_message
             FROM turn_attempts a
             JOIN (SELECT session_id, MAX(id) AS id FROM turn_attempts GROUP BY session_id) m
               ON a.id = m.id",
        )?;
        let rows = stmt.query_map([], row_to_turn_attempt)?;
        let mut out = std::collections::HashMap::new();
        for row in rows {
            let attempt = row?;
            out.insert(attempt.session_id.clone(), attempt);
        }
        Ok(out)
    }

    /// 会话的全部尝试（升序；供测试与审计查询）。
    pub fn turn_attempts(&self, session_id: &str) -> Result<Vec<TurnAttempt>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT session_id, client_request_id, attempt, task_id, status,
                    error_code, error_class, request_id, started_at, finished_at,
                    error_message
             FROM turn_attempts WHERE session_id = ?1 ORDER BY id",
        )?;
        let rows = stmt
            .query_map(rusqlite::params![session_id], row_to_turn_attempt)?
            .filter_map(Result::ok)
            .collect();
        Ok(rows)
    }

    /// 测试辅助：读取指定尝试的原始错误原文（`error_message` 列）。
    ///
    /// `TurnAttempt` 故意不扩字段（会牵动所有查询与构造点）；归因验收只需要
    /// 「这一行的 error_message 到底有没有写进去」，单点读取即可。
    #[cfg(test)]
    pub fn turn_attempt_error_message(&self, task_id: &str) -> Result<Option<String>> {
        let db = self.db()?;
        match db.query_row(
            "SELECT error_message FROM turn_attempts WHERE task_id = ?1",
            rusqlite::params![task_id],
            |row| row.get(0),
        ) {
            Ok(v) => Ok(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 追加一条**工具调用**记录（`role='tool'`）。
    ///
    /// 网关路径此前只在内存里累计工具的 token 开销，`session_messages` 里没有任何
    /// 工具行 —— 会话历史看不到「调了什么、多久、结果如何」，任务复盘也无从统计。
    /// 这里按行落盘；`input` / `output` 会按上限截断（见
    /// [`MAX_STORED_TOOL_FIELD_CHARS`]），完整输出仍以工具自身产物为准。
    // 7 个业务字段 + &self 超出门槛：参数都是独立的列值，再包一层结构体
    // 只会把同一组必填信息藏到别处，不提升可读性。
    #[allow(clippy::too_many_arguments)]
    pub fn append_tool_message(
        &self,
        session_id: &str,
        tool_name: &str,
        tool_input: &str,
        tool_output: &str,
        elapsed_ms: Option<u64>,
        ok: Option<bool>,
        timestamp_rfc3339: &str,
    ) -> Result<()> {
        self.append_tool_message_audited(
            session_id,
            tool_name,
            tool_input,
            tool_output,
            elapsed_ms,
            ok,
            timestamp_rfc3339,
            None,
            None,
        )
        .map(|_| ())
    }

    /// 带回合归属的工具行落盘（失败归因用）。
    ///
    /// 与 [`Self::append_tool_message`] 的唯一区别是多写 `turn_id` / `started_at`
    /// 两列，并返回新行 id（供去重命中时补写归属）。`content` 在失败行里带上
    /// **错误原文首行**——历史侧若只读 `content` 也不会再只看到 `[shell_exec]`。
    ///
    /// `timestamp_rfc3339` 是**结束**时间；`started_at` 由调用方按真实开始时刻给。
    #[allow(clippy::too_many_arguments)]
    pub fn append_tool_message_audited(
        &self,
        session_id: &str,
        tool_name: &str,
        tool_input: &str,
        tool_output: &str,
        elapsed_ms: Option<u64>,
        ok: Option<bool>,
        timestamp_rfc3339: &str,
        turn_id: Option<&str>,
        started_at: Option<&str>,
    ) -> Result<i64> {
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        let input = truncate_chars(tool_input.trim(), MAX_STORED_TOOL_FIELD_CHARS);
        let output = truncate_chars(tool_output.trim(), MAX_STORED_TOOL_FIELD_CHARS);
        let content = tool_row_content(tool_name, &output, ok);
        let tx = db.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO sessions
                (session_id, summary, state, message_count, tokens_used, created_at, updated_at)
             VALUES (?1, 'Empty session', 'idle', 0, 0, ?2, ?2)",
            rusqlite::params![session_id, now],
        )?;
        tx.execute(
            "INSERT INTO session_messages
                (session_id, role, content, tool_name, tool_input, tool_output, elapsed_ms,
                 tool_ok, timestamp, turn_id, started_at)
             VALUES (?1, 'tool', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            rusqlite::params![
                session_id,
                content,
                tool_name,
                input,
                output,
                elapsed_ms.map(|ms| ms as i64),
                ok.map(|v| if v { 1i64 } else { 0i64 }),
                timestamp_rfc3339,
                turn_id.map(str::trim).filter(|s| !s.is_empty()),
                started_at,
            ],
        )?;
        let row_id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE sessions SET
                message_count = (SELECT COUNT(*) FROM session_messages WHERE session_id = ?1),
                updated_at = ?2
             WHERE session_id = ?1",
            rusqlite::params![session_id, now],
        )?;
        tx.commit()?;
        Ok(row_id)
    }

    /// 去重命中时补写回合归属（旧行由引擎侧先落盘、只有网关知道 `turn_id`）。
    pub fn backfill_tool_audit(
        &self,
        row_id: i64,
        turn_id: Option<&str>,
        started_at: Option<&str>,
    ) -> Result<()> {
        let db = self.db()?;
        db.execute(
            "UPDATE session_messages SET
                turn_id = COALESCE(turn_id, ?2),
                started_at = COALESCE(started_at, ?3)
             WHERE id = ?1",
            rusqlite::params![
                row_id,
                turn_id.map(str::trim).filter(|s| !s.is_empty()),
                started_at,
            ],
        )?;
        Ok(())
    }

    /// 刷新会话元数据（message_count / updated_at），**不触碰消息行**。
    ///
    /// 供 `persist_session` 在不再整段重写消息后维持 `sessions.list` 的计数与排序。
    pub fn touch_session(&self, session_id: &str) -> Result<()> {
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        db.execute(
            "INSERT OR IGNORE INTO sessions
                (session_id, summary, state, message_count, tokens_used, created_at, updated_at)
             VALUES (?1, 'Empty session', 'idle', 0, 0, ?2, ?2)",
            rusqlite::params![session_id, now],
        )?;
        db.execute(
            "UPDATE sessions SET
                message_count = (SELECT COUNT(*) FROM session_messages WHERE session_id = ?1),
                updated_at = ?2
             WHERE session_id = ?1",
            rusqlite::params![session_id, now],
        )?;
        Ok(())
    }

    /// 恢复会话的所有消息
    pub fn restore_session(&self, session_id: &str) -> Result<Vec<Message>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT role, content, thinking, tool_name, tool_input, tool_output, timestamp, elapsed_ms
             FROM session_messages WHERE session_id = ?1 ORDER BY id",
        )?;

        let messages: Vec<Message> = stmt
            .query_map(rusqlite::params![session_id], |row| {
                let role: String = row.get(0)?;
                let content: String = row.get(1)?;
                let thinking: Option<String> = row.get(2)?;
                let tool_name: Option<String> = row.get(3)?;
                let tool_input: Option<String> = row.get(4)?;
                let tool_output: Option<String> = row.get(5)?;
                let timestamp_str: String = row.get(6)?;
                // P2-10/T14：工具耗时列（旧库迁移后为 NULL → None，历史卡不显示耗时）。
                let elapsed_ms: Option<i64> = row.get(7)?;
                let timestamp = timestamp_str
                    .parse::<chrono::DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now());

                let msg = match role.as_str() {
                    "user" => Message::User { content, timestamp },
                    "assistant" => Message::Assistant {
                        content,
                        thinking,
                        timestamp,
                    },
                    "system" => Message::System { content, timestamp },
                    "tool" => Message::Tool {
                        name: tool_name.unwrap_or_default(),
                        input: tool_input.unwrap_or_default(),
                        output: tool_output.unwrap_or_default(),
                        timestamp,
                        elapsed_ms: elapsed_ms.and_then(|ms| u64::try_from(ms).ok()),
                    },
                    _ => Message::System { content, timestamp },
                };
                Ok(msg)
            })?
            .filter_map(|r| r.ok())
            .collect();

        Ok(messages)
    }

    /// 按行序返回工具成败标记（非工具行 = `None`），与 [`Self::restore_session`]
    /// 的 `ORDER BY id` 同序。
    ///
    /// `tool_ok` 一直随工具行落盘（[`Self::append_tool_message`]），但读取链
    /// 此前没把它带上，于是 `chat.history` 的历史工具卡只能按「有没有输出」
    /// 推断成败 —— **刷新后失败的工具一律显示成成功**。NULL 是旧数据或回合
    /// 被中断（无信号），调用方必须按「未知」呈现，不得臆测。
    pub fn tool_outcome_flags(&self, session_id: &str) -> Result<Vec<Option<bool>>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT role, tool_ok FROM session_messages WHERE session_id = ?1 ORDER BY id",
        )?;
        let flags = stmt
            .query_map(rusqlite::params![session_id], |row| {
                let role: String = row.get(0)?;
                let ok: Option<i64> = row.get(1)?;
                Ok(if role == "tool" {
                    ok.map(|v| v != 0)
                } else {
                    None
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(flags)
    }

    /// 生成会话摘要（基于消息内容）
    fn generate_summary(messages: &[Message]) -> String {
        if messages.is_empty() {
            return "Empty session".to_string();
        }
        // 取第一条用户消息的前 100 个字符作为摘要
        for msg in messages {
            if let Message::User { content, .. } = msg {
                let truncated: String = content.chars().take(100).collect();
                return if content.len() > 100 {
                    format!("{}...", truncated)
                } else {
                    truncated
                };
            }
        }
        // 如果没有用户消息，取第一条消息
        let first = &messages[0];
        let content = match first {
            Message::User { content, .. } => content.as_str(),
            Message::Assistant { content, .. } => content.as_str(),
            Message::System { content, .. } => content.as_str(),
            Message::Tool { name, .. } => name.as_str(),
        };
        let truncated: String = content.chars().take(100).collect();
        if content.len() > 100 {
            format!("{}...", truncated)
        } else {
            truncated
        }
    }

    // ── bot 归属（2026-11-03，增量接口；不改既有签名）────────────────────────

    /// 绑定会话到某个 bot。已属于**同一** bot 时为幂等 no-op；已属于**别的** bot
    /// 时拒绝（`session.agent_conflict`）——归属不能被静默改写。
    ///
    /// 会话行不存在时先建一条空行（与 `touch_session` 同口径）：定时任务需要一个
    /// 真实可写的目标会话，而不是一个悬空 key。
    pub fn bind_agent(&self, session_id: &str, agent_id: &str) -> Result<()> {
        let agent = agent_id.trim();
        if agent.is_empty() {
            anyhow::bail!("agent_id 不可为空");
        }
        if session_id.trim().is_empty() {
            anyhow::bail!("session_id 不可为空");
        }
        let db = self.db()?;
        let now = Utc::now().to_rfc3339();
        db.execute(
            "INSERT OR IGNORE INTO sessions
                (session_id, summary, state, message_count, tokens_used, created_at, updated_at, agent_id)
             VALUES (?1, ?2, 'idle', 0, 0, ?3, ?3, ?4)",
            rusqlite::params![session_id, PLACEHOLDER_SUMMARY, now, agent],
        )?;
        let existing: Option<String> = db
            .query_row(
                "SELECT agent_id FROM sessions WHERE session_id = ?1",
                rusqlite::params![session_id],
                |row| row.get::<_, Option<String>>(0),
            )?
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(owner) = existing.as_deref() {
            if owner != agent {
                anyhow::bail!("session.agent_conflict: 会话 {session_id} 已属于 bot {owner}");
            }
            return Ok(());
        }
        db.execute(
            "UPDATE sessions SET agent_id = ?2, updated_at = ?3 WHERE session_id = ?1",
            rusqlite::params![session_id, agent, now],
        )?;
        Ok(())
    }

    /// 读取会话归属（NULL = 无 bot 的旧会话/普通会话）。
    pub fn agent_id_of(&self, session_id: &str) -> Result<Option<String>> {
        let db = self.db()?;
        let row = db.query_row(
            "SELECT agent_id FROM sessions WHERE session_id = ?1",
            rusqlite::params![session_id],
            |row| row.get::<_, Option<String>>(0),
        );
        match row {
            Ok(v) => Ok(v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// 按 bot 列出会话（新的在前）。
    pub fn list_sessions_by_agent(&self, agent_id: &str, limit: usize) -> Result<Vec<SessionInfo>> {
        let db = self.db()?;
        let mut stmt = db.prepare(&format!(
            "SELECT {SESSION_INFO_COLUMNS} FROM sessions WHERE agent_id = ?1 ORDER BY updated_at DESC LIMIT ?2"
        ))?;
        let results = stmt
            .query_map(
                rusqlite::params![agent_id.trim(), limit as i64],
                session_info_from_row,
            )?
            .filter_map(|r| r.ok())
            .collect();
        Ok(results)
    }

    /// 某 bot 名下的会话数（重启后核对数量用）。
    pub fn count_sessions_by_agent(&self, agent_id: &str) -> Result<usize> {
        let db = self.db()?;
        let n: i64 = db.query_row(
            "SELECT COUNT(*) FROM sessions WHERE agent_id = ?1",
            rusqlite::params![agent_id.trim()],
            |row| row.get(0),
        )?;
        Ok(n.max(0) as usize)
    }

    /// 确保某个会话归 `agent_id` 所有，并返回它（定时任务注册的目标会话）。
    pub fn ensure_agent_session(&self, agent_id: &str, session_id: &str) -> Result<String> {
        let sid = session_id.trim();
        if sid.is_empty() {
            anyhow::bail!("session_id 不可为空");
        }
        self.bind_agent(sid, agent_id)?;
        Ok(sid.to_string())
    }
}

/// 落盘思考正文的字符上限：复盘要能读，但不能让一条思考把 DB 撑爆。
const MAX_STORED_THINKING_CHARS: usize = 8_000;

/// 工具入参/输出单字段落盘上限。完整输出以工具自身产物为准，这里只留可读证据。
const MAX_STORED_TOOL_FIELD_CHARS: usize = 4_000;

/// 单轮思考缓冲上限（字符）：超出即截断，只保留可复盘的主体。
const MAX_PENDING_THINKING_CHARS: usize = 16_000;

/// 进程级思考缓冲的条目数上限（默认 128 个会话，LS-03 / R4 口径）。
/// 超出按最近写入时刻做 LRU 驱逐（每次 `note_` 都会刷新写入时刻）。
///
/// 为什么需要：进程异常终止（崩溃 / 被杀）时，没有任何路径会调 `take_`/`clear_`，
/// 残留条目会永久驻留在这张进程级表里，长时间运行后内存单调增长。
const PENDING_THINKING_MAX_DEFAULT: usize = 128;
const PENDING_THINKING_MAX_ENV: &str = "MARGUERITE_PENDING_THINKING_MAX";

/// 进程级思考缓冲条目的 TTL（默认 30 分钟）。超期条目在下一次写入时清理。
const PENDING_THINKING_TTL_SECS_DEFAULT: u64 = 30 * 60;
const PENDING_THINKING_TTL_SECS_ENV: &str = "MARGUERITE_PENDING_THINKING_TTL_SECS";

/// 条目数上限（env 可覆盖；非法值回落默认并告警）。进程内只解析一次。
fn pending_thinking_max() -> usize {
    static CACHE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| match std::env::var(PENDING_THINKING_MAX_ENV) {
        Ok(raw) => match raw.trim().parse::<usize>() {
            Ok(v) if v > 0 => v,
            _ => {
                tracing::warn!(
                    env = PENDING_THINKING_MAX_ENV,
                    value = %raw,
                    default = PENDING_THINKING_MAX_DEFAULT,
                    "pending thinking 条目上限环境变量非法，回落到默认值"
                );
                PENDING_THINKING_MAX_DEFAULT
            }
        },
        Err(_) => PENDING_THINKING_MAX_DEFAULT,
    })
}

/// 条目 TTL（env 可覆盖；非法值回落默认并告警）。进程内只解析一次。
fn pending_thinking_ttl() -> std::time::Duration {
    static CACHE: std::sync::OnceLock<std::time::Duration> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| match std::env::var(PENDING_THINKING_TTL_SECS_ENV) {
        Ok(raw) => match raw.trim().parse::<u64>() {
            Ok(v) if v > 0 => std::time::Duration::from_secs(v),
            _ => {
                tracing::warn!(
                    env = PENDING_THINKING_TTL_SECS_ENV,
                    value = %raw,
                    default = PENDING_THINKING_TTL_SECS_DEFAULT,
                    "pending thinking TTL 环境变量非法，回落到默认值"
                );
                std::time::Duration::from_secs(PENDING_THINKING_TTL_SECS_DEFAULT)
            }
        },
        Err(_) => std::time::Duration::from_secs(PENDING_THINKING_TTL_SECS_DEFAULT),
    })
}

/// 单条思考缓冲：正文 + 最近一次写入时刻（TTL 与最旧驱逐的唯一依据）。
struct PendingThinkingEntry {
    text: String,
    touched_at: std::time::Instant,
}

/// 进程级工具活动去重表上限（超出即整体清空；去重只防同一次调用被多条路径重复落盘）。
const MAX_TOOL_ACTIVITY_KEYS: usize = 4_096;

/// 单轮思考缓冲：思考增量/整段先攒着，assistant 行落盘时一起写 `thinking` 列。
///
/// 放在 persistence 层而不是网关层：桌面主路径（`agent::runtime` 非流式回路）
/// 不发 `Thinking` 事件，只有网关的流式桥能攒到；两条路径必须共用同一个缓冲，
/// 否则「智能体思路」在主流路径上永远是空的。
///
/// 有界性（R4）：条目带写入时刻，写入前先清 TTL 再按容量驱逐；驱逐必须留痕。
fn pending_thinking_store(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, PendingThinkingEntry>> {
    static BUF: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, PendingThinkingEntry>>,
    > = std::sync::OnceLock::new();
    BUF.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// 按最旧写入时刻驱逐，直到条目数不超过 `target`。驱逐一律 `warn` 留痕，不静默。
fn evict_pending_thinking_to(
    buf: &mut std::collections::HashMap<String, PendingThinkingEntry>,
    target: usize,
) {
    while buf.len() > target {
        let oldest = buf
            .iter()
            .min_by_key(|(_, entry)| entry.touched_at)
            .map(|(key, _)| key.clone());
        match oldest {
            Some(key) => {
                buf.remove(&key);
                tracing::warn!(
                    session = %key,
                    reason = "capacity",
                    "pending thinking 条目超出上限被驱逐（该会话本轮思考将丢失）"
                );
            }
            None => break,
        }
    }
}

/// 清掉超期条目，并把总数压回上限内。
fn prune_pending_thinking(buf: &mut std::collections::HashMap<String, PendingThinkingEntry>) {
    prune_pending_thinking_at(buf, std::time::Instant::now(), pending_thinking_ttl());
}

/// 时钟可注入版：`now` / `ttl` 显式传入，单测无需墙钟等待即可驱动 TTL 判定。
fn prune_pending_thinking_at(
    buf: &mut std::collections::HashMap<String, PendingThinkingEntry>,
    now: std::time::Instant,
    ttl: std::time::Duration,
) {
    let expired: Vec<String> = buf
        .iter()
        .filter(|(_, entry)| now.saturating_duration_since(entry.touched_at) > ttl)
        .map(|(key, _)| key.clone())
        .collect();
    for key in expired {
        buf.remove(&key);
        tracing::warn!(
            session = %key,
            reason = "expired",
            "pending thinking 条目超过 TTL 被驱逐（该会话本轮思考将丢失）"
        );
    }
    evict_pending_thinking_to(buf, pending_thinking_max());
}

/// 记一段思考（增量或整段；按字符上限截断）。
pub fn note_pending_thinking(session: &str, text: &str) {
    if text.trim().is_empty() {
        return;
    }
    let mut guard = pending_thinking_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    prune_pending_thinking(&mut guard);
    let now = std::time::Instant::now();
    let is_new = !guard.contains_key(session);
    if is_new {
        // 新条目要占位：先腾出一格，避免先插入再超限。
        evict_pending_thinking_to(&mut guard, pending_thinking_max().saturating_sub(1));
    }
    let entry = guard
        .entry(session.to_string())
        .or_insert_with(|| PendingThinkingEntry {
            text: String::new(),
            touched_at: now,
        });
    entry.touched_at = now;
    if entry.text.chars().count() >= MAX_PENDING_THINKING_CHARS {
        return;
    }
    let room = MAX_PENDING_THINKING_CHARS.saturating_sub(entry.text.chars().count());
    entry.text.extend(text.chars().take(room));
}

/// 取走本轮的思考缓冲（assistant 落盘时调用）。
pub fn take_pending_thinking(session: &str) -> Option<String> {
    pending_thinking_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(session)
        .map(|entry| entry.text.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 读取本轮思考缓冲但**不消费**（回合收尾发事件时用；落盘仍需 `take_` 取走）。
pub fn peek_pending_thinking(session: &str) -> Option<String> {
    pending_thinking_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(session)
        .map(|entry| entry.text.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 丢弃残留思考（新一轮用户输入到达时调用，避免跨轮串味）。
pub fn clear_pending_thinking(session: &str) {
    pending_thinking_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(session);
}

/// 进程级 `sessions.db` 句柄（工具活动落盘共用一条连接，避免每条工具行都重新打开库）。
fn tool_activity_db() -> &'static std::sync::Mutex<SessionManager> {
    static MGR: std::sync::OnceLock<std::sync::Mutex<SessionManager>> = std::sync::OnceLock::new();
    MGR.get_or_init(|| {
        let path = crate::persistence::config::Config::config_dir().join("sessions.db");
        let mut manager = SessionManager::new(&path);
        if let Err(e) = manager.init() {
            tracing::warn!(err = %e, "工具活动落盘：sessions.db 初始化失败");
        }
        std::sync::Mutex::new(manager)
    })
}

// 幂等台账：key → 已写入的 `session_messages.id`（0 = 已认领、行 id 未知）。
// 存行 id 是为了让「引擎先写、网关后到」的重复事件还能补写回合归属，
// 而不是像旧实现那样直接 return 把 `turn_id` 永久丢掉。
fn tool_activity_seen() -> &'static std::sync::Mutex<std::collections::HashMap<String, i64>> {
    static SEEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, i64>>> =
        std::sync::OnceLock::new();
    SEEN.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// 记一次工具活动（`role='tool'` 行），供**网关桥**与**计划路径**共用。
///
/// 幂等：`call_id` 存在时按 `(session, call_id)` 去重 —— 同一次调用可能被
/// 引擎侧与网关事件桥各看到一次，不能因此写两行。缺 `call_id` 时退化为
/// `(session, tool, 输出哈希)`，仍能拦住完全相同的重复事件。
///
/// 失败只记日志、绝不影响回合（复盘证据不该拖垮主链路）。
pub fn append_tool_activity(
    session: &str,
    call_id: Option<&str>,
    tool: &str,
    input: &str,
    output: &str,
    elapsed_ms: Option<u64>,
    ok: Option<bool>,
) {
    append_tool_activity_impl(
        session, call_id, tool, input, output, elapsed_ms, ok, None, None,
    );
}

/// 带回合归属的工具活动落盘（失败归因用）。
///
/// `turn_id` / `started_at` 只由知道回合身份的调用方（网关事件桥）提供；
/// 去重命中时仍会补写到既有行上，保证「引擎先写、网关后到」不丢归属。
#[allow(clippy::too_many_arguments)]
pub fn append_tool_activity_audited(
    session: &str,
    call_id: Option<&str>,
    tool: &str,
    input: &str,
    output: &str,
    elapsed_ms: Option<u64>,
    ok: Option<bool>,
    turn_id: Option<&str>,
    started_at: Option<&str>,
) {
    append_tool_activity_impl(
        session, call_id, tool, input, output, elapsed_ms, ok, turn_id, started_at,
    );
}

#[allow(clippy::too_many_arguments)]
fn append_tool_activity_impl(
    session: &str,
    call_id: Option<&str>,
    tool: &str,
    input: &str,
    output: &str,
    elapsed_ms: Option<u64>,
    ok: Option<bool>,
    turn_id: Option<&str>,
    started_at: Option<&str>,
) {
    let tool = tool.trim();
    if session.trim().is_empty() || tool.is_empty() {
        return;
    }
    // 单测禁止写真实用户库：事件 tap 跑在独立线程，线程局部的 config_dir 覆盖
    // 传不过去，一旦落盘就会把测试会话混进用户的 `~/.marguerite/sessions.db`。
    // 集成测试（tests/ 目录）编译时不带 cfg(test)，仍按真实路径验证。
    if cfg!(test) {
        let _ = (call_id, input, output, elapsed_ms, ok, turn_id, started_at);
        return;
    }
    use std::hash::{Hash, Hasher};
    let key = match call_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => format!("{session}|id:{id}"),
        None => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            session.hash(&mut hasher);
            tool.hash(&mut hasher);
            output.hash(&mut hasher);
            format!("{session}|h:{:016x}", hasher.finish())
        }
    };
    let existing = {
        let mut seen = tool_activity_seen()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(row_id) = seen.get(&key).copied() {
            Some(row_id)
        } else {
            // 先认领再落盘：并发重复事件只有一个写入者，其余走补写分支。
            if seen.len() > MAX_TOOL_ACTIVITY_KEYS {
                seen.clear();
            }
            seen.insert(key.clone(), 0);
            None
        }
    };
    let manager = tool_activity_db().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(row_id) = existing {
        if row_id > 0 && (turn_id.is_some() || started_at.is_some()) {
            if let Err(e) = manager.backfill_tool_audit(row_id, turn_id, started_at) {
                tracing::warn!(err = %e, session = %session, tool = %tool, "工具行回合归属补写失败（忽略）");
            }
        }
        return;
    }
    let timestamp = Utc::now().to_rfc3339();
    match manager.append_tool_message_audited(
        session, tool, input, output, elapsed_ms, ok, &timestamp, turn_id, started_at,
    ) {
        Ok(row_id) => {
            tool_activity_seen()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(key, row_id);
        }
        Err(e) => {
            tool_activity_seen()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&key);
            tracing::warn!(err = %e, session = %session, tool = %tool, "工具活动落盘失败（忽略）");
        }
    }
}

/// 项目路径归一化：去空白、丢空串、去重（保持首次出现顺序）。
fn normalize_projects(projects: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(projects.len());
    for p in projects {
        let p = p.trim();
        if !p.is_empty() && !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    out
}

/// 空会话占位标题（`append_message_with` / `touch_session` / 空快照 / 工具行共用）。
const PLACEHOLDER_SUMMARY: &str = "Empty session";

/// 把仍是占位标题的会话补成真实标题：用户消息用调用方给的种子（前 100 字），
/// 没有种子时只在首条真实消息是 assistant 的情况下用正文兜底（与
/// [`SessionManager::generate_summary`]「没有用户消息就取第一条」口径一致）。
/// 标题已被重命名过（不等于占位符）时**绝不覆盖**。
fn backfill_placeholder_summary(
    tx: &rusqlite::Transaction<'_>,
    session_id: &str,
    role: &str,
    content: &str,
    summary_seed: Option<&str>,
) -> Result<()> {
    let seed = summary_seed.map(str::trim).filter(|s| !s.is_empty());
    let title = match seed {
        Some(s) => s.chars().take(100).collect::<String>(),
        None if role == "assistant" && !content.trim().is_empty() => {
            content.trim().chars().take(100).collect::<String>()
        }
        None => return Ok(()),
    };
    tx.execute(
        "UPDATE sessions SET summary = ?1 WHERE session_id = ?2 AND summary = ?3",
        rusqlite::params![title, session_id, PLACEHOLDER_SUMMARY],
    )?;
    Ok(())
}

/// 工具行的正文（`content` 列）：成功保持 `[tool]`，失败带**错误原文首行**。
///
/// 为什么必须写进 `content`：历史/复盘/支持包有多条读取链只取 `content`，
/// 失败行若仍是 `[shell_exec]`，现象就是「40 条失败但查不出原因」。
/// 完整原文仍在 `tool_output`；这里只是让最短路径也能看到原因。
fn tool_row_content(tool_name: &str, tool_output: &str, ok: Option<bool>) -> String {
    let failed = matches!(ok, Some(false))
        || tool_output.trim_start().starts_with("[工具错误")
        || tool_output.trim_start().starts_with("[工具超时");
    if !failed {
        return format!("[{tool_name}]");
    }
    let first_line = tool_output.lines().next().unwrap_or("").trim();
    if first_line.is_empty() {
        return format!("[{tool_name}] 失败（未记录错误原文）");
    }
    format!("[{tool_name}] {}", truncate_chars(first_line, 240))
}

/// 按字符（不是字节）截断，避免切断多字节字符导致乱码。
fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

/// 把 `turn_attempts` 行映射为结构体（两处查询共用，避免列序漂移）。
fn row_to_turn_attempt(row: &rusqlite::Row<'_>) -> rusqlite::Result<TurnAttempt> {
    Ok(TurnAttempt {
        session_id: row.get(0)?,
        client_request_id: row.get(1)?,
        attempt: row.get::<_, i64>(COL_ATTEMPT)? as u32,
        task_id: row.get(COL_TASK_ID)?,
        status: row.get(COL_STATUS)?,
        error_code: row.get(5)?,
        error_class: row.get(6)?,
        request_id: row.get(7)?,
        started_at: row.get(8)?,
        finished_at: row.get(9)?,
        error_message: row.get(10)?,
    })
}

/// 从消息中提取数据库字段（P2-10/T14：末位为工具耗时 `elapsed_ms`，非工具消息为 None）
#[allow(clippy::type_complexity)]
fn extract_message_fields(
    msg: &Message,
) -> (
    &str,
    &str,
    Option<&str>,
    Option<&str>,
    Option<&str>,
    Option<&str>,
    Option<i64>,
) {
    match msg {
        Message::User { content, .. } => {
            (msg.role(), content.as_str(), None, None, None, None, None)
        }
        Message::Assistant {
            content, thinking, ..
        } => (
            msg.role(),
            content.as_str(),
            thinking.as_deref(),
            None,
            None,
            None,
            None,
        ),
        Message::System { content, .. } => {
            (msg.role(), content.as_str(), None, None, None, None, None)
        }
        Message::Tool {
            name,
            input,
            output,
            elapsed_ms,
            ..
        } => (
            msg.role(),
            "",
            None,
            Some(name.as_str()),
            Some(input.as_str()),
            Some(output.as_str()),
            elapsed_ms.map(|ms| ms as i64),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Message;
    use chrono::Utc;

    /// 每个用例独占目录：固定 tag 目录会跨**运行**残留 —— Windows 下用例结束时
    /// manager 仍持有 sessions.db，收尾的 `remove_dir_all` 静默失败，下一轮就把
    /// 上一轮的数据当成自己的初始状态（实测 `touch_session` 之后读到旧标题）。
    fn setup_manager(name: &str) -> (SessionManager, PathBuf) {
        // 独立 UUID 目录：PID 可能被复用，而失败展开时旧连接会让目录清理失败。
        let tmp_dir =
            std::env::temp_dir().join(format!("marguerite_test_{}_{}", name, uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("sessions.db");
        let mut manager = SessionManager::new(&db_path);
        manager.init().unwrap();
        (manager, tmp_dir)
    }

    #[test]
    fn newer_schema_version_is_rejected_before_any_migration() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "marguerite_test_session_high_version_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("sessions.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(&format!(
                "PRAGMA user_version = {};",
                SESSION_SCHEMA_VERSION + 1
            ))
            .unwrap();
        }

        let mut manager = SessionManager::new(&db_path);
        let error = manager
            .init()
            .expect_err("高版本会话库必须 fail-closed，不能继续执行幂等 ALTER/DDL");
        assert!(
            error.to_string().contains("unsupported schema version"),
            "错误必须明确指出来自更高版本：{error:#}"
        );

        let conn = Connection::open(&db_path).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, SESSION_SCHEMA_VERSION + 1);
        let tables: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='sessions'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0, "拒绝前不得创建或迁移 sessions 表");
        drop(conn);
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    fn session_db_file_states(db_path: &Path) -> Vec<(String, Option<(u64, String)>)> {
        ["", "-wal", "-shm"]
            .iter()
            .map(|suffix| {
                let mut os = db_path.as_os_str().to_os_string();
                os.push(suffix);
                let path = PathBuf::from(os);
                let bytes = match std::fs::read(&path) {
                    Ok(bytes) => bytes,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        return ((*suffix).to_string(), None)
                    }
                    Err(error) => panic!("读取 {} 失败: {error}", path.display()),
                };
                let digest = <sha2::Sha256 as sha2::Digest>::digest(&bytes);
                let hex = digest
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>();
                ((*suffix).to_string(), Some((bytes.len() as u64, hex)))
            })
            .collect()
    }

    /// 高版本哨兵库的结构快照：五个字段收进一个结构体，
    /// 避免 `-D warnings` 下 clippy::type_complexity 判红（不靠 `#[allow]` 压警告）。
    #[derive(Debug, PartialEq)]
    struct HighVersionSentinelState {
        user_version: i64,
        journal_mode: String,
        tables: Vec<String>,
        columns: Vec<String>,
        sentinel: (String, String, i64, i64),
    }

    fn high_version_sentinel_state(db_path: &Path) -> HighVersionSentinelState {
        let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
        let version = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        let journal_mode = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get::<_, String>(0))
            .unwrap();
        let tables = conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        let columns = conn
            .prepare("PRAGMA table_info(sessions)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        let sentinel = conn
            .query_row(
                "SELECT session_id, summary, message_count, tokens_used FROM sessions",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        HighVersionSentinelState {
            user_version: version,
            journal_mode,
            tables,
            columns,
            sentinel,
        }
    }

    #[test]
    fn newer_schema_version_leaves_delete_mode_db_bytes_and_sentinel_untouched() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "marguerite_test_session_high_version_bytes_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("sessions.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(&format!(
                "PRAGMA journal_mode = DELETE;
                 PRAGMA user_version = {};
                 CREATE TABLE sessions (
                     session_id TEXT PRIMARY KEY,
                     summary TEXT NOT NULL,
                     state TEXT NOT NULL DEFAULT 'Ready',
                     message_count INTEGER DEFAULT 0,
                     tokens_used INTEGER DEFAULT 0,
                     created_at TEXT NOT NULL,
                     updated_at TEXT NOT NULL
                 );
                 INSERT INTO sessions VALUES (
                     'high-sentinel', 'Empty session', 'Ready', 1, 7,
                     '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'
                 );",
                SESSION_SCHEMA_VERSION + 1
            ))
            .unwrap();
            let mode: String = conn
                .query_row("PRAGMA journal_mode", [], |row| row.get(0))
                .unwrap();
            assert_eq!(mode, "delete", "夹具必须从 DELETE 模式开始");
        }

        let before_files = session_db_file_states(&db_path);
        let before_schema = high_version_sentinel_state(&db_path);
        assert!(
            before_files
                .iter()
                .any(|(suffix, state)| suffix.is_empty() && state.is_some()),
            "主数据库必须存在"
        );
        assert!(
            before_files
                .iter()
                .all(|(suffix, state)| suffix.is_empty() || state.is_none()),
            "DELETE 模式夹具不得预置 wal/shm: {before_files:?}"
        );

        let mut manager = SessionManager::new(&db_path);
        let error = manager
            .init()
            .expect_err("高版本库必须拒绝初始化，且不得执行任何迁移");
        assert!(error.to_string().contains("unsupported schema version"));

        let after_files = session_db_file_states(&db_path);
        assert_eq!(
            after_files, before_files,
            "拒绝高版本前后 db/wal/shm 的存在性、长度和 SHA-256 必须一致"
        );
        let after_schema = high_version_sentinel_state(&db_path);
        assert_eq!(
            after_schema, before_schema,
            "user_version、journal_mode、表/列和哨兵行不得变化"
        );
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_save_and_load_snapshot() {
        let (manager, tmp_dir) = setup_manager("ss_save_load");
        let now = Utc::now();

        let messages = vec![
            Message::User {
                content: "Hello".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "Hi there".to_string(),
                timestamp: now,
                thinking: None,
            },
        ];

        manager
            .save_snapshot("session-1", "Ready", &messages, 100)
            .unwrap();

        let snapshot = manager.load_snapshot("session-1").unwrap();
        assert_eq!(snapshot.session_id, "session-1");
        assert_eq!(snapshot.state, "Ready");
        assert_eq!(snapshot.messages.len(), 2);
        assert_eq!(snapshot.tokens_used, 100);

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_list_sessions() {
        let (manager, tmp_dir) = setup_manager("ss_list");
        let now = Utc::now();

        for i in 0..3 {
            let messages = vec![Message::User {
                content: format!("msg {}", i),
                timestamp: now,
            }];
            manager
                .save_snapshot(&format!("session-{}", i), "Ready", &messages, i as u32 * 10)
                .unwrap();
        }

        let sessions = manager.list_sessions(10).unwrap();
        assert_eq!(sessions.len(), 3);

        // 最新的在前
        assert_eq!(sessions[0].session_id, "session-2");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_delete_session() {
        let (manager, tmp_dir) = setup_manager("ss_delete");
        let now = Utc::now();

        let messages = vec![Message::User {
            content: "test".to_string(),
            timestamp: now,
        }];
        manager
            .save_snapshot("session-1", "Ready", &messages, 50)
            .unwrap();
        assert_eq!(manager.list_sessions(10).unwrap().len(), 1);

        manager.delete_session("session-1").unwrap();
        assert_eq!(manager.list_sessions(10).unwrap().len(), 0);

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_get_session() {
        let (manager, tmp_dir) = setup_manager("ss_get");
        let now = Utc::now();

        let messages = vec![Message::User {
            content: "Hello world".to_string(),
            timestamp: now,
        }];
        manager
            .save_snapshot("session-1", "Running", &messages, 75)
            .unwrap();

        let info = manager.get_session("session-1").unwrap().unwrap();
        assert_eq!(info.session_id, "session-1");
        assert_eq!(info.state, "Running");
        assert_eq!(info.message_count, 1);
        assert_eq!(info.tokens_used, 75);

        // 不存在的会话
        let info = manager.get_session("non-existent").unwrap();
        assert!(info.is_none());

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_restore_session() {
        let (manager, tmp_dir) = setup_manager("ss_restore");
        let now = Utc::now();

        let messages = vec![
            Message::User {
                content: "Hello".to_string(),
                timestamp: now,
            },
            Message::Assistant {
                content: "Hi".to_string(),
                timestamp: now,
                thinking: Some("thinking...".to_string()),
            },
            Message::Tool {
                name: "calc".to_string(),
                input: "1+1".to_string(),
                output: "2".to_string(),
                timestamp: now,
                // P2-10/T14：带上真实耗时，验证迁移列往返。
                elapsed_ms: Some(1234),
            },
        ];

        manager
            .save_snapshot("session-1", "Ready", &messages, 100)
            .unwrap();

        let restored = manager.restore_session("session-1").unwrap();
        assert_eq!(restored.len(), 3);
        assert_eq!(restored[0].role(), "user");
        assert_eq!(restored[1].role(), "assistant");
        assert_eq!(restored[2].role(), "tool");
        // P2-10/T14：工具耗时列往返（迁移列 + INSERT + SELECT）。
        match &restored[2] {
            Message::Tool { elapsed_ms, .. } => {
                assert_eq!(*elapsed_ms, Some(1234), "工具耗时必须原样往返")
            }
            other => panic!("第三条应为工具消息，实际 {:?}", other.role()),
        }

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_summary_generation() {
        let (manager, tmp_dir) = setup_manager("ss_summary");
        let now = Utc::now();

        let messages = vec![Message::User {
            content: "What is the weather today in Beijing China?".to_string(),
            timestamp: now,
        }];

        manager
            .save_snapshot("session-1", "Ready", &messages, 10)
            .unwrap();

        let info = manager.get_session("session-1").unwrap().unwrap();
        assert!(info.summary.contains("What is the weather"));

        // 测试没有用户消息的情况
        let messages = vec![Message::Assistant {
            content: "Hello, how can I help?".to_string(),
            timestamp: now,
            thinking: None,
        }];
        manager
            .save_snapshot("session-2", "Ready", &messages, 5)
            .unwrap();
        let info = manager.get_session("session-2").unwrap().unwrap();
        assert!(info.summary.contains("Hello"));

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_empty_snapshot() {
        let (manager, tmp_dir) = setup_manager("ss_empty");

        let messages = vec![];
        manager
            .save_snapshot("session-1", "Ready", &messages, 0)
            .unwrap();

        let info = manager.get_session("session-1").unwrap().unwrap();
        assert_eq!(info.summary, "Empty session");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    // 占位标题回填：行可能先由 touch_session / 空快照 / 工具行创建
    // （'Empty session'），真实消息到达时必须自愈，否则侧栏里全是
    // 带完整内容的空标题会话（真机 DB 实测存在）。
    #[test]
    fn test_append_message_backfills_placeholder_summary_with_seed() {
        let (manager, tmp_dir) = setup_manager("ss_backfill_seed");
        let now = Utc::now().to_rfc3339();

        manager.touch_session("session-1").unwrap();
        let info = manager.get_session("session-1").unwrap().unwrap();
        assert_eq!(info.summary, "Empty session");

        manager
            .append_message(
                "session-1",
                "user",
                "配置一下本地模型",
                &now,
                Some("配置一下本地模型"),
            )
            .unwrap();

        let info = manager.get_session("session-1").unwrap().unwrap();
        assert_eq!(info.summary, "配置一下本地模型");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_append_message_backfills_placeholder_summary_from_assistant() {
        let (manager, tmp_dir) = setup_manager("ss_backfill_assistant");
        let now = Utc::now().to_rfc3339();

        manager.touch_session("session-1").unwrap();
        manager
            .append_message(
                "session-1",
                "assistant",
                "已为你启用本地模型路由。",
                &now,
                None,
            )
            .unwrap();

        let info = manager.get_session("session-1").unwrap().unwrap();
        assert_eq!(info.summary, "已为你启用本地模型路由。");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_append_message_keeps_renamed_summary() {
        let (manager, tmp_dir) = setup_manager("ss_backfill_rename");
        let now = Utc::now().to_rfc3339();

        manager.touch_session("session-1").unwrap();
        manager
            .update_summary("session-1", Some("用户自定义标题"))
            .unwrap();
        manager
            .append_message("session-1", "user", "随便聊聊", &now, Some("随便聊聊"))
            .unwrap();

        let info = manager.get_session("session-1").unwrap().unwrap();
        assert_eq!(info.summary, "用户自定义标题");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// `update_summary` 命中 0 行时必须报错（与 `set_reasoning_settings` 同口径）。
    /// 旧实现忽略 affected rows 直接 `Ok(())`，调用方据此回 `ok:true`。
    #[test]
    fn test_update_summary_reports_zero_row_update() {
        let (manager, tmp_dir) = setup_manager("ss_update_summary_missing");

        let err = manager
            .update_summary("session-missing", Some("新标题"))
            .expect_err("行不存在时 affected rows = 0，必须报错");
        assert!(
            err.to_string().contains("会话不存在"),
            "错误信息要能指明原因: {err}"
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// 存量修复：init 必须把「有内容但仍是占位标题」的旧数据补成真实标题，
    /// 且**只**动占位符（用户重命名过的标题不受影响）。
    #[test]
    fn init_repairs_legacy_placeholder_titles_but_not_renames() {
        let (mut manager, tmp_dir) = setup_manager("ss_title_repair");
        let now = Utc::now().to_rfc3339();

        manager
            .append_message(
                "session-1",
                "user",
                "帮我看看部署日志",
                &now,
                Some("帮我看看部署日志"),
            )
            .unwrap();
        manager
            .append_message("session-2", "assistant", "已检查完成", &now, None)
            .unwrap();
        manager.touch_session("session-3").unwrap();
        // `update_summary` 只 UPDATE 已存在的行（不建行），所以重命名必须发生在
        // 行创建之后；随后再追加一条消息，验证重命名不会被回填覆盖。
        manager
            .append_message("session-4", "user", "随便聊聊", &now, Some("随便聊聊"))
            .unwrap();
        manager
            .update_summary("session-4", Some("用户自定义标题"))
            .unwrap();
        manager
            .append_message("session-4", "user", "再聊一句", &now, Some("再聊一句"))
            .unwrap();
        manager
            .db()
            .unwrap()
            .execute(
                "UPDATE sessions SET summary = 'Empty session' WHERE session_id = 'session-1'",
                [],
            )
            .unwrap();

        // init 常驻在每次 sessions.list 打开 manager 时执行，必须幂等。
        manager.init().unwrap();
        manager.init().unwrap();

        assert_eq!(
            manager.get_session("session-1").unwrap().unwrap().summary,
            "帮我看看部署日志"
        );
        assert_eq!(
            manager.get_session("session-2").unwrap().unwrap().summary,
            "已检查完成",
            "没有用户消息时用首条真实消息兜底"
        );
        assert_eq!(
            manager.get_session("session-3").unwrap().unwrap().summary,
            "Empty session",
            "零消息会话保持占位符（不会凭空造标题）"
        );
        assert_eq!(
            manager.get_session("session-4").unwrap().unwrap().summary,
            "用户自定义标题",
            "用户重命名过的不受影响"
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_session_project_scoped_apis() {
        let (manager, tmp_dir) = setup_manager("ss_project");
        let now = Utc::now();

        let messages = vec![Message::User {
            content: "优化桌面端".to_string(),
            timestamp: now,
        }];
        manager
            .save_snapshot_for_project("proj-a-1", "/dev/marguerite", "Ready", &messages, 12)
            .unwrap();
        manager
            .save_snapshot_for_project("proj-a-2", "/dev/marguerite", "Ready", &[], 0)
            .unwrap();
        manager
            .save_snapshot_for_project("proj-b-1", "/sandbox/7f3a", "Ready", &[], 0)
            .unwrap();

        // 按项目过滤
        let a = manager
            .list_sessions_by_project("/dev/marguerite", 10)
            .unwrap();
        assert_eq!(a.len(), 2);
        assert!(a
            .iter()
            .all(|s| s.project_path.as_deref() == Some("/dev/marguerite")));
        let b = manager
            .list_sessions_by_project("/sandbox/7f3a", 10)
            .unwrap();
        assert_eq!(b.len(), 1);

        // 全量列表也带 project_path
        let all = manager.list_sessions(10).unwrap();
        assert!(all
            .iter()
            .any(|s| s.session_id == "proj-a-1" && s.project_path.is_some()));

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn test_save_snapshot_preserves_project_path() {
        // 回归：无归属的 save_snapshot 不得把已绑定项目的会话抹成 NULL（否则重启后掉进「最近」）
        let (manager, tmp_dir) = setup_manager("ss_preserve");
        let now = Utc::now();

        manager
            .save_snapshot_for_project(
                "s1",
                "/dev/marguerite",
                "Ready",
                &[Message::User {
                    content: "a".to_string(),
                    timestamp: now,
                }],
                0,
            )
            .unwrap();

        // 后续无 project 的 save_snapshot 不应清除 project_path
        manager
            .save_snapshot(
                "s1",
                "idle",
                &[Message::User {
                    content: "b".to_string(),
                    timestamp: now,
                }],
                0,
            )
            .unwrap();

        let info = manager.get_session("s1").unwrap().unwrap();
        assert_eq!(info.project_path.as_deref(), Some("/dev/marguerite"));
        assert_eq!(info.message_count, 1); // 消息被覆盖重建，仍为 1 条
        assert_eq!(info.summary, "b");

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn save_snapshots_preserve_workspace_and_reasoning_settings() {
        let (mut manager, tmp_dir) = setup_manager("ss_preserve_settings");

        manager.save_snapshot("plain", "idle", &[], 0).unwrap();
        manager
            .bind_projects("plain", &["D:/proj/a".into(), "D:/proj/b".into()])
            .unwrap();
        manager
            .set_reasoning_settings("plain", Some("deep"), Some(65_536))
            .unwrap();
        manager.save_snapshot("plain", "idle", &[], 0).unwrap();
        assert_eq!(
            manager.project_paths_of("plain").unwrap(),
            vec!["D:/proj/a".to_string(), "D:/proj/b".to_string()]
        );
        assert_eq!(
            manager.get_reasoning_settings("plain").unwrap(),
            (Some("deep".into()), Some(65_536))
        );

        manager
            .save_snapshot_for_project("scoped", "D:/proj/c", "idle", &[], 0)
            .unwrap();
        manager
            .bind_projects("scoped", &["D:/proj/c".into(), "D:/proj/d".into()])
            .unwrap();
        manager
            .set_reasoning_settings("scoped", Some("max"), Some(131_072))
            .unwrap();
        manager
            .save_snapshot_for_project("scoped", "D:/proj/c", "idle", &[], 0)
            .unwrap();
        assert_eq!(
            manager.project_paths_of("scoped").unwrap(),
            vec!["D:/proj/c".to_string(), "D:/proj/d".to_string()]
        );
        assert_eq!(
            manager.get_reasoning_settings("scoped").unwrap(),
            (Some("max".into()), Some(131_072))
        );

        drop(manager);
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    #[test]
    fn concurrent_session_initialization_preserves_legacy_data() {
        let dir = std::env::temp_dir().join(format!("marg_session_init_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sessions.db");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                "CREATE TABLE sessions (
                    session_id TEXT PRIMARY KEY, summary TEXT NOT NULL,
                    state TEXT NOT NULL, message_count INTEGER, tokens_used INTEGER,
                    created_at TEXT NOT NULL, updated_at TEXT NOT NULL
                );
                INSERT INTO sessions VALUES ('existing', 'keep me', 'idle', 0, 7, 'before', 'before');",
            ).unwrap();
        }
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..8).map(|_| scope.spawn(|| {
                barrier.wait();
                let mut manager = SessionManager::new(&path);
                manager.init().unwrap();
                let info = manager.get_session("existing").unwrap().unwrap();
                assert_eq!(info.summary, "keep me");
                assert_eq!(info.tokens_used, 7);
                let count: u32 = manager.db().unwrap().query_row(
                    "SELECT count(*) FROM pragma_table_info('turn_attempts') WHERE name = 'error_message'",
                    [], |row| row.get(0),
                ).unwrap();
                assert_eq!(count, 1);
            })).collect();
            for handle in handles {
                handle.join().unwrap();
            }
        });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_session_migration_adds_project_column() {
        // 旧库（无 project_path 列）init 后应自动补列，不 panic
        let tmp_dir = std::env::temp_dir().join("mg_test_migration");
        let _ = std::fs::remove_dir_all(&tmp_dir); // 清理残留，保证幂等
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("sessions.db");
        {
            let db = rusqlite::Connection::open(&db_path).unwrap();
            db.execute_batch(
                "CREATE TABLE sessions (
                    session_id TEXT PRIMARY KEY,
                    summary TEXT NOT NULL,
                    state TEXT NOT NULL DEFAULT 'Ready',
                    message_count INTEGER DEFAULT 0,
                    tokens_used INTEGER DEFAULT 0,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );",
            )
            .unwrap();
        }
        let mut manager = SessionManager::new(&db_path);
        manager.init().unwrap();
        let info = manager.get_session("none").unwrap();
        assert!(info.is_none(), "旧库迁移后查询应正常");
        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }

    /// P2-9：迁移后多根双写/回读；只写旧列时回退单值。
    #[test]
    fn test_project_paths_multivalue_roundtrip_and_legacy_fallback() {
        let (mut manager, tmp_dir) = setup_manager("ss_multi_paths");

        // init 的幂等迁移补齐 `project_paths` 列后，写入 2 个路径 → 回读顺序一致
        manager
            .bind_projects(
                "multi-1",
                &["D:/proj/a".to_string(), "D:/proj/b".to_string()],
            )
            .unwrap();
        assert_eq!(
            manager.project_paths_of("multi-1").unwrap(),
            vec!["D:/proj/a".to_string(), "D:/proj/b".to_string()],
            "多根必须原序回读"
        );
        assert_eq!(
            manager
                .get_session("multi-1")
                .unwrap()
                .unwrap()
                .project_path
                .as_deref(),
            Some("D:/proj/a"),
            "主根（project_path）必须是第一个"
        );

        // 只写旧列（bind_project）→ 回退为 1 个
        manager.bind_project("legacy-1", "D:/proj/only").unwrap();
        assert_eq!(
            manager.project_paths_of("legacy-1").unwrap(),
            vec!["D:/proj/only".to_string()],
            "旧列必须回退为单值"
        );

        // 空列表为无操作：不得清空已有归属
        manager.bind_projects("legacy-1", &[]).unwrap();
        assert_eq!(
            manager.project_paths_of("legacy-1").unwrap(),
            vec!["D:/proj/only".to_string()]
        );

        std::fs::remove_dir_all(&tmp_dir).unwrap_or(());
    }
}

#[cfg(test)]
mod append_only_tests {
    use super::*;

    fn temp_db() -> (SessionManager, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("marg_append_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        (SessionManager::new(&dir.join("sessions.db")), dir)
    }

    /// R70 核心契约：**追加永不删除**。
    ///
    /// 历史缺陷：`save_snapshot` 是「DELETE 全部 + 重插」，台账压缩折叠后用它落盘，
    /// 用户翻回去的历史就少一截。`append_message` 必须逐条累加、顺序稳定。
    #[test]
    fn append_never_deletes_and_preserves_order() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        mgr.append_message(
            "s1",
            "user",
            "第一条用户消息",
            "2026-10-19T10:00:00Z",
            Some("第一条用户消息"),
        )
        .unwrap();
        mgr.append_message(
            "s1",
            "assistant",
            "第一条回复",
            "2026-10-19T10:00:05Z",
            None,
        )
        .unwrap();
        mgr.append_message(
            "s1",
            "user",
            "第二条用户消息",
            "2026-10-19T10:01:00Z",
            Some("第二条用户消息"),
        )
        .unwrap();

        let snap = mgr.load_snapshot("s1").unwrap();
        assert_eq!(snap.messages.len(), 3, "三次追加必须都在，一条不能少");
        match &snap.messages[0] {
            Message::User { content, timestamp } => {
                assert_eq!(content, "第一条用户消息");
                assert_eq!(
                    timestamp.timestamp_millis(),
                    1_792_404_000_000,
                    "必须保留传入的真实时间戳（不得偷换成 now）"
                );
            }
            other => panic!("首条应为 user：{other:?}"),
        }
        match &snap.messages[1] {
            Message::Assistant { content, .. } => assert_eq!(content, "第一条回复"),
            other => panic!("第二条应为 assistant：{other:?}"),
        }
        // message_count 与实际行数一致（sessions.list 展示用）
        let info = mgr.get_session("s1").unwrap().expect("会话行应存在");
        assert_eq!(info.message_count, 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 标题只认**首条**种子，且后续追加/重命名不被覆盖。
    #[test]
    fn summary_seed_applies_only_on_first_creation() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        mgr.append_message(
            "s2",
            "user",
            "开场的用户消息",
            "2026-10-19T10:00:00Z",
            Some("开场的用户消息"),
        )
        .unwrap();
        let t1 = mgr.get_session("s2").unwrap().unwrap().summary;
        assert_eq!(t1, "开场的用户消息");
        // 后续追加即使带不同的种子，也不得改标题（用户可能已重命名）
        mgr.append_message(
            "s2",
            "assistant",
            "回复内容",
            "2026-10-19T10:00:05Z",
            Some("回复内容"),
        )
        .unwrap();
        let t2 = mgr.get_session("s2").unwrap().unwrap().summary;
        assert_eq!(t2, "开场的用户消息", "追加不得覆盖既有标题");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 项目归属绑定不得动消息行（拆自 save_snapshot_for_project）。
    #[test]
    fn bind_project_keeps_messages_and_count() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        mgr.append_message("s3", "user", "msg-a", "2026-10-19T10:00:00Z", None)
            .unwrap();
        mgr.append_message("s3", "assistant", "msg-b", "2026-10-19T10:00:05Z", None)
            .unwrap();
        mgr.bind_project("s3", "D:/proj/demo").unwrap();
        let info = mgr.get_session("s3").unwrap().unwrap();
        assert_eq!(info.project_path.as_deref(), Some("D:/proj/demo"));
        assert_eq!(info.message_count, 2, "绑项目不得影响消息行");
        let snap = mgr.load_snapshot("s3").unwrap();
        assert_eq!(snap.messages.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 复盘数据面：思考正文与工具行都必须真正落盘（此前网关路径两者全丢）。
    #[test]
    fn thinking_and_tool_rows_are_persisted() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        mgr.append_message(
            "s4",
            "user",
            "排查一下项目",
            "2026-10-24T10:00:00Z",
            Some("排查一下项目"),
        )
        .unwrap();
        mgr.append_tool_message(
            "s4",
            "read_file",
            "{\"path\":\"Cargo.toml\"}",
            "package name = marguerite",
            Some(37),
            Some(true),
            "2026-10-24T10:00:01Z",
        )
        .unwrap();
        mgr.append_message_with(
            "s4",
            "assistant",
            "已定位问题",
            "2026-10-24T10:00:02Z",
            None,
            Some("先读清单，再看依赖"),
        )
        .unwrap();

        let snap = mgr.load_snapshot("s4").unwrap();
        assert_eq!(snap.messages.len(), 3, "user / tool / assistant 三行都在");
        match &snap.messages[1] {
            Message::Tool {
                name,
                input,
                output,
                elapsed_ms,
                ..
            } => {
                assert_eq!(name, "read_file");
                assert!(input.contains("Cargo.toml"), "{input}");
                assert!(output.contains("marguerite"), "{output}");
                assert_eq!(*elapsed_ms, Some(37));
            }
            other => panic!("第二行应为 tool：{other:?}"),
        }
        match &snap.messages[2] {
            Message::Assistant { thinking, .. } => {
                assert_eq!(thinking.as_deref(), Some("先读清单，再看依赖"))
            }
            other => panic!("第三行应为 assistant：{other:?}"),
        }
        let info = mgr.get_session("s4").unwrap().unwrap();
        assert_eq!(info.message_count, 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 超长工具输出/思考按字符截断，不得把 DB 撑爆，也不得切碎多字节字符。
    #[test]
    fn oversized_tool_fields_are_truncated_by_chars() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        let huge = "玛".repeat(MAX_STORED_TOOL_FIELD_CHARS + 500);
        mgr.append_tool_message(
            "s5",
            "shell_exec",
            &huge,
            &huge,
            None,
            None,
            "2026-10-24T10:00:01Z",
        )
        .unwrap();
        let snap = mgr.load_snapshot("s5").unwrap();
        match &snap.messages[0] {
            Message::Tool { input, output, .. } => {
                assert_eq!(input.chars().count(), MAX_STORED_TOOL_FIELD_CHARS + 1);
                assert!(input.ends_with('…'));
                assert_eq!(output.chars().count(), MAX_STORED_TOOL_FIELD_CHARS + 1);
            }
            other => panic!("应为 tool：{other:?}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `sessions.search` 的对话面：必须真的扫到消息正文，并把命中处标出来。
    #[test]
    fn search_messages_finds_content_and_marks_the_hit() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        let now = Utc::now();
        mgr.save_snapshot(
            "s-search",
            "idle",
            &[
                Message::User {
                    content: "帮我排查部署失败的原因".into(),
                    timestamp: now,
                },
                Message::Assistant {
                    content: "日志里显示端口被占用".into(),
                    timestamp: now,
                    thinking: None,
                },
            ],
            0,
        )
        .unwrap();

        let hits = mgr.search_messages("端口", 10).unwrap();
        assert_eq!(hits.len(), 1, "应命中助手消息：{hits:?}");
        assert_eq!(hits[0].session_id, "s-search");
        assert_eq!(hits[0].role, "assistant");
        assert!(
            hits[0].snippet.contains(">>>端口<<<"),
            "命中处必须可高亮：{}",
            hits[0].snippet
        );
        assert!(hits[0].created_at_ms > 0);

        // LIKE 元字符按字面匹配：`%` 不能变成通配符扫出全部消息
        assert!(mgr.search_messages("%", 10).unwrap().is_empty());
        // 空结果不 panic
        assert!(mgr.search_messages("不存在的词", 10).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_messages_scans_tool_output_columns() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        mgr.append_tool_message(
            "s-tool",
            "shell_exec",
            "ls",
            "ENOENT: no such file",
            None,
            None,
            "2026-10-24T10:00:01Z",
        )
        .unwrap();
        let hits = mgr.search_messages("ENOENT", 10).unwrap();
        assert_eq!(hits.len(), 1, "工具输出必须可被搜到：{hits:?}");
        assert_eq!(hits[0].role, "tool");
        assert!(hits[0].snippet.contains(">>>ENOENT<<<"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_snippet_is_char_safe_and_marks_the_match() {
        let long = format!("{}{}{}", "前".repeat(100), "命中的词", "后".repeat(100));
        let snippet = search_snippet(&long, "命中的词");
        assert!(snippet.contains(">>>命中的词<<<"));
        assert!(snippet.starts_with('…'), "左侧被截断应有省略号：{snippet}");
        assert!(snippet.ends_with('…'), "右侧被截断应有省略号：{snippet}");
        // 大小写不敏感，但标记区间必须来自原文
        assert_eq!(
            search_snippet("The Deployment Failed", "deployment"),
            "The >>>Deployment<<< Failed"
        );
        // 未命中时退化为纯前缀，绝不 panic
        assert_eq!(search_snippet("短文本", "缺"), "短文本");
    }

    /// 2026-11-02 发送侧幂等：同一 `(session, client_message_id)` 只允许一行。
    /// 这里直接钉数据层契约 —— 网关的「重放不产生第二条」最终必须落在这条约束上。
    #[test]
    fn client_message_id_makes_append_idempotent() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        let ts = "2026-11-02T10:00:00Z";
        assert!(
            mgr.append_message_with_client_id(
                "s-idem",
                "user",
                "你好",
                ts,
                Some("你好"),
                None,
                Some("cmid-1")
            )
            .unwrap(),
            "首次写入应真实插入"
        );
        let inserted = mgr
            .append_message_with_client_id(
                "s-idem",
                "user",
                "你好",
                ts,
                Some("你好"),
                None,
                Some("cmid-1"),
            )
            .unwrap();
        assert!(!inserted, "同一 client_message_id 重放必须被幂等跳过");
        assert_eq!(
            mgr.user_message_count("s-idem").unwrap(),
            1,
            "同一请求重放不得产生第二条用户消息"
        );
        // 不同 id 的同一句话仍然允许（用户真的又发了一次）。
        assert!(mgr
            .append_message_with_client_id(
                "s-idem",
                "user",
                "你好",
                "2026-11-02T10:01:00Z",
                None,
                None,
                Some("cmid-2")
            )
            .unwrap());
        assert_eq!(mgr.user_message_count("s-idem").unwrap(), 2);
        // 无 client id 的旧调用方保持旧行为（不做跨行去重）。
        assert!(mgr
            .append_message_with_client_id("s-idem", "user", "你好", ts, None, None, None)
            .unwrap());
        assert_eq!(mgr.user_message_count("s-idem").unwrap(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 重试判据：只有「末条就是内容相同的未回答 user」才返回 true；
    /// 一旦其后有 assistant/tool 行，同一句话再次出现就是新的用户消息。
    #[test]
    fn unanswered_user_detection_is_last_row_only() {
        let (mut mgr, dir) = temp_db();
        mgr.init().unwrap();
        let ts = "2026-11-02T10:00:00Z";
        mgr.append_message("s-retry", "user", "你好", ts, Some("你好"))
            .unwrap();
        assert!(mgr
            .last_message_is_unanswered_user("s-retry", "你好")
            .unwrap());
        assert!(!mgr
            .last_message_is_unanswered_user("s-retry", "再见")
            .unwrap());
        mgr.append_message_with("s-retry", "assistant", "收到", ts, None, None)
            .unwrap();
        assert!(
            !mgr.last_message_is_unanswered_user("s-retry", "你好")
                .unwrap(),
            "已有回复后，同文案再次出现不得被判为重试"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod bot_ownership_tests {
    use super::*;

    fn temp_db() -> (SessionManager, PathBuf) {
        let dir = std::env::temp_dir().join(format!("marg_bot_owner_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mgr = SessionManager::new(&dir.join("sessions.db"));
        mgr.init().unwrap();
        (mgr, dir)
    }

    /// 旧库（`sessions` 没有 agent_id）迁移后旧行保持 NULL，读写/列表行为不变。
    #[test]
    fn legacy_sessions_migrate_without_assignment() {
        let dir = std::env::temp_dir().join(format!("marg_bot_legacy_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("sessions.db");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (
                    session_id TEXT PRIMARY KEY, summary TEXT NOT NULL,
                    state TEXT NOT NULL DEFAULT 'Ready', message_count INTEGER DEFAULT 0,
                    tokens_used INTEGER DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL
                 );
                 INSERT INTO sessions VALUES ('legacy-s','旧会话标题','idle',1,7,'2026-01-01T00:00:00Z','2026-01-02T00:00:00Z');",
            )
            .unwrap();
        }
        let mut mgr = SessionManager::new(&db_path);
        mgr.init().unwrap();

        assert_eq!(
            mgr.agent_id_of("legacy-s").unwrap(),
            None,
            "旧会话必须保持“无 bot”，不得被塞给默认 bot"
        );
        let info = mgr.get_session("legacy-s").unwrap().unwrap();
        assert_eq!(info.summary, "旧会话标题");
        assert_eq!(info.message_count, 1);
        // 旧会话照常可写；写入不会顺带给它绑定 bot。
        let now = Utc::now().to_rfc3339();
        mgr.append_message("legacy-s", "user", "新增一条", &now, Some("新增一条"))
            .unwrap();
        assert_eq!(mgr.agent_id_of("legacy-s").unwrap(), None);
        // 夹具只有会话行（message_count 是元数据，没有真实消息行）；追加后应有 1 行。
        assert_eq!(mgr.load_snapshot("legacy-s").unwrap().messages.len(), 1);
        assert!(mgr.list_sessions_by_agent("main", 10).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(dir);
    }

    /// 绑定幂等、跨 bot 抢归属被拒绝；每 bot 的列表/计数正确，重启后仍在。
    #[test]
    fn bind_agent_conflict_and_reopen_counts() {
        let (mgr, dir) = temp_db();
        mgr.append_message(
            "agent:a:webchat:1",
            "user",
            "A 的消息",
            "2026-01-01T00:00:00Z",
            Some("A 的消息"),
        )
        .unwrap();
        mgr.append_message(
            "agent:b:webchat:1",
            "user",
            "B 的消息",
            "2026-01-01T00:00:00Z",
            Some("B 的消息"),
        )
        .unwrap();

        mgr.bind_agent("agent:a:webchat:1", "a").unwrap();
        mgr.bind_agent("agent:a:webchat:1", "a").unwrap(); // 幂等
        assert_eq!(
            mgr.agent_id_of("agent:a:webchat:1").unwrap().as_deref(),
            Some("a")
        );
        assert_eq!(
            mgr.bind_agent("agent:a:webchat:1", "b")
                .unwrap_err()
                .to_string(),
            "session.agent_conflict: 会话 agent:a:webchat:1 已属于 bot a"
        );
        mgr.bind_agent("agent:b:webchat:1", "b").unwrap();

        assert_eq!(mgr.list_sessions_by_agent("a", 10).unwrap().len(), 1);
        assert_eq!(mgr.list_sessions_by_agent("b", 10).unwrap().len(), 1);
        assert_eq!(mgr.count_sessions_by_agent("a").unwrap(), 1);
        assert_eq!(mgr.count_sessions_by_agent("b").unwrap(), 1);
        println!(
            "SESSION_BEFORE_REOPEN a={} b={}",
            mgr.count_sessions_by_agent("a").unwrap(),
            mgr.count_sessions_by_agent("b").unwrap()
        );
        // 重启（drop + 重新 init）后归属仍在，数量正确。
        drop(mgr);
        let mut reopened = SessionManager::new(&dir.join("sessions.db"));
        reopened.init().unwrap();
        assert_eq!(reopened.count_sessions_by_agent("a").unwrap(), 1);
        assert_eq!(reopened.count_sessions_by_agent("b").unwrap(), 1);
        println!(
            "SESSION_AFTER_REOPEN a={} b={}",
            reopened.count_sessions_by_agent("a").unwrap(),
            reopened.count_sessions_by_agent("b").unwrap()
        );
        assert_eq!(
            reopened
                .agent_id_of("agent:a:webchat:1")
                .unwrap()
                .as_deref(),
            Some("a")
        );
        assert_eq!(
            reopened
                .load_snapshot("agent:b:webchat:1")
                .unwrap()
                .messages
                .len(),
            1
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    /// 整段重写快照（`INSERT OR REPLACE`）不得把归属列重置成 NULL。
    #[test]
    fn save_snapshot_preserves_agent_ownership() {
        let (mgr, dir) = temp_db();
        mgr.save_snapshot(
            "agent:a:webchat:2",
            "idle",
            &[Message::User {
                content: "第一条".into(),
                timestamp: Utc::now(),
            }],
            0,
        )
        .unwrap();
        mgr.bind_agent("agent:a:webchat:2", "a").unwrap();
        mgr.save_snapshot(
            "agent:a:webchat:2",
            "idle",
            &[Message::User {
                content: "第二条".into(),
                timestamp: Utc::now(),
            }],
            0,
        )
        .unwrap();
        assert_eq!(
            mgr.agent_id_of("agent:a:webchat:2").unwrap().as_deref(),
            Some("a"),
            "整段快照重写不得抹掉 agent_id"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `ensure_agent_session`：会话不存在时建行并绑定；被别的 bot 占用时拒绝。
    #[test]
    fn ensure_agent_session_creates_or_rejects() {
        let (mgr, dir) = temp_db();
        let sid = mgr.ensure_agent_session("a", "routine-target-a").unwrap();
        assert_eq!(sid, "routine-target-a");
        assert_eq!(mgr.agent_id_of(&sid).unwrap().as_deref(), Some("a"));
        assert_eq!(mgr.count_sessions_by_agent("a").unwrap(), 1);
        assert!(
            mgr.ensure_agent_session("b", "routine-target-a").is_err(),
            "routine 只能绑定到发起它的 bot 的会话"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 会话表的列下标（与 SELECT 顺序绑定）。
const COL_ATTEMPT: usize = 2;
const COL_TASK_ID: usize = 3;
const COL_STATUS: usize = 4;

#[cfg(test)]
mod annotate_running_tests {
    use super::*;

    #[test]
    fn annotate_writes_error_without_finishing_and_survives_partial_finish() {
        let dir = std::env::temp_dir().join(format!("marg_annotate_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mgr = SessionManager::new(&dir.join("sessions.db"));
        mgr.init().unwrap();
        mgr.begin_turn_attempt("s-ann", None, 1, "task-ann", "2026-11-17T00:00:00Z")
            .unwrap();
        assert!(mgr
            .annotate_running_turn_attempt(
                "s-ann",
                "BUDGET_EXHAUSTED",
                "plan_step",
                "hard_cap: tokens 180767/157284"
            )
            .unwrap());
        let row = mgr.latest_turn_attempt("s-ann").unwrap().unwrap();
        assert_eq!(row.status, "running", "标注不得改变运行态");
        assert_eq!(row.error_code.as_deref(), Some("BUDGET_EXHAUSTED"));
        // partial 收口读回透传（chat.rs Ok 分支同款路径）后原因仍在。
        mgr.finish_turn_attempt(
            "task-ann",
            "partial",
            row.error_code.as_deref(),
            row.error_class.as_deref(),
            None,
            row.error_message.as_deref(),
            "2026-11-17T00:01:00Z",
        )
        .unwrap();
        assert_eq!(
            mgr.turn_attempt_error_message("task-ann")
                .unwrap()
                .as_deref(),
            Some("hard_cap: tokens 180767/157284")
        );
        // 已收口后再标注不得命中任何行（没有 running 行）。
        assert!(!mgr
            .annotate_running_turn_attempt("s-ann", "X", "y", "z")
            .unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---- LS-03（R4）：pending_thinking 缓冲的 LRU + TTL 有界性 ----

    /// 写 200 个会话后，进程级缓冲条目数必须收敛到上限（默认 128）以内。
    /// 用例操作全局静态表：结束后逐一清理自己的 key，不给同进程其它用例留残留。
    #[test]
    fn test_pending_thinking_store_bounded_after_200_sessions() {
        let sessions: Vec<String> = (0..200).map(|i| format!("ls03-cap-{i}")).collect();
        for sid in &sessions {
            note_pending_thinking(sid, "一段思考");
        }
        let len = pending_thinking_store()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len();
        let max = pending_thinking_max();
        assert!(
            len <= max,
            "写 200 个会话后条目数必须 ≤ 上限: {len} > {max}"
        );
        assert!(len <= 128, "LS-03 验收口径：map ≤ 128，实际 {len}");
        for sid in &sessions {
            clear_pending_thinking(sid);
        }
    }

    /// TTL 驱逐只删超期条目，新鲜条目保留（时钟注入，无墙钟等待）。
    #[test]
    fn test_pending_thinking_ttl_prunes_expired_only() {
        let base = std::time::Instant::now();
        let ttl = std::time::Duration::from_secs(30 * 60);
        let mut buf = std::collections::HashMap::new();
        buf.insert(
            "expired".to_string(),
            PendingThinkingEntry {
                text: "旧".into(),
                touched_at: base,
            },
        );
        buf.insert(
            "fresh".to_string(),
            PendingThinkingEntry {
                text: "新".into(),
                touched_at: base + ttl / 2,
            },
        );
        // now 比 base 晚 31 分钟：expired 超 TTL，fresh（晚写 15 分钟）仍在窗口内。
        prune_pending_thinking_at(
            &mut buf,
            base + ttl + std::time::Duration::from_secs(60),
            ttl,
        );
        assert!(!buf.contains_key("expired"), "超 TTL 条目必须被清掉");
        assert!(buf.contains_key("fresh"), "TTL 窗口内条目不得误删");
    }

    /// 容量驱逐按「最近写入时刻」做 LRU：最旧的先走，最新的留下。
    #[test]
    fn test_pending_thinking_evicts_oldest_touched_first() {
        let base = std::time::Instant::now();
        let mut buf = std::collections::HashMap::new();
        for (i, key) in ["oldest", "middle", "newest"].iter().enumerate() {
            buf.insert(
                key.to_string(),
                PendingThinkingEntry {
                    text: "x".into(),
                    touched_at: base + std::time::Duration::from_secs(i as u64 * 10),
                },
            );
        }
        evict_pending_thinking_to(&mut buf, 1);
        assert_eq!(buf.len(), 1);
        assert!(buf.contains_key("newest"), "LRU 必须保留最近写入的条目");
    }
}
