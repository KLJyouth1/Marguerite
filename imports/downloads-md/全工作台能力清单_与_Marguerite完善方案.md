# 本地全工作台能力清单 · 与 Marguerite 完善方案

> 生成时间：2026-12-15 14:55 GMT+8  
> 边界声明：**本次全程只读取证，未改动控制台、DSH 进程或任何运行中的服务。**  
> 用途：以 DeepSeek Harness（DSH）的能力装配体系为参照基底，摸清本机各工作台，并给出 Marguerite 桌面端 + 三款 Chrome 插件的完善方案与可直接使用的提示词。

---

## 第一部分 · 全工作台能力清单（只读实测）

### 1.1 总览表

| #  | 工作台                                     | 安装/配置路径                                            | 版本                               | 形态                 | 可借鉴的能力点                                        |
| -- | --------------------------------------- | -------------------------------------------------- | -------------------------------- | ------------------ | ---------------------------------------------- |
| 1  | **DeepSeek Harness (DSH)**              | `E:\DeepSeek\dsh-canary` + `dsh-home`              | 0.2.2-rc.5                       | 本地 Web Agent（4568） | **基底**：338 插件、6 技能、20 节作业契约、多 provider 反代、插件自愈 |
| 2  | **WorkBuddy 国际版**                       | `C:\Program Files\WorkBuddy`                       | 5.12.5                           | Electron 桌面        | 反代上游（deepseek-v4.1-flash）、工具调用完整               |
| 3  | **WorkBuddy 国内版**                       | `E:\workbuddy`（stub 5.12.3 → versions 5.13.1）      | 5.13.1                           | Electron 桌面        | 双版本隔离、官方更新通道                                   |
| 4  | **Trae CN / TRAE SOLO CN**              | `%APPDATA%\Trae CN`、`%APPDATA%\TRAE SOLO CN`       | —                                | IDE                | 国内 AI IDE 双形态、会话/缓存分层                          |
| 5  | **Codex**                               | `~/.codex`（含 provisioning guard）                   | —                                | CLI                | 轻量配置、只读守护标记                                    |
| 6  | **ChatGPT**                             | `%LOCALAPPDATA%\OpenAI`                            | —                                | 桌面/CLI             | 官方客户端数据隔离                                      |
| 7  | **DeepAI Code**                         | `D:\Programs\DeepAI Code`                          | —                                | IDE                | 已从临时目录迁出的独立安装                                  |
| 8  | **Qoder IDE / Qoder CN / QoderWork CN** | `C:\Program Files\QoderCN`、`QoderWork CN`          | —                                | IDE（三入口）           | 多版本并存、CN/国际分流                                  |
| 9  | **Cursor**                              | `C:\Program Files\cursor`                          | 3.5.33                           | IDE                | 成熟 Agent IDE 交互范式                              |
| 10 | **Claude Code**                         | `E:\Claude_code`（仅 hello.py，主程序疑在 PATH/全局 npm）     | —                                | CLI                | CLI Agent 范式                                   |
| 11 | **LibTV**                               | 桌面快捷方式 `LibTV.lnk`                                 | —                                | 桌面客户端              | 视频场景（Marguerite 视频模式参照）                        |
| 12 | **CodeBuddy**                           | `E:\CodeBuddy`、`%LOCALAPPDATA%\CodeBuddyExtension` | —                                | 扩展/桌面              | 扩展 Data/Public/auth 分层                         |
| 13 | **Marguerite**                          | `D:\Downloads\Marguerite`                          | 分支 `muse-bridge`，HEAD `55c28b78` | Rust 引擎 + 4 入口     | **本方案目标项目**                                    |
| 14 | **反代网关 wb-proxy**                       | `...\wb-proxy`（8377）                               | —                                | OpenAI 兼容网关        | 让任意工具复用国际版模型                                   |

### 1.2 DSH 能力基底（重点参照）

这是本机最完整的 Agent 能力装配体，Marguerite 可直接借鉴其架构：

