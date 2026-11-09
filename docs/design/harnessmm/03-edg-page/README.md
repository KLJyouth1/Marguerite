# EDG 消费侧原型与 Vue 组件集成契约

> 本目录只提供设计区原型，**尚未修改或接入 `webui/`**。`index.html` 是无 CDN、可双击打开的独立 mock 原型；`EdgDecisionWorkbench.vue` 是可移入现有 Chat 表面的 Vue 3 SFC 候选实现。不引入 React，**不新增独立路由**，不新增左侧导航。

## 1. 两个交付形态

| 文件 | 作用 | 明确边界 |
|---|---|---|
| `index.html` | 三层工作台、DAG、发布表单、公开/高危二次确认、本地 Blob 演示下载 | 全部 mock；不请求网络，不执行真实工具，不代表产品实测 |
| `EdgDecisionWorkbench.vue` | 同一消费侧能力的 Vue 组件版 | 只接收 props、发出 events；宿主负责 RPC、下载、Chat 发送与审批 |
| `test_ui_contract.py` | 离线资源、JS 语法、三层视图、质量门、Vue 契约静态回归 | 不是浏览器视觉测试，也不是 webui 编译结果 |

三层视图是同一现有页面内的状态切换：

1. **简洁交付**：质量配对摘要、交付下载卡片、线程命中率及质量配对标记。
2. **执行 Trace**：决策、推理 token、真实执行、mandatory steps、verification、结果一致性和校验耗时。
3. **EDG DAG**：因果节点、参数 schema、守卫、前置依赖、失败兜底和高危确认入口。

**EDG 只替代推理，不替代执行与校验。只有 token 数字而没有质量配对的命中，不进入收益。**

## 2. 建议挂载方式

挂载到现有 Chat / 资产详情表面的扩展槽，由当前会话 store 提供数据；不要创建路由记录或新页面。下面仅说明组件调用形状，不是已写入产品文件的集成：

```vue
<EdgDecisionWorkbench
  :asset="edgAsset"
  :trace="traceSteps"
  :threads="threadMarkers"
  :deliverables="deliveryCards"
  :quality="qualityPairSummary"
  :standard-messages="chatMessages"
  :initial-cache-enabled="cacheEnabled"
  :busy="requestPending"
  @cache-update="setCacheEnabled"
  @layer-change="activeLayer = $event"
  @download="downloadArtifact"
  @high-risk-confirm="openExistingApproval"
  @retry-native="sendThroughExistingChat"
/>
```

组件 CSS 使用现有颜色/字体变量并带原型回退值；modal 的 `z-index` 只引用项目层级 token `var(--layer-modal)`，不写死应用级层级数值。

## 3. Props

SFC 中的 `EdgAsset`、`TraceStep`、`DeliveryCard`、`ThreadHitMarker`、`QualityPairSummary` 等 interface 是字段权威形状。

| Prop | 类型 | 必填 / 默认 | 宿主职责 |
|---|---|---|---|
| `asset` | `EdgAsset` | 必填 | 当前 EDG 资产、冻结字段、DAG 节点、高危工具与复用资格 |
| `trace` | `TraceStep[]` | 必填 | 原生/缓存 token、执行与校验证据、结果一致性、质量配对与校验耗时 |
| `threads` | `ThreadHitMarker[]` | 必填 | 每线程 lookup/hit/quality-paired 计数；零样本保持零分母 |
| `deliverables` | `DeliveryCard[]` | 必填 | 可下载产物的私有 `artifactRef`、文件名、MIME、bytes 与质量证据 |
| `quality` | `QualityPairSummary` | 必填 | 质量配对命中、配对步数、配对 token 总额与净估算 |
| `standardMessages` | `StandardChatMessage[]` | `[]` | 现有 Chat 消息；组件不伪造助手回复 |
| `initialCacheEnabled` | `boolean` | `false` | 初始缓存状态；关闭即标准 Agent Chat |
| `initialLayer` | `'delivery' \| 'trace' \| 'dag'` | `'delivery'` | 初始层，不映射 URL 路由 |
| `busy` | `boolean` | `false` | 宿主请求期间禁用相关动作 |

`EdgAsset` 保留共用冻结字段：

