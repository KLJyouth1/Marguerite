# EDG 双存储实现：本地 SQLite 与服务端 PostgreSQL

> 日期：2026-11-06  
> 状态：**设计草案；SQLite DDL 已在独立内存库验证；本机无可用 PG 实例，PostgreSQL DDL 未执行；未做性能实测。**  
> 范围：线程私有库与个人库的 SQLite 真相源；组织库与社区库的 PostgreSQL 真相源；双 DDL、字段映射、同步与强制分享剥离。  
> 与前文关系：本文细化 [`01-edg-schema.md`](01-edg-schema.md) 的部署位置。组织/社区的本地 SQLite 文件**仅保留为可删除的离线只读快照**，不再是这些域的权威真相源；个人与线程数据不上传到社区库。

## 1. 权威边界

| 库域 | 权威存储 | `visibility` | 本地离线形态 | 允许写入方 |
|---|---|---|---|---|
| 线程私有 | 每线程独立 SQLite：`<config_dir>/edg/threads/<thread_id>.db` | `personal` | 本身就是真相源，断网可用 | 当前本机、当前用户、该 thread 的 writer |
| 个人 | SQLite：`<config_dir>/edg/personal/assets.db` | `personal` | 本身就是真相源，断网可用 | 当前本机、当前用户 |
| 组织 | 服务端 PostgreSQL，**每组织独立 schema** | `organization` | 经签名组织快照生成的只读 SQLite，可随时删除重建 | 该组织发布服务；普通成员不能直接写 base tables |
| 社区 | 服务端 PostgreSQL，**独立 community schema** | `public` | 经签名社区快照生成的只读 SQLite，可随时删除重建 | 社区审核/赛马发布服务 |

- 每组织 schema 与 community schema 会形成不同的物理表，不是在同一张 `edg_nodes` 里用一行 `domain` 区分。连接角色只获授权 schema 的权限，`search_path` 由受信连接工厂设置，禁止把用户输入拼接为 schema 名。
- 本地检索顺序扩展为 **thread → personal → organization → community**。只有前两个域是本地可写真相源；后两个域的本地副本只读，离线时明确标记“快照时间”，不作为服务端最新状态的假证明。
- 个人命中/未命中审计只写 thread/personal SQLite。组织/社区本地副本即使包含统计，也只是服务端公开统计投影，不接收个人运行回传。
- `thread_id` 是物理隔离键，不新增冻结 `visibility` 枚举值。线程私有资产 `visibility='personal'`，通过 `edg_libraries.domain='thread'` 与 `thread_id` 区分。

## 2. 方言与并发约定

| 事项 | SQLite | PostgreSQL 15+ | 设计选择 |
|---|---|---|---|
| JSON | `TEXT` + `json_valid(...) CHECK` | `JSONB` | 交换时统一 RFC 8785/JCS；PostgreSQL 不用 JSONB 包含查询替代精确 hash |
| 时间 | UTC Unix 毫秒 `INTEGER`，字段后缀 `_ms` | `TIMESTAMPTZ`，字段去掉 `_ms` | 导出统一毫秒；精度高于毫秒的 PG 值导出时向下取整并记录舍入口径 |
| 审计顺序号 | `INTEGER PRIMARY KEY AUTOINCREMENT` | `BIGINT GENERATED ALWAYS AS IDENTITY` | 另保留全局 `id TEXT`，跨库同步不以本地序列号为主键 |
| 布尔 | `INTEGER CHECK (x IN (0,1))` | `BOOLEAN` | 交换统一 true/false |
| 比例 | `REAL` | `DOUBLE PRECISION` | 都是 `[0,1]`，不是百分比整数 |
| 部分索引 | `CREATE INDEX IF NOT EXISTS ... WHERE ...` | 同语法 | 只索引 `raced_passed` 的精确候选 |
| 视图幂等 | `CREATE VIEW IF NOT EXISTS` | `CREATE OR REPLACE VIEW` | PostgreSQL 不支持 `CREATE VIEW IF NOT EXISTS` |
| 忽略冲突 | `INSERT OR IGNORE` | `INSERT ... ON CONFLICT DO NOTHING` | 不混用方言 |
| 外键 | 每连接 `PRAGMA foreign_keys=ON`；`ON DELETE RESTRICT` | 默认受约束；`ON DELETE RESTRICT` | 跨 schema/跨文件只保存逻辑 ref，不伪造跨库 FK |
| 写并发 | WAL；`busy_timeout=5000ms`；私域审计 `synchronous=FULL` | MVCC + 服务端 WAL；事务与连接池 | 不用 DDL 修改 PostgreSQL 全局 WAL/synchronous_commit；组织发布用库级 advisory lock |
| 快照发布 | 临时文件 + 原子替换 `CURRENT` | `pg_advisory_xact_lock(hashtext(library_id))` + 同事务版本行 | 任何一侧都不允许“半代资产”被查询 |