- **内核**：`@deepseek-ai/dsh@0.2.2-rc.5`，web profile 组合树 **249 条目**，`@deepseek-ai/*` 插件 **338 个**。
- **Provider 层**（`cordis.patch.yml` 的 `llm-pi-ai`）：挂载 9+ 个上游，含 SLO/ScNet/MilioneSeek/Agnes/Claude-Fable/NEW_API 与 **workbuddy 反代（`http://127.0.0.1:8377/v1`）**，默认模型 `deepseek-v4.1-flash-sg`。
- **13 个能力插件**（0.2.2 新增）：`codegraph`（tree-sitter 代码图谱 18 语言）、`code-review`（五视角并行）、`code-security`（10 个 secure\_* 工具）、`test-autofix`、`oracle-gate`（验收判据冻结）、`ui-ux-pro-max`（84 风格/192 配色）、`web-clone`（13 脚本）、`read-url`、`dialog-fence`、`better-debug`、`context`、`opc-ops`、`plugin-health`（升级自愈）。
- **插件联动链**：`codegraph 定位 → code-review 结论 → secure_* 证据 → run_tests 失败上下文 → oracle_gate 对账验收`；设计侧 `design_recommend/review → ArtCraft 出稿 → 截图+像素 diff 验收`。
- **6 大领域技能**（按需加载，不占常驻上下文）：`backend-audit`、`security-audit`、`frontend-maintenance`、`design-taste`、`growth-marketing`、`site-replication`。
- **20 节作业契约**：证据纪律、完成四态、根因修复、元素级审计 + 意图契约、专注力纪律、能力路由、完成度标准、把模型能力用满。
- **自愈工具**：`sync-dsh-preset.js`（预设漂移自检/重建）、`dsh-plugin-health`（版本兼容豁免）、`dsh-doctor.py`。

> **结论**：DSH 的「provider 可插拔 + 插件按需 + 技能延迟加载 + 契约先行 + 验收门禁 + 自愈」六件套，正是 Marguerite 桌面端“完善”时可对标的成熟范式。

### 1.3 三款 Chrome 插件实测解析

| 插件                      | ID / 路径                                                                                 | 版本     | 权限面                                                                                                                                                                             | 定位                                                                                    |
| ----------------------- | --------------------------------------------------------------------------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| **Muse from Meta**      | `jnakhhjmpmoohbjgfccbccfoifnmbdjd`（商店安装）                                                | 2.1.86 | `debugger, tabs, tabGroups, webNavigation, storage, alarms, declarativeNetRequest, nativeMessaging, sidePanel, contextMenus`；host 仅 `hatch.meta.ai / muse.ai / agent.meta.ai` 等 | Meta 的浏览器内 Agent，WASM 内核（`hatch_browser_core_wasm`）、头像动效、side panel、麦克风，**能力最强、权限最大** |
| **Marguerite 超脑**       | `D:\Downloads\Marguerite\extensions\superbrain`（解包加载，ID 前缀 `kgjihgihldfedejb`）          | 0.4.1  | `storage, alarms, notifications, sidePanel`；host `marguerite.gxggm.com/admin/*`                                                                                                 | 管理员值班终端：状态/告警确认/晨报/巡检时间线/审批入口/维护动作                                                    |
| **Marguerite 助手（普通用户）** | `D:\Downloads\marguerite-assistant-extension-0.1.1-chrome`（解包，ID 前缀 `onhcpcnhijmjknic`） | 0.1.1  | `sidePanel`；host `marguerite.gxggm.com/*`                                                                                                                                       | 普通用户版：看懂套餐/下载/设备授权/MCP 接入，给下一步操作                                                      |

**超脑的设计亮点（可直接复用到助手版）**：

- `lib/contract.js`：能力契约 `GET /api/superbrain/capabilities`，会话级缓存（TTL 5min）、形状校验、版本比较、**服务端不可达时降级到内置默认契约并如实标注**，绝不假装拿到服务端契约。
- 分级审批：`read → none`、`write → confirm`、`write_high → typed_confirm`、`browser → typed_confirm`，且设**审批地板**（契约把高危标成只读也不认）。
- token 治理：默认只放 `chrome.storage.session`（关浏览器即失效），旧版落盘副本读进 session 后立刻删除。
- `lib/` 模块化：`actions / api / cards / charts / contract / snapshots / store`，另有 `sidepanel-muse.js`、`options-muse.js` —— **已预留 Muse 对接面**。

**Muse 对 Marguerite 的启示**（可借鉴，不侵权）：

- side panel 作为常驻 Agent 面板 + 头像情绪锚点（对应 Marguerite 的 Mallow）。
- `nativeMessaging` + `declarativeNetRequest` 做浏览器侧能力编排（超脑未来可加，走本地桥接）。
- 权限最小化：Muse 的 host 权限严格限定自家域名 —— 超脑/助手已做到（仅 `marguerite.gxggm.com`）。

---

## 第二部分 · Marguerite 项目现状（完善基线）

### 2.1 架构事实（来自 AGENTS.md 权威段）