```text
id、name、tags、summary、author、visibility、version、
depends_on_plugins、guard_schema、success_rate、token_saved_est、
verification_status、source_trace_ref、share_link
```

附加字段仅服务消费侧：`highRiskTools`、`autoReuseEligible`、`demo`、`nodes`。`verification_status` 使用 `unverified / raced_passed / retired`；节点展示状态与资产校验状态分开。

`DeliveryCard.artifactRef` 是宿主可鉴权解析的私有产物引用，不是公开 URL。宿主必须自行完成权限检查、读取真实 bytes 与下载，组件不拼接公开链接。

## 4. Emits

| Event | Payload | 宿主必须做什么 |
|---|---|---|
| `cache-update` | `enabled: boolean` | 更新现有缓存策略；`false` 时停止使用 EDG 候选，保留标准 Chat |
| `layer-change` | `layer: 'delivery' \| 'trace' \| 'dag'` | 如需同步本地 UI 偏好可保存；不得变成独立路由 |
| `download` | `card: DeliveryCard` | 按 `artifactRef` 鉴权并下载真实产物；质量非 `passed` 时组件不发事件 |
| `high-risk-confirm` | `{ assetId: string; context: 'reuse' \| 'publish' }` | 打开既有审批面，重新核验工具、参数、环境与权限；事件本身不是授权 |
| `retry-native` | `{ assetId: string; text: string }` | 经现有 Chat 发送链路走标准 Agent，不调用 EDG 缓存 |

## 5. WorkbenchState

```ts
interface WorkbenchState {
  layer: 'delivery' | 'trace' | 'dag'
  cacheEnabled: boolean
  selectedNodeId: string
  highRiskConfirmOpen: boolean
  highRiskConfirmed: boolean
  highRiskChecked: boolean
  highRiskContext: 'reuse' | 'publish' | null
  standardDraft: string
  notice: string
}
```

- `layer` 与 `cacheEnabled` 是局部 UI 状态，同时通过 emit 通知宿主；没有第二个路由状态源。
- `highRiskContext` 明确本次确认来自复用还是发布，不靠文案反推。
- `highRiskConfirmed` 只表示 mock 二次确认已通知宿主，不表示审批通过或工具已执行。
- 切换资产会重置节点选择与高危确认，防止旧资产确认污染新资产。

## 6. 质量与降级不变量

1. 缓存关闭：隐藏 EDG 三层工作区，显示 `standardAgentChat`；发送只发 `retry-native`。
2. 交付卡片：`quality !== 'passed'` 时禁用下载；组件不擅自把“执行成功”翻成“校验通过”。
3. Trace：未观察保持 `null / —`；结果不一致、执行未完成或 verification 未全通过都不得显示“质量配对通过”。
4. 线程标记：命中率旁必须同时出现质量配对计数；零 lookup 显示“暂无命中率”，不显示 0% 冒充结论。
5. Token：简洁交付同时显示配对命中、配对步数和净 token 估算；原始 token 差值不得单独成为收益卡。
6. 高危：所有视图共用组件根的确认 modal；宿主审批前不得直接执行高危工具。

## 7. 验证范围

- `test_ui_contract.py`：5 项静态契约与 Vue SFC 内存编译检查通过。
- `runtime_browser_check.py`：以无头 Chrome 经 `file://` 打开原型，26 项真实交互断言通过；结果见 `browser-runtime-report.json`，稳定截图见 `01-delivery.png`、`02-trace.png`、`03-dag-node.png`、`04-high-risk-confirm.png`。质量达标卡片产生本地下载，不达标卡片没有下载；console error、page error、失败请求和 HTTP 错误均为 0。
- `tsconfig.typecheck.json` + `typecheck-host.ts`：继承真实 `webui/tsconfig.json`，以 Vue 3.5.43、TypeScript 5.9.3、vue-tsc 3.3.9 完成隔离 props/emits 类型核对，退出码 0；证据见 `vue-typecheck-report.json`。

当前仍未把 SFC 移入或挂载到 `webui`，未跑产品全量构建，未验证真实 props → RPC → 下载/审批的端到端链路；这些后续集成工作不在本次文档区交付中假称完成。
