# Agentic Infra 资讯 → Marguerite 落点（2026-11-15）

> 原则：**只写已经存在的落点与明确未做的差距**。本文不是路线图宣传，而是把外部资讯翻译成
> 「改哪个文件、用什么验收」。任何一条在实现前都保持“未做”状态。

## 1. openEuler 24.03 LTS SP5（Agent 原生底座）

| 资讯能力 | Marguerite 现有落点 | 差距 / 下一步 |
|---|---|---|
| 融合安全沙箱（Agent 不污染主系统） | `--safe` 隔离环境（临时目录，已实测 0.1s 启动）；`MARGUERITE_CAPABILITY_GUARD` 闸门 | 只隔离了数据目录，**没有进程/文件系统级沙箱**；桌面自动化仍直接操作用户会话 |
| 原生 KV Cache 调度 | 无 | 上游模型服务侧能力，工作台只能做**请求侧**复用（同一会话少重发上下文） |
| Agent 记忆子系统 | 记忆/知识库面板 + `%LOCALAPPDATA%\Marguerite\skills` 目录（49 项）与运行时 175 项 | 缺**过期/溯源/版本**三件事，见 §4 Memorix |
| Agent 安全治理（白名单/审计/阻断） | `mouse cluster` 的 dry-run + `--live` 双闸门；`cli::argv` 旗标白名单；动作类 RPC 需副作用证据（门禁 `check_action_evidence`） | 缺**统一动作审计日志**（谁、何时、对哪个窗口、结果） |
| 「思程」（任务生命周期/分支/回滚） | `orchestration/dag`（子代理 NO-GO 必须非零退出）；`harness-watch` 快照目录 | 缺**断点恢复与分支回滚**的一等公民语义 |
| SkillHub（技能标准化分发） | `skills/*.yaml`（16 个工作台技能）+ 49 个目录技能 | 缺**签名/版本/依赖**声明，分发仍是拷贝 |

## 2. Kora（Playtron）Neural Workspace

- 启示：**按内容索引**而不是按文件名。
- 现有落点：`scripts/asset_index.py`（4/4 用例）、`artifacts/muse` 资产 38 条、`docs/integrations/scnet-client-alignment.md`。
- 差距：索引目前是**元数据级**，没有内容向量；跨「提示词案例 / 前端模板 / 插件 / 工程代码 / 剪辑素材」的统一检索未做。
- 下一步（可验收）：给 `asset_index.py` 增加 `--query` 子命令，对 38 条资产做**字符级 BM25**（不引入模型），
  验收 = 给定「轮船舷窗 夜景」返回 top3 且包含 `night-cockpit-16x9.png`。

## 3. Anthropic Fable 5.2（1000+ 子 Agent 8 天写 OS 原型）

- 结论对齐：**分层 > 堆数量**。我们已有 `subagent` 交付门（NO-GO → 退出码 9），但 C6 子代理曾零交付、
  C7 `--trellis` >7min 无输出（`artifacts/matrix/matrix-report.md` 已记录）。
- 下一步：把「角色 = 实现 / 评审 / 回归」写进 `orchestration` 的任务模板，并让**评审角色**拥有一票否决
  （当前只有交付门，没有评审门）。

## 4. arXiv：Agentic OS Kernel / TenonAgent / Memorix

| 论文点 | 对 Marguerite 的直接动作 |
|---|---|
| 上下文快照、分支探索、失败回滚 | 把 `harness-watch/snapshots/` 从「事后取证」升级为「可回滚检查点」，需先定义快照最小集 |
| 执行驻留虚拟化（长任务内存复用） | Rust 引擎侧无对应物；可先在**会话层**做「同一任务不重发历史」的压缩策略，并用 token 计量验证 |
| 记忆筛选/过期/溯源/版本 | 给记忆面板加 `expires_at` / `source` / `revision` 三列；验收 = 过期条目默认不进上下文 |

## 5. UFO2 Desktop AgentOS

- Host Agent + App Agent + UIA/视觉双识别 + 画中画隔离。
- 我们的现状：`desktop_automation` 已有 pointer / mouse_cluster / overlay（本轮新增热键与边框闪烁）；
  识别层**只有坐标级**，没有 UIA 树与 App 专属 Agent。
- 下一步（P1）：先做 **UIA 只读快照**（`IUIAutomation` 遍历前台窗口控件树），验收 = 对记事本返回 ≥10 个控件
  且包含菜单项名称；再谈 App Agent 分工。**画中画隔离未做**，不宣称。

## 6. 本轮已落地（有实测证据）

- 多智能体小窗：8 个自绘胶囊、点击终止、长按全停、`Esc` 退出、`--idle-tail` 停留；
- 全局热键 `Ctrl+Shift+X` = 全停（注册成功日志 + 触发日志）；
- 屏幕边框闪烁：3 个周期、半周期 180ms（2.8Hz，低于光敏阈值），实测顶边亮度 `255,32,32,255,...` 交替后归零；
- 单测：`desktop_automation` 117 passed / 0 failed。

## 7. 明确未做（不要读成“已规划=已实现”）

导演台 / 画布 / 工作流 / 资产管理 / 剧本 / 虚拟场务、英文提示词出片与质检、3D 建模渲染、
可上线 ERP、Android APP、小程序游戏、WPS 动效 PPT/Word —— **均未开始**。
