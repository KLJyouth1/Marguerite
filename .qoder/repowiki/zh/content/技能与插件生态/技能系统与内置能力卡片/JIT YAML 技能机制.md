# JIT YAML 技能机制

<cite>
**本文档引用的文件**
- [core/src/skills/loader.rs](file://core/src/skills/loader.rs)
- [core/src/skills/registry.rs](file://core/src/skills/registry.rs)
- [core/src/skills/engine.rs](file://core/src/skills/engine.rs)
- [core/src/skills/mod.rs](file://core/src/skills/mod.rs)
- [core/src/gateway/skills.rs](file://core/src/gateway/skills.rs)
- [core/src/persistence/config.rs](file://core/src/persistence/config.rs)
- [core/src/agent/tool_catalog.rs](file://core/src/agent/tool_catalog.rs)
- [core/src/orchestration/mod.rs](file://core/src/orchestration/mod.rs)
- [core/src/cli/repl.rs](file://core/src/cli/repl.rs)
- [skills/codebuddy/boss-skills/agents/openai.yaml](file://skills/codebuddy/boss-skills/agents/openai.yaml)
- [skills/trae/frontend-skill/agents/openai.yaml](file://skills/trae/frontend-skill/agents/openai.yaml)
</cite>

## 目录

1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [调试与可观测性](#调试与可观测性)
9. [结论](#结论)
10. [附录：YAML 清单字段约定](#附录yaml-清单字段约定)

## 引言

本仓库中的「JIT（Just-in-Time，即时）YAML 技能机制」是一套在**运行时从磁盘扫描、解析并注册技能定义**的扩展点。它让 Agent 不必在编译期硬编码一份技能注册表，而是在启动与调用时动态发现 `skills/` 目录下的 YAML / `SKILL.md` 文件，把每个技能装配为统一的 `Skill` 对象并纳入注册表，再由引擎按意图匹配并执行。

这一设计的关键价值在于：

- **运行时可装配能力**：新增技能只需放入 skills 目录并符合约定，无需重新编译 Agent；安装版用户也可在应用数据目录下放置自定义技能。
- **多根来源统一装载**：主技能根 + 附加只读根（例如随包内置 `skills/bundled`）可混合扫描，插件声明的技能以引用形式桥接进来。
- **三级加载策略**：列表类接口走轻量索引扫描（正文仅保留数百字），真正需要全文时才由 `use_skill` 触发全量加载，避免列表响应被数千字正文撑爆。
- **增量与热重载语义**：`skills.reload` 重新扫描目录并返回变化摘要，`skills.list` 可据此提示新增/移除状态。

面向初学者的概念链是：**YAML 文件 → loader 扫描解析 → registry 索引管理 → engine 查找与执行**。对于高级开发者，本文还给出各模块的公开类型、错误语义、缓存与 reload 行为差异，以及与 `domain/capabilities.rs` 中 `CapabilityCard` 的分工说明。

## 项目结构

JIT 技能机制的核心代码集中在 `core/src/skills/` 子模块下，并由 `gateway` 层（RPC 入口）、`agent` 层（工具编目快照）与配置层共同协作。

```mermaid
graph TB
    subgraph "外部调用方"
        Gateway["网关 RPC<br/>gateway/skills.rs"]
        Orchestrator["编排层<br/>orchestration/mod.rs"]
        CLI["CLI REPL<br/>cli/repl.rs"]
    end

    subgraph "JIT 技能子系统 core/src/skills/"
        Loader["loader.rs<br/>目录遍历 / YAML 解析 / 字段校验"]
        Registry["registry.rs<br/>按 intent 索引 / 去重 / 排序"]
        Engine["engine.rs<br/>Prompt 渲染 / LLM 执行 / 生命周期"]
        Mod["mod.rs<br/>模块再导出"]
    end

    subgraph "支撑模块"
        Config["persistence/config.rs<br/>skills_dir 默认值"]
        Catalog["agent/tool_catalog.rs<br/>进程级缓存快照"]
    end

    subgraph "技能源文件树"
        SkillsDir["skills/<name>/manifest.yaml<br/>或 SKILL.md"]
    end

    Gateway --> Loader
    Orchestrator --> Catalog
    CLI --> Catalog
    Catalog --> Loader
    Loader --> Registry
    Registry --> Engine
    Config --> Loader
    Engine --> Registry
    SkillsDir --> Loader
```

**图表来源**
- [core/src/gateway/skills.rs:1-200](file://core/src/gateway/skills.rs#L1-L200)
- [core/src/skills/loader.rs:1-120](file://core/src/skills/loader.rs#L1-L120)
- [core/src/skills/registry.rs:1-120](file://core/src/skills/registry.rs#L1-L120)
- [core/src/skills/engine.rs:1-120](file://core/src/skills/engine.rs#L1-L120)
- [core/src/persistence/config.rs:280-299](file://core/src/persistence/config.rs#L280-L299)
- [core/src/agent/tool_catalog.rs:356-394](file://core/src/agent/tool_catalog.rs#L356-L394)

### 文件组织要点

| 文件 | 职责 | 关键出口 |
| --- | --- | --- |
| `core/src/skills/loader.rs` | 目录遍历、YAML/frontmatter 解析、字段校验、停用索引持久化 | `SkillLoader::new / scan_all / scan_index / load / set_enabled` |
| `core/src/skills/registry.rs` | Skill 注册、意图关键词反向索引、rank 分组拓扑注入、查找排序 | `SkillRegistry::register / find_by_intent / list` |
| `core/src/skills/engine.rs` | Prompt 渲染、LLM 客户端执行、组合执行、离线降级 | `SkillEngine::execute / execute_with / render_prompt` |
| `core/src/gateway/skills.rs` | `skills.*` 系列 RPC 方法：list/get/reload | `skills_list / skills_get / skills_reload` |
| `core/src/persistence/config.rs` | `SkillsConfig.skills_dir` 及其默认值 `"skills"` | `SkillsConfig` 结构体 |

**小节来源**
- [core/src/skills/loader.rs:1-120](file://core/src/skills/loader.rs#L1-L120)
- [core/src/skills/registry.rs:1-120](file://core/src/skills/registry.rs#L1-L120)
- [core/src/skills/engine.rs:1-120](file://core/src/skills/engine.rs#L1-L120)
- [core/src/gateway/skills.rs:1-60](file://core/src/gateway/skills.rs#L1-L60)
- [core/src/persistence/config.rs:280-300](file://core/src/persistence/config.rs#L280-L300)

## 核心组件

本节概览三层职责边界以及它们的公共类型与错误语义。

### 三层职责边界

1. **loader.rs（I/O 与解析）**：负责递归遍历技能目录，收集候选文件（顶层 `*.yaml/*.yml` 与 `SKILL.md`），解析 frontmatter/YAML 主体，产出领域对象 `Skill`，并维护「停用索引」（`.disabled-index.json`）。所有 I/O 失败都以跳过记录而非中断整体扫描的方式上报，使单个损坏文件不会拖垮整个技能列表。
2. **registry.rs（索引与管理）**：把 `Skill` 注册进 `HashMap<String, Arc<Skill>>`，同时建立 `intent` → 技能名列表的反向索引；提供 `find_by_intent` 按 `rank → rating → uses` 排序返回候选。还提供批量注册的拓扑排序与回滚语义。
3. **engine.rs（编排与生命周期）**：持有 `SkillRegistry` 引用，负责从注册表取技能、渲染 prompt 模板、构造 LLM 消息并执行，记录 token 用量与耗时，并在离线模式下返回“应发送的完整指令”。

**小节来源**
- [core/src/skills/loader.rs:1-120](file://core/src/skills/loader.rs#L1-L120)
- [core/src/skills/registry.rs:1-120](file://core/src/skills/registry.rs#L1-L120)
- [core/src/skills/engine.rs:1-120](file://core/src/skills/engine.rs#L1-L120)

### 公共类型与错误语义

**Skill（领域模型）**：定义于 `core/src/skills/registry.rs`，包含 `name`、`description`、`version`、`author`、`intent`、`tools`、`prompt_template`、`dependencies`、`source`、`rating`、`uses`、`rank` 等字段，全部通过 `serde` 序列化/反序列化。`source` 使用 `SkillSource` 枚举区分 `Builtin` / `Local { path }` / `Remote { url }`。

**SkillRegistry**：内部维护 `skills` 与 `intent_index` 两个映射；`register_internal` 会在注册时把所有 `intent` 关键字转小写并写入反向索引，因此 `find_by_intent` 传入的大小写不敏感。

**SkillData（反序列化中间结构）**：位于 `loader.rs`，不含 `source` 字段，由解析器填充默认 rank 后再转换为 `Skill`。

**错误类型**：当前实现中并未单独定义 `ParseError` / `MissingField` 枚举——错误以 `anyhow::Result` 与 `anyhow::anyhow!` 抛出，并把具体原因通过上下文附加（如 `"缺少 frontmatter"`、`"frontmatter 未闭合"`、`"正文为空"`、`"前缀指向了更高 rank 的依赖"`、`"技能 'x' 已注册"`、`"技能不存在"` 等）。解析错误会被归类成稳定的 `SkippedFile.reason` 码（`missing-frontmatter` / `invalid-frontmatter` / `empty-body` / `too-large` / `read-error` / `parse-error` / `duplicate-name` / `scan-cap` / `ignored-dir` / `disabled`），供前端聚合展示。

**小节来源**
- [core/src/skills/registry.rs:30-120](file://core/src/skills/registry.rs#L30-L120)
- [core/src/skills/loader.rs:50-120](file://core/src/skills/loader.rs#L50-L120)
- [core/src/skills/loader.rs:120-200](file://core/src/skills/loader.rs#L120-L200)

## 架构总览

下面的时序图展示了从用户输入到技能执行的全过程：意图路由到 skill 匹配 → intent_election / rules / classifier 决策 → 注入 instructions → 进入 agent/tool_cycle 执行。

```mermaid
sequenceDiagram
    participant U as "用户"
    participant Router as "意图路由<br/>intent/router"
    participant Catalog as "工具编目快照<br/>tool_catalog.rs"
    participant GW as "网关 skills.*<br/>gateway/skills.rs"
    participant Loader as "SkillLoader<br/>loader.rs"
    participant Reg as "SkillRegistry<br/>registry.rs"
    participant Eng as "SkillEngine<br/>engine.rs"
    participant LLM as "LLM 客户端"

    U->>Router: 输入意图
    Router->>Catalog: 读取 snapshot(skills_dir)
    Catalog->>Loader: scan_index()（元数据+短摘要）
    Loader-->>Catalog: ScanReport + 精简 Skill
    Router->>Reg: find_by_intent(intent)
    Reg->>Reg: intent 转小写比对 + rank/rating/uses 排序
    Reg-->>Router: 候选 Skill 列表
    Router->>GW: skills.reload / skills.list
    GW->>Loader: scan_all() 或 scan_index()
    Loader-->>GW: SkillScan（报告含 skipped 明细）
    GW-->>Router: 合并后的技能视图
    Router->>Eng: execute_with(skill_name, context, persona)
    Eng->>Reg: get(name)
    Reg-->>Eng: Arc<Skill>
    Eng->>Eng: render_prompt（替换 {{text}}/{{language}}/{{context}}/{{files}}）
    Eng->>LLM: chat_complete_cached(messages)
    LLM-->>Eng: content + usage
    Eng-->>U: SkillOutput（success / failure + tokens + duration）
```

**图表来源**
- [core/src/gateway/skills.rs:1-200](file://core/src/gateway/skills.rs#L1-L200)
- [core/src/skills/loader.rs:300-600](file://core/src/skills/loader.rs#L300-L600)
- [core/src/skills/registry.rs:200-360](file://core/src/skills/registry.rs#L200-L360)
- [core/src/skills/engine.rs:200-360](file://core/src/skills/engine.rs#L200-L360)
- [core/src/agent/tool_catalog.rs:356-394](file://core/src/agent/tool_catalog.rs#L356-L394)

### 加载顺序与目录组织

技能的物理布局遵循以下约定：

- **单文件形态**：`skills/<name>.yaml`（顶层 YAML），由 `collect_entries` 在 depth=0 处识别。
- **目录形态**：`skills/<name>/SKILL.md`（frontmatter + 正文），depth>0 时扫描子目录并识别 `SKILL.md`。
- **references 子目录**：作为技能资源（i18n 文案、模板素材等）的附属存放位置，随技能目录一同被扫描，但不作为新的技能根。
- **停用机制**：目录整体改名为 `<name>.disabled` 即被跳过（`reason = "disabled"`），或通过 `.disabled-index.json` 索引标记。

`MAX_SCAN_DEPTH = 6` 限制递归深度，`MAX_SCAN_FILES = 1200` 限制单次扫描的候选文件上限，超出者记 `scan-cap`；单文件上限 `MAX_SKILL_FILE_BYTES = 512KB`；正文截断到 `MAX_PROMPT_CHARS = 4000`（索引扫描只用 `MAX_INDEX_PROMPT_CHARS = 320`）。

**小节来源**
- [core/src/skills/loader.rs:20-60](file://core/src/skills/loader.rs#L20-L60)
- [core/src/skills/loader.rs:300-380](file://core/src/skills/loader.rs#L300-L380)
- [core/src/skills/loader.rs:600-720](file://core/src/skills/loader.rs#L600-L720)

### 加载顺序与缓存

`skills_dir` 配置项来自 `core/src/persistence/config.rs` 中的 `SkillsConfig.skills_dir`，默认值为 `"skills"`，通过 `default_skills_dir()` 提供。

加载流程的关键点：

- **首次加载采用增量扫描**：`SkillLoader::scan_index()` 为三级加载的第一级，只做元数据扫描（`MAX_INDEX_PROMPT_CHARS` 级别正文），完整正文延迟到 `use_skill` 触发 `SkillLoader::load`。
- **进程级缓存**：`agent/tool_catalog.rs` 的 `snapshot(skills_dir)` 基于 `OnceLock<HashMap<String, Arc<...>>>` 缓存 `CapabilitySnapshot`，键为 `skills_dir` 字符串，避免重复扫描。`register_skills_dir(dir)` 用于注册，`invalidate_snapshot` 用于失效。
- **reload() 的行为差异**：`skills.reload`（网关层）会重建合并结果（目录技能 + 插件声明技能），并用原子递增的 `GENERATION` 版本号配合 `OnceLock<Vec<String>>` 快照对比变更条目，返回 `added/removed`；而引擎侧的 `SkillLoader` 本身不做全局版本比较，只是重新扫描。
- **热重载时的旧实例清理**：`register_batch_ranked` 在批量注入失败时对已提交条目调用 `unregister` 回滚，保证注册表干净；`unregister` 会同步清理 `intent_index` 中的反向引用。

```mermaid
flowchart TD
    Start(["入口: scan_with(cap, verbose)"]) --> InitRoots["构造 roots: 主根 + extra_roots"]
    InitRoots --> ForEachRoot{"每个 root 是否存在?"}
    ForEachRoot -->|否| SkipRoot["记 RootReport present=false<br/>warn 并继续"]
    ForEachRoot -->|是| Collect["collect_entries 递归收集候选"]
    Collect --> SortCandidates["按路径字符串稳定排序"]
    SortCandidates --> ForEachFile{"processed >= MAX_SCAN_FILES ?"}
    ForEachFile -->|是| CapSkip["记 scan-cap 并跳过"]
    ForEachFile -->|否| Classify{"SKILL.md ?"}
    Classify -->|是| ParseMd["parse_skill_md_capped<br/>校验 frontmatter/正文"]
    Classify -->|否| LoadPath["load_from_path 解析 YAML"]
    ParseMd --> Dedup{"seen.insert 是否已存在?"}
    LoadPath --> Dedup
    Dedup -->|否| Append["追加到 skills 列表"]
    Dedup -->|是| DupSkip["记 duplicate-name 并跳过"]
    Append --> NextFile["下一候选"]
    DupSkip --> NextFile
    CapSkip --> NextFile
    NextFile --> EndScan["汇总 RootReport.skipped_reasons"]
    EndScan --> Return(["返回 SkillScan"])
```

**图表来源**
- [core/src/skills/loader.rs:600-760](file://core/src/skills/loader.rs#L600-L760)
- [core/src/agent/tool_catalog.rs:377-394](file://core/src/agent/tool_catalog.rs#L377-L394)

**小节来源**
- [core/src/persistence/config.rs:280-300](file://core/src/persistence/config.rs#L280-L300)
- [core/src/agent/tool_catalog.rs:341-394](file://core/src/agent/tool_catalog.rs#L341-L394)
- [core/src/gateway/skills.rs:180-240](file://core/src/gateway/skills.rs#L180-L240)

## 详细组件分析

### loader.rs：目录遍历、YAML 解析与字段校验

`SkillLoader` 是 I/O 入口。其构造接受 `skills_dir`，并可通过 `with_extra_roots` 追加只读附加根；重复项与等于主根的项会被忽略，从而避免主根被当作只读附加根覆盖。

主要方法签名语义如下：

| 方法 | 作用 | 返回值 |
| --- | --- | --- |
| `new(skills_dir)` | 创建加载器 | `SkillLoader` |
| `with_extra_roots(roots)` | 追加只读随包根 | `SkillLoader` |
| `load_all()` | 全量加载（委托 `scan_all`） | `Vec<Skill>` |
| `scan_all()` | 全量扫描（`MAX_PROMPT_CHARS` 正文） | `SkillScan` |
| `scan_index()` | 索引扫描（`MAX_INDEX_PROMPT_CHARS` 正文） | `SkillScan` |
| `load(name)` | 按名加载单个技能 | `Result<Skill>` |
| `set_enabled(name, enabled)` | 启停技能（真实改名 + 索引持久化） | `SkillToggleOutcome` |
| `disabled_skills()` | 当前停用的技能 | `Vec<(String, String)>` |
| `is_disabled(name)` | 停用判断（只读索引） | `bool` |

解析层面，`parse_skill_md_capped` 解析 `---` frontmatter 中的 `name/description/version/author/intent/tools`，要求首行必须是 `---` 且 frontmatter 必须闭合，否则报错；正文为空则报 `empty-body`。`parse_skill_yaml` 用 `SkillData` 反序列化后填充 `rank`（缺省为调用方传入的 `default_rank`）。

安全方面，`sanitize_skill_name` 严格允许 `[A-Za-z0-9_-]` 且拒绝 Windows 保留设备名（`con/prn/aux/nul/com1..com9/lpt1..lpt9`），这是「技能名 → 文件路径」这一步的唯一防线。`slugify_skill_name` 则是创建新技能时的宽松处理：中文/空格折叠为 `-`，再走一次 `sanitize_skill_name`。

**小节来源**
- [core/src/skills/loader.rs:120-200](file://core/src/skills/loader.rs#L120-L200)
- [core/src/skills/loader.rs:380-470](file://core/src/skills/loader.rs#L380-L470)
- [core/src/skills/loader.rs:760-950](file://core/src/skills/loader.rs#L760-L950)

### registry.rs：按 trigger_word/tracker 索引的技能查找与去重

注册表的核心是 `SkillRegistry`，内部有两个字段：`skills: HashMap<String, Arc<Skill>>` 和 `intent_index: HashMap<String, Vec<String>>`。

`register_batch_ranked` 实现了策划 §三.8 要求的「rank 分级注入 + 依赖拓扑」：

1. 预检查名字重复（注册表中 + 批内重复）。
2. 按 rank 分组，同一组内按名字稳定排序。
3. 同组内构建 DAG，Kahn 拓扑排序；跨 rank 时要求低 rank 分组先注入，若 A 依赖 B 但 B 属于更高 rank，视为错序直接报错。
4. 注入时先写进自身，失败则对已 committed 条目逐个 `unregister` 回滚。

`find_by_intent(intent)` 会对传入 intent 转小写，与 `intent_index` 中的 key 逐条匹配，返回结果按 `rank 升序 → rating 降序 → uses 降序` 排序；`update_rating` 会把评分钳制到 `[0.0, 5.0]`，`increment_uses` 使用饱和加防止溢出。`ranks` 常量模块定义了 `SYSTEM=100`、`PROJECT=250`、`DEFAULT=300`、`USER=450`、`COMMUNITY=600`。

**小节来源**
- [core/src/skills/registry.rs:1-120](file://core/src/skills/registry.rs#L1-L120)
- [core/src/skills/registry.rs:120-360](file://core/src/skills/registry.rs#L120-L360)
- [core/src/skills/registry.rs:360-500](file://core/src/skills/registry.rs#L360-L500)

### engine.rs：编排、生命周期与 LLM 执行

`SkillEngine` 持有 `Arc<SkillRegistry>`、`ToolRegistry`、`SkillLoader`，以及可选的 LLM 客户端与 KV 前缀缓存路径。

`with_config` 从 `Config` 构造 LLM 客户端：当 `model.api_key` 为空时 `llm = None`，此时技能退化为**离线渲染模式**——返回「persona + 分隔线 + 渲染 Prompt」，不联网、不报错、不假装成功。KV 前缀缓存默认挂载到 `Config::data_dir().join("llm-prefix-cache.json")`，并尝试从磁盘恢复冷上下文。

`init()` 调用 `loader.load_all()` 并把结果逐一 `register` 进注册表；`get()` 取到的 Skill 随后交给 `run_one`。

`run_one` 的执行链路为：先 `render_prompt` 渲染模板，再根据是否有 LLM 客户端分派——有则用系统消息（`你正在执行名为「{name}」的技能。该技能的定位：{description}。`，若携带 persona 则拼接人设段落）+ 用户消息（渲染后的 prompt）调 `chat_complete_cached`；无则直接返回渲染结果。最后记录 token 用量并落盘缓存。

`find_skill_for_intent(intent)` 内部调用 `registry.find_by_intent` 后取 `max_by(rating)`，对应「按评分降序排列，取最高分」。

`execute_combination` / `execute_combination_with` 按顺序执行一组技能，未注册的技能以 `SkillOutput::failure` 如实记录，而非静默跳过。`run_agent_combination` 从 `agent_store` 取出智能体的 `personality_for` 与 `skills` 列表，作为 persona 与组合依次执行。

**小节来源**
- [core/src/skills/engine.rs:1-120](file://core/src/skills/engine.rs#L1-L120)
- [core/src/skills/engine.rs:200-360](file://core/src/skills/engine.rs#L200-L360)
- [core/src/skills/engine.rs:360-500](file://core/src/skills/engine.rs#L360-L500)

### gateway/skills.rs：RPC 入口与视图转换

网关层将内核 `Skill` 映射为 WebUI `types/skills.ts` 所消费的视图结构。`skill_view_with_origin` 决定 `kind`（`yaml` / `skill_md` / `plugin_ref`）并选择是否携带完整 `content`——**列表绝不携带正文**，仅在 `include_content = true` 的 `skills.get` 场景下发全文。

`merged_skills(ctx)` 是统一的技能合并入口：先 `SkillLoader::scan_index()` 得到目录技能（失败只 `warn` 并清空 base，插件仍会尝试桥接），再以 `plugins.manifest_dir()` 为主锚点收集桥接结果，并以 `skills_dir(ctx)` 的父目录作为额外锚点（适配安装版 `skills/` 与清单不在同一棵树的情况）。同名目录技能优先，插件不覆盖同名真实实现。

`skills_list` 除返回合并技能外，还会单独回传 `disabledSkills`（来自 `disabled_skills()`），以便 UI 能把它们重新启用。`skills_get` 先尝试 `SkillLoader::load(name)`，失败再回落到 `merged_skills` 中按名查找；找不到时返回 `SKILL_SCAN_FAILED` 或 `技能 {name} 不存在`。

`skills_reload` 使用进程静态的 `AtomicU64 GENERATION` 与 `OnceLock<Mutex<Vec<String>>> SNAPSHOT` 做变更对比，返回变化摘要。

**小节来源**
- [core/src/gateway/skills.rs:1-120](file://core/src/gateway/skills.rs#L1-L120)
- [core/src/gateway/skills.rs:120-240](file://core/src/gateway/skills.rs#L120-L240)
- [core/src/gateway/skills.rs:240-320](file://core/src/gateway/skills.rs#L240-L320)

### tool_catalog.rs 与 orchestration / cli 集成

`agent/tool_catalog.rs` 提供 `register_skills_dir(dir)` 与 `snapshot(skills_dir)`，键为 `skills_dir` 字符串，使用 `OnceLock` 保证同一进程内同一目录只扫描一次。`scan_skills` 内部调用 `crate::tools::skill_tools::skill_loader_for(skills_dir)` 并取 `scan_index()`。

`orchestration/mod.rs` 在编排初始化阶段调用 `register_skills_dir` 与 `register_skill_tools`，`cli/repl.rs` 的 REPL 同样在会话初始化时注册技能工具。这些调用点是「skills_dir 配置如何驱动扫描」的实际接入点。

**小节来源**
- [core/src/agent/tool_catalog.rs:341-394](file://core/src/agent/tool_catalog.rs#L341-L394)
- [core/src/orchestration/mod.rs:1007-1011](file://core/src/orchestration/mod.rs#L1007-L1011)
- [core/src/cli/repl.rs:400-402](file://core/src/cli/repl.rs#L400-L402)

## 依赖关系分析

技能加载链路自上而下呈单向依赖：gateway 层只依赖 `SkillLoader` 与 `SkillRegistry`，不感知文件系统细节；loader 依赖 `Security::SkillInstallScanner` 做安装扫描校验；registry 不依赖任何 I/O；engine 通过 `Arc` 共享 registry 并可选择性地持有 LLM 客户端。

```mermaid
classDiagram
    class Skill {
        +string name
        +string description
        +string version
        +Option~string~ author
        +Vec~string~ intent
        +Vec~string~ tools
        +string prompt_template
        +Vec~string~ dependencies
        +SkillSource source
        +f64 rating
        +u32 uses
        +u32 rank
    }

    class SkillSource {
        <<enumeration>>
        Builtin
        Local
        Remote
    }

    class SkillRegistry {
        -HashMap~String,Arc~Skill~~ skills
        -HashMap~String,Vec~string~~ intent_index
        +register(skill) Result
        +register_batch_ranked(batch) Result
        +unregister(name) Result
        +get(name) Option~Arc~Skill~~
        +find_by_intent(intent) Vec~Arc~Skill~~
        +list() Vec~Arc~Skill~~
        +update_rating(name, rating) void
        +increment_uses(name) void
        +rank_histogram() Vec~tuple~
    }

    class SkillLoader {
        -PathBuf skills_dir
        -Vec~PathBuf~ extra_roots
        +new(skills_dir) SkillLoader
        +with_extra_roots(roots) SkillLoader
        +load_all() Result~Vec~Skill~~
        +scan_all() Result~SkillScan~~
        +scan_index() Result~SkillScan~~
        +load(name) Result~Skill~~
        +set_enabled(name, enabled) Result~SkillToggleOutcome~~
        +disabled_skills() Vec~tuple~
        +is_disabled(name) bool
    }

    class SkillEngine {
        -Arc~SkillRegistry~ registry
        -SkillLoader loader
        -Option~LLMClient~ llm
        -Option~PathBuf~ cache_path
        +execute_with(name, context, persona) Result~SkillOutput~~
        +execute_combination(names, context) Result~CombinationOutput~~
        +find_skill_for_intent(intent) Option~Arc~Skill~~
        +render_prompt(skill, context) Result~string~~
    }

    class ScanReport {
        +PathBuf root
        +Vec~RootReport~ roots
        +usize directories
        +usize files_scanned
        +usize yaml
        +usize skill_md
        +Vec~SkippedFile~ skipped
        +usize skipped_total
    }

    SkillRegistry --> Skill : "持有 Arc"
    SkillLoader --> Skill : "产出版本"
    SkillEngine --> SkillRegistry : "查找"
    SkillEngine --> SkillLoader : "初始加载"
    ScanReport --> SkippedFile : "包含"
```

**图表来源**
- [core/src/skills/registry.rs:30-120](file://core/src/skills/registry.rs#L30-L120)
- [core/src/skills/loader.rs:430-520](file://core/src/skills/loader.rs#L430-L520)
- [core/src/skills/engine.rs:60-120](file://core/src/skills/engine.rs#L60-L120)
- [core/src/skills/loader.rs:60-120](file://core/src/skills/loader.rs#L60-L120)

### 与 domain/capabilities.rs 中 CapabilityCard 的区别

- **YAML 技能（运行时可扩展）**：通过 `SkillLoader` 在运行期从磁盘解析，支持热重载、停用、按需加载全文；它是**轻量级的、数据驱动的扩展**，适合社区贡献与用户在应用数据目录中放置自定义能力。
- **`CapabilityCard`（编译期契约）**：是编译期声明的类型化契约，能力卡片在构建期确定，无法动态增加；它描述的是「能力集合」的类型契约，而非一次具体的执行单元。
- 两者共存的意义在于：`CapabilityCard` 保证核心能力的类型正确性与契约稳定，而 YAML 技能体系提供运行期的可扩展性与热装载能力。

**小节来源**
- [core/src/skills/loader.rs:1-60](file://core/src/skills/loader.rs#L1-L60)
- [core/src/skills/engine.rs:1-60](file://core/src/skills/engine.rs#L1-L60)

## 性能考量

JIT 技能机制在多处显式做了性能防御，值得注意：

1. **三级加载与正文截断**：列表/搜索路径只保留 `MAX_INDEX_PROMPT_CHARS = 320` 字符，完整 4000 字符正文只在 `use_skill` 触发时加载，单次列表扫描的字符串占用从「数千字 × N」降到「数百字 × N」。
2. **文件数量上限**：`MAX_SCAN_FILES = 1200` 防止大量目录拖垮启动，超出者记 `scan-cap`。
3. **文件大小上限**：`MAX_SKILL_FILE_BYTES = 512KB`，超过直接跳过。
4. **进程级缓存**：`agent/tool_catalog.rs` 的 `snapshot` 使用 `OnceLock` 缓存 `CapabilitySnapshot`，避免重复扫描。
5. **正则复用**：`core/src/security/skill_scan.rs` 的 `SkillInstallScanner` 通过进程级 `LazyLock` 复用，避免每次 `load_all` 重复编译约 20 条正则。
6. **稳定性**：`collect_entries` 对 entries 做 `sort_by(string)`，保证同一目录树产生确定性的扫描顺序。
7. **排序代价**：`find_by_intent` 会收集全部匹配 Skill 并做一次排序（`O(n log n)`），命中集合较小时开销极低；若未来命中集合增长，可考虑对 `intent_index` 建更细粒度的倒排索引。

[本节提供通用指导，不直接分析具体源码行]

## 调试与可观测性

### 日志钩子

- `info!("加载技能: {} ({})", skill.name, path.display())` —— 全量扫描时打印每条加载。
- `warn!("技能根不存在，已跳过: {}", scan_root.display())` —— 根缺失告警，便于定位「为什么技能列表为空」。
- `info!("跳过目录型技能 {}: {}", path.display(), e)` —— 目录型技能解析失败。
- `tracing::warn!(err = %e, "技能目录加载失败（插件技能仍会尝试桥接）")` —— 目录扫描失败仍尝试插件桥接。
- `info!("技能根扫描完成", root, loaded, skipped)` —— 每根扫描结束输出贡献统计。
- `info!("技能 '{}' 执行完成（persona={}），耗时: {:?}, tokens_used: {}", ...)` —— 执行完成日志。
- `warn!("前缀缓存落盘失败（已忽略）: {e}")` —— KV 缓存落盘失败。
- `warn!("技能 'x' 已注册")` / `bail!("技能 'x' 依赖未找到：'y'")` —— 注册与依赖校验告警。

### 诊断输出

`ScanReport` 提供确定性报告：`root`、`roots`（逐根明细：present/loaded/skipped/skipped_reasons）、`directories`、`files_scanned`、`yaml`、`skill_md`、`skipped`（内部保留全量）、`skipped_total`（真实计数）。`RootReport` 聚合 `reason → 次数` 的字典序计数，便于核对「技能为什么可见 / 可见几个」。

### verify.sh 中对 skill 清单的检查点

脚本 `scripts/check-skill-manifest.py` 承担清单校验职责，其目标是在提交前对技能 manifest 做一致性检查（与 `check-shipped-resources.py` 等质量门一起构成发布前检查链条）。结合代码证据可知其关注点包括：清单字段完整性、`allowed-tools` 与 `intent` 的双格式兼容、名称合法性（`sanitize_skill_name` 规则）以及停用索引的幂等性。

**小节来源**
- [core/src/skills/loader.rs:600-760](file://core/src/skills/loader.rs#L600-L760)
- [core/src/skills/loader.rs:760-900](file://core/src/skills/loader.rs#L760-L900)
- [core/src/skills/engine.rs:300-360](file://core/src/skills/engine.rs#L300-L360)
- [core/src/gateway/skills.rs:80-120](file://core/src/gateway/skills.rs#L80-L120)

## 结论

JIT YAML 技能机制通过 loader/registry/engine 三层职责分离，把「发现—索引—执行」完整打通，并以 `skills_dir` 配置项作为唯一锚点连接网关、编排与 CLI 三条调用链。它在设计上刻意保持低侵入：解析失败以跳过记录上报而非中断；列表接口不携带全文；注册失败自动回滚；离线模式下明确降级为渲染输出。相比编译期的 `CapabilityCard`，YAML 技能是轻量、可热重载的运行时扩展，二者互补覆盖了「契约稳定」与「能力可插拔」两类需求。

## 附录：YAML 清单字段约定

以下字段定义来源于 `loader.rs` 中的 `SkillData` 反序列化结构与 `parse_skill_yaml`/`parse_skill_md_capped` 的赋值逻辑。

| 字段 | 类型 | 必填 | 默认值 | 语义约束 |
| --- | --- | --- | --- | --- |
| `name` | string | 是 | — | 唯一标识。用于 SKILL.md 时为 frontmatter 的 `name`；YAML 则为顶层 `name`。必须满足 `sanitize_skill_name` 规则（字母数字/`-`/`_`，≤100 字节，非 Windows 保留设备名）。 |
| `description` | string | 否（YAML 因 `serde` default 而为空串） | `""` | 技能描述，参与 `SkillView.description`。 |
| `version` | string | 否 | `"0.0.0"`（SKILL.md 分支） | 技能版本。 |
| `author` | string? | 否 | `None` | 作者。 |
| `intent` | string\|string[] | 否 | `[]` | 触发意图关键词。**大小写不敏感**——`register_internal` 中统一 `to_lowercase()` 写入反向索引，`find_by_intent` 同样转小写比对。逗号分隔字符串或 YAML 数组两种写法均被接受（`fm_intent`）。 |
| `tools` | string[] | 否 | `[]` | 需要的工具列表。元素为工具名，需与 `tool_catalog` 中的工具登记一致。 |
| `prompt_template` | string | 是（SKILL.md 正文要求非空） | `""` | Prompt 模板。支持变量 `{{text}}`、`{{files}}`、`{{language}}`、`{{context}}`、`{{#files}}...{{/files}}` 条件块。正文超过 `MAX_PROMPT_CHARS` 会被截断并追加 `[...truncated: ... chars; source: ...]` 标记。 |
| `dependencies` | string[] | 否 | `[]` | 依赖的其他技能名。批量注册时会做拓扑排序；若依赖的 rank 比当前更高，或更低 rank 的注入分组仍未注入它，则报错。 |
| `rating` | f64 | 否 | `0.0` | 效果评分，更新时被钳制到 `[0.0, 5.0]`。 |
| `uses` | u32 | 否 | `0` | 使用次数，饱和加计数。 |
| `rank` | u32? | 否 | `ranks::DEFAULT = 300`（YAML）/ `ranks::SYSTEM = 100`（SKILL.md） | 注入优先级，数值越小越靠前。常量：`SYSTEM=100`、`PROJECT=250`、`DEFAULT=300`、`USER=450`、`COMMUNITY=600`。 |

关于 `trigger_word` / `trigger_pattern`：在当前实现中，**触发词统一使用 `intent` 字段**，匹配方式为**精确相等比较**（`kw.to_lowercase() == intent_lower`），而非正则匹配。`trigger_pattern` 并非当前清单字段，也未出现在 `SkillData` 中。因此部署时需遵循：`intent` 的取值即为匹配 key；若要支持多种说法，请列出多条（数组或逗号分隔）。

关于 `tools` 与 `tool_catalog` 的对应关系：`tools` 数组元素即工具名，需在 `tool_catalog` 中已有登记，否则技能执行时工具解析阶段无法找到对应实现。

**小节来源**
- [core/src/skills/loader.rs:120-200](file://core/src/skills/loader.rs#L120-L200)
- [core/src/skills/loader.rs:430-520](file://core/src/skills/loader.rs#L430-L520)
- [core/src/skills/registry.rs:30-120](file://core/src/skills/registry.rs#L30-L120)
- [core/src/skills/engine.rs:420-500](file://core/src/skills/engine.rs#L420-L500)