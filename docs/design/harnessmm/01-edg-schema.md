# HarnessMM EDG 存储设计：SQLite Schema 与交换格式

> 日期：2026-11-06  
> 状态：**设计草案；未实施、未迁移、未做性能或命中率实测。**  
> 范围：只定义 EDG（Executable Decision Graph）资产、运行证据、审计、分发隔离与增量建表草案。本文不创建数据库，不修改 `sessions.db`、`usage.db`、`memory.db`，不实现 RPC。  
> 论文边界：本文不采用或转述任何命中率作为 Marguerite 实测结论；文中的阈值均为**本设计给出的保守初始值（D，design default）**，需在离线回放后校准。

## 1. 设计结论

1. **三域分库，不分表混存。**个人、每个组织、每个社区分发快照使用不同 SQLite 文件、不同连接和不同 Repository 实例；运行时禁止 `ATTACH DATABASE` 把社区库接入私域连接。
2. **社区库不是用户轨迹库。**它只接收经过白名单导出、二次确认、签名与赛马验证的公开资产及公开证明。命中/未命中审计、任务 ID、私有 `source_trace_ref`、原始参数和原始聊天永远在社区库之外。
3. **精确匹配是唯一命中方式。**`receipt_hash` 提供模型调用前的候选键，SHA-256 参数/守卫哈希、模型身份、工具/插件版本、因果前置和环境前置条件全部相等才可命中；任何错误、缺失、新增证据、模型身份或参数差异都返回 miss。向量检索最多用于“给人推荐案例”，不得参与自动复用判定。
4. **资产与运行统计归一化。**冻结字段 `success_rate`、`token_saved_est` 由 `edg_node_stats` 计算，`edg_assets` 视图向外部暴露；不在节点表和统计表各写一份相互漂移的数值。
5. **具体动作参数默认不落 EDG 资产。**默认只保存动作名、参数 JSON Schema、守卫与哈希；`action_params` 是可空敏感字段。没有具体参数时，节点只能作为案例推荐，**不得自动复用**。
6. **版本不可变。**内容变化创建新 `id` 与新 `version`，以 `parent_id` 溯源；`retired` 只下架，不物理删除历史证据，不把旧版本改回 `raced_passed`。
7. **EDG 只替代推理，不替代执行与校验。**`mandatory_steps` 与 `verification_plan` 在命中后仍须完整执行；缺少任一项在复用前即 miss。token 节省只有与同一 `quality_metric` 的质量对照同时存在、全部验证通过且未低于 `quality_baseline` 时才计入收益。

## 2. 与现有存储的衔接