SQLite 仍复用 [`persistence/mod.rs:26-80`](../../../core/src/persistence/mod.rs#L26-L80) 的 WAL 检查与 busy timeout。PostgreSQL 的 WAL 是服务端机制，不等于 SQLite `PRAGMA journal_mode=WAL`；部署时分别验证，不写一个“两边 WAL 已开启”的笼统结论。

## 3. SQLite DDL：thread / personal 真相源

线程库与个人库分别执行同一套脚本。每个文件一个权威 `edg_libraries` 行；不在线程库中创建个人库表副本，也不用 `ATTACH` 跨文件查询。

```sql
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
BEGIN IMMEDIATE;

CREATE TABLE IF NOT EXISTS edg_libraries (
    id TEXT PRIMARY KEY,
    domain TEXT NOT NULL CHECK (domain IN ('thread', 'personal', 'organization', 'community')),
    owner_user_id TEXT NOT NULL,
    thread_id TEXT,
    org_id TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    CHECK ((domain = 'thread') = (thread_id IS NOT NULL)),
    CHECK ((domain = 'organization') = (org_id IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS edg_nodes (
    id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL REFERENCES edg_libraries(id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    tags TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags)),
    summary TEXT NOT NULL DEFAULT '',
    author TEXT NOT NULL,
    visibility TEXT NOT NULL CHECK (visibility IN ('personal', 'organization', 'public')),
    version TEXT NOT NULL,
    parent_id TEXT REFERENCES edg_nodes(id) ON DELETE RESTRICT,
    depends_on_plugins TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(depends_on_plugins)),
    guard_schema TEXT NOT NULL CHECK (json_valid(guard_schema)),
    verification_status TEXT NOT NULL DEFAULT 'unverified'
        CHECK (verification_status IN ('unverified', 'raced_passed', 'retired')),
    source_trace_ref TEXT,
    share_link TEXT,

    action_name TEXT NOT NULL,
    action_params_schema TEXT NOT NULL CHECK (json_valid(action_params_schema)),
    action_params TEXT CHECK (action_params IS NULL OR json_valid(action_params)),
    mandatory_steps TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(mandatory_steps)),
    verification_plan TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(verification_plan)),
    quality_metric TEXT CHECK (quality_metric IS NULL OR json_valid(quality_metric)),
    quality_baseline REAL CHECK (quality_baseline IS NULL OR quality_baseline BETWEEN 0 AND 1),
    params_schema_hash TEXT NOT NULL,
    action_params_hash TEXT,
    receipt_hash TEXT NOT NULL,
    pre_trace_hash TEXT NOT NULL,
    file_fingerprint TEXT NOT NULL CHECK (json_valid(file_fingerprint)),
    permission_tags TEXT NOT NULL CHECK (json_valid(permission_tags)),
    permission_hash TEXT NOT NULL,
    causal_dependencies TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(causal_dependencies)),
    tools_version TEXT NOT NULL,
    plugin_version TEXT NOT NULL,
    env_fingerprint TEXT NOT NULL CHECK (json_valid(env_fingerprint)),
    guard_hash TEXT NOT NULL,
    license TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    retired_at_ms INTEGER,
    retire_reason TEXT,

    UNIQUE (library_id, id),
    UNIQUE (library_id, author, name, version),
    CHECK ((action_params IS NULL) = (action_params_hash IS NULL)),
    CHECK ((verification_status = 'retired') = (retired_at_ms IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS idx_sqlite_edg_exact_active
ON edg_nodes(library_id, receipt_hash, pre_trace_hash, params_schema_hash, guard_hash)
WHERE verification_status = 'raced_passed';
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_permission
ON edg_nodes(library_id, permission_hash, verification_status);
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_parent ON edg_nodes(parent_id);

CREATE TABLE IF NOT EXISTS edg_node_dependencies (
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    depends_on_node_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    PRIMARY KEY (node_id, depends_on_node_id),
    UNIQUE (node_id, position),
    CHECK (node_id <> depends_on_node_id),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT,
    FOREIGN KEY (library_id, depends_on_node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS edg_asset_references (
    id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    referencing_asset_type TEXT NOT NULL
        CHECK (referencing_asset_type IN ('edg', 'case', 'skill', 'plugin', 'chain')),
    referencing_asset_id TEXT NOT NULL,
    referencing_asset_version TEXT NOT NULL,
    relation TEXT NOT NULL CHECK (relation IN ('depends_on', 'embeds', 'forked_from')),
    created_at_ms INTEGER NOT NULL,
    UNIQUE (node_id, referencing_asset_type, referencing_asset_id, referencing_asset_version, relation),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_references_target ON edg_asset_references(library_id, node_id);

CREATE TABLE IF NOT EXISTS edg_node_stats (
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    lookup_count INTEGER NOT NULL DEFAULT 0 CHECK (lookup_count >= 0),
    hit_count INTEGER NOT NULL DEFAULT 0 CHECK (hit_count >= 0),
    reuse_attempt_count INTEGER NOT NULL DEFAULT 0 CHECK (reuse_attempt_count >= 0),
    success_count INTEGER NOT NULL DEFAULT 0 CHECK (success_count >= 0),
    failure_count INTEGER NOT NULL DEFAULT 0 CHECK (failure_count >= 0),
    misuse_count INTEGER NOT NULL DEFAULT 0 CHECK (misuse_count >= 0),
    consecutive_misuse_count INTEGER NOT NULL DEFAULT 0 CHECK (consecutive_misuse_count >= 0),
    success_rate REAL NOT NULL DEFAULT 0 CHECK (success_rate BETWEEN 0 AND 1),
    misuse_rate REAL NOT NULL DEFAULT 0 CHECK (misuse_rate BETWEEN 0 AND 1),
    confidence_score REAL NOT NULL DEFAULT 0 CHECK (confidence_score BETWEEN 0 AND 1),
    output_quality_score REAL CHECK (output_quality_score IS NULL OR output_quality_score BETWEEN 0 AND 1),
    quality_sample_count INTEGER NOT NULL DEFAULT 0 CHECK (quality_sample_count >= 0),
    quality_paired_sample_count INTEGER NOT NULL DEFAULT 0 CHECK (quality_paired_sample_count >= 0),
    token_saved_est INTEGER NOT NULL DEFAULT 0,
    token_estimate_sample_count INTEGER NOT NULL DEFAULT 0 CHECK (token_estimate_sample_count >= 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    last_lookup_at_ms INTEGER,
    PRIMARY KEY (library_id, node_id),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS edg_reuse_audit (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    library_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    run_id TEXT,
    node_id TEXT,
    node_version TEXT,
    node_content_sha256 TEXT,
    snapshot_id TEXT,
    receipt_hash TEXT NOT NULL,
    pre_trace_hash TEXT,
    receipt_ref TEXT,
    permission_hash TEXT,
    guard_checks TEXT NOT NULL CHECK (json_valid(guard_checks)),
    decision TEXT NOT NULL CHECK (decision IN ('hit', 'miss', 'blocked', 'recommend')),
    reason_code TEXT NOT NULL,
    lookup_duration_ms INTEGER NOT NULL CHECK (lookup_duration_ms >= 0),
    guard_duration_ms INTEGER NOT NULL CHECK (guard_duration_ms >= 0),
    total_duration_ms INTEGER NOT NULL CHECK (total_duration_ms >= 0),
    plan_completeness_hash TEXT,
    verification_plan_hash TEXT,
    quality_metric TEXT CHECK (quality_metric IS NULL OR json_valid(quality_metric)),
    output_quality_score REAL CHECK (output_quality_score IS NULL OR output_quality_score BETWEEN 0 AND 1),
    previous_output_quality_score REAL CHECK (previous_output_quality_score IS NULL OR previous_output_quality_score BETWEEN 0 AND 1),
    quality_baseline REAL CHECK (quality_baseline IS NULL OR quality_baseline BETWEEN 0 AND 1),
    quality_paired INTEGER NOT NULL DEFAULT 0 CHECK (quality_paired IN (0, 1)),
    verification_passed INTEGER CHECK (verification_passed IN (0, 1)),
    benefit_eligible INTEGER NOT NULL DEFAULT 0 CHECK (benefit_eligible IN (0, 1)),
    regression_case INTEGER NOT NULL DEFAULT 0 CHECK (regression_case IN (0, 1)),
    token_saved_est INTEGER,
    token_estimate_basis TEXT NOT NULL
        CHECK (token_estimate_basis IN ('provider_usage', 'source_usage', 'heuristic', 'unavailable')),
    created_at_ms INTEGER NOT NULL,
    previous_record_hash TEXT,
    record_hash TEXT NOT NULL,
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT,
    CHECK (benefit_eligible = 0 OR (
        quality_paired = 1 AND COALESCE(verification_passed, 0) = 1 AND regression_case = 0
        AND output_quality_score IS NOT NULL AND quality_baseline IS NOT NULL
        AND output_quality_score >= quality_baseline
    ))
);
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_audit_task ON edg_reuse_audit(library_id, task_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_audit_receipt ON edg_reuse_audit(receipt_hash, pre_trace_hash);

CREATE TABLE IF NOT EXISTS edg_runs (
    run_id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    root_node_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'aborted')),
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER,
    actual_model_tokens INTEGER,
    baseline_model_tokens_est INTEGER,
    token_saved_est INTEGER,
    error_code TEXT,
    FOREIGN KEY (library_id, root_node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_runs_task ON edg_runs(library_id, task_id, started_at_ms);

CREATE TABLE IF NOT EXISTS edg_run_nodes (
    run_id TEXT NOT NULL REFERENCES edg_runs(run_id) ON DELETE RESTRICT,
    execution_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    parent_execution_id TEXT,
    execution_order INTEGER NOT NULL CHECK (execution_order >= 0),
    reused INTEGER NOT NULL CHECK (reused IN (0, 1)),
    result_status TEXT NOT NULL
        CHECK (result_status IN ('running', 'succeeded', 'failed', 'skipped', 'misused')),
    receipt_hash TEXT NOT NULL,
    pre_trace_hash TEXT NOT NULL,
    duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    PRIMARY KEY (run_id, execution_id),
    UNIQUE (run_id, execution_order),
    FOREIGN KEY (run_id, parent_execution_id)
        REFERENCES edg_run_nodes(run_id, execution_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS edg_race_receipts (
    proof_id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    race_run_ref TEXT NOT NULL,
    input_hash TEXT NOT NULL,
    expected_hash TEXT NOT NULL,
    actual_hash TEXT NOT NULL,
    passed INTEGER NOT NULL CHECK (passed IN (0, 1)),
    runner_version TEXT NOT NULL,
    proof_hash TEXT NOT NULL,
    signature TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_race_node ON edg_race_receipts(library_id, node_id, created_at_ms);

CREATE TABLE IF NOT EXISTS edg_regression_cases (
    id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    audit_id TEXT NOT NULL UNIQUE REFERENCES edg_reuse_audit(id) ON DELETE RESTRICT,
    regression_case INTEGER NOT NULL DEFAULT 1 CHECK (regression_case = 1),
    quality_metric TEXT NOT NULL CHECK (json_valid(quality_metric)),
    output_quality_score REAL NOT NULL CHECK (output_quality_score BETWEEN 0 AND 1),
    previous_output_quality_score REAL CHECK (previous_output_quality_score BETWEEN 0 AND 1),
    quality_baseline REAL NOT NULL CHECK (quality_baseline BETWEEN 0 AND 1),
    verification_plan TEXT NOT NULL CHECK (json_valid(verification_plan)),
    sample_ref TEXT NOT NULL,
    guard_tightening_status TEXT NOT NULL DEFAULT 'open'
        CHECK (guard_tightening_status IN ('open', 'tightened', 'verified')),
    created_at_ms INTEGER NOT NULL,
    CHECK (
        output_quality_score < quality_baseline
        OR (previous_output_quality_score IS NOT NULL
            AND output_quality_score < previous_output_quality_score)
    ),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_sqlite_edg_regression_node
ON edg_regression_cases(library_id, node_id, created_at_ms);

CREATE VIEW IF NOT EXISTS edg_assets AS
SELECT
    n.id, n.library_id, n.name, n.tags, n.summary, n.author, n.visibility, n.version,
    n.depends_on_plugins, n.guard_schema,
    n.quality_metric, n.quality_baseline, s.output_quality_score,
    COALESCE(s.success_rate, 0) AS success_rate,
    COALESCE(s.token_saved_est, 0) AS token_saved_est,
    n.verification_status, n.source_trace_ref, n.share_link,
    n.parent_id, n.action_name, n.action_params_schema, n.action_params,
    n.mandatory_steps, n.verification_plan,
    n.params_schema_hash, n.action_params_hash, n.receipt_hash, n.pre_trace_hash,
    n.file_fingerprint, n.permission_tags, n.permission_hash, n.causal_dependencies,
    n.tools_version, n.plugin_version, n.env_fingerprint, n.guard_hash,
    n.license, n.content_sha256, n.created_at_ms, n.updated_at_ms,
    n.retired_at_ms, n.retire_reason
FROM edg_nodes n
LEFT JOIN edg_node_stats s ON s.library_id = n.library_id AND s.node_id = n.id;

COMMIT;
```

## 4. PostgreSQL DDL：organization / community 真相源

在每个组织 schema 和 community schema 分别执行。执行角色是迁移 owner；运行时使用不同的最小权限角色。`BEGIN` 后 DDL 在 PostgreSQL 同一事务中生效。以下不使用 SQLite `PRAGMA`、`AUTOINCREMENT`、`INSERT OR IGNORE` 或 `CREATE VIEW IF NOT EXISTS`。

```sql
BEGIN;

CREATE TABLE IF NOT EXISTS edg_libraries (
    id TEXT PRIMARY KEY,
    domain TEXT NOT NULL CHECK (domain IN ('thread', 'personal', 'organization', 'community')),
    owner_user_id TEXT NOT NULL,
    thread_id TEXT,
    org_id TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((domain = 'thread') = (thread_id IS NOT NULL)),
    CHECK ((domain = 'organization') = (org_id IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS edg_nodes (
    id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL REFERENCES edg_libraries(id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (length(btrim(name)) > 0),
    tags JSONB NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(tags) = 'array'),
    summary TEXT NOT NULL DEFAULT '',
    author TEXT NOT NULL,
    visibility TEXT NOT NULL CHECK (visibility IN ('personal', 'organization', 'public')),
    version TEXT NOT NULL,
    parent_id TEXT REFERENCES edg_nodes(id) ON DELETE RESTRICT,
    depends_on_plugins JSONB NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(depends_on_plugins) = 'array'),
    guard_schema JSONB NOT NULL CHECK (jsonb_typeof(guard_schema) = 'object'),
    verification_status TEXT NOT NULL DEFAULT 'unverified'
        CHECK (verification_status IN ('unverified', 'raced_passed', 'retired')),
    source_trace_ref TEXT,
    share_link TEXT,

    action_name TEXT NOT NULL,
    action_params_schema JSONB NOT NULL CHECK (jsonb_typeof(action_params_schema) = 'object'),
    action_params JSONB CHECK (action_params IS NULL OR jsonb_typeof(action_params) = 'object'),
    mandatory_steps JSONB NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(mandatory_steps) = 'array'),
    verification_plan JSONB NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(verification_plan) = 'object'),
    quality_metric JSONB CHECK (quality_metric IS NULL OR jsonb_typeof(quality_metric) = 'object'),
    quality_baseline DOUBLE PRECISION CHECK (quality_baseline IS NULL OR quality_baseline BETWEEN 0 AND 1),
    params_schema_hash TEXT NOT NULL,
    action_params_hash TEXT,
    receipt_hash TEXT NOT NULL,
    pre_trace_hash TEXT NOT NULL,
    file_fingerprint JSONB NOT NULL CHECK (jsonb_typeof(file_fingerprint) = 'object'),
    permission_tags JSONB NOT NULL CHECK (jsonb_typeof(permission_tags) = 'array'),
    permission_hash TEXT NOT NULL,
    causal_dependencies JSONB NOT NULL DEFAULT '[]'::jsonb
        CHECK (jsonb_typeof(causal_dependencies) = 'array'),
    tools_version TEXT NOT NULL,
    plugin_version TEXT NOT NULL,
    env_fingerprint JSONB NOT NULL CHECK (jsonb_typeof(env_fingerprint) = 'object'),
    guard_hash TEXT NOT NULL,
    license TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    retired_at TIMESTAMPTZ,
    retire_reason TEXT,

    UNIQUE (library_id, id),
    UNIQUE (library_id, author, name, version),
    CHECK ((action_params IS NULL) = (action_params_hash IS NULL)),
    CHECK ((verification_status = 'retired') = (retired_at IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS idx_pg_edg_exact_active
ON edg_nodes(library_id, receipt_hash, pre_trace_hash, params_schema_hash, guard_hash)
WHERE verification_status = 'raced_passed';
CREATE INDEX IF NOT EXISTS idx_pg_edg_permission
ON edg_nodes(library_id, permission_hash, verification_status);
CREATE INDEX IF NOT EXISTS idx_pg_edg_parent ON edg_nodes(parent_id) WHERE parent_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_pg_edg_public_active
ON edg_nodes(receipt_hash, pre_trace_hash)
WHERE visibility = 'public' AND verification_status = 'raced_passed';

CREATE TABLE IF NOT EXISTS edg_node_dependencies (
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    depends_on_node_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position >= 0),
    PRIMARY KEY (node_id, depends_on_node_id),
    UNIQUE (node_id, position),
    CHECK (node_id <> depends_on_node_id),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT,
    FOREIGN KEY (library_id, depends_on_node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS edg_asset_references (
    id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    referencing_asset_type TEXT NOT NULL
        CHECK (referencing_asset_type IN ('edg', 'case', 'skill', 'plugin', 'chain')),
    referencing_asset_id TEXT NOT NULL,
    referencing_asset_version TEXT NOT NULL,
    relation TEXT NOT NULL CHECK (relation IN ('depends_on', 'embeds', 'forked_from')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (node_id, referencing_asset_type, referencing_asset_id, referencing_asset_version, relation),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_pg_edg_references_target ON edg_asset_references(library_id, node_id);

CREATE TABLE IF NOT EXISTS edg_node_stats (
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    lookup_count BIGINT NOT NULL DEFAULT 0 CHECK (lookup_count >= 0),
    hit_count BIGINT NOT NULL DEFAULT 0 CHECK (hit_count >= 0),
    reuse_attempt_count BIGINT NOT NULL DEFAULT 0 CHECK (reuse_attempt_count >= 0),
    success_count BIGINT NOT NULL DEFAULT 0 CHECK (success_count >= 0),
    failure_count BIGINT NOT NULL DEFAULT 0 CHECK (failure_count >= 0),
    misuse_count BIGINT NOT NULL DEFAULT 0 CHECK (misuse_count >= 0),
    consecutive_misuse_count BIGINT NOT NULL DEFAULT 0 CHECK (consecutive_misuse_count >= 0),
    success_rate DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (success_rate BETWEEN 0 AND 1),
    misuse_rate DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (misuse_rate BETWEEN 0 AND 1),
    confidence_score DOUBLE PRECISION NOT NULL DEFAULT 0 CHECK (confidence_score BETWEEN 0 AND 1),
    output_quality_score DOUBLE PRECISION CHECK (output_quality_score IS NULL OR output_quality_score BETWEEN 0 AND 1),
    quality_sample_count BIGINT NOT NULL DEFAULT 0 CHECK (quality_sample_count >= 0),
    quality_paired_sample_count BIGINT NOT NULL DEFAULT 0 CHECK (quality_paired_sample_count >= 0),
    token_saved_est BIGINT NOT NULL DEFAULT 0,
    token_estimate_sample_count BIGINT NOT NULL DEFAULT 0 CHECK (token_estimate_sample_count >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_lookup_at TIMESTAMPTZ,
    PRIMARY KEY (library_id, node_id),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS edg_reuse_audit (
    seq BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    library_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    run_id TEXT,
    node_id TEXT,
    node_version TEXT,
    node_content_sha256 TEXT,
    snapshot_id TEXT,
    receipt_hash TEXT NOT NULL,
    pre_trace_hash TEXT,
    receipt_ref TEXT,
    permission_hash TEXT,
    guard_checks JSONB NOT NULL CHECK (jsonb_typeof(guard_checks) = 'array'),
    decision TEXT NOT NULL CHECK (decision IN ('hit', 'miss', 'blocked', 'recommend')),
    reason_code TEXT NOT NULL,
    lookup_duration_ms BIGINT NOT NULL CHECK (lookup_duration_ms >= 0),
    guard_duration_ms BIGINT NOT NULL CHECK (guard_duration_ms >= 0),
    total_duration_ms BIGINT NOT NULL CHECK (total_duration_ms >= 0),
    plan_completeness_hash TEXT,
    verification_plan_hash TEXT,
    quality_metric JSONB CHECK (quality_metric IS NULL OR jsonb_typeof(quality_metric) = 'object'),
    output_quality_score DOUBLE PRECISION CHECK (output_quality_score IS NULL OR output_quality_score BETWEEN 0 AND 1),
    previous_output_quality_score DOUBLE PRECISION CHECK (previous_output_quality_score IS NULL OR previous_output_quality_score BETWEEN 0 AND 1),
    quality_baseline DOUBLE PRECISION CHECK (quality_baseline IS NULL OR quality_baseline BETWEEN 0 AND 1),
    quality_paired BOOLEAN NOT NULL DEFAULT false,
    verification_passed BOOLEAN,
    benefit_eligible BOOLEAN NOT NULL DEFAULT false,
    regression_case BOOLEAN NOT NULL DEFAULT false,
    token_saved_est BIGINT,
    token_estimate_basis TEXT NOT NULL
        CHECK (token_estimate_basis IN ('provider_usage', 'source_usage', 'heuristic', 'unavailable')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    previous_record_hash TEXT,
    record_hash TEXT NOT NULL,
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT,
    CHECK (NOT benefit_eligible OR (
        quality_paired AND verification_passed IS TRUE AND NOT regression_case
        AND output_quality_score IS NOT NULL AND quality_baseline IS NOT NULL
        AND output_quality_score >= quality_baseline
    ))
);
CREATE INDEX IF NOT EXISTS idx_pg_edg_audit_task ON edg_reuse_audit(library_id, task_id, created_at);
CREATE INDEX IF NOT EXISTS idx_pg_edg_audit_receipt ON edg_reuse_audit(receipt_hash, pre_trace_hash);
CREATE INDEX IF NOT EXISTS idx_pg_edg_audit_misuse
ON edg_reuse_audit(library_id, node_id, created_at)
WHERE decision = 'hit' AND reason_code = 'CONFIRMED_MISUSE';

CREATE TABLE IF NOT EXISTS edg_runs (
    run_id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    root_node_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'aborted')),
    started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    ended_at TIMESTAMPTZ,
    actual_model_tokens BIGINT,
    baseline_model_tokens_est BIGINT,
    token_saved_est BIGINT,
    error_code TEXT,
    FOREIGN KEY (library_id, root_node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_pg_edg_runs_task ON edg_runs(library_id, task_id, started_at);

CREATE TABLE IF NOT EXISTS edg_run_nodes (
    run_id TEXT NOT NULL REFERENCES edg_runs(run_id) ON DELETE RESTRICT,
    execution_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    parent_execution_id TEXT,
    execution_order INTEGER NOT NULL CHECK (execution_order >= 0),
    reused BOOLEAN NOT NULL,
    result_status TEXT NOT NULL
        CHECK (result_status IN ('running', 'succeeded', 'failed', 'skipped', 'misused')),
    receipt_hash TEXT NOT NULL,
    pre_trace_hash TEXT NOT NULL,
    duration_ms BIGINT CHECK (duration_ms IS NULL OR duration_ms >= 0),
    PRIMARY KEY (run_id, execution_id),
    UNIQUE (run_id, execution_order),
    FOREIGN KEY (run_id, parent_execution_id)
        REFERENCES edg_run_nodes(run_id, execution_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS edg_race_receipts (
    proof_id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    race_run_ref TEXT NOT NULL,
    input_hash TEXT NOT NULL,
    expected_hash TEXT NOT NULL,
    actual_hash TEXT NOT NULL,
    passed BOOLEAN NOT NULL,
    runner_version TEXT NOT NULL,
    proof_hash TEXT NOT NULL,
    signature TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_pg_edg_race_node ON edg_race_receipts(library_id, node_id, created_at);
CREATE INDEX IF NOT EXISTS idx_pg_edg_race_passed
ON edg_race_receipts(library_id, node_id, created_at) WHERE passed;

CREATE TABLE IF NOT EXISTS edg_regression_cases (
    id TEXT PRIMARY KEY,
    library_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    audit_id TEXT NOT NULL UNIQUE REFERENCES edg_reuse_audit(id) ON DELETE RESTRICT,
    regression_case BOOLEAN NOT NULL DEFAULT true CHECK (regression_case),
    quality_metric JSONB NOT NULL CHECK (jsonb_typeof(quality_metric) = 'object'),
    output_quality_score DOUBLE PRECISION NOT NULL CHECK (output_quality_score BETWEEN 0 AND 1),
    previous_output_quality_score DOUBLE PRECISION CHECK (previous_output_quality_score BETWEEN 0 AND 1),
    quality_baseline DOUBLE PRECISION NOT NULL CHECK (quality_baseline BETWEEN 0 AND 1),
    verification_plan JSONB NOT NULL CHECK (jsonb_typeof(verification_plan) = 'object'),
    sample_ref TEXT NOT NULL,
    guard_tightening_status TEXT NOT NULL DEFAULT 'open'
        CHECK (guard_tightening_status IN ('open', 'tightened', 'verified')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (
        output_quality_score < quality_baseline
        OR (previous_output_quality_score IS NOT NULL
            AND output_quality_score < previous_output_quality_score)
    ),
    FOREIGN KEY (library_id, node_id) REFERENCES edg_nodes(library_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_pg_edg_regression_node
ON edg_regression_cases(library_id, node_id, created_at);

CREATE OR REPLACE VIEW edg_assets AS
SELECT
    n.id, n.library_id, n.name, n.tags, n.summary, n.author, n.visibility, n.version,
    n.depends_on_plugins, n.guard_schema,
    n.quality_metric, n.quality_baseline, s.output_quality_score,
    COALESCE(s.success_rate, 0) AS success_rate,
    COALESCE(s.token_saved_est, 0) AS token_saved_est,
    n.verification_status, n.source_trace_ref, n.share_link,
    n.parent_id, n.action_name, n.action_params_schema, n.action_params,
    n.mandatory_steps, n.verification_plan,
    n.params_schema_hash, n.action_params_hash, n.receipt_hash, n.pre_trace_hash,
    n.file_fingerprint, n.permission_tags, n.permission_hash, n.causal_dependencies,
    n.tools_version, n.plugin_version, n.env_fingerprint, n.guard_hash,
    n.license, n.content_sha256, n.created_at, n.updated_at, n.retired_at, n.retire_reason
FROM edg_nodes n
LEFT JOIN edg_node_stats s ON s.library_id = n.library_id AND s.node_id = n.id;

COMMIT;
```

PostgreSQL 统计更新必须使用单事务并对 `(library_id,node_id)` 统计行 `SELECT ... FOR UPDATE` 或原子 `UPDATE ... SET count=count+1`，禁止“读计数 → 应用层加一 → 覆盖写回”。同一 library 的发布事务先取 `pg_advisory_xact_lock(hashtext(library_id))`；`hashtext` 只有 32 位，锁冲突只会串行化，不影响正确性。

## 5. 字段映射与迁移方向

方向定义：**本地→服务端**指私域资产经净化后发布到组织/社区；**服务端→本地**指验签快照下载；**双向**表示两种路径都有定义，但不等于原值双向复制；**仅本地**表示个人运行值不上传，即使 PostgreSQL 为服务端自身审计保留了同名列，也不跨域同步。

“重建”必须由白名单导出器完成。“仅本地”字段若进入上传包，默认按 `EDG_LOCAL_ONLY_FIELD` 拒绝；允许为 `null` 的字段必须显式携带 `null` 和原因码，不能用“字段消失”代替。

| 字段名 | SQLite 类型 | PostgreSQL 类型 | 方向 | 同步/转换规则与缺字段处理 |
|---|---|---|---|---|
| `id` | TEXT | TEXT | **双向** | 内容未变时沿用；净化改变内容时新建 ID，并在 `id_map` 记录 source/target，不能覆盖旧 ID |
| `library_id` | TEXT | TEXT | **双向** | 映射到目标物理库 ID；跨 schema 不建 FK，目标库不存在即 `EDG_LIBRARY_NOT_FOUND` |
| `name` | TEXT | TEXT | **双向** | 长度/控制字符扫描后保留 |
| `tags` | TEXT JSON | JSONB | **双向** | 白名单重建；未知嵌套键报错，不静默忽略 |
| `summary` | TEXT | TEXT | **双向** | 脱敏重建；原摘要不上传，改写值必须经预览确认 |
| `author` | TEXT | TEXT | **双向** | 本地作者映射为公开假名；`author_map` 缺失即拒绝 |
| `visibility` | TEXT | TEXT | **双向** | 上传显式改为 organization/public；下载按来源库映射，不能默认 public |
| `version` | TEXT | TEXT | **双向** | 内容不变可沿用；净化派生新版本并记录 parent/provenance |
| `parent_id` | TEXT NULL | TEXT NULL | **双向** | 同库保留；跨域无对应父节点时显式 `null + PARENT_REBASED`，不得静默丢关系 |
| `depends_on_plugins` | TEXT JSON | JSONB | **双向** | 白名单重建精确名称/版本；未知依赖报错 |
| `guard_schema` | TEXT JSON | JSONB | **双向** | 从允许算子重建并复算 hash；私有原列不上传，未知算子整包拒绝 |
| `success_rate` | REAL（视图取统计） | DOUBLE PRECISION（视图取统计） | **服务端→本地** | 仅下载服务端公开统计投影作展示；个人统计不上传，下载值不参与本地资格 |
| `token_saved_est` | INTEGER（视图取统计） | BIGINT（视图取统计） | **服务端→本地** | 仅下载带同口径质量对照的收益投影；个人审计不上传，无质量配对不得导出收益 |
| `verification_status` | TEXT | TEXT | **双向** | 上传强制 unverified；服务端赛马后由服务端→本地发布 raced_passed/retired |
| `source_trace_ref` | TEXT NULL | TEXT NULL | **双向** | 原私域 ref **仅本地**；上传替换为公开证明或 `null + PRIVATE_TRACE_REMOVED`，下载仅接收公开 ref |
| `share_link` | TEXT NULL | TEXT NULL | **服务端→本地** | 只能由服务端签发；本机链接不上传，缺失时不伪造 URL |
| `action_name` | TEXT | TEXT | **双向** | 工具白名单与版本核验后保留，未知动作拒绝 |
| `action_params_schema` | TEXT JSON | JSONB | **双向** | 结构校验并复算 schema hash；缺 schema 即 `EDG_MISSING_REQUIRED_FIELD` |
| `action_params` | TEXT JSON NULL | JSONB NULL | **双向（组织受控）；公共默认仅本地** | 默认不上传；仅组织且二次确认后净化重建，社区始终 `null + PRIVATE_PARAMS_REMOVED`；下载只接收验签且有权限的参数 |
| `mandatory_steps` | TEXT JSON | JSONB | **双向** | 强类型重建；缺失或任一步被删减即 `EDG_PLAN_FIELD_MISSING`，不随 token 优化删除 |
| `verification_plan` | TEXT JSON | JSONB | **双向** | 强类型重建且验证强度不下降；缺计划/弱步骤报错，禁止任意新 shell |
| `quality_metric` | TEXT JSON NULL | JSONB NULL | **双向** | 指标定义可同步，版本变化必须重赛；自动复用资产缺指标即拒绝 |
| `quality_baseline` | REAL NULL | DOUBLE PRECISION NULL | **服务端→本地** | 以服务端同计划原生赛马结果为公开基线；个人基线不上传，下载基线须能追溯验证计划 |
| `output_quality_score` | REAL NULL（视图取统计） | DOUBLE PRECISION NULL（视图取统计） | **服务端→本地** | 下载服务端实测分数作展示；个人分数不上传，低于基线仅推荐并留 regression_case |
| `previous_output_quality_score` | REAL NULL（审计/回退表） | DOUBLE PRECISION NULL（审计/回退表） | **仅本地** | 私域质量历史可能泄露任务表现与轨迹；PG 服务端自身事故值不往个人库回填 |
| `benefit_eligible` | INTEGER（审计） | BOOLEAN（审计） | **仅本地** | 属于个人运行审计，不能上传个人收益判定；服务端只在自身赛马域内独立计算 |
| `regression_case` | INTEGER（审计/回退表） | BOOLEAN（审计/回退表） | **仅本地** | 回退样本含私有任务、参数与质量事故；只用于私域收紧，不进入公共导出 |
| `params_schema_hash` | TEXT | TEXT | **双向** | 两侧各自重算并比对；缺失/不一致即 `EDG_HASH_MISMATCH`，不信任上传 hash |
| `action_params_hash` | TEXT NULL | TEXT NULL | **双向** | 有安全参数才重算；无参数必须 `null + PRIVATE_PARAMS_REMOVED`，不得直接省略字段 |
| `receipt_hash` | TEXT | TEXT | **双向** | 净化投影改变时重算并生成新版本；无法重算即拒绝 |
| `pre_trace_hash` | TEXT | TEXT | **双向** | 用公开可复现 fixture 重建；私域完整轨迹原值不上传，重建失败即拒绝 |
| `file_fingerprint` | TEXT JSON | JSONB | **双向** | 仅白名单相对路径和文件 hash；绝对路径/越界/symlink 报错，不能删字段后放行 |
| `permission_tags` | TEXT JSON | JSONB | **双向** | 由动作与当前策略重新推导，不能继承作者权限；推导失败即拒绝 |
| `permission_hash` | TEXT | TEXT | **双向** | 由净化 permission_tags 重算，缺失/不一致报错 |
| `causal_dependencies` | TEXT JSON | JSONB | **双向** | 与依赖边一起按 `id_map` 重建并查环；缺前置即 `EDG_DEPENDENCY_MISSING` |
| `tools_version` | TEXT | TEXT | **双向** | 精确版本同步；未知版本拒绝自动复用，不做 semver 近似 |
| `plugin_version` | TEXT | TEXT | **双向** | 精确版本同步；未知或缺失即拒绝 |
| `env_fingerprint` | TEXT JSON | JSONB | **双向** | 公开仅 workspace_relative；私有绝对路径只留本地，净化失败即拒绝 |
| `guard_hash` | TEXT | TEXT | **双向** | 净化后重算并比对，不能只复制 hash 而替换守卫内容 |
| `license` | TEXT | TEXT | **双向** | 用户明确选择；缺失/不兼容拒绝公开，不能默认继承仓库许可 |
| `content_sha256` | TEXT | TEXT | **双向** | 对最终规范化包重算；任何字段变化都生成新内容 hash |
| `created_at_ms` | INTEGER ms | `created_at TIMESTAMPTZ` | **双向** | 本地→PG 转 timestamptz，反向转 UTC ms；字段改名必须显式映射，转换失败报错 |
| `updated_at_ms` | INTEGER ms | `updated_at TIMESTAMPTZ` | **双向** | 同 created_at；不得让数据库默认 now() 无声替代源值，采用服务端新时间时记录 `SERVER_TIME_ASSIGNED` |
| `retired_at_ms` | INTEGER ms NULL | `retired_at TIMESTAMPTZ NULL` | **双向** | 显式时间转换；与 verification_status 的 NULL 一致性不符即拒绝 |
| `retire_reason` | TEXT NULL | TEXT NULL | **双向** | 脱敏后同步；原私有错误正文不上传，净化后为空必须显式 `null + PRIVATE_REASON_REMOVED` |

运行表的其他差异：`reused/passed/quality_paired/verification_passed/benefit_eligible/regression_case` 在 SQLite 为 0/1、PG 为 boolean；所有计数值 SQLite `INTEGER`、PG `BIGINT`；审计 `seq` 只是本库排序，跨库以 `id` 和 `record_hash` 为准。`duration_ms` 两侧都保持整数毫秒，不转时间戳。

### 5.1 用字段清单和显式拒绝拦住静默丢字段

每个上传/下载包必须携带 `schema_version`、逐字段 `fields`、`omissions` 和 `id_map`。下列只是结构示例，不是已生成的真实资产：

```json
{
  "schema_version": "harnessmm-edg-sync/v2",
  "asset_id": "target-node-id",
  "fields": {
    "mandatory_steps": {
      "presence": "required",
      "direction": "bidirectional",
      "type": "json_array"
    },
    "action_params": {
      "presence": "null",
      "direction": "local_to_server",
      "type": "json_object",
      "omission_reason": "PRIVATE_PARAMS_REMOVED"
    }
  },
  "omissions": [
    { "field": "source_trace_ref", "reason_code": "PRIVATE_TRACE_REMOVED" },
    { "field": "regression_case", "reason_code": "LOCAL_ONLY_QUALITY_INCIDENT" }
  ],
  "id_map": [
    { "source_id": "private-node-id", "target_id": "target-node-id" }
  ]
}
```

强制规则：

1. **未知字段必报错**：上传或下载出现 schema 未声明的列/JSON 键，返回 `EDG_UNKNOWN_FIELD`，整包拒绝；旧读取方不能忽略新字段。
2. **必需字段缺失必报错**：返回 `EDG_MISSING_REQUIRED_FIELD` 或 `EDG_FIELD_SET_MISMATCH`。可空字段也必须显式出现并为 `null`，缺失与 null 不等价。
3. **仅本地字段必报错**：`local_only` 字段若出现在上传包，返回 `EDG_LOCAL_ONLY_FIELD`；不得以空字符串、空对象或 hash 形式绕过。
4. **有意剥离必须登记**：允许的剥离写入 `omissions.field + reason_code`，不携带原值。`PRIVATE_PARAMS_REMOVED`、`PRIVATE_TRACE_REMOVED`、`PARENT_REBASED`、`SERVER_TIME_ASSIGNED` 是审计状态，不是静默兼容。
5. **类型/方向错误必报错**：JSON、boolean、时间或方向不符合清单时分别返回 `EDG_FIELD_TYPE_MISMATCH` / `EDG_FIELD_DIRECTION_DENIED`，不做隐式字符串转换。
6. **schema 漂移必报错**：SQLite 用 `pragma_table_info`，PostgreSQL 用 `information_schema.columns`，与同步 schema 的预期列集对账。除本文显式声明的 `_ms ↔ TIMESTAMPTZ` 命名映射外，SQLite 独有、PG 独有或反向缺失都中止同步。
7. **历史字段不得暗中消失**：`01-edg-schema.md` 的 `asset_domain` 到本文 `library_id` 必须由 `domain_map` 显式迁移；没有映射时返回 `EDG_SCHEMA_VERSION_MISMATCH`。`seq` 是各自数据库局部顺序号，只保证本库排序，跨库冲突不当主键处理。
8. **内容身份变化必须新建版本**：任何字段被重建、置 null、重映射或删除都会改变 `content_sha256`；同步后重新计算并生成新节点版本，不能沿用旧 hash 假装字段未变。

### 5.2 表级同步方向

| 表/结构 | 方向 | 边界 |
|---|---|---|
| `edg_libraries` | **双向** | 只同步经过域映射的 library/owner/org/thread 元数据；个人 owner 原标识不公开 |
| `edg_nodes` | **按 §5 逐字段** | 节点资产是主要同步对象，任何不对称都走字段清单校验 |
| `edg_node_dependencies` | **双向** | 只随对应资产按 `id_map` 重建；缺前置、跨私有域或成环即拒绝 |
| `edg_asset_references` | **双向** | 只同步公开可解析引用；私有 case/skill/plugin 引用必须显式省略并登记原因 |
| `edg_node_stats` | **服务端→本地（公开投影）；个人统计仅本地** | 下载值只展示，不参与本地资格；个人计数不上传，服务端只信自身赛马/授权聚合 |
| `edg_race_receipts` | **双向（仅公开证明）** | 只含公开 run ref、hash、签名与结果；私有 fixture、原始参数和完整赛马轨迹仅本地 |
| `edg_reuse_audit` | **仅本地（个人运行）；服务端自建域内证据** | 个人命中/未命中、任务引用与审计链不上传；服务端审计也不回填个人库 |
| `edg_runs` / `edg_run_nodes` | **仅本地（个人运行）** | task/run/execution 关联、状态与真实 token 用量属于私域运行证据 |
| `edg_regression_cases` | **仅本地** | 质量事故、sample_ref 和前后分数只用于私域收紧；公共派生版本重新赛马，不复制事故包 |

### 5.3 同名字段在不同表中的方向不能混用

| 字段/字段组 | 节点资产中的方向 | 个人审计/运行表中的方向 | 为什么 |
|---|---|---|---|
| `receipt_hash/pre_trace_hash/permission_hash` | 可双向，作为可复现资产契约并重新计算 | **仅本地**，作为当次任务证据 | 资产契约可公开，个人何时以何权限执行什么任务不可公开 |
| `quality_metric` | 可双向，属于指标定义 | **仅本地**，记录个人实际测量过程 | 定义可分享，个人测量轨迹不分享 |
| `output_quality_score` | 服务端→本地的公开实测投影 | **仅本地**，个人每次运行的实际分数 | 公共赛马分数和个人任务分数不是同一统计域 |
| `previous_output_quality_score/benefit_eligible/regression_case` | 不进入公共资产包 | **仅本地** | 个人质量历史、收益判定与事故样本均敏感 |
| `token_saved_est` | 服务端→本地且必须带质量对照 | **仅本地**，个人原始估算和 usage 不上传 | 防止个人成本泄露，也防止自报节省污染公共统计 |
| `task_id/run_id/receipt_ref/sample_ref/guard_checks` | 不属于公开节点字段 | **仅本地** | 可直接或间接定位个人会话、文件、错误与私有样本 |
| `created_at/updated_at/retired_at` | 双向，按 §5 显式改名和时区转换 | 运行记录时间仅本地 | 资产发布元数据与个人活动时间线不是同一语义 |

这套清单同时约束上传器和下载器：不能因 PostgreSQL 有同名 `JSONB` 列就默认接收，也不能因 SQLite 旧版本缺列就跳过。方向不清、字段缺失、字段额外或类型不一致都必须是显式失败。

## 6. 完整前置轨迹与文件指纹

`pre_trace_hash` 不是“最近一条消息 hash”，而是以下规范化数组的 SHA-256：

```text
[
  {
    "ordinal": 0,
    "logical_branch": "root 或派生分支的稳定逻辑哈希",
    "observation": {"producer": "user|tool|env", "content_sha256": "sha256:…"},
    "decision": {
      "node_content_sha256": "sha256:…",
      "action_name": "read_file",
      "params_schema_hash": "sha256:…",
      "action_params_hash": "sha256:…"
    },
    "result": {"status": "succeeded", "result_sha256": "sha256:…"},
    "tool_surface_sha256": "sha256:…",
    "skill_snapshot_sha256": "sha256:…"
  },
  ...
]
```

- ordinal 从 0 连续递增；缺一步、插入新证据、交换顺序、换分支、改一个参数或结果都改变完整前缀哈希。
- 私有线程可使用完整内部投影；公开导出必须用公开可复现 fixture 重新生成轨迹并重算，不得只删除几个字段后沿用旧 hash。
- `file_fingerprint` 采用 `{version, working_dir_mode, files:[{path,sha256}]}`。公开 `path` 只能是 `/` 分隔的相对路径；绝对路径、用户目录名、`..`、symlink 目标和未声明文件均拒绝。
- `permission_tags` 是有序最小能力数组，例如 `["tool:read_file:read","fs:workspace:read"]`。它不包含生成者拥有的其他权限，也不包含用户 ID；复用时由当前权限策略逐项判定是否满足。

## 6.1 计划完整性与质量收益

- `mandatory_steps` 与 `verification_plan` 进入节点内容 hash 和 `guard_schema.plan_completeness`。复用前比较当前任务计划：任一 mandatory step 或 verification step 缺失、定义 hash 不同、验证强度下降，均以 `PLAN_INCOMPLETE` miss；命中后这些步骤仍由原生执行链完整运行。
- `quality_baseline` 必须来自不复用 EDG 的原生执行，`output_quality_score` 必须来自相同 `quality_metric` 和验证计划的复用执行。质量样本不足 20 次（D）、分数或基线缺失、指标不一致、分数低于基线均只能推荐。
- `edg_reuse_audit` 同时保存质量配对、验证结果、分数、基线和 `benefit_eligible`。两侧 CHECK 均限制：只有验证通过、质量配对且未回退时才可计收益；`edg_node_stats.token_saved_est` 只汇总合格审计。
- `edg_regression_cases` 保存 `regression_case`、当前质量、`previous_output_quality_score`、原生基线、验证计划、私域样本引用和守卫收紧状态。跌破基线或低于上次复用分数均留样；只有跌破基线才强制仅推荐。回退样本用于创建更严格的新 `unverified` 版本，不得静默删除，也不得把原节点直接改回合格。
- 对外报表必须同时给出 token 估算、质量指标、基线、当前分数与质量样本数；只有 token 数字而没有质量对照时 `benefit_eligible=false`。

## 7. 强制分享剥离：白名单 + 物理 staging + 双侧校验

不能只靠开发者记得“别导出敏感字段”。采用四道强制边界：

1. **类型化导出器**：`PrivateEdgReader` 只能读取私库；`PublicPackageBuilder` 的输入不是原始节点，而是显式构造的 `ShareDraft`。它没有原始会话、绝对路径、凭证、审计或原始 `guard_schema` 字段，无法整行 `SELECT *` 后导出。
2. **独立 staging 文件**：构建器把净化包写到 `<config_dir>/edg/export-staging/<content_sha256>.json`。上传器只能读取 staging 目录，**没有个人/线程数据库路径与打开权限**。SQLite 没有角色权限，因此这里用文件边界而不是假设有 SQL ROLE。
3. **严格交换 Schema**：根与嵌套对象均 `additionalProperties=false`；`raw_messages/thinking/tool_output/credentials/env/absolute_path/task_id/session_key` 不在允许键集合。任何额外键、绝对路径、凭证模式或 `file://` 本机引用都使整包失败，不做“删一个键继续发”。
4. **服务端再验证**：PostgreSQL 导入服务只接收 staging JSON，重新计算所有 hash、权限标签和 `content_sha256`。初始状态强制 `unverified`；经隔离赛马与审核才写 `raced_passed`。上传者提供的成功率、token 节省和赛马状态不直接进权威统计。

### 7.1 出库列决策

| 数据 | 处理方式 | 强制机制 |
|---|---|---|
| `id/name/version/license`、净化后的 `tags/author` | 允许，经格式校验 | `ShareDraft` 必填字段与交换 Schema |
| `depends_on_plugins`、工具版本、参数 Schema | 允许，经精确版本与 schema 校验 | 白名单解析器重算 hash |
| `guard_schema`、依赖边、前置轨迹、文件指纹、权限标签 | **从公开 fixture 重建后允许** | 不使用原列复制；路径/算子/环/权限校验 |
| `mandatory_steps`、`verification_plan` | 仅从强类型白名单重建 | 每一步定义 hash 与计划完整性重算；禁止借导出删除验证项或加入任意 shell |
| `quality_metric/quality_baseline/output_quality_score` | 指标定义可导出；分数由服务端重赛重建 | 上传自报分数不可信；导出报表必须成对包含质量与 token 口径 |
| `regression_case` 与私域回退样本 | **不进入公共导出** | 仅用于私域守卫收紧；公开派生版本重新验证 |
| 具体 `action_params` | 默认丢弃；特殊资产二次确认后重建 | 默认 `NULL`；确认绑定新 `content_sha256` |
| `summary` | 脱敏重写或用户逐字确认 | 敏感扫描与预览确认 |
| `source_trace_ref/share_link` | 原值丢弃，服务端重新签发 | 上传 Schema 不接收私有 ref 字段 |
| `success_rate/token_saved_est/verification_status` | 不作为可信上传值 | 服务端统计从 0 样本开始，状态强制 unverified |
| 原始会话内容、thinking、原始工具输出 | **永不因 EDG 分享出库** | `PrivateEdgReader` 与 `ShareDraft` 类型上不存在这些字段 |
| 文件绝对路径、home 目录、symlink 目标 | **拒绝** | 路径解析器 + staging 扫描 + 服务端复核 |
| API key、token、cookies、credential ref、环境变量 | **拒绝** | 密钥扫描；不得以哈希或截断形式绕过 |
| session/task/run ID、receipt_ref、个人审计、本地统计明细 | **拒绝** | 上传 Schema 无对应键，staging 与私库物理分离 |

### 7.2 服务端读取与导出权限

- 组织 schema、community schema 各自使用不同数据库角色；普通 API 角色只获得所需表的最小权限，不能读取另一个 schema。
- 公开下载由独立 exporter 角色读取 `edg_assets` 视图与公开赛马表，不授予 `edg_reuse_audit`、`edg_runs`、`edg_run_nodes` 的权限。
- 对 community，base tables 只保存已经净化的公开包；原始上传 staging 有独立短期对象存储与访问策略，处理期满即删除，不与社区资产表混存。
- 组织导出到社区必须再走一次完整公共构建，不因“组织内可见”而直接改 `visibility='public'`。

## 8. 同步、离线与迁移边界

- **上传**：thread/personal → staging → 组织/社区；始终创建净化派生版本，原私域节点不变。
- **下载**：组织/社区签名快照 → 本地独立只读 SQLite。下载包要验证签名、快照根 hash、许可和依赖版本；离线命中必须显示所用快照 ID。
- **冲突**：本地个人版本与服务端同名版本不自动合并。以 `content_sha256` 判同，内容不同就是不同节点版本；不靠 last-write-wins 覆盖。
- **统计**：本地个人统计不上传。服务端组织/社区统计只来自服务端授权赛马或明确 opt-in 的聚合事件；离线下载统计快照不参与本地自动复用资格。
- **回滚**：服务端回滚快照仍合并后续安全 tombstone；本地只读副本可整体切回旧快照，但不能覆盖 thread/personal 真相源。
- **迁移**：脚本只新增当前 schema 的表/索引/视图，不读取或改写既有 `sessions.db`、`usage.db`、`memory.db`，不跨组织 schema 执行。本文未实际执行 PostgreSQL DDL；实施验收必须在隔离 PG 实例跑两次验证幂等，并验证不同组织角色互不可读。

### 8.1 本机 PostgreSQL 检测结论（2026-11-06）

本次实际检查了：PATH 中的 `psql/postgres/pg_ctl/docker/podman`、Windows PostgreSQL/Docker/Podman 服务、`127.0.0.1` 与其他本机地址的 5432/5433/15432 监听、常见 PostgreSQL/Docker/Podman 安装目录、相关进程以及 WSL 发行版。结果为：上述客户端与服务均未发现，相关端口无监听，常见目录无对应程序；WSL 命令存在，但没有可用发行版，`wsl --list --verbose` 返回安装用法并退出 1。

**结论：本机无可用 PG 实例，PostgreSQL DDL 未执行。**未创建临时库/schema，未连接外部 PG，也未为验证安装或拉取依赖。这里不是“检测到实例但缺凭据”，而是没有发现可连接的本地实例。

### 8.2 将来由谁在哪一步验证，以及什么条件算通过

责任人和时机：**HarnessMM 存储迁移的实施者，在存储迁移验收的“隔离 PostgreSQL schema 验证”步骤执行**，不是文档编写阶段，也不能由普通应用角色在真实组织/社区 schema 中试跑。环境只能是 PostgreSQL 15+ 的一次性容器、专用测试实例或明确隔离的临时 schema，并具备该 schema 的 DDL 权限。

执行顺序固定为：

1. 建立空的 `harnessmm_verify_<uuid>` schema，把连接 `search_path` 只指向该 schema；先确认 `current_schema()` 与目标一致，避免误写其他 schema。
2. 执行本文 §4 完整 DDL，再在同一 schema 原样执行第二次。两次都必须独立返回 `exit 0`，第二次用于验证幂等。
3. 核对 `edg_libraries/edg_nodes/edg_node_dependencies/edg_asset_references/edg_node_stats/edg_reuse_audit/edg_runs/edg_run_nodes/edg_race_receipts/edg_regression_cases` 十张表、`edg_assets` 视图及精确匹配部分索引均存在；再用 `information_schema.columns` 与 SQLite `pragma_table_info` 对账，除本文显式时间映射外任何缺失/额外字段都必须让同步校验失败。
4. 插入一条 `benefit_eligible=true` 且质量配对、验证通过、未回退、分数不低于基线的审计，必须成功。分别构造无质量配对、`verification_passed=NULL`、质量回退、低于基线四条同类记录，必须各自因 CHECK 失败且没有行落库。此步骤专门防止 SQL 三值逻辑把非法记录放行。
5. 建立两个组织测试 schema 与各自最小权限角色，验证跨组织读写均被拒绝；另验 community exporter 不能读取 `edg_reuse_audit/edg_runs/edg_run_nodes`。对代表性精确查询执行 `EXPLAIN`，确认使用目标部分索引而非全表扫描；这只是查询计划验证，不作为性能实测。
6. `DROP SCHEMA harnessmm_verify_<uuid> CASCADE`，再查 `pg_namespace`，目标 schema 必须为 0 行；同时确认没有遗留测试角色、连接或临时文件。任何一步失败都停止并保留失败日志，不能把后续步骤记为通过。

只有六项全部满足且所有命令退出码符合预期，才可写“PostgreSQL DDL 验证通过”。验收记录必须包含 PG 版本、临时 schema 名、本文 DDL 的 SHA-256、两次 DDL 退出码、正反例结果、权限检查、查询计划和清理后 `pg_namespace=0` 证据；`SKIP` 不计通过。上述条件未满足前，只能沿用本节的明确状态：**本机无可用 PG 实例，未执行**。
