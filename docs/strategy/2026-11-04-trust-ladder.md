# 信任阶梯蓝图

> 日期：2026-11-04  
> 状态：只读盘点与施工设计，未实施。行号是本次工作树快照；并发改动可能使后续行号移动。  
> 范围：只读检索、计数、`git status/diff`，以及一次只读提交一致性审计；未修改现有代码，未跑构建或测试套件。

## 结论先行

1. 本仓有 **17 类可取得实证的零件**：**5 类**是生产 Agent 可直接调用的工具，**6 类**可经现有 `shell_exec` / 浏览器协议间接调用，合计 **11 类可自取证**；其余 6 类属于测试专用、RPC 专用或收尾自动门。**能在任务中途统一采集证据并自动进入交付回执的专用验证技能是 0 个。**“可自取证”不等于“足以独立证明任意任务正确”。
2. 能串起“功能名 → 访问路径 → 交互元素 → 稳定选择器 → 相关断言 → 证据目录”的机器可读产品地图是 **0 份**。路由、60 份 e2e、App Control 实时 DOM、能力包和 CasePackage 都是原料，但没有被物化成同一份地图。
3. 第一刀架构改造应选 **把已有 `check-commit-consistency.py` 接入 `--fast / --core / --all`**：不改运行行为，复用现有反例自测，能直接阻止“本地能编、提交后缺模块”。本次实测该审计已经发现 **12 个引用、10 个未跟踪目标**，但它尚未接入统一闸门。
4. 三刀计划改动面：**验证技能 v0 = 5 个文件；特征图 v0 = 3 个文件；架构杜绝第一刀 = 5 个文件**。任何一刀若实际牵连超过 **3 个模块或 5 个文件**，停止实施，只交方案。

---

## 一、验证类能力零件清单

### 口径

- **是（直接）**：生产工具注册表中的 Agent 工具，任务中途可调用。
- **是（间接）**：不需新增代码，Agent 可经 `shell_exec` 或 `browser.evaluate` 调用现有 CLI / 页面协议。
- **否**：存在实现，但任务中途没有合适的自取证入口，或只能读取既有结果。
- **只能靠人派**：`cfg(test)` / pytest 专用、仅 RPC 可达，或只在收尾自动运行。