> Marguerite = **单 Rust 引擎 + 四入口**：CLI / ratatui TUI / **Tauri 桌面端** / **Vue3 Web 控制台**。

- `core/` Rust 引擎；`tui/` 独立 bin。
- `gui/` = **纯 Tauri 壳**（bin `marguerite-gui`），主窗口加载网关地址 `http://localhost:18790/control/`；`gui/src` React 前端已归档移除，**前端只在 `webui/`（Vue）一处维护**。
- `webui/` = Vue3 + Vite + Pinia + vue-i18n，40 个视图，产物 `webui/dist`，由回环网关托管（**不开放公网**）。
- `mobile/android` = Android Compose，`extensions/` = 两版浏览器扩展 + `tests/`（含 `chrome-runtime.cjs` 真实 Chromium 取证）。
- 治理：`verify.sh --all` 共 **73 项门禁**，含提交一致性、门禁覆盖、七守卫、扩展运行时取证、移动端产物核验、`check_build_disk`（防磁盘写满截断源码）等。

### 2.2 现存改造文档资产（已很丰富，避免重复造轮子）

`D:\Downloads\*.md` 下已有：逐文件证据诊断、全面审计、生产就绪评估、开源桌面 Agent 生态调研、EXTENSION-USER-PLAN/SOLUTION、融合 LumiMax 方案，以及 **8 版「APP/桌面端设计与本地虚拟机」改造归档**（最新 12-11）。这些是先验，完善前应先读取而非从零开始。

### 2.3 用户已明确的四条不满 + 一条新设定（来自 12-11 归档，完善时需继承）

1. 手机端 release APK 不是最新；
2. APP 效果/功能/动效/特效不理想；
3. APP 首开缺「开箱仪式感」（动态欢迎、精细感、激动感、感动触动）；
4. 桌面端每个模式不同界面，APP 也应每模式独立视觉语言；
5. 新设定：把「7×24 云电脑」改为「**本地桌面端自带虚拟机**」——agent 电脑操控跑在桌面端内置 VM，不影响用户桌面；需入口、状态/监管界面、文案、架构与文档同步。

**红线（必须保留）**：官网三支宣传视频、开发故事、页面底部雏菊与雏菊主题山间小屋效果（只能增强微调）、开屏与官网视频素材。**不要 push 到 GitHub。**

---

## 第三部分 · 完善方案（以 DSH 为基底）

### 3.1 总体策略：把 DSH 六件套移植进 Marguerite

| DSH 机制       | Marguerite 落点                             | 具体动作                                              |
| ------------ | ----------------------------------------- | ------------------------------------------------- |
| Provider 可插拔 | `webui/src/capabilities/packs` + core 模型层 | 抽象 provider 接口，接入 workbuddy 反代作为可选上游；模型切换走契约而非硬编码 |
| 插件按需加载       | `core` 能力注册 + `webui` 动态视图                | 40 视图按模式/能力包懒加载，避免首屏全量                            |
| 技能延迟加载       | agent 技能目录                                | 把 6 类领域技能做成按需注入，不占常驻上下文                           |
| 契约先行         | 新增 `desktop-contract`                     | 桌面端「完成四态 + 意图契约 + 验收判据」，动手前冻结判据                   |
| 验收门禁         | `verify.sh --all` 已 73 项                  | 新增「桌面端视觉门禁」：四宽度截图 + 模式界面存在性 + 首开动效可观测             |
| 自愈           | `sync-dsh-preset.js` 思路                   | 新增 `sync-marguerite-claims.js`：文档宣称 ↔ 代码事实对账      |

### 3.2 桌面端完善三条主线

**主线 A · 首开仪式感（开箱动效）**

- 落点：`webui/src/components/boot/`、Mallow 资产 `webui/src/assets/modes`。
- 做法：三段式（品牌点亮 → Mallow 苏醒 → 能力巡览），可跳过、可重播、尊重 `prefers-reduced-motion`。
- 验证：截图 + 动效帧序列；写入门禁（首开流程可观测 + 跳过路径可用）。

**主线 B · 每模式独立视觉语言**

- 落点：`webui/src/assets/modes`、`components/{coding,multimodal,music,video,office 若缺则新增}`。
- 做法：为每个模式定义 token（配色/字阶/动效曲线/背景），切换模式时整体换肤；Mallow 为统一情绪锚点。
- 验证：模式截图矩阵（视频/编程/办公 × 四宽度）。

**主线 C · 本地虚拟机（替代云电脑）**

