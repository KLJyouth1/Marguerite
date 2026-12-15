# Workbench 独立子项目

<cite>
**本文档引用的文件**
- [workbench/README.md](file://workbench/README.md)
- [workbench/packaging/package_workbench.py](file://workbench/packaging/package_workbench.py)
- [scripts/verify.sh](file://scripts/verify.sh)
- [docs/UNIFIED_WORKBENCH_MERGE_PLAN.md](file://docs/UNIFIED_WORKBENCH_MERGE_PLAN.md)
- [workbench/backend/marguerite_workbench/api.py](file://workbench/backend/marguerite_workbench/api.py)
- [workbench/backend/marguerite_workbench/auth.py](file://workbench/backend/marguerite_workbench/auth.py)
- [workbench/backend/marguerite_workbench/core_bridge.py](file://workbench/backend/marguerite_workbench/core_bridge.py)
- [workbench/backend/marguerite_workbench/memory.py](file://workbench/backend/marguerite_workbench/memory.py)
- [workbench/backend/marguerite_workbench/cli.py](file://workbench/backend/marguerite_workbench/cli.py)
</cite>

## 目录
1. [引言](#引言)
2. [项目结构与边界](#项目结构与边界)
3. [架构概貌：为何被剥离](#架构概貌为何被剥离)
4. [后端与前端的职责划分](#后端与前端的职责划分)
5. [packaging 与构建产出](#packaging-与构建产出)
6. [与统一工作区的合并计划](#与统一工作区的合并计划)
7. [与核心引擎的集成约束与解耦原则](#与核心引擎的集成约束与解耦原则)
8. [依赖关系分析](#依赖关系分析)
9. [在 workbench 下新增功能的推荐位置](#在-workbench-下新增功能的推荐位置)
10. [部署与测试影响](#部署与测试影响)
11. [结论](#结论)

## 引言

`workbench/` 是 Marguerite 仓库中一个**拥有独立版本号、独立打包流程、独立版本门禁**的子项目。它对外暴露的是一个独立的 FastAPI HTTP 服务（默认 `http://127.0.0.1:8011`），内置 React SPA，提供「文件智能 + LLM 实验台 + 智能体循环」的实验能力；同时提供一个 CLI（`python -m marguerite_workbench`）复用同一套 engine 对象，不走 HTTP 中转。

需要强调的是：**workbench 不纳入「四端共用同一引擎」的描述**。CLI / TUI / GUI / Web 四端共享的是 Rust `core/` 引擎及其 gateway；而 workbench 是一个 Python 侧车项目，仅通过 `core_bridge` 物理桥接核心存储（CoreSqlite），并不被 Rust 二进制直接导入，也不参与 Cargo workspace。它因此被视为**第五个入口**。

本专题停留在一级子节级别：不继续下沉到模块源码行级细节，只描述定位、边界、职责划分与合并影响。

## 项目结构与边界

权威布局定义见 `workbench/README.md`。顶层 `VERSION` 是唯一版本声明源，由 `packaging/check_version_sync.py` 强制与后端 API 前端声明保持同步。

| 位置 | 职责 |
|---|---|
| `workbench/VERSION` | 唯一版本来源（X.Y.Z） |
| `workbench/backend/marguerite_workbench/` | Python 包：engine · API · CLI · llmlab · ttc · agentloop |
| `workbench/backend/marguerite_workbench/tests/` | 71 个离线 pytest 用例（无需 API key） |
| `workbench/frontend/` | React SPA（原 workbench-web），registry 注册制面板 |
| `workbench/packaging/` | 构建→暂存→真启动验证→zip 一条龙，含版本漂移门禁 |
| `workbench/dist/` | 生成的分发 zip |

需要注意 `backend/marguerite_workbench/` 下的 `drama/`、`gelab/`、`llmlab/`、`office/` 在当前快照中内容为空目录，但它们的模块 import 仍被 `api.py` 等路径引用（例如 `from marguerite_workbench.gelab.router import router as gelab_router`），说明这些是**预留扩展点 / 支柱 A、B、C 的实现占位**，而非已就绪功能。

```mermaid
graph TB
    subgraph "Workbench 子项目"
        VERSION["VERSION<br/>单一版本源"]
        Backend["backend/marguerite_workbench/<br/>Python 包：engine · api · cli"]
        Tests["tests/<br/>71 个离线用例"]
        Frontend["frontend/<br/>React SPA"]
        Packaging["packaging/<br/>package_workbench.py<br/>check_version_sync.py"]
    end

    subgraph "外部依赖"
        CoreBridge["core_bridge.py<br/>物理桥接核心 store"]
        Pyengine["pyengine/<br/>OpenSquilla 微内核"]
    end

    VERSION --> Backend
    Tests --> Backend
    Frontend --> Backend
    Packaging --> Version
    Packaging --> Frontend
    Backend --> CoreBridge
    Backend -.同一哲学.-> Pyengine
```

**图表来源**
- [workbench/README.md:1-72](file://workbench/README.md#L1-L72)
- [workbench/packaging/package_workbench.py:1-200](file://workbench/packaging/package_workbench.py#L1-L200)

**本节来源**
- [workbench/README.md:1-72](file://workbench/README.md#L1-L72)
- [workbench/packaging/package_workbench.py:1-200](file://workbench/packaging/package_workbench.py#L1-L200)

## 架构概貌：为何被剥离

### 四个事实构成剥离原因

1. **语言栈完全不同**：workbench 后端是 Python（FastAPI + Uvicorn），前端是 React；而「四端」是 Rust CLI/TUI/GuI/Web 通过 gateway 访问 core。两者不是同一代码族。
2. **版本线相互独立**：文档注释明确记录实测值——引擎 `0.2.6`、workbench `1.1.0`。workbench 有自己的一套版本门禁，不参与 `check-version-sync.py` 那 9 处引擎检查。
3. **桥接而非导入**：workbench 不导入 core 的 Rust crate，也不被 Rust 侧显式引用。它与核心的连接只有 `core_bridge` 这一条物理通道。
4. **自有打包产物**：`package_workbench.py` 产出的 `Marguerite_Workbench_<ver>.zip` 自带 `requirements.txt`、`start.bat` / `start.ps1` / `start.sh`，用户解压即用，端口 `8011` 独立于 webui 的 `18790`。

`docs/UNIFIED_WORKBENCH_MERGE_PLAN.md` 将 workbench 标注为「**子项目，不变**」，并保留在工作区合并后的树中；其架构图同样把它画进「Python 侧车层」而非核心引擎。这印证了设计取向：**合并的是项目根目录结构，而不是把 workbench 的代码搬进 core。**

### 版本与端口对照

| 组件 | 技术栈 | 端口 | 版本管理 |
|---|---|---|---|
| CLI / TUI / GUI / Web（四端） | Rust core + gateway | 18790（Web） | core/Cargo.toml |
| Workbench | Python FastAPI + React | 8011 | `workbench/VERSION` + `api.py` + `frontend package.json` |
| pyengine | OpenSquilla 微内核 | 由 gateway 调度 | 独立 |

**本节来源**
- [docs/UNIFIED_WORKBENCH_MERGE_PLAN.md:1-200](file://docs/UNIFIED_WORKBENCH_MERGE_PLAN.md#L1-L200)
- [scripts/verify.sh:1628-1633](file://scripts/verify.sh#L1628-L1633)
- [workbench/README.md:1-72](file://workbench/README.md#L1-L72)

## 后端与前端的职责划分

### 后端：FastAPI 应用 + 领域模块

后端以 `api.py` 中的 `app = FastAPI(...)` 为中心，在 `lifespan` 中构造单例 `Workbench`（workspace + engines）挂到 `app.state.wb`，所有路由通过 `wb(request)` 依赖注入获取。主要职责分块如下：

| 模块 | 职责 |
|---|---|
| `api.py` | 路由装配、CORS 策略、Bearer 认证中间件、`lifespan` 生命周期 |
| `auth.py` | 绑定地址安全策略、token 校验、CORS preflight 判别 |
| `core_bridge.py` | 7 层记忆的物理桥接（CoreSqlite / Local 双后端） |
| `memory.py` | `MemoryEngine` 委托层，保持兼容重导出 |
| `kb.py` | 知识库索引与搜索 |
| `research.py` | 联网研究 |
| `expert_teams.py`、`task_board.py` | 专家团队与任务看板 |
| `cli.py` | 复用同一 engine 对象的 CLI 门面 |
| `gelab/`、`drama/`、`llmlab/`、`office/` | 支柱 A/B/C 扩展占位，路由与模型在此组装 |

### 前端：React SPA + registry 面板

`workbench/frontend/src/` 按 convention 组织为 `api/`、`components/ui/`、`features/`、`hooks/`、`lib/`、`store/`、`styles/`、`types/`。`README.md` 指出其主题契约需与 `webui` 的 `tokens.css` 同步（蓝主 + 橙强），且开发模式通过 Vite 代理 `/api → :8011`。

```mermaid
graph TB
    DevClient["开发者浏览器<br/>:5173 (Vite dev)"]
    SPAClient["生产 React SPA<br/>index.html"]
    API["FastAPI app<br/>port 8011"]
    Router["gelab router<br/>路由挂载"]
    WB["Workbench(engine)<br/>files/kb/memory/experts"]
    Bridge["core_bridge.CoreBridge<br/>CoreSqlite / Local"]
    Auth["BearerAuthMiddleware"]
    CORS["CORSMiddleware"]

    DevClient -->|"Proxy /api"| API
    SPAClient --> API
    API --> Auth
    Auth --> CORS
    API --> Router
    Router --> WB
    WB --> Bridge
```

**图表来源**
- [workbench/backend/marguerite_workbench/api.py:1-200](file://workbench/backend/marguerite_workbench/api.py#L1-L200)
- [workbench/backend/marguerite_workbench/auth.py:1-200](file://workbench/backend/marguerite_workbench/auth.py#L1-L200)
- [workbench/README.md:1-72](file://workbench/README.md#L1-L72)

**本节来源**
- [workbench/backend/marguerite_workbench/api.py:1-200](file://workbench/backend/marguerite_workbench/api.py#L1-L200)
- [workbench/backend/marguerite_workbench/auth.py:1-200](file://workbench/backend/marguerite_workbench/auth.py#L1-L200)
- [workbench/backend/marguerite_workbench/memory.py:1-80](file://workbench/backend/marguerite_workbench/memory.py#L1-L80)

## packaging 与构建产出

`package_workbench.py` 实现「构建→暂存→真启动验证→zip」五步流水线：

1. **检测版本**：读取 `VERSION` 并用正则从 `api.py` 的 `version="..."` 抽取另一处声明，两者不一致即抛错；这是**第二条版本线**的门禁。
2. **构建 Web**：调用 `npm run build`（要求 Node.js 在 PATH），产出 `frontend/dist/index.html`。
3. **Staging**：把 Python 包、静态资源、`requirements.txt`、`README.md`、`VERSION` 以及三个 `start.*` 启动器拷入 `dist/package_stage/marguerite-workbench-<ver>/`。
4. **真实启动验证**：以 uvicorn 在随机空闲回环端口拉起暂存产物，探测 `/api/health`、SPA index、SPA 资源、`/api/agent/tools`、`/harness/capabilities`，全部通过才认为合格。
5. **压缩输出**：生成 `workbench/dist/Marguerite_Workbench_<ver>.zip`。

验证阶段刻意使用临时数据目录与 `MARGUERITE_HOME`，避免触碰到真实的核心库；代理也通过空的 `ProxyHandler({})` 关闭系统代理回环劫持。这意味着**打包产出是真正自包含的**：解压后运行 start 脚本即可获得完整工作台。

```mermaid
flowchart TD
    Start(["执行 package_workbench.py"]) --> Detect["读取 VERSION 并与 api.py 的版本字段交叉比对"]
    Detect --> Verok{"版本一致?"}
    Verok -->|否| Fail["抛出 RuntimeError 并中止"]
    Verok -->|是| BuildWeb["npm run build frontend"]
    BuildWeb --> Stage["拷贝 Python 包 + dist/webapp + requirements.txt + VERSION + start.*"]
    Stage --> Boot["uvicorn 在自由回环端口启动暂存目录"]
    Boot --> Probe["依次探测 health / SPA index / SPA asset / tools / capabilities"]
    Probe --> Pass{"全部通过?"}
    Pass -->|否| Fail
    Pass -->|是| Zip["写入 workbench/dist/Marguerite_Workbench_&lt;ver&gt;.zip"]
    Zip --> End(["完成"])
```

**图表来源**
- [workbench/packaging/package_workbench.py:1-271](file://workbench/packaging/package_workbench.py#L1-L271)

**本节来源**
- [workbench/packaging/package_workbench.py:1-271](file://workbench/packaging/package_workbench.py#L1-L271)

## 与统一工作区的合并计划

`docs/UNIFIED_WORKBENCH_MERGE_PLAN.md` 的目标是把外层包装目录 `D:\Downloads\Marguerite` 与实际项目根 `.../marguerite` 合并为单一根，并让 CLI/TUI/GUI/Web 四端统一为单一工作台。该方案对 workbench 的定位非常清晰：

| 维度 | 现状 | 合并后约定 |
|---|---|---|
| 目录 | `Marguerite/workbench/` | `Marguerite/workbench/`（**位置不变**） |
| 角色 | 独立子项目 | 子项目，**不变** |
| 后端 | FastAPI on 8011 | FastAPI on 8011 |
| 前端 | React SPA | React SPA |
| 核心集成 | `core_bridge` 物理桥接 | `core_bridge` 物理桥接 |
| 构建 | `package_workbench.py` | 不受合并影响 |
| 版本线 | 1.1.0 独立 | 独立，与 core 引擎版互相独立 |

### 范围、优先级与影响面

- **范围**：Phase 1 只做目录归一（上移项目根、归档清理 `_archive`）、Phase 2 统一 Cargo workspace 配置与 Tauri `tauri.conf.json`、Phase 3 统一 README 与启动器命名、Phase 4 通过 `bash scripts/verify.sh --clean --all` 验收。workbench 不在 Phase 2 的 `Cargo.toml workspace = [...]` 列表内（该列表仅含 `core, gui/src-tauri, tui`），因此**不会被并入 cargo workspace**。
- **优先级**：workbench 属于待观察项。由于它已是「不变」的叶子节点，合并优先级低于目录归一与构建系统统一，但仍需在整体 `--all` 门禁中保持一致可用。
- **影响面**：主要影响路径字符串（旧 `%~dp0..` 多跳一层改为 `%~dp0`），以及 CI/CI 脚本中对 workbench 的识别方式。`scripts/verify.sh` 中 `--workbench`、`check_workbench_tests`、`check_workbench_version` 已在 R28 接入主入口，不再存在此前「71 个用例与版本检查没有任何门禁跑过」的问题。

```mermaid
graph LR
    MergePlan["统一工作台合并方案<br/>Phase 1 目录归一"] --> Root["单一项目根"]
    MergePlan --> Workspace["cargo workspace = core/gui/tui"]
    Root --> Keep["workbench/<br/>子项目，不变"]
    Workspace -.不含.-> Keep
    Keep --> Plan["仍随提交发布<br/>仍需 verify.sh --workbench"]
```

**图表来源**
- [docs/UNIFIED_WORKBENCH_MERGE_PLAN.md:1-200](file://docs/UNIFIED_WORKBENCH_MERGE_PLAN.md#L1-L200)
- [scripts/verify.sh:1611-1633](file://scripts/verify.sh#L1611-L1633)

**本节来源**
- [docs/UNIFIED_WORKBENCH_MERGE_PLAN.md:1-200](file://docs/UNIFIED_WORKBENCH_MERGE_PLAN.md#L1-L200)
- [scripts/verify.sh:1611-1633](file://scripts/verify.sh#L1611-L1633)

## 与核心引擎的集成约束与解耦原则

### 集成的唯一通道：core_bridge

`core_bridge.py` 是 workbench 与核心之间**唯一**的耦合点，承担两项职责：

- **核心存储直连（CoreSqlite 模式）**：探测并挂载 Marguerite 既有数据目录中的 SQLite 记忆库，把工作台的 `memory_items` 表放入同一份数据库，实现**物理共享**。
- **本地回退（Local 模式）**：发现不了核心库时回落到 `core_bridge.db`，保证离线与测试可运行。

两种后端暴露完全相同的接口（`store` / `query` / `layers_status` / `count` / `capabilities` 及异步对端），因此 `memory.MemoryEngine` 作为委托层只需转发，不需要感知底层是谁。

### 解耦原则

1. **不做函数式导入**：workbench 不 import core 的 Rust 符号，Rust 侧也无对应 `use workbench::*` 引用。连接是进程内的数据库文件，不是跨语言调用。
2. **嵌入算法字节级对齐**：`VEC_DIM = 256`、FNV-1a 参数、unigram+bigram、L2 归一化必须与 Rust `core/src/memory/long_term.rs` 的 `LocalEmbedding` 保持一致，否则语义空间错位会导致检索结果不一致。
3. **安全前置校验**：所有库文件路径先经 `security.safe_resolve` 处理，`api.py` 中请求体由 Pydantic 校验，不产生 `eval` 或反向 shell。
4. **no-op / 200 契约**：`memory.sync_to_core()` 在找不到核心库时返回成功但实际无动作，不调用方失败——这是一条明确的容错契约。
5. **向后兼容再导出**：`memory.py` 重新导出 `LAYER_DEFS` / `VEC_DIM` / `SIM_THRESHOLD` / `embed` / `cosine`，保证已有 KB / file_intel 消费者不因内部迁移而 break。

### 绑定与认证边界

`auth.py` 定义了默认仅绑定 `127.0.0.1` 的安全基线：绑定非回环地址时必须提供长度至少 32 位的强 token（`MARGERITE_API_TOKEN` 或别名 `MARGINERITE_WORKBENCH_TOKEN`）。`MARGINERITE_CORS_ALLOW_ALL` 只能用于放宽 origin，但启用后会关闭 credentials，防止凭据跨域泄露。Health 与 SPA 静态页保持公开以便客户端可达，业务 path（`/api/*` 和 `/memory/sync`、`/harness/capabilities`）受鉴权保护。

```mermaid
flowchart TD
    BindCheck["配置的绑定主机"] --> Loopback{"是回环?"}
    Loopback -->|是| Public["无 token 需求<br/>默认 127.0.0.1:8011"]
    Loopback -->|否| Token{"存在 >= 32 位 token?"}
    Token -->|否| Deny["抛出 BindSecurityError 拒绝启动"]
    Token -->|是| Allow["允许非回环启动"]
    Public --> SPA["SPA + /api/health 公开"]
    Allow --> SPA
    SPA --> Business["/api/* 及受保护根路径需 Bearer"]
```

**图表来源**
- [workbench/backend/marguerite_workbench/auth.py:1-200](file://workbench/backend/marguerite_workbench/auth.py#L1-L200)
- [workbench/backend/marguerite_workbench/core_bridge.py:1-120](file://workbench/backend/marguerite_workbench/core_bridge.py#L1-L120)

**本节来源**
- [workbench/backend/marguerite_workbench/core_bridge.py:1-120](file://workbench/backend/marguerite_workbench/core_bridge.py#L1-L120)
- [workbench/backend/marguerite_workbench/memory.py:1-80](file://workbench/backend/marguerite_workbench/memory.py#L1-L80)
- [workbench/backend/marguerite_workbench/auth.py:1-200](file://workbench/backend/marguerite_workbench/auth.py#L1-L200)

## 依赖关系分析

workbench 的依赖方向单向且浅：前端通过 Vite 代理访问后端；后端通过 fastapi/uvicorn/pydantic/httpx/pytest 支撑运行与测试；仅通过 `core_bridge` 读写字节流级的 memory 数据库。

```mermaid
graph TD
    FE["frontend/ (React SPA)"] --> BE["backend/marguerite_workbench (FastAPI)"]
    BE --> COREBR["core_bridge.CoreBridge<br/>SQLite 物理桥接"]
    BE --> KB["kb.py"]
    BE --> EXPERT["expert_teams.py"]
    BE --> TASK["task_board.py"]
    BE --> RESEARCH["research.py"]
    BE --> AGENT["agentloop.py"]
    CLIMOD["cli.py"] --- BE
    VERIFY["verify.sh --workbench"] --> PYTEST["pytest backend/tests"]
    VERIFY --> VSYNC["packaging/check_version_sync.py"]
    PACK["packaging/package_workbench.py"] --> VERIFY
```

**图表来源**
- [scripts/verify.sh:1611-1633](file://scripts/verify.sh#L1611-L1633)
- [workbench/packaging/package_workbench.py:1-200](file://workbench/packaging/package_workbench.py#L1-L200)

**本节来源**
- [scripts/verify.sh:1611-1633](file://scripts/verify.sh#L1611-L1633)
- [workbench/README.md:1-72](file://workbench/README.md#L1-L72)

## 在 workbench 下新增功能的推荐位置

| 要新增的内容 | 推荐位置 | 理由 |
|---|---|---|
| 新的 REST 路由 | `api.py` 中对应分组的新段 | 集中装配，通过 `Depends(wb)` 取得 engine |
| 新的 CLI verb | `cli.py` 的 `VERBS` 注册表 | 驱动表驱动派发的约定 |
| 新的记忆层能力 | `core_bridge.py` 与 `memory.py` | 修改 `LAYER_DEFS`、插入/查询语义 |
| 新的知识库能力 | `kb.py` | 与现有 ingest/search 风格一致 |
| 新的实验台支柱（A/B/C） | `gelab/`、`drama/`、`llmlab/`、`office/` | 各支柱目录按 `router.py` 注册制装配 |
| 新测试 | `backend/marguerite_workbench/tests/` | 保持在离线、无 key 的 pytest 集合中 |
| 新前端页面/特性 | `frontend/src/features/` 与 `api/` | 与 registry 面板约定一致 |
| 版本号变更 | 同时更新 `VERSION`、`api.py` 与 `frontend/package.json` | 否则 `check_version_sync.py` 失败 |
| 构建行为 | `packaging/package_workbench.py` | 只在确实改变产物内容时改 |

**边界提醒**：不要在 `core_bridge.py` 之外新增对核心 Rust 代码的调用；不要新增磁盘上的明文 token；不要把网络请求从 `localhost` 外发而不给 operator 显式开关；不要绕过 `security.safe_resolve` 解析用户提供的路径。

**本节来源**
- [workbench/backend/marguerite_workbench/api.py:1-200](file://workbench/backend/marguerite_workbench/api.py#L1-L200)
- [workbench/backend/marguerite_workbench/cli.py:1-200](file://workbench/backend/marguerite_workbench/cli.py#L1-L200)
- [workbench/backend/marguerite_workbench/core_bridge.py:1-120](file://workbench/backend/marguerite_workbench/core_bridge.py#L1-L120)
- [workbench/README.md:1-72](file://workbench/README.md#L1-L72)

## 部署与测试影响

### 部署侧

- **独立端口**：workbench 默认监听 `8011`（可由 `MARGINERITE_BIND_PORT` 覆盖），与 `webui` 的 `18790` 互不影响。发布 zip 解压即用。
- **独立数据目录**：验证流程通过 `MARGINERITE_DATA_DIR` 与 `MARGINERITE_HOME` 指向临时目录，不会污染既有 `~/.marguerite/sessions.db`；当 `core_bridge` 探测到核心库时才共享同一份文件。
- **安全基线**：只要绑定非回环地址就必须配置强 token，否则启动即失败（fail-fast）。
- **CORS 默认严格**：只允许 localhost 源；需要全网开放必须显式设置 `MARGINERITE_CORS_ALLOW_ALL`，且此时 credentials 被关闭。
- **原生桥接可选**：能否直连核心存储取决于运行时是否发现对应 SQLite，未找到则优雅降级到 Local，不中断服务。

### 测试侧

- **71 个离线用例**：`cd workbench/backend && python -m pytest marguerite_workbench/tests -q`，无需 API key。
- **两条门禁**：`verify.sh --workbench` 既跑 pytest 又执行 `check_version_sync.py`；二者已通过 `check_workbench_tests` 与 `check_workbench_version` 接入主入口，不再像历史注释所记那样「零门禁」。
- **版本门禁**：`VERSION` 与 `api.py` 的 version 字段不一致会中断打包。
- **E2E 级门禁**：`package_workbench.py` 的 `verify()` 拉起真实 uvicorn 实例并在回环端口做健康、SPA、tools、capabilities 全链路探针。

```mermaid
stateDiagram-v2
    [*] --> 未配置
    未配置 --> 本地绑定 : 默认 127.0.0.1
    未配置 --> 非回环 : 指定非回环 HOST
    非回环 --> 绑定失败 : 缺少强 token
    非回环 --> 启动成功 : token >= 32 位
    本地绑定 --> 启动成功
    启动成功 --> 已发现核心 : core_bridge 探测到
    启动成功 --> 本地模式 : 未找到核心库
    已发现核心 --> 共享存储 : memory_items 同库
    本地模式 --> 独立存储 : core_bridge.db
    共享存储 --> 测试 : pytest + 真启动验证
    独立存储 --> 测试
```

**图表来源**
- [workbench/packaging/package_workbench.py:200-271](file://workbench/packaging/package_workbench.py#L200-L271)
- [workbench/backend/marguerite_workbench/auth.py:1-200](file://workbench/backend/marguerite_workbench/auth.py#L1-L200)
- [scripts/verify.sh:1611-1633](file://scripts/verify.sh#L1611-L1633)

**本节来源**
- [workbench/packaging/package_workbench.py:200-271](file://workbench/packaging/package_workbench.py#L200-L271)
- [scripts/verify.sh:1611-1633](file://scripts/verify.sh#L1611-L1633)
- [workbench/backend/marguerite_workbench/auth.py:1-200](file://workbench/backend/marguerite_workbench/auth.py#L1-L200)

## 结论

Workbench 应被理解为**拥有独立生命周期与版本线的 Python 子项目**：独立的后端（FastAPI，端口 8011）、独立的前端（React SPA）、独立的版本源（`workbench/VERSION`）与独立的打包产物（`workbench/dist`）。它与「四端共用同一引擎」的关系不是继承也不是并列的四端之一，而是**通过 `core_bridge` 物理桥接核心存储的侧车式集成**——能共享内存数据，但不共享 crate、workspace、构建与版本号。

这一设计带来明确收益：可以在不涉及 Rust 编译的前提下迭代文件智能、LLM 实验与智能体循环能力，并且即使找不到核心库也能以 Local 模式稳定运行；代价是多一条版本线和多一次打包通道，因此 `check_version_sync.py` 与 `verify.sh --workbench` 成为不可或缺的守卫。

统一工作区合并计划进一步确认了其定位：**位置不变、角色不变、集成方式不变**。未来任何功能扩展都应遵循“前端在 `frontend/src/*`、路由在 `api.py`、领域逻辑在后端同名模块、测试进入 `tests/`、版本改动三处同步”的边界约定，并在涉及核心存储访问时优先复用 `core_bridge` 的能力端点而非新增私有协议。