| # | 能力与可实证结果 | 定义位置 | 现有调用者 | 任务中途暴露 |
|---|---|---|---|---|
| 1 | `shell_exec`：跑应用、服务、测试和脚本，返回进程结果与输出 | [`web.rs:70-90`](../../core/src/tools/builtin/web.rs#L70-L90) | 注册于 [`builtin.rs:165`](../../core/src/tools/builtin.rs#L165)；回执识别于 [`task_receipt.rs:39-46`](../../core/src/gateway/task_receipt.rs#L39-L46) | **是（直接）** |
| 2 | `terminal`：常驻 PTY、写命令、增量读输出、取存活/退出状态 | [`terminal.rs:1079-1112`](../../core/src/tools/terminal.rs#L1079-L1112)、[`terminal.rs:1200-1209`](../../core/src/tools/terminal.rs#L1200-L1209) | 注册于 [`builtin.rs:166-171`](../../core/src/tools/builtin.rs#L166-L171) | **是（直接）** |
| 3 | Chromium/CDP：打开页面、DOM/JS 断言、a11y 快照、PNG 截图 | [`browser.rs:64-87`](../../core/src/tools/builtin/browser.rs#L64-L87)、[`browser_actions.rs:96-107`](../../core/src/tools/builtin/browser_actions.rs#L96-L107)、[`browser_actions.rs:147-183`](../../core/src/tools/builtin/browser_actions.rs#L147-L183) | 注册于 [`builtin.rs:184`](../../core/src/tools/builtin.rs#L184) | **是（直接）** |
| 4 | App Control：本应用真实 DOM 清单、选择器、逐路由巡检与错误采集 | [`appControl.ts:390-469`](../../webui/src/utils/appControl.ts#L390-L469)、[`appControl.ts:472-528`](../../webui/src/utils/appControl.ts#L472-L528) | 安装于 [`main.ts:10`](../../webui/src/main.ts#L10)、[`main.ts:49`](../../webui/src/main.ts#L49) | **是（间接）**：页面加载后可由 `browser.evaluate` 调 `window.MargueriteAppControl` |
| 5 | `computer_use`：启动桌面应用、屏幕截图、像素/视觉定位与键鼠 | [`computer_use.rs:2419-2469`](../../core/src/tools/computer_use.rs#L2419-L2469) | 注册于 [`builtin.rs:251-256`](../../core/src/tools/builtin.rs#L251-L256) | **是（直接）** |
| 6 | `desktop_action`：UIA 控件树、动作前后状态、`verified/effect` 与审计路径 | [`computer_use.rs:2369-2396`](../../core/src/tools/computer_use.rs#L2369-L2396)、[`driver.rs:230-303`](../../core/src/desktop_automation/driver.rs#L230-L303)、[`recorder.rs:123-153`](../../core/src/desktop_automation/recorder.rs#L123-L153) | 与桌面工具一起注册于 [`computer_use.rs:2468-2469`](../../core/src/tools/computer_use.rs#L2468-L2469) | **是（直接）**；像素轨另有“生产后端未接通”边界，见 [`pixel_evidence.rs:36-44`](../../core/src/desktop_automation/pixel_evidence.rs#L36-L44) |
| 7 | trace JSONL：按 trace_id 写入、读取 `traces-YYYYMMDD.jsonl` | [`trace.py:204-242`](../../pyengine/src/opensquilla/observability/trace.py#L204-L242) | `logs.status` 统计文件于 [`rpc_logs.py:121-165`](../../pyengine/src/opensquilla/gateway/rpc_logs.py#L121-L165)、RPC 注册于 [`rpc_logs.py:185-189`](../../pyengine/src/opensquilla/gateway/rpc_logs.py#L185-L189) | **否**：可用 shell 读既有文件，但没有 Agent 专用 trace 采集/查询工具 |
| 8 | 堆快照/内存量：`tracemalloc` 前后快照与分配差分 | [`test_task_runtime_terminal_cleanup.py:2186-2232`](../../pyengine/tests/test_gateway/test_task_runtime_terminal_cleanup.py#L2186-L2232)、[`test_task_runtime_terminal_cleanup.py:2261-2265`](../../pyengine/tests/test_gateway/test_task_runtime_terminal_cleanup.py#L2261-L2265) | 仅 pytest 用例 | **只能靠人派** |
| 9 | 外部请求计数：真实回环 TCP 服务记录 hits 与 request lines | [`mock_http.rs:124-210`](../../core/src/tests/mock_http.rs#L124-L210) | 仅测试编译，见 [`lib.rs:135-146`](../../core/src/lib.rs#L135-L146)；用例例如 [`network_recovery.rs:192-199`](../../core/src/agent/network_recovery.rs#L192-L199) | **只能靠人派** |
| 10 | 沙箱快照与恢复：逐文件 SHA-256、归档校验、恢复后复核 | [`snapshot.rs:75-190`](../../core/src/sandbox/snapshot.rs#L75-L190)、[`snapshot.rs:193-289`](../../core/src/sandbox/snapshot.rs#L193-L289) | RPC 于 [`sandbox.rs:168-240`](../../core/src/gateway/sandbox.rs#L168-L240)，方法登记于 [`protocol.rs:281-282`](../../core/src/gateway/protocol.rs#L281-L282) | **只能靠人派**：有 RPC，无对应 Agent 工具 |
| 11 | doctor：结构化环境体检，深检可发真实 `/models` 请求 | [`mod.rs:150-217`](../../core/src/doctor/mod.rs#L150-L217) | CLI 于 [`program.rs:1108-1120`](../../core/src/cli/program.rs#L1108-L1120)；RPC 于 [`methods.rs:936-940`](../../core/src/gateway/methods.rs#L936-L940) | **是（间接）**：CLI 可经 `shell_exec` |
| 12 | CompletionGate：文件存在/内容/命令退出结果与完成裁决 | [`completion_gate.rs:435-479`](../../core/src/governance/completion_gate.rs#L435-L479)、[`completion_gate.rs:571-588`](../../core/src/governance/completion_gate.rs#L571-L588) | 编排收尾于 [`orchestration/mod.rs:3228-3251`](../../core/src/orchestration/mod.rs#L3228-L3251)，计划收尾于 [`runner.rs:1294-1309`](../../core/src/plan/runner.rs#L1294-L1309) | **否**：是收尾自动门，不是中途自调用工具 |
| 13 | 门禁脚本族：静态/动态检查；侧车冒烟含真启动、HTTP 与 WS 探测 | 只读计数 `scripts/check-*.{py,cjs,mjs}` = **35**；调度证据见 [`verify.sh:402-472`](../../scripts/verify.sh#L402-L472)、[`verify.sh:1084-1092`](../../scripts/verify.sh#L1084-L1092)；真实启动见 [`check-sidecar-boot.py:107-170`](../../scripts/check-sidecar-boot.py#L107-L170) | `scripts/verify.sh` 各分层 | **是（间接）**：可经 `shell_exec` 单跑指定脚本，不能把 `[SKIP]` 算通过 |
| 14 | `task.receipt`：把工具命令、改动、产物和未证实项聚成回执 | [`task_receipt.rs:39-76`](../../core/src/gateway/task_receipt.rs#L39-L76)、[`task_receipt.rs:293-365`](../../core/src/gateway/task_receipt.rs#L293-L365) | RPC 于 [`methods.rs:2291`](../../core/src/gateway/methods.rs#L2291)；卡片于 [`DeliveryReceiptCard.vue:35-53`](../../webui/src/components/chat/DeliveryReceiptCard.vue#L35-L53) | **否**：是 RPC 聚合器，不是 Agent 工具 |
| 15 | 用户态哈希快照：记录文件存在性、大小、mtime 与 SHA-256 | [`isolation_snapshot.py:12-38`](../../bench/isolation_snapshot.py#L12-L38) | 独立 CLI；仓内只找到 bench 运行日志调用记录 | **是（间接）**：可经 `shell_exec`，但不是工作区沙箱快照 |
| 16 | Playwright：受管服务、60 份 e2e、失败截图与 retry trace | 只读计数 `webui/e2e/*.spec.ts` = **60**；服务管理见 [`playwright.config.ts:16-31`](../../webui/playwright.config.ts#L16-L31)，证据开关见 [`playwright.config.ts:61-66`](../../webui/playwright.config.ts#L61-L66)；视觉断言例见 [`chat.spec.ts:273-281`](../../webui/e2e/chat.spec.ts#L273-L281) | `npm run test:e2e`，脚本登记于 [`package.json:21-24`](../../webui/package.json#L21-L24) | **是（间接）**：可经 `shell_exec` |
| 17 | 交付物存在性：缺失/空文件非零退出 | [`assert-deliverables.sh:21-48`](../../scripts/assert-deliverables.sh#L21-L48) | 仓库完成纪律调用点见 [`AGENTS.md:98`](../../AGENTS.md#L98) | **是（间接）**：可经 `shell_exec` |

**合计（由表内 # 计算）**：直接 = #1/#2/#3/#5/#6，共 **5**；间接 = #4/#11/#13/#15/#16/#17，共 **6**；不可中途自取证/只能人派 = #7/#8/#9/#10/#12/#14，共 **6**。因此可自取证为 **5 + 6 = 11 / 17**。其中没有一项同时满足“专用 Agent 验证入口 + 结构化证据清单 + 自动入回执”，所以专用验证技能仍为 **0**。

---

## 二、特征图（物化记忆）

### 2.1 现有原料，不把原料误记成地图

| 原料 | 证据 | 可复用内容 | 缺口 |
|---|---|---|---|
| 路由表 | [`sharedRoutes.ts:61-97`](../../webui/src/router/sharedRoutes.ts#L61-L97)、[`webRoutes.ts:14-18`](../../webui/src/router/webRoutes.ts#L14-L18)、[`index.ts:25-40`](../../webui/src/router/index.ts#L25-L40) | 功能名、path、component、platforms、导航元数据、设置深链 | 没有交互元素、断言和证据目录 |
| 稳定 DOM 锚点 | [`AssistantMessage.vue:2-11`](../../webui/src/components/chat/AssistantMessage.vue#L2-L11)、[`SourcesRow.vue:18-25`](../../webui/src/components/chat/SourcesRow.vue#L18-L25)、[`DeliveryReceiptCard.vue:14-21`](../../webui/src/components/chat/DeliveryReceiptCard.vue#L14-L21)、[`App.vue:224-236`](../../webui/src/App.vue#L224-L236) | `data-message-id`、`data-source-id`、`.receipt`、`.topbar` | 分散在 SFC，未与功能/断言关联 |
| e2e 断言 | 只读计数 **60 份**；对话输入见 [`chat.spec.ts:192-197`](../../webui/e2e/chat.spec.ts#L192-L197)，引用不变量见 [`citations.spec.ts:133-160`](../../webui/e2e/citations.spec.ts#L133-L160)，设置深链见 [`settings-modal.spec.ts:114-148`](../../webui/e2e/settings-modal.spec.ts#L114-L148) | 选择器、访问路径、真实交互与断言源行 | 没有统一索引；部分 live 用例会跳过 |
| App Control 实时图 | 元素结构见 [`appControl.ts:27-54`](../../webui/src/utils/appControl.ts#L27-L54)，选择器优先级见 [`appControl.ts:119-141`](../../webui/src/utils/appControl.ts#L119-L141) | 真实 DOM、role/name/selector/rect、路由巡检 | `RouteScanEntry` 只有 path/ok/elements/alerts/errors/ms，没有功能名、断言引用和证据目录 |
| 能力包 schema | [`schema.ts:80-109`](../../webui/src/capabilities/packs/schema.ts#L80-L109) | intents、actions、tools、permissions、preview、acceptance | `acceptance` 是人读文本，不是页面交互断言，见 [`registry.ts:91-96`](../../webui/src/capabilities/packs/registry.ts#L91-L96) |
| CasePackage manifest | [`case_pack.py:29-32`](../../scripts/case_pack.py#L29-L32)、[`case_pack.py:83-84`](../../scripts/case_pack.py#L83-L84)、[`case_pack.py:120-154`](../../scripts/case_pack.py#L120-L154)；夹具字段见 [`test_case_pack.py:31-41`](../../scripts/test_case_pack.py#L31-L41) | `tool_contract`、`budget_template`、`permissions`、`checks`、`fallback`、文件 SHA-256 | 是案例包，不是 UI 产品地图；目标 RPC 设计不能冒充已实现 |

### 2.2 对“对话页排版没美感”可引用的地图数量

**答案：0 份。**判定要求是一份机器可读文件同时关联功能、路径、交互、稳定选择器、断言和证据目录。

只读反证：

- 全仓（排除 `third_party`）`feature-map.json / feature_map.json / product-map.json / product_map.json` 文件名计数 = **0**。
- `webui` 中 `feature[-_ ]?map|featureMap|产品地图|功能地图|物化记忆` 只有 **1** 个命中，且是 [`useChatFeatureToggles.test.ts:171`](../../webui/src/composables/chat/useChatFeatureToggles.test.ts#L171) 的 “feature mapping”，不是产品地图。
- App Control 虽能实时枚举，但其扫描结构明确没有上述关联字段，见 [`appControl.ts:47-54`](../../webui/src/utils/appControl.ts#L47-L54)。
- 对话页已有像素基线 [`chat.spec.ts:273-299`](../../webui/e2e/chat.spec.ts#L273-L299)，但它也没有反向生成“功能 → 元素 → 断言”的地图；更不能单独把“没美感”翻译为具体元素和可证伪断言。

### 2.3 `feature-map.json` 字段设计草案

```json
{
  "schema_version": "feature-map/v0",
  "generated_from": [
    { "path": "webui/src/router/sharedRoutes.ts", "sha256": "<source-hash>" }
  ],
  "features": [
    {
      "id": "chat",
      "name": "Chat",
      "access": {
        "path": "/chat",
        "route_name": "chat",
        "component": "webui/src/views/ChatView.vue",
        "platforms": ["web", "desktop"],
        "deep_links": ["/chat/new"]
      },
      "interactions": [
        {
          "id": "composer-input",
          "role": "textbox",
          "name": "Message",
          "selector": ".chat-textarea",
          "selector_kind": "stable-class",
          "actions": ["fill", "read"],
          "source": { "path": "<sfc-path>", "line": 0 }
        }
      ],
      "assertions": [
        {
          "id": "chat-input-visible",
          "kind": "visible",
          "selector": ".chat-textarea",
          "source": { "path": "webui/e2e/chat.spec.ts", "line": 195 }
        }
      ],
      "evidence": {
        "directory": "artifacts/trust-ladder/<run-id>/feature-map/chat",
        "required": ["dom.json", "screenshot.png", "assertions.json"],
        "latest": null
      },
      "sources": {
        "route": "<path+hash>",
        "components": ["<path+hash>"],
        "specs": ["<path+hash>"]
      }
    }
  ]
}
```

约束：`latest: null` 只表示“尚未挂接运行证据”，不能写 `passed`；`line: 0` 在上例只是字段形状占位，真实生成器必须写实际正整数行号，否则该记录拒绝生成。

### 2.4 自动生成，而不是手写

1. **路由输入**：用本仓已有 TypeScript 解析 [`sharedRoutes.ts`](../../webui/src/router/sharedRoutes.ts) 与 [`webRoutes.ts`](../../webui/src/router/webRoutes.ts)，v0 只取 `chat`、`chat-new`、`settings`、`settings-section`。TypeScript 已是现有开发依赖，见 [`package.json:58-66`](../../webui/package.json#L58-L66)，不新增依赖。
2. **组件与选择器输入**：沿路由 component 的静态 import 解析直接相关 SFC；用现有 `@vue/compiler-sfc` 读取模板。现有测试已经采用同源 AST 方案，见 [`topbarStructure.test.ts:17-35`](../../webui/src/components/shell/topbarStructure.test.ts#L17-L35)。选择器稳定性沿用 App Control 的 `data-testid → #id → aria-label → 结构路径` 优先级，见 [`appControl.ts:119-141`](../../webui/src/utils/appControl.ts#L119-L141)。
3. **断言输入**：v0 只解析 `chat.spec.ts`、`receipt.spec.ts`、`citations.spec.ts`、`settings-modal.spec.ts`、`sandbox-settings.spec.ts` 的 Playwright locator 与 `expect` 源行。选择器必须同时出现在 SFC 与 e2e；只在一侧出现的标为 `unresolved` 并使 `--check` 判红，避免生成看似完整但不可执行的地图。
4. **证据要求输入**：从 e2e 是否使用 `toHaveScreenshot`、DOM locator、trace 配置生成 `required`；CasePackage 的 `checks/files.sha256` 只作为后续证据包封装格式，不把案例 manifest 当运行证明。
5. **生成位置**：新增 `webui/scripts/generate-feature-map.mjs`，产物为 `webui/feature-map.json`。键、features、interactions、assertions 全部排序；不写当前时间，保证同输入同字节。
6. **防漂移**：同一脚本支持 `--write / --check / --self-test`。`--check` 在内存重建并逐字节比较；把 `node scripts/generate-feature-map.mjs --check` 加进现有 `check:architecture` 链，入口现状见 [`package.json:13`](../../webui/package.json#L13)。`--self-test` 必须用临时夹具证明“改路由/选择器/断言但不重生”会失败，不能只测 happy path。

---

## 三、“结构上允许错误发生”的现存案例

### 案例 1：出网判定有两个抽象，生产只手工调其中一个

- **证据**：`EffectiveSandboxPolicy::blocks_egress` 定义于 [`policy.rs:395-403`](../../core/src/sandbox/policy.rs#L395-L403)；全仓 Rust 搜索 `blocks_egress(` 只有定义 1 次和同文件测试 2 次，测试见 [`policy.rs:601-610`](../../core/src/sandbox/policy.rs#L601-L610)，**生产调用 = 0**。实际生产使用另一个直接读 JSON 的 `egress_guard::check`，见 [`policy_store.rs:346-386`](../../core/src/sandbox/policy_store.rs#L346-L386)。只读统计后者为 **10 个文件、20 个调用点**。
- **为什么允许出错**：同一个策略存在“类型化谓词”和“散点手写 JSON 查询”两条路；新网络出口只要漏调一次 guard 就绕过，死谓词还会给维护者“已统一”的错觉。当前 guard 已覆盖一批真实出口，**不能再把 UI 开关整体称为假开关**。
- **结构上不可能**：先让 `egress_guard` 与 `EffectiveSandboxPolicy::blocks_egress` 共用唯一类型化求值器；再把外发收进必须经 guard 的传输包装，不能让每个业务文件自行记得调用。
- **代价**：至少 **12 个文件**（2 个策略文件 + 当前 10 个 guard 调用文件），还要排查 23 个含 `reqwest::Client` 的文件；现有五类出网对照测试需保留并可能改接线。**不是第一刀。**

### 案例 2：Rust JSON 与 Python SQLite 是策略双源

- **证据**：Rust 写 `data_dir/sandbox-policy.json`，见 [`policy_store.rs:254-277`](../../core/src/sandbox/policy_store.rs#L254-L277)，UI 调 `sandbox.policy.get/update` 于 [`useSandboxSettings.ts:106-107`](../../webui/src/composables/settings/useSandboxSettings.ts#L106-L107)、[`useSandboxSettings.ts:304`](../../webui/src/composables/settings/useSandboxSettings.ts#L304)，Rust-first 登记于 [`methods.rs:498-500`](../../core/src/gateway/methods.rs#L498-L500)。Python 却在 `sessions.db.sandbox_policy` 建表和读写，见 [`policy_store.py:40-82`](../../pyengine/src/opensquilla/sandbox/policy_store.py#L40-L82)，运行上下文从该库取策略于 [`policy_store.py:147-159`](../../pyengine/src/opensquilla/sandbox/policy_store.py#L147-L159)，真实网络裁决消费 `block_all_network` 于 [`network_guard.py:91-97`](../../pyengine/src/opensquilla/sandbox/network_guard.py#L91-L97)。
- **为什么允许出错**：同一用户开关在 UI/Rust 写入路径和 Python 执行读取路径上不是同一份状态；版本号也无法跨库做同一次 CAS。
- **结构上不可能**：只保留一个策略权威存储与版本序列；另一侧改成运行期只读适配器，禁止双写。选 Rust JSON 或 SQLite 均可，但选择后必须让 Python 每次运行构造拿到同一 effective snapshot。
- **代价**：至少 **6 个文件**，跨 Rust 存储、RPC、Python store、运行上下文和两侧测试；需要迁移与冲突回归。**不是第一刀。**

### 案例 3：`App.vue` 把多个独立壳职责压在同一修改单点

- **证据**：本次只读统计 `App.vue` 为 **2802 行、97 个静态 import**；侧栏在 [`App.vue:8-158`](../../webui/src/App.vue#L8-L158)，顶栏及工作台入口在 [`App.vue:208-430`](../../webui/src/App.vue#L208-L430)，大量会话、主题、Workbench、快捷键接线从 [`App.vue:552-669`](../../webui/src/App.vue#L552-L669) 开始。测试直接读这个文件的真实 AST，见 [`topbarStructure.test.ts:17-35`](../../webui/src/components/shell/topbarStructure.test.ts#L17-L35)；`webui/src` 测试中有 **17 个文件**含 `App.vue` 引用。
- **为什么允许出错**：互不相关的侧栏、顶栏、主题、会话与工作台改动必须改同一文件，冲突和跨域回归不是靠再加规则就能消除的。
- **结构上不可能**：按稳定边界抽 `ShellSidebar` / `ShellTopbar`，App 只保留组合；slot 契约保持不变，测试改读对应组件 AST，而不是继续扫描总壳。
- **代价**：最小顶栏拆分预计 **4 个文件**（App、一个新组件、一个迁移测试、一个新组件测试），但 17 个引用文件须逐一核查；超过 5 文件即停。**不作为当前并发线下的第一刀。**

### 案例 4：已跟踪模块声明可以引用只存在本机的实现

- **证据**：[`agent/mod.rs:18`](../../core/src/agent/mod.rs#L18) 声明 `network_recovery`，但本次 `git status --short` 显示实现为 `?? core/src/agent/network_recovery.rs`，且 `git ls-files --error-unmatch` 返回未跟踪。现有审计已经能识别这一类问题，分类逻辑见 [`check-commit-consistency.py:260-268`](../../scripts/check-commit-consistency.py#L260-L268)，失败退出门见 [`check-commit-consistency.py:387-405`](../../scripts/check-commit-consistency.py#L387-L405)。本次实际运行输出：`referenced_untracked=12`、`unique_untracked_targets=10`、exit 1；但 `--fast/--core` 调度块 [`verify.sh:1230-1251`](../../scripts/verify.sh#L1230-L1251) 与 `--all` 块 [`verify.sh:1291-1332`](../../scripts/verify.sh#L1291-L1332) 都没有这项。
- **为什么允许出错**：审计脚本存在不等于门禁存在；只提交声明或只提交部分调用文件，fresh checkout 仍会缺实现。
- **结构上不可能**：把审计设为 fast/core/all 的必过项，引用未跟踪或引用不存在即退出非零；模块声明、实现与调用点作为同一提交单元。
- **代价**：**5 个文件**：`verify.sh` 加调度，另外同步 `AGENTS.md`、`docs/agents/02-build-and-test.md`、`README.md`、`README.zh-Hans.md` 的 34→35 基线。现有文档对账会从 `verify.sh` 实算调度数，见 [`check-test-baselines.py:88-102`](../../scripts/check-test-baselines.py#L88-L102)。不改生产代码、不删测试；当前 10 个未跟踪目标须由各自工作线原子入提交，不能由本刀代收。

### 案例 5：同一 `sandbox_policy` DDL 在迁移与运行时各写一份

- **证据**：迁移 DDL 在 [`V029__sandbox_policy_tokens.py:32-39`](../../pyengine/migrations/V029__sandbox_policy_tokens.py#L32-L39)，运行时 `_ensure_schema` 又写同表于 [`policy_store.py:40-52`](../../pyengine/src/opensquilla/sandbox/policy_store.py#L40-L52)；直接构造 Store 会建表的期望被 [`test_policy_store.py:25-31`](../../pyengine/tests/test_sandbox/test_policy_store.py#L25-L31) 固定。
- **为什么允许出错**：两份手写 DDL 可以独立改变，fresh DB 与迁移 DB 能得到不同结构；当前相同不代表未来不能漂移。
- **结构上不可能**：DDL 只留迁移一处；运行时 Store 遇到缺表直接报“迁移未执行”，不再自行建第二套 schema。测试统一用真实迁移 fixture。
- **代价**：约 **3 个文件**（store、policy 测试、另一个直接构造 Store 的测试）；会改变直接构造 Store 的测试约定，需跑迁移与 sandbox 两层。文件少但改变运行初始化语义，风险高于案例 4。

---

## 四、三刀施工顺序与验收

### 刀 1：验证技能 v0 —— 先让证据能由 Agent 自采并入回执

**最小可证伪范围**：新增生产 `verify` 工具，只做两类确定性动作：

- `command`：固定参数执行一条命令，保存 argv/cwd/stdout/stderr/真实退出码/耗时；
- `artifact`：对已由 browser、desktop 或生成工具产出的文件，核验存在、非空并计算 SHA-256。

每个动作都写 `result.json`；失败也写，不允许只返回自然语言。`skills/verify.yaml` 固定“先采证、再交付”的调用协议。`task.receipt` 对 `verify` 不再靠关键词猜测，直接纳入检查并显示 `evidencePath`。v0 **不宣称**截图存在就等于排版正确，也不支持自定义任意断言 DSL。

**计划文件（5）**：

1. 新增 `core/src/tools/builtin/verify.rs`；
2. [`core/src/tools/builtin.rs`](../../core/src/tools/builtin.rs)：模块声明与生产注册；
3. [`core/src/gateway/task_receipt.rs`](../../core/src/gateway/task_receipt.rs)：识别 `verify` 与证据路径；
4. [`core/src/tools/builtin/tests.rs`](../../core/src/tools/builtin/tests.rs)：生产注册、命令失败、空产物、回执反例；
5. 新增 `skills/verify.yaml`。

**改前证明“没有”**：

```bash
rg -n '"verify"|VERIFY_TOOLS' core/src/tools core/src/gateway/task_receipt.rs
# 现状只有 VERIFY_TOOLS 的 shell/code/terminal 白名单，无 verify 生产工具。
```

注册现状也可由 [`builtin.rs:140-214`](../../core/src/tools/builtin.rs#L140-L214) 与回执白名单 [`task_receipt.rs:39-46`](../../core/src/gateway/task_receipt.rs#L39-L46) 复核。

**改后证明“有了”**：

```bash
RUN_ID=<run-id>
OUT="artifacts/trust-ladder/$RUN_ID/verify"
mkdir -p "$OUT"
CARGO_TARGET_DIR='E:\mgt-target-trust' cargo test -p marguerite-core verify -- --nocapture > "$OUT/core-verify.log" 2>&1
echo $? > "$OUT/core-verify.exit"
```

必须新增并通过四个反例/正例：生产注册表可调用 `verify`；命令非零时证据落盘且回执 `failed`；空/缺失 artifact 不得通过；成功命令与真实文件进入 `task.receipt.checks` 且含 `evidencePath`。最后用一个无模型任务实际调用 `verify`，读取 `task.receipt`，将 JSON 保存为 `$OUT/receipt.json`；不能只用函数存在作为证据。

**证据目录**：`artifacts/trust-ladder/<run-id>/verify/`。

**停止条件**：牵连超过 **3 个模块或 5 个文件**，或需要改 provider、会话协议、RPC 才能闭环，就只交设计，不继续堆实现。

### 刀 2：特征图 v0 —— 从路由、e2e 与 SFC 自动生成

**最小范围**：只覆盖对话页与设置页；只收 SFC 与 e2e 双向可解析的稳定选择器；未解析项显式失败，不手写补齐。

**计划文件（3）**：

1. 新增 `webui/scripts/generate-feature-map.mjs`；
2. 新增生成物 `webui/feature-map.json`；
3. [`webui/package.json`](../../webui/package.json)：把 `--check` 接入 `check:architecture`。

**改前证明“没有”**：

```bash
python -c "from pathlib import Path; raise SystemExit(Path('webui/feature-map.json').exists())"
# 当前 exit 0 = 文件不存在；若已存在则 exit 1，说明前提变化，需重新盘点。
```

同时保留第二节的“文件名 0、语义命中仅 1 个无关项、App Control 字段不全”三项反证。

**改后证明“有了”**：

```bash
RUN_ID=<run-id>
OUT="artifacts/trust-ladder/$RUN_ID/feature-map"
mkdir -p "$OUT"
node webui/scripts/generate-feature-map.mjs --self-test > "$OUT/self-test.log" 2>&1
echo $? > "$OUT/self-test.exit"
node webui/scripts/generate-feature-map.mjs --check > "$OUT/check.log" 2>&1
echo $? > "$OUT/check.exit"
node -e "const m=require('./webui/feature-map.json'); if(!m.features.some(x=>x.id==='chat')||!m.features.some(x=>x.id==='settings'))process.exit(1); for(const f of m.features){if(!f.interactions.length||!f.assertions.length||!f.evidence.directory)process.exit(2)}" > "$OUT/shape.log" 2>&1
echo $? > "$OUT/shape.exit"
```

三个退出文件都必须是 0；`--self-test` 必须包含“源改动后地图过期”的反例。再让 Agent 输入同一句“对话页排版没美感”，要求其回答至少引用 `chat` 的 route、一个稳定选择器、一条相关断言和证据目录；把回答与引用片段存为 `$OUT/agent-readback.json`，以证明地图可被消费，而非只生成了 JSON。

**证据目录**：`artifacts/trust-ladder/<run-id>/feature-map/`。

**停止条件**：需要全站覆盖、运行时服务编排、手写选择器补丁，或牵连超过 **3 个模块或 5 个文件**（本刀预算 3），就只交方案。

### 刀 3：架构杜绝第一刀 —— 让提交缺模块在门禁中不可能变绿

**计划文件（5）**：

1. [`scripts/verify.sh`](../../scripts/verify.sh)：新增 `check_commit_consistency`，在 fast/core/all 各调度一次；
2. [`AGENTS.md`](../../AGENTS.md)：34→35；
3. [`docs/agents/02-build-and-test.md`](../../docs/agents/02-build-and-test.md)：登记新门禁与 34→35；
4. [`README.md`](../../README.md)：34→35；
5. [`README.zh-Hans.md`](../../README.zh-Hans.md)：34→35。

不修改 `core/src`、`webui/src`，不代收其他工作线的未跟踪实现。

**改前证明“没有”（本次已实际执行）**：

```bash
python scripts/check-commit-consistency.py
# exit 1；referenced_untracked=12，unique_untracked_targets=10。
# 同时 rg 在 verify.sh 的 fast/core/all 调度块找不到 check_commit_consistency。
```

**改后证明“有了”**：

```bash
RUN_ID=<run-id>
OUT="artifacts/trust-ladder/$RUN_ID/architecture"
mkdir -p "$OUT"
python scripts/check-commit-consistency.py --self-test > "$OUT/self-test.log" 2>&1
echo $? > "$OUT/self-test.exit"
python scripts/check-commit-consistency.py > "$OUT/audit.log" 2>&1
echo $? > "$OUT/audit.exit"
bash -n scripts/verify.sh > "$OUT/bash-n.log" 2>&1
echo $? > "$OUT/bash-n.exit"
python -c "from pathlib import Path; s=Path('scripts/verify.sh').read_text(); assert s.count('check_commit_consistency') >= 4" > "$OUT/wiring.log" 2>&1
echo $? > "$OUT/wiring.exit"
```

`self-test/audit/bash-n/wiring` 都必须 exit 0；`audit` 为 0 的前提是各工作线已把声明、实现和调用点原子纳入提交集。随后在该刀允许执行的验证窗口运行 `bash scripts/verify.sh --fast`，保存原始日志与退出码，确认新项真实进入汇总；不得用文本 grep 代替这次运行证据。

**证据目录**：`artifacts/trust-ladder/<run-id>/architecture/`。

**停止条件**：若需要修改任何 `core/src` / `webui/src` 文件、处理他人未跟踪 WIP，或文件数超过 5，就只交门禁接线方案与当前审计清单。

---

## 五、边界

### 5.1 不建议照搬“禁止写代码注释”

Rust 大工程里，注释正在承载真实事故、平台限制和不变量，例如顶栏布局回归说明 [`topbarStructure.test.ts:2-14`](../../webui/src/components/shell/topbarStructure.test.ts#L2-L14)、像素后端未接线说明 [`pixel_evidence.rs:36-44`](../../core/src/desktop_automation/pixel_evidence.rs#L36-L44)、策略执行链说明 [`policy_store.rs:7-23`](../../core/src/sandbox/policy_store.rs#L7-L23)。一刀切禁注释会删掉降低错误率的证据，代价过高。

**只给替代判据，不在本蓝图实现**：`TODO / HACK / FIXME / 临时方案 / workaround` 类注释必须挂可追踪任务编号，或指向同仓库可执行断言；既无任务号又无断言的此类注释应由门禁判红。普通“为什么这样做”的注释不禁；不得把该规则扩大成注释数量考核。

### 5.2 本蓝图未验证的内容

- 未运行 `cargo build/check/test/clippy`，未运行任何 Rust 测试。
- 未运行 `npm run build/typecheck/test:unit/test:e2e`，未生成前端产物。
- 未运行 Python pytest，未执行 `tracemalloc` 用例。
- 未启动网关、侧车、应用或浏览器；未采集新截图、DOM、trace、堆快照或真实外部请求计数。
- 未运行 `scripts/verify.sh` 的任何分层模式；更没有运行 `--clean --all` 或 `--release`。
- 未执行第四节任何施工命令；所有文件数、测试名与验收命令都是实施设计，不是完成声明。
- 未验证 CasePackage 目标 RPC；本蓝图只引用现有 `scripts/case_pack.py` 的 manifest 实现。
- 行号与 git 状态来自当前并发工作树；没有把它们当成 HEAD 已提交状态。

### 5.3 本次实际执行的只读核验

- Python 只读计数，exit 0：**35 个 check 脚本、60 个 e2e spec、0 个指定产品地图文件名**。
- Python 只读统计，exit 0：`App.vue` **2802 行 / 97 imports**；`egress_guard::check()` **10 文件 / 20 调用**；`blocks_egress(` 只在 `policy.rs` 出现 3 次（定义 + 两测试）。
- `python scripts/check-commit-consistency.py`：**exit 1**，`references=4527`、`referenced_untracked=12`、`tracked_reference_missing=0`、`unique_untracked_targets=10`。这是一次真实发现问题的审计，不是通过证据。
- `git status --short` 与 `git diff -- core/src/agent/mod.rs`：只读确认 `network_recovery` 声明与未跟踪实现分离。

后续任何一刀若声称“完成/通过/已修复”，仍须按仓库铁律取得当次 `bash scripts/verify.sh --clean --all` 全绿证据；本蓝图的分项验收不替代该门禁。