现有本地库已经采用 `CREATE TABLE IF NOT EXISTS` 和缺列检测的增量方式：会话表见 [`persistence/session.rs:161-218`](../../../core/src/persistence/session.rs#L161-L218)，用量表见 [`usage/mod.rs:78-115`](../../../core/src/usage/mod.rs#L78-L115)。Python 侧车的版本化迁移也采用幂等建表与索引，见 [`pyengine/migrations/V029__sandbox_policy_tokens.py:10-54`](../../../pyengine/migrations/V029__sandbox_policy_tokens.py#L10-L54)。

新库必须复用现有 SQLite 写盘策略：WAL、`busy_timeout=5s`，普通库 `synchronous=NORMAL`；审计写至关重要的私域运行库采用 `FULL`。权威实现位于 [`persistence/mod.rs:26-80`](../../../core/src/persistence/mod.rs#L26-L80)。该 helper 会读取 WAL 实际返回值，不能在设计上假设执行 `PRAGMA` 就一定生效。

“现有三库同风格”在本设计中理解为沿用上述 SQLite 与迁移惯例，**不是把 EDG 表塞进现有三个数据库**。

## 3. 三域物理隔离

### 3.1 文件与连接布局

```text
<config_dir>/edg/
  personal/assets.db                    # 个人资产、全部本地运行审计与本地统计；读写
  organizations/<org_id>/assets.db     # 每个组织独立文件；本地只读副本
  community/<channel>/<snapshot_id>/assets.db
                                        # 每个公开快照独立文件；本地只读、验签后挂载
```

| 域 | `visibility` | 本地连接 | 可写内容 | 明确禁止 |
|---|---|---|---|---|
| 个人 | `personal` | 独立读写连接 | 私有资产、运行/引用、审计、统计、私有复现引用 | 被社区发布流程直接整库复制 |
| 组织 | `organization` | 每组织独立只读副本；发布走单独受控流水线 | 组织审核后的资产与公开到组织的赛马证明 | 混入成员个人会话、个人审计或未授权参数 |
| 社区 | `public` | 每快照独立只读连接 | 清洗后的公开资产、统计快照、公开赛马证明、签名 | 原始聊天、私钥、绝对路径、私有 task/session key、个人审计表记录 |

约束：

- 查询顺序固定为 `personal → 当前用户明确加入的 organization → public`，同优先级冲突不是“取最相似”，而是 `AMBIGUOUS_CANDIDATE` miss。
- 组织和社区资产在本地只有只读副本。它们的运行审计写入**执行者自己的** `personal/assets.db`，以 `(asset_domain, node_id, version)` 引用外部资产，不建立跨库外键。
- 跨库统计不自动回传。组织/社区统计只能来自明确授权的聚合流水线；默认不上传个人计数。
- 公开导入使用临时文件、哈希和签名校验后原子改名；不以用户上传直接覆盖在用的社区快照。
- `source_trace_ref` 是逻辑引用，不是跨库外键。公开导出时必须改写为公开证明引用；若无法提供，则为 `null`，不得保留本机 session/task 路径。

### 3.2 为什么不用“分表 + 行级隔离”

行级隔离依赖每条查询都正确带 `domain/tenant` 条件，一次遗漏就会跨域读取；SQLite 也没有适合本场景的内建行级安全策略。分库可以把社区连接直接设为只读，并让备份、删除、导出、权限和故障爆炸半径都落在文件边界上。代价是跨域查询需要在 Repository 层逐个执行并合并，不能一条 SQL 跨库 join；这是有意接受的复杂度。

## 4. 字段契约与哈希口径

### 4.1 通用编码

- 时间：UTC Unix 毫秒，SQLite `INTEGER`，字段后缀 `_ms`。
- 哈希：`sha256:` + 64 位小写十六进制；JSON 规范化采用 RFC 8785/JCS，再对 UTF-8 字节计算 SHA-256。
- JSON：SQLite `TEXT`，UTF-8 无 BOM；入库时要求 `json_valid`，导出时解析为真实 JSON，而不是二次编码字符串。
- 比例：REAL，范围 `[0,1]`，不是 `[0,100]`；展示层自行换算百分比。
- token：`INTEGER`，单位是 model tokens；估算值不是账单实测，样本不足时保持 `NULL`，不得写 0 冒充“已节省 0”。

### 4.2 `guard_schema` 结构

```json
{
  "guard_version": "edg-guard/v1",
  "env_fingerprint": {
    "os": { "system": "windows", "release": "11", "arch": "x86_64" },
    "working_dir": {
      "mode": "absolute",
      "normalized_hash": "sha256:<private-normalized-absolute-path>"
    },
    "key_files": [
      { "path": "Cargo.toml", "sha256": "sha256:<file-bytes>" }
    ],
    "tool_versions": { "git": "2.51.0", "rustc": "1.91.0" },
    "model": {
      "provider": "ollama",
      "model": "qwen3:4b",
      "revision": "weights-sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "quantization": "Q4_K_M",
      "context": {
        "context_window": "262144",
        "max_tokens": "4096",
        "thinking": "off",
        "wire_api": "chat"
      }
    }
  },
  "receipt_hash": "sha256:<canonical-receipt-match-projection>",
  "params_schema_hash": "sha256:<canonical-action-params-schema>",
  "action_params_hash": "sha256:<canonical-concrete-action-params>",
  "plan_completeness": {
    "mandatory_steps_hash": "sha256:<canonical-mandatory-steps>",
    "verification_plan_hash": "sha256:<canonical-verification-plan>"
  },
  "preconditions": [
    { "kind": "path_within_workspace", "path": "Cargo.toml" },
    { "kind": "receipt_field_eq", "path": "/git/branch", "value": "main" }
  ],
  "fallback": {
    "on_guard_error": "native_llm",
    "on_new_evidence": "native_llm",
    "on_execution_error": "native_llm_with_observation"
  }
}
```

规则：

- `working_dir.mode=absolute` 只允许个人域。组织/社区只能使用 `workspace_relative`，此时哈希绑定规范化相对目录约束和关键文件布局，绝不导出绝对路径。两种模式都只是精确比较的一种键，不能互相近似换算。
- `key_files.path` 必须是 `/` 分隔的工作区相对路径；拒绝绝对路径、`..`、符号链接逃逸。比较键包含相对路径和文件内容哈希。
- `tool_versions` 与节点 `tools_version`、`plugin_version`、`depends_on_plugins` 必须一致；版本未知即不可自动复用。
- `model` 是环境指纹的必需维度，不是可选审计注释。`provider`、`model`、`revision`、`quantization` 或 `context` 任一项变化都返回 `MODEL_DRIFT` / 环境指纹 miss；禁止“同系列”“同名但不同量化”“只是改了上下文窗口”的宽容复用。
- `revision` 只接受三种显式形式：`weights-sha256:<64 位小写哈希>`（真实权重或本地模型 digest，证据最强）、`provider:<版本>`（provider 明确声明的版本）、`surrogate:<稳定替代标识>`（取不到前两者时的弱替代）。`unknown`、空值、未标注来源的字符串和未知量化档均 fail-closed，不得自动复用。
- surrogate 可由稳定的 active profile ID + provider + model + base URL 构成，作用仅是给当前声明配置一个确定复用键；它**不能证明远端别名背后的权重未变**。若 provider 静默替换权重、digest 采集失败或量化标签虚报，仍可能漏判；能取得真实 digest 时必须升级，不能把 surrogate 写成精确权重哈希。
- `context` 至少包含 `context_window`、`max_tokens`、`thinking`、`wire_api`，值使用调用方确定的十进制/枚举字符串；键或值增加、删除、改变都精确 miss。运行时必须从生效模型配置采集，不得从用户显示名猜测。
- **设计缺口记录（2026-11-07）**：此前本 schema 的 `env_fingerprint` 没有模型字段，属于设计缺口，不是已有模型维度后的实现遗漏。trace 比较函数本已精确比较整个环境对象，但 schema 会拒绝额外的 `model` 字段，导致生产契约无法表达该维度。
- **能力边界**：harness 层的复用不能替代模型层的能力提升；模型层自我改进越频繁，harness 层越要靠严格守卫而不是靠经验判断。
- `preconditions` 只接受版本化强类型算子。任何算子返回 `error`、缺字段、出现新分支或新观测，都按失败处理；不执行任意脚本表达式。
- `receipt_hash` 是当前观测匹配投影的 SHA-256，用于模型调用前的精确候选检索；投影包含证据游标、分支与已声明动作约束，不包含随机任务 ID 或墙钟时间，完整定义见 [`02-controller-pseudocode.md`](02-controller-pseudocode.md)。节点与守卫中的两个同名字段必须一致。
- `params_schema_hash` 锁定参数**形状**；`action_params_hash` 锁定具体参数**值**。当前候选参数的规范化 JSON 任一字节语义值不同，包括数字 `1` 与字符串 `"1"`、增加可选键、改一个路径字符，均 cache miss。不得用 embedding、文本相似度或“语义等价”替代。
- 未保存具体参数时 `action_params` 与 `action_params_hash` 都为 `null`，该节点只能推荐。运行中动态生成的参数不能绕过这一规则。
- `plan_completeness` 将规范化 `mandatory_steps` 与 `verification_plan` 的 hash 固定进守卫。当前任务计划必须包含全部必做步骤与验证步骤，且每一步的定义版本/hash 相同；缺少任一项、降低验证强度或以同名弱步骤替代均 `PLAN_INCOMPLETE` miss。额外步骤不视为缺失，但若改变环境、证据或权限守卫仍 miss。
- `mandatory_steps` 只声明结构化步骤 ID、动作契约、顺序与后置条件；`verification_plan` 只接受宿主编排的 test/build/artifact/schema 等强类型校验项。公开资产不得携带任意新 shell 命令，构建/测试仍走原生执行与审批，不能因 EDG 命中而省略。
- `fallback` 只能回到原生 LLM/原生执行路径，不能在出现新证据时自动换到另一个缓存分支。

### 4.3 状态机

```text
unverified ──独立赛马全部通过──> raced_passed ──阈值/人工下架──> retired
     │                              │
     │                              ├─内容或依赖变化：创建 unverified 新版本
     │                              └─统计降级：仅案例推荐（状态仍可保留）
     └─永不直接公开上架

retired：不可自动复用、不可重新激活；只能 fork 出新版本重新验证
```

个人、组织、社区的自动复用都要求 `raced_passed`。`unverified` 可保存在个人草稿库，但只可作为案例；社区公开自动复用包还必须带可验证的公开赛马证明与签名。

### 4.4 执行计划与质量不变量

- `mandatory_steps` 是该节点覆盖但**仍必须真实执行**的有序步骤集合；`verification_plan` 是复用后仍必须运行的校验、测试、构建与产物检查。命中只省去形成动作的重复推理，不减少任何步骤。两项为空的节点只能作为未验证草稿，不能自动复用。
- `quality_metric` 是结构化度量契约，例如 `{"name":"runnability","measurement":"build_and_test","aggregation":"pass_rate","higher_is_better":true,"calculation_version":"quality/v1","window":{"type":"rolling","sample_count":20}}`，也可为 `pass_at_1`、`artifact_completeness` 或其他确定性度量。聚合窗口和计算版本必须写入该对象，原生/复用样本来源写审计，不能只存一个不可解释的分数。
- `quality_baseline` 是同类任务在不复用 EDG、执行同一验证计划时得到的原生质量基线；`output_quality_score` 是复用后在同一指标、同一验证计划下的质量分。二者范围均为 `[0,1]`。基线或当前分数缺失、指标不同、质量样本少于 20 次（D）均只能推荐；`output_quality_score < quality_baseline` 也立即仅推荐。
- `output_quality_score` 物理上存放在 `edg_node_stats`，由已完成验证的质量样本计算；节点通过 `edg_assets` 视图暴露该字段，避免节点行与统计行各写一份。`quality_sample_count` 记录全部质量样本，`quality_paired_sample_count` 记录具有同指标原生对照的样本。
- 质量下降时保留 `edg_regression_cases`：`regression_case=true`、当前质量、`previous_output_quality_score`、原生基线、验证计划、样本引用与守卫收紧状态均留痕。跌破基线或低于上次复用分数都算质量下降；只有跌破基线才强制仅推荐。收紧守卫必须创建新 `unverified` 版本，不能静默删除回退样本或把旧分数改写为合格。
- `benefit_eligible` 由 SQL CHECK 限定：只有质量配对、全部验证通过、未发生质量回退且分数不低于基线时才可为 1。`edg_node_stats.token_saved_est` 只累计这类审计；原始 token 估算可留审计，但没有质量对照时不计收益。

库级激活使用不可变清单而不是改写历史节点：`<config_dir>/edg/generations/<snapshot_id>.json` 记录 `parent_snapshot_id`、有序 `(node_id, content_sha256)` 清单、`kill_list_hash` 与 `content_root_hash`，`CURRENT` 通过同目录临时文件 + 原子替换指向新清单。节点行仍是 SQL 权威内容，清单只决定哪一代可被检索；`edg_reuse_audit.snapshot_id` 与 `node_content_sha256` 固定当次输入。回滚切换 `CURRENT` 时必须合并其后形成的安全下架墓碑，不能让 `retired` 节点复活。清单不含原始聊天或运行审计。

## 5. SQLite DDL 草案

以下脚本是**新增独立 EDG 数据库的 v1 增量草案**。它不含 `DROP`、既有表 `ALTER`、跨库 `ATTACH` 或对现有三库的写入。不得对 `sessions.db`、`usage.db`、`memory.db` 执行。本文交付时不执行此脚本。

```sql
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;

BEGIN IMMEDIATE;

CREATE TABLE IF NOT EXISTS edg_schema_meta (
    singleton_id INTEGER PRIMARY KEY CHECK (singleton_id = 1),
    schema_version TEXT NOT NULL,
    domain TEXT NOT NULL CHECK (domain IN ('personal', 'organization', 'community')),
    owner_scope TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS edg_nodes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    tags TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags)),
    summary TEXT NOT NULL DEFAULT '',
    author TEXT NOT NULL,
    visibility TEXT NOT NULL
        CHECK (visibility IN ('personal', 'organization', 'public')),
    version TEXT NOT NULL CHECK (length(trim(version)) > 0),
    parent_id TEXT REFERENCES edg_nodes(id) ON DELETE RESTRICT,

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

    causal_dependencies TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(causal_dependencies)),
    depends_on_plugins TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(depends_on_plugins)),
    tools_version TEXT NOT NULL,
    plugin_version TEXT NOT NULL,
    env_fingerprint TEXT NOT NULL CHECK (json_valid(env_fingerprint)),
    guard_schema TEXT NOT NULL CHECK (json_valid(guard_schema)),
    guard_hash TEXT NOT NULL,

    verification_status TEXT NOT NULL DEFAULT 'unverified'
        CHECK (verification_status IN ('unverified', 'raced_passed', 'retired')),
    source_trace_ref TEXT,
    share_link TEXT,
    license TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    retired_at_ms INTEGER,
    retire_reason TEXT,

    UNIQUE (author, name, version),
    CHECK ((action_params IS NULL) = (action_params_hash IS NULL)),
    CHECK ((verification_status = 'retired') = (retired_at_ms IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS idx_edg_nodes_exact_lookup
ON edg_nodes(receipt_hash, action_name, params_schema_hash, action_params_hash,
             guard_hash, tools_version, plugin_version, verification_status);
CREATE INDEX IF NOT EXISTS idx_edg_nodes_parent ON edg_nodes(parent_id);
CREATE INDEX IF NOT EXISTS idx_edg_nodes_visibility_status
ON edg_nodes(visibility, verification_status);

-- 因果依赖的规范化投影；edg_nodes.causal_dependencies 是同事务写入的可移植 JSON 快照。
CREATE TABLE IF NOT EXISTS edg_node_dependencies (
    node_id TEXT NOT NULL REFERENCES edg_nodes(id) ON DELETE RESTRICT,
    depends_on_node_id TEXT NOT NULL REFERENCES edg_nodes(id) ON DELETE RESTRICT,
    position INTEGER NOT NULL CHECK (position >= 0),
    PRIMARY KEY (node_id, depends_on_node_id),
    UNIQUE (node_id, position),
    CHECK (node_id <> depends_on_node_id)
);

-- 节点被哪些资产引用；引用方可位于外部包，所以只对被引用节点声明本库外键。
CREATE TABLE IF NOT EXISTS edg_asset_references (
    id TEXT PRIMARY KEY,
    node_id TEXT NOT NULL REFERENCES edg_nodes(id) ON DELETE RESTRICT,
    referencing_asset_type TEXT NOT NULL
        CHECK (referencing_asset_type IN ('edg', 'case', 'skill', 'plugin', 'chain')),
    referencing_asset_id TEXT NOT NULL,
    referencing_asset_version TEXT NOT NULL,
    relation TEXT NOT NULL CHECK (relation IN ('depends_on', 'embeds', 'forked_from')),
    created_at_ms INTEGER NOT NULL,
    UNIQUE (node_id, referencing_asset_type, referencing_asset_id,
            referencing_asset_version, relation)
);
CREATE INDEX IF NOT EXISTS idx_edg_references_target ON edg_asset_references(node_id);

CREATE TABLE IF NOT EXISTS edg_runs (
    run_id TEXT PRIMARY KEY,
    root_asset_domain TEXT NOT NULL
        CHECK (root_asset_domain IN ('personal', 'organization', 'community')),
    root_node_id TEXT NOT NULL,
    root_node_version TEXT NOT NULL,
    task_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'aborted')),
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER,
    actual_model_tokens INTEGER,
    baseline_model_tokens_est INTEGER,
    token_saved_est INTEGER,
    token_estimate_basis TEXT
        CHECK (token_estimate_basis IN ('provider_usage', 'source_usage', 'heuristic', 'unavailable')),
    error_code TEXT
);
CREATE INDEX IF NOT EXISTS idx_edg_runs_task ON edg_runs(task_id, started_at_ms);

CREATE TABLE IF NOT EXISTS edg_run_nodes (
    run_id TEXT NOT NULL REFERENCES edg_runs(run_id) ON DELETE RESTRICT,
    execution_id TEXT NOT NULL,
    asset_domain TEXT NOT NULL
        CHECK (asset_domain IN ('personal', 'organization', 'community')),
    node_id TEXT NOT NULL,
    node_version TEXT NOT NULL,
    parent_execution_id TEXT,
    execution_order INTEGER NOT NULL CHECK (execution_order >= 0),
    reused INTEGER NOT NULL CHECK (reused IN (0, 1)),
    result_status TEXT NOT NULL
        CHECK (result_status IN ('running', 'succeeded', 'failed', 'skipped', 'misused')),
    receipt_hash TEXT NOT NULL,
    duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
    PRIMARY KEY (run_id, execution_id),
    UNIQUE (run_id, execution_order),
    FOREIGN KEY (run_id, parent_execution_id)
        REFERENCES edg_run_nodes(run_id, execution_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS idx_edg_run_nodes_node ON edg_run_nodes(asset_domain, node_id);

-- 执行者私域统计。domain 表示资产来源，不表示统计被回写到该域。
CREATE TABLE IF NOT EXISTS edg_node_stats (
    asset_domain TEXT NOT NULL
        CHECK (asset_domain IN ('personal', 'organization', 'community')),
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
    token_estimate_sample_count INTEGER NOT NULL DEFAULT 0
        CHECK (token_estimate_sample_count >= 0),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL,
    last_lookup_at_ms INTEGER,
    PRIMARY KEY (asset_domain, node_id)
);

CREATE TABLE IF NOT EXISTS edg_reuse_audit (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    run_id TEXT,
    asset_domain TEXT NOT NULL
        CHECK (asset_domain IN ('personal', 'organization', 'community')),
    node_id TEXT,
    node_version TEXT,
    node_content_sha256 TEXT,
    snapshot_id TEXT,
    receipt_hash TEXT NOT NULL,
    receipt_ref TEXT,
    action_name TEXT,
    params_schema_hash TEXT,
    action_params_hash TEXT,
    guard_hash TEXT,
    guard_checks TEXT NOT NULL CHECK (json_valid(guard_checks)),
    decision TEXT NOT NULL CHECK (decision IN ('hit', 'miss', 'blocked', 'recommend')),
    reason_code TEXT NOT NULL,
    verification_status TEXT
        CHECK (verification_status IN ('unverified', 'raced_passed', 'retired')),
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
    CHECK (benefit_eligible = 0 OR (
        quality_paired = 1 AND COALESCE(verification_passed, 0) = 1 AND regression_case = 0
        AND output_quality_score IS NOT NULL AND quality_baseline IS NOT NULL
        AND output_quality_score >= quality_baseline
    ))
);
CREATE INDEX IF NOT EXISTS idx_edg_audit_task ON edg_reuse_audit(task_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_edg_audit_node ON edg_reuse_audit(asset_domain, node_id, created_at_ms);
CREATE INDEX IF NOT EXISTS idx_edg_audit_receipt ON edg_reuse_audit(receipt_hash);

-- 只放可公开的赛马证明，不放原始对话或原始参数。
CREATE TABLE IF NOT EXISTS edg_race_receipts (
    proof_id TEXT PRIMARY KEY,
    node_id TEXT NOT NULL REFERENCES edg_nodes(id) ON DELETE RESTRICT,
    race_run_ref TEXT NOT NULL,
    input_hash TEXT NOT NULL,
    expected_hash TEXT NOT NULL,
    actual_hash TEXT NOT NULL,
    passed INTEGER NOT NULL CHECK (passed IN (0, 1)),
    runner_version TEXT NOT NULL,
    proof_hash TEXT NOT NULL,
    signature TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_edg_race_node ON edg_race_receipts(node_id, created_at_ms);

CREATE TABLE IF NOT EXISTS edg_regression_cases (
    id TEXT PRIMARY KEY,
    node_id TEXT NOT NULL REFERENCES edg_nodes(id) ON DELETE RESTRICT,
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
    )
);
CREATE INDEX IF NOT EXISTS idx_edg_regression_node ON edg_regression_cases(node_id, created_at_ms);

CREATE TABLE IF NOT EXISTS edg_high_risk_tools (
    rule_id TEXT PRIMARY KEY,
    tool_pattern TEXT NOT NULL,
    match_kind TEXT NOT NULL CHECK (match_kind IN ('exact', 'glob')),
    tool_source TEXT NOT NULL DEFAULT 'any'
        CHECK (tool_source IN ('any', 'local', 'mcp', 'plugin', 'python')),
    risk_class TEXT NOT NULL
        CHECK (risk_class IN ('delete', 'network_submit', 'payment',
                              'arbitrary_execution', 'interactive_control', 'unknown_external')),
    auto_reuse_allowed INTEGER NOT NULL DEFAULT 0 CHECK (auto_reuse_allowed = 0),
    force_llm_review INTEGER NOT NULL DEFAULT 1 CHECK (force_llm_review = 1),
    force_native_approval INTEGER NOT NULL DEFAULT 1 CHECK (force_native_approval = 1),
    priority INTEGER NOT NULL DEFAULT 100,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    reason TEXT NOT NULL,
    UNIQUE (tool_pattern, match_kind, tool_source)
);

CREATE TABLE IF NOT EXISTS edg_retirement_policy (
    policy_key TEXT PRIMARY KEY,
    value REAL NOT NULL CHECK (value >= 0),
    unit TEXT NOT NULL CHECK (unit IN ('count', 'ratio', 'days')),
    configurable INTEGER NOT NULL DEFAULT 1 CHECK (configurable IN (0, 1)),
    source TEXT NOT NULL DEFAULT 'D',
    updated_at_ms INTEGER NOT NULL
);

-- 冻结资产字段 + 动作/守卫字段的只读导出投影；统计只有一个权威来源。
CREATE VIEW IF NOT EXISTS edg_assets AS
SELECT
    n.id, n.name, n.tags, n.summary, n.author, n.visibility, n.version,
    n.depends_on_plugins, n.guard_schema,
    n.quality_metric, n.quality_baseline, s.output_quality_score,
    COALESCE(s.success_rate, 0) AS success_rate,
    COALESCE(s.token_saved_est, 0) AS token_saved_est,
    n.verification_status, n.source_trace_ref, n.share_link,
    n.parent_id, n.action_name, n.action_params_schema, n.action_params,
    n.mandatory_steps, n.verification_plan,
    n.params_schema_hash, n.action_params_hash, n.receipt_hash, n.causal_dependencies,
    n.tools_version, n.plugin_version, n.env_fingerprint, n.guard_hash,
    n.license, n.content_sha256, n.created_at_ms, n.updated_at_ms,
    n.retired_at_ms, n.retire_reason
FROM edg_nodes AS n
LEFT JOIN edg_node_stats AS s
  ON s.node_id = n.id
 AND s.asset_domain = CASE n.visibility
     WHEN 'personal' THEN 'personal'
     WHEN 'organization' THEN 'organization'
     ELSE 'community'
 END;

COMMIT;
```

`edg_node_stats.success_rate = success_count / reuse_attempt_count`，分母为 0 时值为 0 并同时显示“无样本”；`misuse_rate = misuse_count / reuse_attempt_count` 同理。`confidence_score = (success_count + 1) / (reuse_attempt_count + 2)`，是 Laplace 平滑的运营分数，不是统计置信区间，也不是论文指标。成功必须在工具返回成功后继续通过节点后置条件核验；工具 `Ok` 本身不等于复用正确。

## 6. 默认高危工具规则

以下 `INSERT` 属于迁移草案的一部分，默认全部“永不自动复用 + 强制原生 LLM 审核 + 保留原生审批”。精确名来自当前工具面中可见的 `delete_file`、`shell_exec`、`code_exec`、`http_request`、`computer_use` 等；通配规则是保守兜底，**不表示对应名称均已注册**。

```sql
BEGIN IMMEDIATE;
INSERT OR IGNORE INTO edg_high_risk_tools
(rule_id, tool_pattern, match_kind, tool_source, risk_class, priority, reason) VALUES
('hr-delete-file', 'delete_file', 'exact', 'any', 'delete', 10, '删除不可逆或影响范围大'),
('hr-delete-glob', 'delete*', 'glob', 'any', 'delete', 20, '删除类名称兜底'),
('hr-remove-glob', 'remove*', 'glob', 'any', 'delete', 20, '移除类名称兜底'),
('hr-trash', 'trash', 'exact', 'any', 'delete', 20, '回收站操作仍不得跳过模型审核'),
('hr-shell-rust', 'shell_exec', 'exact', 'local', 'arbitrary_execution', 10, '任意命令可删除、外发或支付'),
('hr-shell-python', 'exec_command', 'exact', 'python', 'arbitrary_execution', 10, '任意命令可删除、外发或支付'),
('hr-code-rust', 'code_exec', 'exact', 'local', 'arbitrary_execution', 10, '任意代码副作用不可由缓存声明限定'),
('hr-code-python', 'execute_code', 'exact', 'python', 'arbitrary_execution', 10, '任意代码副作用不可由缓存声明限定'),
('hr-http-request', 'http_request', 'exact', 'any', 'network_submit', 10, '方法/正文可能形成联网提交，默认整工具禁复用'),
('hr-submit-glob', '*submit*', 'glob', 'any', 'network_submit', 20, '联网提交类名称兜底'),
('hr-pay-prefix', 'pay*', 'glob', 'any', 'payment', 10, '支付类名称兜底'),
('hr-payment-infix', '*payment*', 'glob', 'any', 'payment', 10, '支付类名称兜底'),
('hr-computer-use', 'computer_use', 'exact', 'local', 'interactive_control', 10, 'GUI 可点击删除、发送或支付'),
('hr-devices-call', 'devices_call', 'exact', 'local', 'interactive_control', 10, '设备动作具有物理副作用'),
('hr-mcp-default', '*', 'glob', 'mcp', 'unknown_external', 100, '外部 MCP 默认禁复用，逐工具审核后才可另建安全资产'),
('hr-plugin-default', '*', 'glob', 'plugin', 'unknown_external', 100, '外部插件默认禁复用，逐工具审核后才可另建安全资产');
COMMIT;
```

冲突时取所有命中规则中最严格者，再按 `priority` 升序决定展示原因；任何高危命中都不能被资产作者的 `allow` 或成功率覆盖。未命中高危表并不等于安全：工具来源、可靠性类别或版本未知仍默认禁止自动复用。普通只读/确定性工具如 `read_file`、精确查询和模板渲染可在完整守卫与赛马通过后开放。

## 7. 淘汰与降级阈值

所有默认值来源均为 **D：本设计保守初始值，不是 Marguerite 实测，也不是论文报告值**。实现时放入 `edg_retirement_policy`，允许管理员按域配置；配置变化写审计，不 retroactively 修改历史审计。

```sql
BEGIN IMMEDIATE;
INSERT OR IGNORE INTO edg_retirement_policy
(policy_key, value, unit, configurable, updated_at_ms) VALUES
('auto_reuse_min_attempts', 20, 'count', 1, 0),
('auto_reuse_min_success_rate', 0.98, 'ratio', 1, 0),
('auto_reuse_max_misuse_rate', 0.01, 'ratio', 1, 0),
('auto_reuse_min_confidence', 0.95, 'ratio', 1, 0),
('retire_window', 30, 'days', 1, 0),
('retire_min_lookups', 100, 'count', 1, 0),
('retire_min_hit_rate', 0.05, 'ratio', 1, 0),
('retire_min_success_samples', 50, 'count', 1, 0),
('retire_min_success_rate', 0.90, 'ratio', 1, 0),
('retire_min_misuse_samples', 20, 'count', 1, 0),
('retire_max_misuse_rate', 0.05, 'ratio', 1, 0),
('retire_consecutive_misuse', 3, 'count', 1, 0);
COMMIT;
```

`updated_at_ms=0` 仅表示“默认值尚未由管理员写入”，不是 1970 年的配置生效时间；加载默认行时用当前时间生成审计事件。

| 判定 | 默认条件（全部单位见上表） | 动作 |
|---|---|---|
| 自动复用资格 | 状态为 `raced_passed`，`reuse_attempt_count >= 20`，`success_rate >= 0.98`，`misuse_rate <= 0.01`，`confidence_score >= 0.95`，质量配对样本 `>= 20` 且 `output_quality_score >= quality_baseline`；赛马样本与运行样本均可计数，但审计须标来源 | 仍须通过计划完整性与当次全部精确守卫才执行，mandatory/verification steps 不减少 |
| 低置信或低质量降级 | 未达到自动复用资格，质量/基线/配对数据缺失，或 `output_quality_score < quality_baseline` | 仅作为案例推荐；不自动取动作、不跳过 LLM；质量回退另存 `regression_case` |
| 低命中下架 | 连续 30 天窗口内 `lookup_count >= 100` 且 `hit_count / lookup_count < 0.05` | `retired`；保留资产供审计，新检索不再自动命中 |
| 低成功下架 | `reuse_attempt_count >= 50` 且 `success_rate < 0.90` | `retired` |
| 高误判下架 | `reuse_attempt_count >= 20` 且 `misuse_rate > 0.05` | `retired` |
| 连续误判下架 | 连续确认误复用 `>= 3` 次，不等待样本窗口 | 立即 `retired` 并生成事故审计 |

误复用必须由后置条件失败、确定性回放不一致或用户明确纠正确认；普通工具超时、权限拒绝记 `failure_count`，不直接当误复用。低命中窗口从节点最近一次重新赛马通过开始计算，样本不足只标记观察，不下架。

## 8. JSON Schema（导入/导出）

交换包根字段为 `schema_version`、`asset`、`references`、`race_receipts`、`stage`。`asset` 与 `edg_assets` 视图及节点表一一对应；统计计数放在 `asset.statistics`。`stage` 只存展示布局，绝不参与哈希、匹配或执行。

隐私默认：

- 公共导出必须把 `action_params`、`action_params_hash` 及 `guard_schema.action_params_hash` 置为 `null`（线格式保留字段名）；因此公开包默认只能推荐。只有参数经扫描且用户二次确认后，才可导出可自动复用的具体参数版本。
- `source_trace_ref` 必须改为公开证明 URI 或 `null`；禁止导出本机路径、session key、task id。
- `race_receipts` 只含哈希、公开运行引用和签名。

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://marguerite.local/schemas/harnessmm-edg-v1.json",
  "title": "HarnessMM EDG Exchange Package v1",
  "type": "object",
  "additionalProperties": false,
  "required": ["schema_version", "asset", "references", "race_receipts"],
  "properties": {
    "schema_version": { "const": "harnessmm-edg/v1" },
    "asset": { "$ref": "#/$defs/asset" },
    "references": {
      "type": "array",
      "items": { "$ref": "#/$defs/reference" }
    },
    "race_receipts": {
      "type": "array",
      "items": { "$ref": "#/$defs/raceReceipt" }
    },
    "stage": { "$ref": "#/$defs/stage" }
  },
  "$defs": {
    "sha256": {
      "type": "string",
      "pattern": "^sha256:[0-9a-f]{64}$"
    },
    "nullableSha256": {
      "anyOf": [{ "$ref": "#/$defs/sha256" }, { "type": "null" }]
    },
    "asset": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "id", "name", "tags", "summary", "author", "visibility", "version",
        "depends_on_plugins", "guard_schema", "success_rate", "token_saved_est",
        "output_quality_score", "quality_metric", "quality_baseline",
        "verification_status", "source_trace_ref", "share_link", "parent_id",
        "action_name", "action_params_schema", "action_params", "mandatory_steps",
        "verification_plan", "params_schema_hash",
        "action_params_hash", "receipt_hash", "causal_dependencies", "tools_version", "plugin_version",
        "env_fingerprint", "guard_hash", "license", "content_sha256",
        "created_at_ms", "updated_at_ms", "retired_at_ms", "retire_reason", "statistics"
      ],
      "properties": {
        "id": { "type": "string", "minLength": 1 },
        "name": { "type": "string", "minLength": 1 },
        "tags": { "type": "array", "items": { "type": "string" }, "uniqueItems": true },
        "summary": { "type": "string" },
        "author": { "type": "string", "minLength": 1 },
        "visibility": { "enum": ["personal", "organization", "public"] },
        "version": { "type": "string", "minLength": 1 },
        "parent_id": { "type": ["string", "null"] },
        "depends_on_plugins": {
          "type": "array",
          "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["name", "version"],
            "properties": {
              "name": { "type": "string", "minLength": 1 },
              "version": { "type": "string", "minLength": 1 }
            }
          }
        },
        "guard_schema": { "$ref": "#/$defs/guard" },
        "success_rate": { "type": "number", "minimum": 0, "maximum": 1 },
        "token_saved_est": { "type": "integer" },
        "output_quality_score": { "type": ["number", "null"], "minimum": 0, "maximum": 1 },
        "quality_metric": {
          "anyOf": [{ "$ref": "#/$defs/qualityMetric" }, { "type": "null" }]
        },
        "quality_baseline": { "type": ["number", "null"], "minimum": 0, "maximum": 1 },
        "verification_status": { "enum": ["unverified", "raced_passed", "retired"] },
        "source_trace_ref": { "type": ["string", "null"] },
        "share_link": { "type": ["string", "null"], "format": "uri" },
        "action_name": { "type": "string", "minLength": 1 },
        "action_params_schema": { "type": "object" },
        "action_params": { "type": ["object", "null"] },
        "mandatory_steps": {
          "type": "array",
          "items": { "$ref": "#/$defs/planStep" }
        },
        "verification_plan": {
          "type": "object",
          "additionalProperties": false,
          "required": ["plan_version", "steps"],
          "properties": {
            "plan_version": { "type": "string", "minLength": 1 },
            "steps": {
              "type": "array",
              "items": { "$ref": "#/$defs/planStep" }
            }
          }
        },
        "params_schema_hash": { "$ref": "#/$defs/sha256" },
        "action_params_hash": { "$ref": "#/$defs/nullableSha256" },
        "receipt_hash": { "$ref": "#/$defs/sha256" },
        "causal_dependencies": {
          "type": "array",
          "items": { "type": "string", "minLength": 1 },
          "uniqueItems": true
        },
        "tools_version": { "type": "string", "minLength": 1 },
        "plugin_version": { "type": "string", "minLength": 1 },
        "env_fingerprint": { "$ref": "#/$defs/envFingerprint" },
        "guard_hash": { "$ref": "#/$defs/sha256" },
        "license": { "type": "string", "minLength": 1 },
        "content_sha256": { "$ref": "#/$defs/sha256" },
        "created_at_ms": { "type": "integer", "minimum": 0 },
        "updated_at_ms": { "type": "integer", "minimum": 0 },
        "retired_at_ms": { "type": ["integer", "null"], "minimum": 0 },
        "retire_reason": { "type": ["string", "null"] },
        "statistics": { "$ref": "#/$defs/statistics" }
      }
    },
    "guard": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "guard_version", "env_fingerprint", "receipt_hash", "params_schema_hash",
        "action_params_hash", "plan_completeness", "preconditions", "fallback"
      ],
      "properties": {
        "guard_version": { "const": "edg-guard/v1" },
        "env_fingerprint": { "$ref": "#/$defs/envFingerprint" },
        "receipt_hash": { "$ref": "#/$defs/sha256" },
        "params_schema_hash": { "$ref": "#/$defs/sha256" },
        "action_params_hash": { "$ref": "#/$defs/nullableSha256" },
        "plan_completeness": {
          "type": "object",
          "additionalProperties": false,
          "required": ["mandatory_steps_hash", "verification_plan_hash"],
          "properties": {
            "mandatory_steps_hash": { "$ref": "#/$defs/sha256" },
            "verification_plan_hash": { "$ref": "#/$defs/sha256" }
          }
        },
        "preconditions": {
          "type": "array",
          "items": {
            "oneOf": [
              {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "path"],
                "properties": {
                  "kind": { "const": "path_within_workspace" },
                  "path": { "type": "string", "pattern": "^(?!/)(?!.*(?:^|/)\\.\\.(?:/|$)).+" }
                }
              },
              {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "path", "value"],
                "properties": {
                  "kind": { "const": "receipt_field_eq" },
                  "path": { "type": "string", "pattern": "^/" },
                  "value": {}
                }
              },
              {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "path"],
                "properties": {
                  "kind": { "const": "receipt_field_exists" },
                  "path": { "type": "string", "pattern": "^/" }
                }
              },
              {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "path", "value"],
                "properties": {
                  "kind": { "const": "version_eq" },
                  "path": { "type": "string", "pattern": "^/" },
                  "value": { "type": "string", "minLength": 1 }
                }
              },
              {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "path", "value"],
                "properties": {
                  "kind": { "const": "sha256_eq" },
                  "path": { "type": "string", "pattern": "^/" },
                  "value": { "$ref": "#/$defs/sha256" }
                }
              }
            ]
          }
        },
        "fallback": {
          "type": "object",
          "additionalProperties": false,
          "required": ["on_guard_error", "on_new_evidence", "on_execution_error"],
          "properties": {
            "on_guard_error": { "const": "native_llm" },
            "on_new_evidence": { "const": "native_llm" },
            "on_execution_error": { "const": "native_llm_with_observation" }
          }
        }
      }
    },
    "modelIdentity": {
      "type": "object",
      "additionalProperties": false,
      "required": ["provider", "model", "revision", "quantization", "context"],
      "properties": {
        "provider": { "type": "string", "minLength": 1 },
        "model": { "type": "string", "minLength": 1 },
        "revision": { "type": "string", "pattern": "^(weights-sha256:[0-9a-f]{64}|provider:.+|surrogate:.+)$" },
        "quantization": {
          "type": "string", "minLength": 1,
          "not": { "enum": ["unknown", "unavailable"] }
        },
        "context": {
          "type": "object",
          "required": ["context_window", "max_tokens", "thinking", "wire_api"],
          "properties": {
            "context_window": { "type": "string", "pattern": "^[1-9][0-9]*$" },
            "max_tokens": { "type": "string", "pattern": "^[1-9][0-9]*$" },
            "thinking": { "type": "string", "minLength": 1 },
            "wire_api": { "type": "string", "minLength": 1 }
          },
          "additionalProperties": { "type": "string", "minLength": 1 }
        }
      }
    },
    "envFingerprint": {
      "type": "object",
      "additionalProperties": false,
      "required": ["os", "working_dir", "key_files", "tool_versions", "model"],
      "properties": {
        "model": { "$ref": "#/$defs/modelIdentity" },
        "os": {
          "type": "object",
          "additionalProperties": false,
          "required": ["system", "release", "arch"],
          "properties": {
            "system": { "type": "string" },
            "release": { "type": "string" },
            "arch": { "type": "string" }
          }
        },
        "working_dir": {
          "type": "object",
          "additionalProperties": false,
          "required": ["mode", "normalized_hash"],
          "properties": {
            "mode": { "enum": ["absolute", "workspace_relative"] },
            "normalized_hash": { "type": "string", "minLength": 1 }
          }
        },
        "key_files": {
          "type": "array",
          "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["path", "sha256"],
            "properties": {
              "path": { "type": "string", "pattern": "^(?!/)(?!.*(?:^|/)\\.\\.(?:/|$)).+" },
              "sha256": { "$ref": "#/$defs/sha256" }
            }
          }
        },
        "tool_versions": {
          "type": "object",
          "additionalProperties": { "type": "string" }
        }
      }
    },
    "planStep": {
      "type": "object",
      "additionalProperties": false,
      "required": ["step_id", "kind", "definition_hash", "order"],
      "properties": {
        "step_id": { "type": "string", "minLength": 1 },
        "kind": { "enum": ["tool", "test", "build", "artifact_check", "schema_check"] },
        "definition_hash": { "$ref": "#/$defs/sha256" },
        "order": { "type": "integer", "minimum": 0 },
        "depends_on": {
          "type": "array",
          "items": { "type": "string" },
          "uniqueItems": true
        }
      }
    },
    "qualityMetric": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "name", "measurement", "aggregation", "higher_is_better",
        "calculation_version", "window"
      ],
      "properties": {
        "name": { "enum": ["pass_at_1", "artifact_completeness", "runnability", "custom_deterministic"] },
        "measurement": { "type": "string", "minLength": 1 },
        "aggregation": { "type": "string", "minLength": 1 },
        "higher_is_better": { "const": true },
        "calculation_version": { "type": "string", "minLength": 1 },
        "window": {
          "type": "object",
          "additionalProperties": false,
          "required": ["type", "sample_count"],
          "properties": {
            "type": { "enum": ["rolling", "fixed"] },
            "sample_count": { "type": "integer", "minimum": 1 }
          }
        }
      }
    },
    "statistics": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "lookup_count", "hit_count", "reuse_attempt_count", "success_count",
        "failure_count", "misuse_count", "consecutive_misuse_count", "misuse_rate",
        "confidence_score", "quality_sample_count", "quality_paired_sample_count",
        "token_estimate_sample_count", "last_lookup_at_ms"
      ],
      "properties": {
        "lookup_count": { "type": "integer", "minimum": 0 },
        "hit_count": { "type": "integer", "minimum": 0 },
        "reuse_attempt_count": { "type": "integer", "minimum": 0 },
        "success_count": { "type": "integer", "minimum": 0 },
        "failure_count": { "type": "integer", "minimum": 0 },
        "misuse_count": { "type": "integer", "minimum": 0 },
        "consecutive_misuse_count": { "type": "integer", "minimum": 0 },
        "misuse_rate": { "type": "number", "minimum": 0, "maximum": 1 },
        "confidence_score": { "type": "number", "minimum": 0, "maximum": 1 },
        "quality_sample_count": { "type": "integer", "minimum": 0 },
        "quality_paired_sample_count": { "type": "integer", "minimum": 0 },
        "token_estimate_sample_count": { "type": "integer", "minimum": 0 },
        "last_lookup_at_ms": { "type": ["integer", "null"], "minimum": 0 }
      }
    },
    "reference": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "id", "node_id", "referencing_asset_type", "referencing_asset_id",
        "referencing_asset_version", "relation", "created_at_ms"
      ],
      "properties": {
        "id": { "type": "string" },
        "node_id": { "type": "string" },
        "referencing_asset_type": { "enum": ["edg", "case", "skill", "plugin", "chain"] },
        "referencing_asset_id": { "type": "string" },
        "referencing_asset_version": { "type": "string" },
        "relation": { "enum": ["depends_on", "embeds", "forked_from"] },
        "created_at_ms": { "type": "integer", "minimum": 0 }
      }
    },
    "raceReceipt": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "proof_id", "node_id", "race_run_ref", "input_hash", "expected_hash",
        "actual_hash", "passed", "runner_version", "proof_hash", "signature", "created_at_ms"
      ],
      "properties": {
        "proof_id": { "type": "string" },
        "node_id": { "type": "string" },
        "race_run_ref": { "type": "string" },
        "input_hash": { "$ref": "#/$defs/sha256" },
        "expected_hash": { "$ref": "#/$defs/sha256" },
        "actual_hash": { "$ref": "#/$defs/sha256" },
        "passed": { "type": "boolean" },
        "runner_version": { "type": "string" },
        "proof_hash": { "$ref": "#/$defs/sha256" },
        "signature": { "type": "string" },
        "created_at_ms": { "type": "integer", "minimum": 0 }
      }
    },
    "stage": {
      "type": "object",
      "additionalProperties": false,
      "required": ["layout"],
      "properties": {
        "layout": {
          "type": "array",
          "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["node_id", "x", "y"],
            "properties": {
              "node_id": { "type": "string" },
              "x": { "type": "number" },
              "y": { "type": "number" },
              "collapsed": { "type": "boolean" }
            }
          }
        }
      }
    }
  }
}
```

## 9. 敏感字段与分享确认

| 字段/数据 | 默认级别 | 私域存储 | 分享规则 |
|---|---|---|---|
| `action_name`、`action_params_schema`、`guard_schema`（净化后） | 可分享结构 | 允许 | 仍须检查工具名、相对路径和前置条件是否泄露项目秘密 |
| `action_params`（具体参数值） | **敏感** | 默认 `NULL`；选择复用后仅私域保存 | 默认置 `null`；扫描报告 + 用户第二次明确确认才可导出 |
| `env_fingerprint.working_dir`、key file 列表 | **敏感** | 个人域可存绝对路径哈希 | 公共域只允许 `workspace_relative`；不导出绝对路径或私有文件名 |
| `source_trace_ref`、`task_id`、`run_id`、`receipt_ref` | **敏感引用** | 仅私域 | 公开时改写为公开证明或 `null`，不可原样复制 |
| 审计 `guard_checks` | 敏感元数据 | 仅私域 | 不进入社区包；公开赛马只保留哈希结果 |
| `mandatory_steps`、`verification_plan`（净化后） | 可含敏感执行细节 | 私域保存完整计划 | 只允许强类型 test/build/artifact/schema 项；公开前审查路径、参数与许可，禁止任意新 shell |
| `quality_metric`、`quality_baseline`、`output_quality_score` | 质量证据 | 基线与指标随节点，当前分数随私域统计 | 必须成对导出同口径定义与样本数；无质量对照不得宣称 token 收益 |
| `regression_case` 与样本引用 | **敏感质量事故** | 私域保留，默认 365 天（D） | 不进入公共包；用于收紧守卫的新版本仍需独立赛马 |
| 原始用户/助手消息、thinking、工具原始输出 | **高敏感** | 继续留在既有私域系统，EDG 不复制 | 永不因 EDG 分享而导出 |
| token/API key、credential ref、环境变量、cookies | **高敏感** | EDG 不接收 | 扫描命中即拒绝导出，不能仅遮盖一半 |
| `author`、`share_link`、`license` | 公开元数据 | 允许 | 作者假名、链接与许可在确认页单独展示 |

分享采用两次独立确认：第一次确认“导出 EDG 资产”，第二次在逐字段预览后确认“包含具体参数与公开溯源”。第二次确认必须绑定规范化包 `content_sha256`，内容变化后确认失效。许可不得默认继承 Marguerite 仓库许可；无明确 `license` 不得公开上架。

## 10. 统计与 token 估算诚实性

- `hit_count`：精确守卫全部通过且具备自动复用资格的次数；高危硬拦、低置信推荐和普通 miss 不计命中。
- `success_count`：复用动作、mandatory steps 与 verification plan 均真实执行且后置条件通过的次数；任一步被跳过都不能计成功或命中收益。
- `misuse_count`：经确定性证据确认的误复用次数；不能由模型自评生成。质量回退同时保留 `regression_case`，不与普通工具失败混为一类。
- `output_quality_score`：仅使用与 `quality_baseline` 相同 `quality_metric`、相同 verification plan 的样本计算。每次报告必须与 `token_saved_est` 成对出现，并带基线、当前分数、指标定义和质量样本数。
- `token_saved_est`：仅累加 `benefit_eligible=1` 且 `token_saved_est IS NOT NULL` 的审计，并同步增加 `token_estimate_sample_count`。只有 token 数字而没有同口径质量对照的命中不得计入收益；原始估算可保留在审计中供排查，但不能进入收益汇总。
- 单次命中估算：优先使用同类原生调用的真实 `provider_usage.total_tokens`；否则可标 `source_usage` 或 `heuristic`。检索和守卫本身不调用模型时，其模型 token 开销为 0，但毫秒耗时必须另记，不能换算成虚构 token。
- 未命中只是本地精确查找时不产生“负 token 节省”；若低置信案例被注入后续提示，则必须将新增提示 token 计入负值。所有估算都不能写成真实账单节省或实测命中率。

## 11. 增量迁移与回滚边界

1. v1 只在新文件执行幂等 `CREATE TABLE/INDEX/VIEW IF NOT EXISTS` 和 `INSERT OR IGNORE` 默认策略；不改既有表、不删数据、不执行跨库迁移。
2. 实施时迁移器先检查 `edg_schema_meta.schema_version` 与文件域；域不符或版本更高返回 `EDG_SCHEMA_UNSUPPORTED`，不得尝试降级。
3. 后续版本只允许新增表/列/索引。缺列检测参照现有 `PRAGMA table_info` 模式；新增 `NOT NULL` 列必须有可解释默认值，历史未知值用 `NULL`，不得回填假数据。
4. 每个域单独事务、单独备份；一个组织快照损坏不影响个人库。社区快照更新采用新目录 + 原子切换，回滚是切回上一只读快照，不在原库做逆向删除。
5. 默认策略更新与资产内容更新分开版本化；`INSERT OR IGNORE` 不覆盖管理员已配置阈值。
6. 本设计交付未执行 SQL、未修改数据库，也未验证真实数据规模下的索引性能。实施验收需在临时隔离库验证语法、外键、状态约束、默认规则、导入/导出往返与旧版本升级。