- 落点：`gui/src-tauri/capabilities/*.json`（已有 agent-layer/task-overlay/view-windows）、新增 VM 监管面板组件、文案与架构文档。
- 做法：桌面端内置 VM 入口 + 状态/监管界面（启动/停止/资源占用/隔离证明）；agent 操控强制走 VM；文档全面替换「7×24 云电脑」表述。
- 验证：VM 监管面板 RPC 带外部副作用证据 token（对齐 `check_action_evidence` 门禁）。

### 3.3 三款插件优化路线

- **超脑（管理员版）**：把 `lib/contract.js` 契约端点补齐服务端 `/capabilities`；把审批地板与 token 会话化经验下沉为共享 `lib/`；加 side-panel 常驻值班台。
- **助手（普通用户版）**：复用超脑的 `lib/` 模块化与契约降级机制，能力裁剪为只读+轻量确认；补 MCP 接入引导与设备授权可视化。
- **Muse 参照**：借鉴 side panel + 头像情绪锚点 + 权限最小化；**不触碰 Muse 本体**（第三方商店扩展，只读解析）。

---

## 第四部分 · 可直接使用的提示词（复制即用）

> 使用方式：把下面对应段落整段复制给 DSH（<http://127.0.0.1:4568）或任意> Agent。  
> 提示词均自包含目标/路径/约束/验收四元组，符合 DSH 的「意图契约」。

### 提示词 A · Marguerite 桌面端完善（主提示词）

```
【目标】完善 Marguerite 桌面端，工作目录 D:\Downloads\Marguerite（分支 muse-bridge）。
【先读，不跳过】
1. AGENTS.md 全文 + docs/agents/03-invariants.md（架构不变量）；
2. D:\Downloads\Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-11_20-27.md（含更早版本）里的四条不满与本地虚拟机设定；
3. artifacts 下「Marguerite 进度看板.html」「Marguerite 会话全量归档.html」；
4. git fetch 后对比 origin/muse-bridge，只检查不 push；保留未提交改动，不做硬 reset。
【架构事实（别搞错）】单 Rust 引擎 + 四入口；gui/ 是纯 Tauri 壳，加载 http://localhost:18790/control/；前端只在 webui/（Vue3）一处维护，gui/src React 已归档，不要复活它。
【交付物】
A. 首开仪式感：三段式开箱动效（品牌点亮→Mallow 苏醒→能力巡览），可跳过/可重播，尊重 prefers-reduced-motion；落在 webui/src/components/boot/。
B. 每模式独立视觉：视频/编程/办公各自 token（配色/字阶/动效曲线/背景），切换整体换肤，Mallow 统一情绪锚点；落在 webui/src/assets/modes 与各 components/。
C. 本地虚拟机：桌面端内置 VM 入口 + 状态/监管界面（启动/停止/资源/隔离证明）+ 文案；agent 操控强制走 VM；把全仓库与文档里「7×24 云电脑」替换为「本地桌面端自带虚拟机」。落在 gui/src-tauri/capabilities/ 与新增监管组件。
D. 手机端 release APK 更新到最新：assembleRelease 并核验产物（体积/签名/SHA256）。
【红线】保留官网三支宣传视频、开发故事、页面底部雏菊与雏菊主题山间小屋（只增强不移除）、开屏与官网视频素材。不要 push。
【能力路由（先判断有没有专用工具）】先用 codegraph 定位改动面 → design_recommend/design_review 定视觉判据 → 出稿 → 四宽度截图 + 像素 diff 验收 → oracle_gate 冻结判据后对账 → run_tests 拿失败上下文 → secure_* 做安全证据。
【验收 / Definition of Done】
1. webui typecheck + build 通过；core 测试/clippy 通过；verify.sh --all 全绿（含新增桌面端视觉门禁）；
2. 三个模式 × 四宽度截图齐全，首开动效可观测、跳过路径可用；
3. VM 监管面板 RPC 带外部副作用证据，文档无「云电脑」残留；
4. APK 产物核验通过；逐条对照 4 条不满 + 本地虚拟机汇报，附证据与剩余风险；
5. 不改控制台与 DSH 运行实例。
【开工前】先复述你理解的四元组（目标/交付物/约束/验收），再动手。
```

### 提示词 B · 超脑插件（管理员版）优化

