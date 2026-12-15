# 引擎持久化与 Sidecar 迁移

<cite>
**本文档引用的文件**
- [mod.rs](file://core/src/persistence/mod.rs)
- [config.rs](file://core/src/persistence/config.rs)
- [session.rs](file://core/src/persistence/session.rs)
- [task_queue.rs](file://core/src/persistence/task_queue.rs)
- [upgrade_guard.rs](file://core/src/persistence/upgrade_guard.rs)
- [safe_mode.rs](file://core/src/persistence/safe_mode.rs)
- [V001__initial_schema.py](file://pyengine/migrations/V001__initial_schema.py)
- [V029__sandbox_policy_tokens.py](file://pyengine/migrations/V029__sandbox_policy_tokens.py)
- [V032__meta_launch_discard_tombstones.py](file://pyengine/migrations/V032__meta_launch_discard_tombstones.py)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考虑](#性能考虑)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)

## 简介

本章聚焦 Marguerite 引擎的「落盘层」——即所有结构化数据、配置、会话元信息、任务队列与升级预检最终落到磁盘的路径。它由两个协作区域组成：

- **Rust 侧 `core/src/persistence/`**：负责 SQLite 连接级别的一致性保障（WAL / synchronous / busy_timeout）、JSON 原子写入、Safe Mode 三目录隔离、升级前一致性备份与写闸门，以及配置、会话、任务队列等子模块的数据结构。
- **Python 侧 `pyengine/migrations/`**：基于 yoyo 的 SQL 版本迁移脚本，描述从 V001 initial_schema 到 V032 meta_launch_discard_tombstones 的每一步 DDL 变更。

这两个侧通过统一的数据库路径约定（配置目录下的 `sessions.db`、数据目录下的各类账本）和统一的迁移执行入口协同工作：**Rust 决定「怎么写」「何时允许写」，Python 决定「表长什么样」**。

## 项目结构

```mermaid
graph TB
    subgraph "核心 Rust 持久化层"
        M["mod.rs<br/>全局职责"]
        C["config.rs<br/>config.yaml 读写"]
        S["session.rs<br/>会话与消息搜索"]
        T["task_queue.rs<br/>任务队列"]
        U["upgrade_guard.rs<br/>升级预检与写闸门"]
        A["safe_mode.rs<br/>S10 安全模式"]
    end

    subgraph "Python 迁移脚本"
        PY001["V001__initial_schema.py"]
        PY002["V002__scheduler_session_fields.py"]
        PYH["... 共 32 个 VNNN 脚本"]
        PY032["V032__meta_launch_discard_tombstones.py"]
    end

    DB[("SQLite 数据库<br/>sessions.db / audit.db 等")]
    JSON[("JSON 台账<br/>.tmp 原子写")]

    M --> C
    M --> S
    M --> T
    M --> U
    M --> A
    C --> DB
    S --> DB
    T --> DB
    U --> DB
    U --> JSON
    A --> JSON
    PY001 --> DB
    PY032 --> DB
    PYH --> DB
```

**图表来源**
- [mod.rs:1-40](file://core/src/persistence/mod.rs#L1-L40)
- [config.rs:1-20](file://core/src/persistence/config.rs#L1-L20)
- [session.rs](file://core/src/persistence/session.rs)
- [task_queue.rs:1-25](file://core/src/persistence/task_queue.rs#L1-L25)
- [upgrade_guard.rs:1-20](file://core/src/persistence/upgrade_guard.rs#L1-L20)
- [safe_mode.rs:1-20](file://core/src/persistence/safe_mode.rs#L1-L20)
- [V001__initial_schema.py:1-15](file://pyengine/migrations/V001__initial_schema.py#L1-L15)
- [V032__meta_launch_discard_tombstones.py:1-15](file://pyengine/migrations/V032__meta_launch_discard_tombstones.py#L1-L15)

**章节来源**
- [mod.rs:1-60](file://core/src/persistence/mod.rs#L1-L60)
- [V001__initial_schema.py:1-15](file://pyengine/migrations/V001__initial_schema.py#L1-L15)

## 核心组件

### persistence/mod.rs：全局职责

该模块是整个持久化层的统一入口，对外暴露 `apply_sqlite_write_pragmas()`、`sqlite_busy_timeout()`、`sqlite_journal_mode()`、`write_json_atomic()` 四个核心能力，并集中定义进程级常量与日志。

| 名称 | 类型/签名 | 职责 | 备注 |
| --- | --- | --- | --- |
| `SQLITE_BUSY_TIMEOUT_MS_DEFAULT` | `u64 = 30_000` | `busy_timeout` 默认毫秒数 | 从历史 5s 提升到 30s，缓解 WAL 写锁排队导致的 `SQLITE_BUSY` |
| `SQLITE_BUSY_TIMEOUT_MS_ENV` | `&str` | 环境变量名 `MARGUERITE_SQLITE_BUSY_TIMEOUT_MS` | 非法值回落默认并输出告警 |
| `sqlite_busy_timeout()` | `fn() -> Duration` | 返回当前生效的等待时长，结果以 `OnceLock` 缓存一次解析 | 多库共用同一份预算，避免每次建连接都读 env |
| `apply_sqlite_write_pragmas()` | `fn(&Connection, &str, &str) -> String` | 施加 `journal_mode=WAL` + `synchronous=xxx` + `busy_timeout`，返回实际生效模式 | 必须使用返回值；Windows 下 `-wal/-shm` 被占用时静默回退 |
| `sqlite_journal_mode()` | `fn(&Path) -> Option<String>` | 只读打开某库，查询当前 `PRAGMA journal_mode` | 不修改任何设置，供 `system.health` 上报 |
| `write_json_atomic()` | `fn(&Path, &str) -> io::Result<()>` | `.tmp` 原子写 + `rename` 覆盖，先确保父目录存在 | 内部调用 `upgrade_guard::write_permit()` 作为写闸门 |
| `harden_private_file()` | `fn(&Path) -> io::Result<()>` | POSIX 下收紧为 `0600`；Windows 下 no-op | 用于 `.env` / `gateway-token` / `credentials.json` |

**关键实现要点**

1. **`sqlite_busy_timeout()` 解析语义**：读取 `MARGUERITE_SQLITE_BUSY_TIMEOUT_MS`，trim 后尝试解析为 `u64`；只有 `v > 0` 才接受，否则记录 `tracing::warn!`（含 `env` / `value` / `default` 三个字段）并退回 30 秒。未设置该变量时直接回落到默认。
2. **`apply_sqlite_write_pragmas()` 的三个动作**：
   - `PRAGMA journal_mode=WAL`：失败时只记 warn（保留默认回滚日志），且**即使返回非 `wal` 也继续往下走**（`synchronous` 与 `busy_timeout` 仍会被设置）。
   - 当 mode != `wal` 时额外记一条 warn，提示 Windows 上常见原因是同目录的 `-wal/-shm` 被其他进程占用。
   - `PRAGMA synchronous = <synchronous>` 与 `busy_timeout(...)` 各自独立处理错误、只记 warn。
   - 审计库传入 `"FULL"`，普通账本传入 `"NORMAL"`。
3. **`write_json_atomic()` 的完整流程**：
   - 先请求 `upgrade_guard::write_permit()`，失败则包装为 `PermissionDenied`。
   - 如果目标文件的父目录不存在则 `create_dir_all`（修复 `~/.marguerite/context/` 从未创建的静默为空问题）。
   - 临时文件名 = 原文件名 + `.tmp`（显式拼接，避免对无扩展名文件使用 `with_extension` 产生 `foo.json.tmp` 这类歧义）。
   - `write_bytes_sync(tmp)` 中 `sync_all()` 保证掉电不丢。
   - `rename(tmp, path)` 成功后同步父目录（unix 下有效）。
   - 若 `rename` 失败（跨设备/目标占用）则删 tmp 并**退回直写**，保证主流程不被阻塞。
4. **测试覆盖的三个断言面**：父目录缺失自动创建、写后无 `.tmp` 残留且内容逐字节一致、二次覆写同样干净；`harden_private_file` 在 unix 下把 mode 钉死为 `0600`。

**章节来源**
- [mod.rs:1-110](file://core/src/persistence/mod.rs#L1-L110)
- [mod.rs:110-320](file://core/src/persistence/mod.rs#L110-L320)
- [mod.rs:320-392](file://core/src/persistence/mod.rs#L320-L392)

### config.rs：config.yaml 读写与覆盖语义

该模块承担 `~/.marguerite/config.yaml` 的加载与保存，并在设计上强调「密钥不落 YAML」。

| 结构体 | 关键字段 | 默认值 / 语义 | 序列化注意 |
| --- | --- | --- | --- |
| `LogConfig` | `level`, `file` | `info` / `logs/marguerite.log` | `default` 派生实现 |
| `ModelConfig` | `provider`, `model_name`, `base_url`, `timeout_secs`, `wire_api`, `copilot_model` | `deepseek` / `deepseek-v4-pro` / `https://api.deepseek.com` / 0 / Chat | `api_key` 带 `skip_serializing`，密钥绝不落 YAML |
| `SecondaryModelConfig` | `provider`, `model_name`, `api_key`, `base_url` | 缺省继承主模型 | `api_key` 同样跳过序列化 |
| `McpServerConfig` | `name`, `command`, `args`, `env`, `url`, `enabled`, `dsn`, `secret_env`, `bearer_token_env`, `bearer_token_ref` | `enabled` 默认 true，DSN 只写不回显 | `dsn` / `bearer_token_ref` 均用 `skip_serializing_if` |

**覆盖语义要点**

- **混合检索引擎风格**：配置对象支持 serde 的 `default` 与 `#[serde(default)]` 组合，旧配置缺少字段不会导致反序列化失败，存量 `config.yaml` 零迁移成本。
- **密钥白名单**：只有 `model.api_key`、`secondary_model.api_key` 被显式标记为「内存注入、不落盘」；其余字段可序列化但需显式判断空。
- **DSN 不回显**：`McpServerConfig.dsn` 只在服务器端持久化，RPC 仅回传 `dsnConfigured` bool，防止通过 `mcp.servers.list` 泄露 DSN。
- **`secret_env` 与 `env` 的区别**：`env` 是明文键值，`secret_env` 仅存键名，由宿主进程环境注入，因此可以安全地回显给界面提示「已挂载 secret」。
- **`bearer_token_env` 与 `bearer_token_ref`**：前者存储环境变量**名**（不是 Token 值），后者由 RPC 自动写为 `mcp/<server-name>` 引用；引用存在但记录缺失时连接 fail-closed。
- **单元测试中的故障注入**：`CONFIG_SAVE_FAIL_AFTER` 线程局部变量配合 `fail_config_save_after_successes_for_test()` 与 `ConfigSaveFailureGuard`，可让第 N 次保存失败，用于验证回退逻辑。

**章节来源**
- [config.rs:1-120](file://core/src/persistence/config.rs#L1-L120)

### session.rs：会话生命周期与消息搜索

该模块定义会话在磁盘上的表达契约，包括列顺序、视图口径与全文检索的转义语义。

| 实体 | 关键字段 | 说明 |
| --- | --- | --- |
| `SessionInfo` | 会话标识、状态、时间戳、摘要长度等 | 会话元信息，对应 `sessions` 表 |
| `MessagesSearchHit` | 命中行、`search_snippet` 片段 | 搜索结果载体 |
| `TurnAttempt` | 回合 ID、起止时间、工具调用列表、令牌用量、错误信息等 | 单条回合尝试记录 |

**列序契约**

- 模块内维护 `SESSION_INFO_COLUMNS` 常量，严格规定各列排列顺序。所有 SELECT 均以该常量参与列索引访问，新增列时必须同步更新此契约，否则按位置解包的代码会在运行时抛出不可见的越界错误。
- 这是一个**稳定性边界**：外层业务代码不感知列名，只感知「第几列是什么」，因此列重排是破坏性变更。

**active / archived / trash 视图口径**

- `active`：当前存活会话；`archived`：已归档会话；`trash`：回收站会话。
- 三者是同一物理表上的不同「语义视图」，靠 `status` 字段区分，查询接口以视图形式暴露，从而屏蔽具体分类条件。

**`search_snippet` 的高亮与 LIKE 转义**

- 搜索结果中会返回一段上下文片段 (`search_snippet`)，其中包含匹配关键词的高亮。
- 为防止用户输入的搜索词中的正则/通配符字符污染查询，需要先做 LIKE 转义；同时高亮需要在片段中用标记包裹关键词。

**章节来源**
- [session.rs](file://core/src/persistence/session.rs)

### task_queue.rs：任务队列状态机与并发消费

```mermaid
stateDiagram-v2
    [*] --> Pending : "TaskQueue::new()"
    Pending --> Running : "worker 取出任务"
    Running --> Done : "execute 返回 Ok"
    Running --> Failed : "execute 返回 Err 且 retries < max_retries"
    Running --> Cancelled : "外部取消"
    Failed --> Pending : "重试 backoff 后重新入队"
    Done --> [*]
    Cancelled --> [*]
    Failed --> [*] : "retries >= max_retries"
```

**图表来源**
- [task_queue.rs:1-100](file://core/src/persistence/task_queue.rs#L1-L100)

**数据结构**

| 类型 | 字段 | 类型 | 说明 |
| --- | --- | --- | --- |
| `TaskStatus` | — | 枚举 | `Pending` / `Running` / `Done` / `Failed` / `Cancelled`；提供 `as_str` 与 `from_str` 互转，`from_str` 对未知值兜底为 `Pending` |
| `Task` | `id` | `String` | UUID v4 生成 |
|  | `kind` | `String` | 任务类型 |
|  | `description` | `String` | 人类可读描述 |
|  | `status` | `TaskStatus` | 初始为 `Pending` |
|  | `error` | `Option<String>` | 失败原因 |
|  | `result` | `Option<String>` | 成功结果 |
|  | `priority` | `i32` | 越大越先执行 |
|  | `retries` | `u32` | 当前重试次数 |
|  | `max_retries` | `u32` | 最大重试次数，默认值常量 |
|  | `created_at` / `updated_at` | `String` | RFC3339 时间戳 |
| `TaskHandler` | `execute(&self, task) -> Result<String>` | async trait | 由调用方实现具体执行逻辑 |
| `TaskQueue` | `db` | `Arc<Mutex<Connection>>` | SQLite 连接共享 |
|  | `active` | `Arc<AtomicU64>` | 活跃任务计数 |
|  | `handler` | `Arc<dyn TaskHandler>` | 处理器 |

**并发消费机制**

- 数据库连接由 `Arc<Mutex<Connection>>` 持有，队列本身可 `Clone` 供多个 worker 拷贝使用。
- `active` 原子计数器用于限制并发量，避免同时执行的任务过多导致后端服务过载。

**章节来源**
- [task_queue.rs:1-120](file://core/src/persistence/task_queue.rs#L1-L120)
- [task_queue.rs:120-200](file://core/src/persistence/task_queue.rs#L120-L200)

### upgrade_guard.rs：升级前一致性备份与写闸门

该模块是「坏数据启动保护」的核心，分为**预检阶段**（收集指纹 → 冷备 → 验证 → SQLite 检查 → 源校验 → L1/L2/L3 修复 → Complete）与**运行期闸门**。

#### 常量与标志位

| 名称 | 值 / 类型 | 用途 |
| --- | --- | --- |
| `PREFLIGHT_FAILED` | `"UPGRADE_PREFLIGHT_FAILED"` | 预检失败时在数据目录下放置的文件名 |
| `READ_ONLY` | `"UPGRADE_GUARD_READ_ONLY"` | 只读标记文件名 |
| `MANIFEST_VERSION` | `u32 = 2` | 清单版本号 |
| `BACKUP_SCHEMA_VERSION` | `u32 = 2` | 冷备 schema 版本 |
| `COLD_BACKUP_REASON` | `&str` | 提示文案：冷备非 SQLite Online Backup API，外部持续写入会导致预检关闭 |
| `READY` / `BLOCKED` / `UNVERIFIED` | `u8` | 进程内模式态 |

#### 公开枚举

| 枚举 | 取值 | 含义 |
| --- | --- | --- |
| `GuardMode` | `Ready` / `ReadOnly` | 是否允许写 |
| `RepairStep` | `L1` / `L2` / `L3` | 三类修复步骤，实现 `PartialOrd` 与 `Display` |
| `RepairStatus` | `NotAttempted` / `Skipped` / `AttemptedFailed` / `AttemptedSucceeded` | 修复结果（`snake_case` 序列化） |
| `PreflightStage` | `Collect` / `Fingerprint` / `ColdBackup` / `VerifyBackup` / `SqliteCheck` / `SourceValidation` / `RepairL1` / `RepairL2` / `RepairL3` / `ReusedBackup` / `Complete` | 预检流水线阶段 |
| `RepairClass` | `NonSqlite` / `Sqlite` / `SkipRepair` | 内部划分损坏类别 |

#### 关键结构体

| 结构体 | 字段 | 说明 |
| --- | --- | --- |
| `PreflightProgress` | `stage`, `completed_files`, `total_files`, `completed_bytes`, `total_bytes`, `elapsed_ms` | 回调进度载体 |
| `RepairOutcome` | `attempted`, `succeeded_step`, `rows_before`, `rows_after`, `verified` | 修复统计 |
| `RecoveryInfo` | `backup_dir`, `manifest_path`, `backup_complete`, `backup_verified`, `source_valid`, `repair`, `repair_status`, `repair_reason` | **恢复决策依据** |
| `GuardError` | `code`, `message`, `recovery`, `repair_class`, `contended`, `locked` | 错误详情 |

**`RecoveryInfo.source_valid` 的精确语义**：它与 `backup_verified` 是两件事。`backup_verified` 只表示副本逐字节等于当时扫描到的源文件；而 `source_valid` 表示**源文件本身能否被正确解析**。当源是坏 JSON 时，即便副本完全一致、`backup_verified=true`，还原也只是回到同样的损坏页，页面文案需要据此区分「可用于恢复」与「与损坏原件一致、恢复无帮助」。

**`contended` 与 `locked` 的区别**

- `contended`：另一个进程正在写数据目录导致的瞬时失败，属于可重试的占用问题。
- `locked`：对应原生 OS error 33（`ERROR_LOCK_VIOLATION`）——open 成功但读取第 1 个字节就失败。此时**不应**把整个文件类从快照里摘掉，而是跳过这一个文件、在 manifest 中记为 `backup_complete=false`，由调用方提示用户。

**`GuardError` 的工厂方法**

- `preflight(message)` → `NonSqlite`
- `sqlite(message)` → `Sqlite`
- `skipped(message)` → `SkipRepair`
- `with_class(message, repair_class)` → 通用构造
- `locked(message)` → 特化为 `SkipRepair` + `locked=true`
- `is_file_lock_violation(error)` → 判定原生 error 33

**预检全流程**

```mermaid
flowchart TD
    Start(["开始"]) --> Collect["Collect：扫描源文件集合"]
    Collect --> Fingerprint["Fingerprint：采集 SHA256 指纹"]
    Fingerprint --> ColdBackup["ColdBackup：复制到独立目录"]
    ColdBackup --> VerifyBackup["VerifyBackup：逐字节比对副本与源"]
    VerifyBackup --> SqliteCheck["SqliteCheck：对每个 .db 跑 PRAGMA 检测"]
    SqliteCheck --> SourceValidation["SourceValidation：JSON 能否被正常解析"]
    SourceValidation --> RepairL1{"是否需要 L1 修复"}
    RepairL1 -->|"是"| L1["L1：轻量修复（如补全列、重建索引）"]
    RepairL1 -->|"否"| RepairL2
    L1 --> RepairL2{"是否需要 L2 修复"}
    RepairL2 -->|"是"| L2["L2：中度修复（数据规整/去重）"]
    RepairL2 -->|"否"| RepairL3
    L2 --> RepairL3{"是否需要 L3 修复"}
    RepairL3 -->|"是"| L3["L3：重度修复（重建表、丢弃垃圾行）"]
    RepairL3 -->|"否"| ReusedBackup
    L3 --> ReusedBackup{"是否需要复用上次备份"}
    ReusedBackup -->|"是"| UsePrev["UsePrev：复用之前的备份"]
    ReusedBackup -->|"否"| Complete
    UsePrev --> Complete["Complete：标记预检完成"]
    Complete --> End(["结束"])
    L1 --> End
    L2 --> End
    L3 --> End
```

**图表来源**
- [upgrade_guard.rs:20-140](file://core/src/persistence/upgrade_guard.rs#L20-L140)

**`UPGRADE_GUARD_READ_ONLY` 对 `write_json_atomic` 的作用**

`write_json_atomic()` 在写入前调用 `upgrade_guard::write_permit()`。当预检未通过时，`write_permit()` 会拒绝获取许可，返回的 `Err` 被包装为 `std::io::ErrorKind::PermissionDenied`。这一设计保证了：**即使 seed/save 分支各自忘记跳过写入，也会被这个门挡住**，从而避免在数据已经损坏的情况下进一步写坏。

**章节来源**
- [upgrade_guard.rs:1-200](file://core/src/persistence/upgrade_guard.rs#L1-L200)

### safe_mode.rs：S10 隔离语义

S10 的目标是「**绝不读用户数据**」地启动一次，用于回答「到底是配置问题还是程序问题」。

| 常量 | 值 | 说明 |
| --- | --- | --- |
| `MARKER_FILE` | `"SAFE_MODE"` | 一次性目录中的标记文件 |
| `ENV_CONFIG_DIR` | `MARGUERITE_CONFIG_DIR` | 配置目录环境变量 |
| `ENV_DATA_DIR` | `MARGUERITE_DATA_DIR` | 数据目录环境变量 |
| `ENV_SIDECAR_LOG_DIR` | `MARGUERITE_SIDECAR_LOG_DIR` | 侧车日志目录环境变量 |

**三目录一起换根的原因**

只隔离其中之一是不够的：

- `config_dir()`（可被 `MARGUERITE_CONFIG_DIR` 覆盖）：存放 `config.yaml` / `.env` / `models.json` / `sessions.db`。
- `data_dir()`（可被 `MARGUERITE_DATA_DIR` 覆盖）：存放 `audit.db` / `credentials.json` / `gateway-token` / 各类 cache / `sidecar.json`。
- 侧车日志目录（`MARGUERITE_SIDECAR_LOG_DIR`）。

三者分别落在 `~/.marguerite` 与平台数据目录两处，**任何一个没盖住都会漏读用户数据**。

**目录布局**

`root_under(base, stamp_ms, pid)` 生成 `<base>/marguerite-safe-<时间戳>-<pid>`，带 pid 与时间戳以保证**可并存**：同一台机器上多个 Safe Mode 实例互不覆盖。纯函数设计便于单测（base 可传 `std::env::temp_dir()`）。

`SafeModePaths` 暴露 `config_dir()`、`data_dir()`、`log_dir()`、`marker()` 四个路径构造器。

**API 调用约束**

- `prepare(root)`：创建三个目录 + 写标记，**不触碰环境变量**，便于单测。
- `apply_env(paths)`：用 `std::env::set_var` 写入三个目录。**必须在任何 `Config` 读取之前调用**，因为一旦 `Config::load()` 先跑过，用户 `config.yaml` 就已经被读进来了。
- `activate_under(base, stamp_ms, pid)`：一步到位（建目录 + 写标记 + 注入环境变量）。
- `activate()`：生产入口，以系统临时目录 + 当前时间戳/pid 建立。
- `is_marked(root)`：供未来残留清理使用，**只认标记**，不按名字猜，避免误删用户同名目录。

**命令行识别**

`requested(args)` 只接受精确的 `"--safe"`，不接受 `--safe=1` 之类的变体，避免把用户随手写的参数误当成「启用隔离」而让人误以为数据被保护了。

**章节来源**
- [safe_mode.rs:1-140](file://core/src/persistence/safe_mode.rs#L1-L140)
- [safe_mode.rs:140-190](file://core/src/persistence/safe_mode.rs#L140-L190)

## 架构总览

```mermaid
graph TB
    subgraph "启动期"
        CFG["Config::load()"]
        SM["Safe Mode activate()"]
        UG["UpgradeGuard::preflight()"]
    end

    subgraph "运行时"
        SQ["apply_sqlite_write_pragmas()<br/>WAL + synchronous + busy_timeout"]
        AJ["write_json_atomic()<br/>.tmp + rename"]
        TQ["TaskQueue<br/>并发消费"]
        SES["Session / MessagesSearchHit / TurnAttempt"]
    end

    subgraph "Python 侧"
        MYOYO["yoyo 迁移引擎"]
        VMIG["V001..V032 迁移脚本"]
    end

    subgraph "介质"
        DB[("SQLite sessions.db / audit.db")]
        JSN[("config.yaml / JSON 台账")]
    end

    SM --> CFG
    CFG --> UG
    UG --> SQ
    UG --> AJ
    SQ --> DB
    TQ --> DB
    SES --> DB
    MYOYO --> VMIG
    VMIG --> DB
    AJ --> JSN
```

**图表来源**
- [mod.rs:60-110](file://core/src/persistence/mod.rs#L60-L110)
- [safe_mode.rs:100-140](file://core/src/persistence/safe_mode.rs#L100-L140)
- [upgrade_guard.rs:20-140](file://core/src/persistence/upgrade_guard.rs#L20-L140)

## 详细组件分析

### WAL 与同步模式的性能取舍

`apply_sqlite_write_pragmas()` 的组合体现了「把该保的性能保住、不该省的安全绝对不省」的分层策略。

| 选项 | 默认值 | 性能影响 | 安全性影响 | 适用场景 |
| --- | --- | --- | --- | --- |
| `journal_mode` | `DELETE` → 强制 `WAL` | 删除每条语句建/删 journal 文件的大头开销 | WAL 本身不降低 durability，只是换了日志组织方式 | 全部数据库（新库一律走这里） |
| `synchronous` | `FULL` → 普通账本改 `NORMAL` | 大幅减少 fsync 次数 | `NORMAL` 在断电时可能丢失最后一条提交记录 | 普通账本（usage / sessions / tool-ledger 等） |
| `synchronous` | `FULL`（审计库保持） | fsync 全部落盘 | 掉电不丢审计记录 | 审计库 |
| `busy_timeout` | 0 → 强制 `30s`（可 env 覆盖） | 把排队等待还给 SQLite，避免 `SQLITE_BUSY` 抛错 | 提升可用性，不改变事务语义 | 全部数据库 |

**为什么 5s 不够**：`usage/mod.rs` 注释记载 init 有 5+ 个入口并发建表，没有 timeout 时直接 `SQLITE_BUSY` ⇒ `UsageLedger::new` 失败 ⇒ 进程内所有用量记录静默变成 no-op。

**真实对比**：仓库内 `automation/long_running.rs` 的注释记着「8279 条后全量重写实测 49.5 s，同库同数据改 WAL/NORMAL 仅 0.22 s」。

**Windows 陷阱**：同目录的 `-wal/-shm` 被别的进程持有时，`PRAGMA journal_mode=WAL` **静默返回原模式且不报错**。因此必须读取返回值而非只看 execute 是否成功，并把实际模式暴露到 `system.health`（W7）以便观测。

**章节来源**
- [mod.rs:60-110](file://core/src/persistence/mod.rs#L60-L110)
- [mod.rs:110-180](file://core/src/persistence/mod.rs#L110-L180)

### 损坏数据时的诊断与恢复路径

```mermaid
flowchart TD
    Boot(["引擎启动"]) --> Preflight["预检：指纹→冷备→验证→SQLite 检查→源校验"]
    Preflight --> Ok{"全部通过？"}
    Ok -->|"是"| Run["正常运行"]
    Ok -->|"否"| Mark["写入 PREFLIGHT_FAILED 与 READ_ONLY 标记"]
    Mark --> Guard["write_json_atomic 被 write_permit 拒绝"]
    Guard --> Diag["导出诊断包（S6/S9）"]
    Diag --> Safe["以 --safe 进入 S10 隔离模式"]
    Safe --> Decide{"确认是配置问题？"}
    Decide -->|"是"| Rollback["S9 回滚到好状态"]
    Decide -->|"否"| Inspect["检查 data/logs 三目录"]
    Inspect --> Repair["根据 RecoveryInfo 决定是否修复"]
    Repair --> Run
    Rollback --> Run
```

**图表来源**
- [upgrade_guard.rs:100-200](file://core/src/persistence/upgrade_guard.rs#L100-L200)
- [safe_mode.rs:80-140](file://core/src/persistence/safe_mode.rs#L80-L140)

**步骤拆解**

1. **预检收集指纹**：`PreflightStage::Collect` → `Fingerprint`，对源文件计算 SHA256。
2. **冷备**：复制到独立目录；`COLD_BACKUP_REASON` 明确告知这是冷备而非 Online Backup API，外部持续写入会导致预检失败关闭。
3. **验证备份**：`VerifyBackup` 逐字节比对副本与源，产出 `RecoveryInfo.backup_verified`。
4. **SQLite 检查**：`SqliteCheck` 对每个 `.db` 做 PRAGMA 探测。
5. **源校验**：`SourceValidation` 判断 JSON 能否被正常解析，产出 `RecoveryInfo.source_valid`。
6. **三类修复**：`RepairL1` / `RepairL2` / `RepairL3`，每一步记录 `RepairOutcome`（`rows_before` / `rows_after` / `verified`）。
7. **完成**：`Complete`，若不需要自行备份则可能 `ReusedBackup` 复用上次备份。
8. **写闸门生效**：`UPGRADE_GUARD_READ_ONLY` 标记使 `write_json_atomic()` 拿不到许可，后续所有 JSON 落盘以 `PermissionDenied` 失败，从而阻止「越修越坏」。

**S9 / S10 分工**：S9 负责「回滚到某个好状态」，S10 负责「用一个干净环境起一次」。两者互补：用户可以先 Safe Mode 起来把诊断包导出来（S6），再决定要不要回滚。

**章节来源**
- [upgrade_guard.rs:1-200](file://core/src/persistence/upgrade_guard.rs#L1-L200)
- [safe_mode.rs:1-80](file://core/src/persistence/safe_mode.rs#L1-L80)

### 表结构与字段一览（迁移侧）

**sessions 系列表（来自 V001）**

| 表名 | 字段 | 类型 | 约束 |
| --- | --- | --- | --- |
| `sessions` | `schema_version` | `INTEGER NOT NULL DEFAULT 1` | 列级默认 |
| `transcript_entries` | `schema_version` | `INTEGER NOT NULL DEFAULT 1` | 列级默认 |
| `session_summaries` | `schema_version` | `INTEGER NOT NULL DEFAULT 1` | 列级默认 |

**meta_launch_discard_tombstones（V032）**

| 字段 | 类型 | 约束 |
| --- | --- | --- |
| `session_key` | `TEXT` | `NOT NULL` |
| `client_request_id` | `TEXT` | `NOT NULL` |
| `created_at` | `INTEGER` | `NOT NULL` |
| `expires_at` | `INTEGER` | `NOT NULL` |
| `schema_version` | `INTEGER` | `NOT NULL DEFAULT 1` |
| 主键 | `(session_key, client_request_id)` | 复合主键 |
| 索引 | `idx_meta_launch_discard_tombstones_expiry` | 建于 `(expires_at, created_at)` |

**sandbox_tokens（V029）**

| 字段 | 类型 | 约束 |
| --- | --- | --- |
| `public_id` | `TEXT` | `PRIMARY KEY` |
| `token_version` | `INTEGER` | `NOT NULL` |
| `name` | `TEXT` | `NOT NULL` |
| `secret_digest` | `BLOB` | `NOT NULL` |
| `roles_json` | `TEXT` | `NOT NULL` |
| `scopes_json` | `TEXT` | `NOT NULL` |
| `capabilities_json` | `TEXT` | `NOT NULL` |
| `source_kind` | `TEXT` | `NOT NULL` |
| `created_at` | `INTEGER` | `NOT NULL` |
| `last_used_at` | `INTEGER` | 可空 |
| `last_peer` | `TEXT` | 可空 |
| `revoked_at` | `INTEGER` | 可空 |
| 索引 | `idx_sandbox_tokens_active` | 建于 `(revoked_at, created_at)` |

**sandbox_policy（V029）**

| 字段 | 类型 | 约束 |
| --- | --- | --- |
| `singleton_id` | `INTEGER` | `PRIMARY KEY CHECK (singleton_id = 1)` |
| `policy_version` | `INTEGER` | `NOT NULL` |
| `policy_json` | `TEXT` | `NOT NULL` |
| `updated_at` | `INTEGER` | `NOT NULL` |

**sandbox_execution_preferences（V029）**

| 字段 | 类型 | 约束 |
| --- | --- | --- |
| `client_id` | `TEXT` | `PRIMARY KEY` |
| `desired_mode` | `TEXT` | `NOT NULL CHECK (desired_mode IN ('safe', 'full'))` |
| `updated_at` | `INTEGER` | `NOT NULL` |

### 迁移脚本书写约定与幂等要求

**命名规范**

- 文件名形如 `VNNN__name.py`，`NNN` 为三位数字，递增顺序即为迁移执行顺序。
- `V001__initial_schema.py` 到 `V032__meta_launch_discard_tombstones.py`，共 32 个脚本。

**结构约定**

- 模块顶层声明 `__depends__: set[str]`，声明前置依赖（例如 `V032` 依赖 `V031`）。
- 定义 `TABLE` / `INDEX` 常量或 `CREATE_TABLE` / `CREATE_EXPIRY_INDEX` 字符串常量。
- 提供 `apply_step(conn)` 与 `rollback_step(conn)`，或通过 `step(ddl, rollback_ddl)` 注册成 `steps` 列表。
- `apply_step` 中必须做 `_table_exists` 检查，对新库走 CREATE，对老库走 ADD COLUMN 或 IF NOT EXISTS，保证**幂等**。
- `rollback_step` 应反向 DROP INDEX / DROP TABLE，支持回滚。

**幂等要求清单**

1. **新库无副作用**：`V001` 中若表不存在直接 `continue`，交给 `SessionStorage.connect()` 的 CREATE TABLE（已自带 `schema_version`）。
2. **列增量添加**：`V001` 中对已有表用 `ALTER TABLE ... ADD COLUMN`，且再次执行时因列已存在而跳过。
3. **IF NOT EXISTS**：`V032` 用 `CREATE TABLE IF NOT EXISTS` 配合 `CREATE INDEX IF NOT EXISTS`，因为运行期 schema 初始化可能在此迁移之前就已创建兼容表。
4. **rollback 对称**：`V032` 的 `DROP INDEX IF EXISTS` + `DROP TABLE IF EXISTS` 确保回滚路径可用。

**关键变更类型速查**

| 编号 | 主题 | 变更类型 |
| --- | --- | --- |
| V001 | initial_schema | 为 `sessions`/`transcript_entries`/`session_summaries` 添加 `schema_version` 列 |
| V002 | scheduler_session_fields | 调度器会话字段 |
| V003 | heartbeat_ticks | 心跳刻度 |
| V004 | memory_schema_version | 记忆库 schema 版本 |
| V005 | agent_tasks | Agent 任务表 |
| V006 | scheduler_reservations | 调度预约 |
| V007 | session_cost_source_rollup | 会话成本源汇总 |
| V008 | scheduler_job_tool_policy | 调度 Job 工具策略 |
| V009 | transcript_reasoning_content | 对话推理内容 |
| V010 | meta_skill_runs / transcript_turn_usage | 元技能运行 & 对话轮次用量 |
| V011–V016 | meta_skill_run_* 系列 | 元技能运行相关字段演进 |
| V017 | router_decisions | 路由决策 |
| V018 | router_decisions_ts_index | 路由决策时间戳索引 |
| V019 | turn_errors | 回合错误 |
| V020 | turn_ingress_receipts | 回合入站收据 |
| V021 | usage_ledger | 用量台账 |
| V022 | telemetry_daily_usage | 遥测日用量 |
| V023 | router_deployment_telemetry | 路由器部署遥测 |
| V024 | usage_native_billing_receipts | 用量原生计费收据 |
| V025 | session_collaboration_state | 会话协作状态 |
| V026 | plan_revisions | 计划修订 |
| V027 | plan_runs | 计划执行 |
| V028 | project_workspaces | 项目工作区 |
| V029 | sandbox_policy_tokens | 沙箱策略令牌与策略表 |
| V030 | meta_control_intents | 元控制意图 |
| V031 | meta_launch_drafts | 元启动草稿 |
| V032 | meta_launch_discard_tombstones | 终端、内容为空的取消标记 |

**新增迁移的书写约定**

1. 文件名遵守 `VNNN__xxx.py`，序号必须大于当前最大值。
2. `__depends__` 声明所有直接前置依赖（建议显式声明，不要留空集除非真的无依赖）。
3. 使用 `_table_exists` 守卫 CREATE / ALTER，保证重复执行幂等。
4. `apply_step` 只做「向前」的动作，`rollback_step` 做对应「向后」的动作。
5. 所有文本型字段若可空必须有 `DEFAULT` 或 `NOT NULL DEFAULT`。
6. 新增索引务必带 `IF NOT EXISTS`，防止运行期初始化与迁移顺序交错导致重复。

**章节来源**
- [V001__initial_schema.py:1-59](file://pyengine/migrations/V001__initial_schema.py#L1-L59)
- [V029__sandbox_policy_tokens.py:1-54](file://pyengine/migrations/V029__sandbox_policy_tokens.py#L1-L54)
- [V032__meta_launch_discard_tombstones.py:1-59](file://pyengine/migrations/V032__meta_launch_discard_tombstones.py#L1-L59)

## 依赖关系分析

```mermaid
graph LR
    MOD["persistence::mod"] --> CFG["config"]
    MOD --> SES["session"]
    MOD --> TQ["task_queue"]
    MOD --> UG["upgrade_guard"]
    MOD --> SM["safe_mode"]

    WRITE_JSON["write_json_atomic"] --> UG_GUARD["upgrade_guard::write_permit"]

    UG --> SHA["sha2::Sha256"]
    UG --> SERDE["serde Serialize/Deserialize"]

    SES --> RUSQL["rusqlite"]
    TQ --> RUSQL
    TQ --> TOKIO["tokio Mutex"]
    TQ --> CHRONO["chrono Utc"]
    TQ --> UUID["uuid"]

    V001 --> Yoyo["yoyo step"]
    V032 --> Yoyo
```

**图表来源**
- [mod.rs:1-60](file://core/src/persistence/mod.rs#L1-L60)
- [task_queue.rs:1-25](file://core/src/persistence/task_queue.rs#L1-L25)
- [upgrade_guard.rs:1-20](file://core/src/persistence/upgrade_guard.rs#L1-L20)
- [V001__initial_schema.py:1-20](file://pyengine/migrations/V001__initial_schema.py#L1-L20)

**依赖要点**

- **Rust 内部耦合**：`mod.rs` 是所有子模块的统一入口，并通过 `pub use task_queue::{Task, TaskHandler, TaskQueue, TaskStatus}` 向上暴露任务队列类型，形成「子模块自治、入口聚合」的结构。
- **写闸门依赖**：`write_json_atomic()` 依赖 `upgrade_guard::write_permit()`，这是唯一能阻断 JSON 落盘的点，因此权限错误一定会冒泡而不是静吞。
- **Python 迁移依赖**：`V032__meta_launch_discard_tombstones.py` 通过 `__depends__` 依赖 `V031__meta_launch_drafts`，体现严格的顺序约束。
- **跨语言一致性**：Rust 的 `SESSION_INFO_COLUMNS` 列序契约与 Python 的 `schema_version` 列共同约束 `sessions` 表结构，两侧必须同步演进。

## 性能考虑

- **WAL 替代 DELETE 模式**：`automation/long_running.rs` 实证显示 8279 条记录在全量重写下 49.5 秒，改为 WAL/NORMAL 后仅 0.22 秒，差距超过百倍。这解释了为何「点了发送没反应」的典型用户反馈背后往往是 WAL 未生效。
- **synchronous=NORMAL 的权衡**：审计库坚持 `synchronous=FULL`，说明「最后一条已提交记录不能为省写入而冒掉电丢失」是安全属性，不是性能参数。
- **busy_timeout 从 5s 提升到 30s**：解决 init 阶段 5+ 入口并发建表的 `SQLITE_BUSY` 问题，避免 `UsageLedger::new` 失败后用量记录整体变 no-op。
- **env 只读一次**：`sqlite_busy_timeout()` 用 `OnceLock` 缓存解析结果，避免每次建连接都读环境变量。
- **JSON 原子写开销**：`rename` 在同一文件系统内是原子的，但跨设备时会退化到直写；`sync_all()` 带来少量额外 I/O，换取掉电一致性。
- **Safe Mode 不产生额外 I/O**：`activate_under()` 只在启动初调用，不涉及用户数据读写。
- **预检的可观测量**：`PreflightProgress` 携带 `completed_files` / `completed_bytes` / `elapsed_ms`，便于 GUI 展示进度与耗时。

## 故障排查指南

### 常见问题定位

| 现象 | 可能原因 | 排查手段 |
| --- | --- | --- |
| 用量统计全为零 | `init` 阶段并发建表触达 `SQLITE_BUSY`，`UsageLedger::new` 失败 | 查看 `sqlite_busy_timeout()` 是否解析到非零值；检查 `MARGUERITE_SQLITE_BUSY_TIMEOUT_MS` |
| 写入明显放大 | WAL 未生效（Windows 上 `-wal/-shm` 被占用） | 调用 `sqlite_journal_mode()` 读回实际模式；观察 `system.health` |
| JSON 台账为空 | 父目录不存在时 `write_json_atomic` 被 `let _ =` 吞错 | 检查是否发生过 `NotFound` 失败；确认 `create_dir_all` 分支触发 |
| 半截文件 | 进程崩溃时 `std::fs::write` 的截断语义 | 改用 `write_json_atomic()`，其 `.tmp` + `rename` 语义保证无中间态 |
| 启动即只读 | 预检失败，`PREFLIGHT_FAILED` 与 `READ_ONLY` 已被写入 | 查看 `RecoveryInfo` 中的 `source_valid` / `backup_verified` / `repair_status` |
| Safe Mode 未按预期隔离 | 参数写成 `--safe=1` | `requested()` 只接受精确 `--safe` |

### 恢复路径

1. **先看预检结果**：`PreFlightProgress.stage` 指示走到哪一步失败；`RecoveryInfo.repair_status` 指示修复是否已尝试、是否成功。
2. **区分可重试与真正损坏**：`GuardError.contended` 表示是其它进程占用的瞬时问题，可重试；`GuardError.locked` 表示单个文件被字节锁占用，应跳过该文件并把 manifest 标记为不完整。
3. **用 S10 隔离诊断**：`--safe` 启动后通过 `MARGUERITE_CONFIG_DIR` / `MARGUERITE_DATA_DIR` / `MARGUERITE_SIDECAR_LOG_DIR` 三条链路拿到干净环境，导出诊断包。
4. **用 S9 回滚**：在确认数据来源后回滚到上一次好状态。
5. **必要时手动修复**：`RepairL1/L2/L3` 对应从轻到重的修复策略，可在受控环境下手工复现对应的 DDL/数据操作。

**章节来源**
- [mod.rs:60-110](file://core/src/persistence/mod.rs#L60-L110)
- [upgrade_guard.rs:100-200](file://core/src/persistence/upgrade_guard.rs#L100-L200)
- [safe_mode.rs:40-140](file://core/src/persistence/safe_mode.rs#L40-L140)

## 结论

Marguerite 的持久化层以「分层防护」为核心思想：

- **最底层**：SQLite 连接级三件套（WAL + synchronous + busy_timeout）保证写入吞吐与并发可用性；`sqlite_journal_mode()` 提供只读可观测面，打破 Windows 上 WAL 静默回退的黑盒。
- **写入层**：`write_json_atomic()` 以 `.tmp` + `rename` 保证进程崩溃与掉电都不产生半截文件，并顺带补齐「父目录必定存在」这一容易遗漏的前置条件。
- **门槛层**：`upgrade_guard.rs` 用完整的预检流水（指纹 → 冷备 → 验证 → SQLite 检查 → 源校验 → 三级修复）在写数据之前就拦住损坏扩散，并用 `UPGRADE_GUARD_READ_ONLY` 让 `write_json_atomic()` 成为事实上的写闸门。
- **隔离层**：`safe_mode.rs` 用三个目录同时换根 + 标记文件 + 环境变量注入，在启动早期（`Config::load()` 之前）构建一个绝不读用户数据的环境。
- **结构层**：`config.rs` / `session.rs` / `task_queue.rs` 分别封装配置、会话与任务的状态机、列序契约与并发消费语义。
- **演进层**：`pyengine/migrations/` 用统一的 `VNNN__name.py` 命名与 `__depends__` 依赖链，把 32 步 DDL 变更纳入可重复、可回滚的版本化管理。

这套体系的关键在于：**每个边界都有明确的失效语义**——WAL 未生效有告警、busy_timeout 非法值有回落告警、预检失败有标记与只读闸门、Safe Mode 用标记文件保证不误删用户目录、迁移脚本靠 `_table_exists` 与 `IF NOT EXISTS` 保证幂等。这使得「看起来没问题但实际数据空洞」这类静默损坏能够被主动发现，而不是在用户点击发送后才暴露。