```
【目标】优化 D:\Downloads\Marguerite\extensions\superbrain（当前 v0.4.1）。
【现状】已有 lib/{actions,api,cards,charts,contract,snapshots,store}.js、sidepanel-muse.js、options-muse.js；contract.js 实现契约拉取+会话缓存(TTL 5min)+形状校验+版本降级，审批四级+地板，token 会话化。
【交付物】
1. 补齐服务端 GET /api/superbrain/capabilities 契约（与 contract.js 逐字对齐：contract/server_time/surfaces/tiers/actions/endpoints），服务端不可达时保持内置默认降级与如实标注；
2. side panel 常驻值班台：告警确认/误报、晨报摘要、巡检时间线、审批入口；所有高危动作 typed_confirm；
3. 把 token 会话化、审批地板、契约降级抽成共享 lib，供普通用户版复用。
【验收】extensions/tests 下 run.cjs 与 chrome-runtime.cjs 全绿；真实 Chromium 加载扩展无 UNVERIFIED；manifest 的 web_accessible_resources.matches 用 https://marguerite.gxggm.com/* 而非 /admin/*（避免整包拒载）。
```

### 提示词 C · 普通用户助手插件优化

```
【目标】优化 D:\Downloads\marguerite-assistant-extension-0.1.1-chrome（v0.1.1），定位普通用户版。
【交付物】
1. 复用超脑 lib/ 模块化与契约降级机制，能力裁剪为只读+轻量确认（不要引入高危写/浏览器权限）；
2. 官网与个人中心场景：套餐解读、下载引导、设备授权可视化、MCP 接入步骤；
3. 与超脑共享组件但权限最小化（当前仅 sidePanel + marguerite.gxggm.com/* 保持不变）。
【验收】extensions/tests 全绿；真实 Chromium 加载无拒载；普通用户路径无管理员能力泄露。
```


### 提示词 D · Muse 插件解析（只读研究）

```
【目标】只读解析 Chrome 中 Muse from Meta 扩展（ID jnakhhjmpmoohbjgfccbccfoifnmbdjd，v2.1.86，路径 %LOCALAPPDATA%\Google\Chrome\User Data\Default\Extensions\jnakhhjmpmoohbjgfccbccfoifnmbdjd\2.1.86_0），输出一份借鉴报告，不修改、不安装、不联网回传。
【分析点】manifest 权限面（debugger/nativeMessaging/declarativeNetRequest/sidePanel 等）、host 权限最小化、WASM 内核职责、side panel + 头像情绪锚点交互、declarativeNetRequest 与 nativeMessaging 的编排方式。
【交付】一份「Marguerite 可借鉴点清单」，逐条标注可借鉴/不可借鉴及原因（版权与权限边界），重点回答：如何在不侵权前提下，把 Mallow 做成类似 Muse 的情绪锚点、把 side panel 做成常驻 Agent 面板。
```

---

## 第五部分 · 执行顺序建议

1. **先读后动**：按提示词 A 的「先读」清单建立上下文，避免与已有 8 版改造归档冲突。
2. **并行取证**：桌面端（主线 A/B/C）与插件（B/C/D）可两条独立轨道推进；两轨都遵循「契约先行 → 专用工具 → 截图/运行时取证 → 门禁对账」。
3. **DSH 作为执行环境**：上述提示词直接在 4568 的 web profile 下跑，默认模型 sg（可用），免费 flash 于 2026-12-16 09:55 重置后可选回。
4. **不动运行实例**：控制台（8390）、网关（8377）、DSH（4568）保持现状，提示词里的验证只读或在新 worktree 内进行。

---

### 附：本次只读取证的关键路径速查

- DSH 能力装配报告：`E:\DeepSeek\DSH-0.2.2升级与能力装配-20261205.md`
- DSH profile：`E:\DeepSeek\dsh-canary\dsh-home\profiles\web\cordis.patch.yml`
- DSH 技能：`E:\DeepSeek\dsh-canary\dsh-home\skills\{backend-audit,security-audit,frontend-maintenance,design-taste,growth-marketing,site-replication}`
- Marguerite 架构：`D:\Downloads\Marguerite\AGENTS.md`
- Marguerite 桌面端改造归档：`D:\Downloads\Marguerite_改造：APP_桌面端设计与本地虚拟机_2026-12-11_20-27.md`
- 超脑：`D:\Downloads\Marguerite\extensions\superbrain`
- 助手：`D:\Downloads\marguerite-assistant-extension-0.1.1-chrome`
- Muse：`%LOCALAPPDATA%\Google\Chrome\User Data\Default\Extensions\jnakhhjmpmoohbjgfccbccfoifnmbdjd\2.1.86_0`
