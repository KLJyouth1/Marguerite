# 产品脑暴记录 —— BCA 视觉、公共面安全、Agent 桌面能力

**主题**：让 BCA 成为可复用的「竞赛/实验项目」顶级展示系统；把公共面防护做成默认能力；补齐桌面端与 Agent-first 产品的能力差距
**HMW**：
1. 我们如何能让 BCA（以及未来每个实验/参赛项目）在**不改版式**的前提下快速上线，并保持顶级视觉与动效？
2. 我们如何能让**任何暴露在公网的链接与入口**在被探测、被滥用、被入侵之前就拦住？
3. 我们如何能让桌面端在**任务委派、并行执行、评审交付**上对齐 Codex / Qoder / Trae Agent 的新范式？
**日期**：2026-12-11
**产出创意数**：26 个（筛选后保留 18 个）
**说明**：X（Twitter）站内检索需要登录，本轮未抓取；视觉参考取自 GitHub 开源设计系统与各产品官方文档。

---

## 一、竞品与事实基线（本轮核实）

| 产品 | 形态 | 关键事实 | 来源 |
|---|---|---|---|
| Codex App | Agent 指挥中心（非 IDE） | 多 Agent 并行 + Git worktree 隔离、计划模式、Skills/MCP、Automations、Computer Use（Appshots）、云端环境、代码评审；2026-06 周活 500 万 | [Codex App 百科](https://baike.baidu.com/item/Codex%20App/67753542)、[功能解析](https://m.blog.csdn.net/weixin_42576186/article/details/169339228) |
| Qoder CN | Agentic 编程平台 | Quest 三栏（任务区/会话/功能区）、Agent 与 Experts 两种子模式、Goal 驱动、任务状态 Running/Action Required/Ready/Error、Pin/Fork、Repo Wiki、插件市场、知识卡片、应用窗口快照；Quest 视窗已并入编辑器视窗 | [Qoder 全貌](https://developer.aliyun.com/article/1795874)、[Quest 概览](https://docs.qoder.cn/user-guide/quest/overview)、[更新日志](https://docs.qoder.cn/product-overview/qoder-cn-ide-update-log) |
| Trae / Trae Agent | IDE（Work/Code/Design 三模式）+ 开源 Agent | Trae Agent 2025-07-04 开源（MIT），CLI + MCP + 轨迹记录 + 上下文压缩，SWE-bench Verified 75.2%；SOLO 模式端到端交付 | [Trae Agent 百科](https://baike.baidu.com/item/Trae%20Agent/66196557)、[开源说明](https://www.yjpoo.com/site/trae-agent.html) |
| 开源编排器 | 桌面工作台 | t3code：每 thread 一个 worktree；Orca：94.8k 星，worktree + 移动端；Multica：ACP 多 Agent 工作台 | [t3code](https://t3code.org/)、[Orca](https://explainx.ai/blog/orca-stablyai-open-source-agent-orchestrator-worktrees-mobile-guide-2026)、[Multica](https://landscape.jimmysong.io/projects/multica/) |
| 豆包会话（用户提供） | 收款核验方案 | 「小票只负责提取键，API 负责判真」：一次性验证码、交易单号幂等、截图哈希防重放、风险分、proof_of_payment、人工复核队列 | [豆包会话](https://www.doubao.com/thread/x4FGWZEnOAVjqr7Oe)（需登录，已读取） |

结论：行业已经从「IDE + 补全」转向「**任务中枢 + 并行 Agent + 评审交付**」；我们的模式轴（Video/Coding/Office）方向一致，缺口集中在任务板、worktree 并行、计划审批、评审交付与上下文工程。

---

## 二、SCAMPER 发散（节选）

### A. BCA / 官网视觉
| 视角 | 创意 |
|---|---|
| S 替换 | **A1 数据驱动模板**：BCA 的「项目/赛道/时间线/资产/证据」抽成一份 JSON，页面只做渲染；新竞赛只填数据。 |
| C 组合 | **A2 证据栏**：每个数字/奖项旁挂「证据」开关（arXiv/仓库/官方公示/截图），沿用现有诚实口径。 |
| A 调整 | **A3 动效语言**：滚动触发的雏菊绽放 + 数字滚动 + 视频 hover 预览；motion tokens 统一时长/缓动，reduced-motion 全静态。 |
| M 修改 | **A4 极简版**：首屏只留「是什么/在打什么/证据在哪」三段，其余折叠；A4 移动端 390px 一屏读完。 |
| P 另作他用 | **A5 竞赛看板**：同一数据源生成倒计时、待办、奖金/规则来源，避免手写漂移。 |
| E 消除 | **A6 删掉一切「装饰性宣称」**：没有来源的数字不上墙；获奖栏空就明写。 |
| R 重排 | **A7 先证据后叙事**：首屏先给「可验证的三件事」，再讲故事。 |

### B. 公共面安全
| 视角 | 创意 |
|---|---|
| S 替换 | **B1 下载链接改为短时签名 URL**（HMAC + 过期 + 绑定文件哈希），替代裸静态路径。 |
| C 组合 | **B2 超脑巡检 × 官网资产清单**：每日扫描公共链接、目录列举、敏感文件、证书到期，出晨报。 |
| A 调整 | **B3 管理面零信任**：SSO + IP 白名单 + 设备指纹 + 速率限制，异常即临时封禁。 |
| M 修改 | **B4 表单放大防护**：Turnstile + 邮箱验证 + 蜜罐字段 + 每 IP/邮箱冷却。 |
| P 另作他用 | **B5 蜜罐入口**：`/admin.php`、`/.env`、`/wp-login` 等诱饵，一旦被踩即告警并封禁来源。 |
| E 消除 | **B6 前端零密钥**：任何 key 不进页面；第三方脚本一律 SRI 或本地化。 |
| R 重排 | **B7 先封后查**：高风险入口（上传/回调/管理）默认拒绝，白名单放行。 |

### C. 桌面 Agent
| 视角 | 创意 |
|---|---|
| S 替换 | **C1 任务板替代会话列表**：以任务为单位（Running / 等待操作 / 完成 / 出错），Pin/Fork/重命名。 |
| C 组合 | **C2 每任务独立 worktree + 分支**，实现真并行；完成后 diff 评审再合并。 |
| A 调整 | **C3 计划先行**：先输出文件清单/依赖/测试步骤，人工 approve 后执行。 |
| M 修改 | **C4 上下文五级压缩 + 逐轮 $ 记账**（对齐归档里的差距清单）。 |
| P 另作他用 | **C5 轨迹即资产**：每次任务落轨迹 JSON，接 harnessmm 评测与一键重放。 |
| E 消除 | **C6 去掉「假进度」**：只报外部证据（进程/文件/退出码），没有证据就不显示成功。 |
| R 重排 | **C7 评审者 ≠ 实现者**：默认双角色，评审通过才可交付。 |

---

## 三、5 Why（示例：用户不敢把长任务交给桌面端）

- 痛点：长任务跑一半失败/断线，用户只能重来。
  - Why1：没有可恢复的检查点 → Why2：回合与任务状态没落盘成可续跑的账本
    - Why3：任务模型以「会话」为中心，而不是以「任务」为中心
      - Why4：界面只展示对话，不展示任务生命周期
        - Why5（根因）：**产品对象错了——应交付「任务」，对话只是过程**。
- 方案：C1 任务板 + C2 worktree + 恢复点（已有 task/turn checkpoint，需产品化）。

---

## 四、约束创新（零开发/一周/一行）

- 零开发：**B5 蜜罐 + B2 巡检脚本**（用现有超脑探针即可）。
- 一周：**A1 BCA 数据化**（单页重构 + JSON）+ **C3 计划门**（现有 plan 模式加确认按钮）。
- 一行杠杆：**B6 给下载页加 `Content-Disposition` 与签名校验中间件开关**（默认关，配置开）。

---

## 五、反向脑暴（怎么让产品更糟 → 逆转）

| 恶化做法 | 逆转 |
|---|---|
| 官网所有链接裸奔、目录可列举 | 资产清单 + 短时签名 URL + 关闭 autoindex |
| 管理面与用户面同域同权限 | 管理面 SSO + 白名单 + 二次验证 + 404 伪装（已部分） |
| Agent 直接改代码不给人看 | 计划审批 + diff 评审 + 回滚点 |
| 任务失败静默重试 | 失败即停、原因可见、可恢复 |
| 进度靠猜 | 只报外部证据 |

---

## 六、Impact / Effort 初筛

| 象限 | 创意 |
|---|---|
| **Quick Wins** | A1 BCA 数据化、A3 动效 tokens、A6 删除无源宣称、B1 签名下载、B5 蜜罐、B2 超脑巡检、C3 计划门、C7 评审分离 |
| **Big Bets** | C1 任务板、C2 worktree 并行、C4 五级压缩+记账、C5 轨迹评测、B3 管理面零信任、B10 上传面加固 |
| **Fill-ins** | A2 证据栏、A5 竞赛看板、B4 表单防护、B7 先封后查、C6 诚实进度 |
| **Money Pits（放弃）** | 全站 3D 首屏（性能/维护成本高）、自研 CMS、给每页单独做设计系统、人脸/声纹登录 |

---

## 七、Top 3 推荐

### 创意 1：BCA 数据驱动模板 + 顶级动效（A1+A3+A5）
- **描述**：把 BCA 抽成 `bca.projects.json`（项目/赛道/时间线/资产/证据/状态），页面只渲染；动效统一为 motion tokens（200/320/560ms，cubic-bezier），滚动触发雏菊、数字滚动、视频 hover 预览；新增项目只填数据。
- **痛点**：新竞赛/新实验每次重做页面；手写状态易漂移；动效零散。
- **预期效果**：新项目上线从「改页面」降到「填 JSON」；Lighthouse 性能 ≥95、CLS <0.05。
- **实现路径**：先做 `website/bca.projects.json` + 渲染脚本（构建期生成静态 HTML）；动效走 IntersectionObserver，尊重 reduced-motion。
- **验证**：Lighthouse 前后对比、390px 截图、reduced-motion 截图、新增一个假项目验证零改版式。
- **风险**：模板化后个性不足 → 保留每项目 `theme` 字段（强调色/插画）做差异化。

### 创意 2：公共面「默认拒绝 + 签名 + 巡检」三件套（B1+B2+B5）
- **描述**：下载/敏感资产走 HMAC 短时签名 URL；超脑每日按资产清单巡检（死链、目录列举、敏感文件、证书、异常登录），异常进晨报；部署诱饵入口与来源封禁。
- **痛点**：任何裸链被爬/被猜；管理面与上传面暴露风险；人工巡检不可持续。
- **预期效果（设计目标，未实测）**：签名校验拒绝过期/篡改链接；异常探测的告警时效取决于巡检周期与邮件通道，当前未压测；巡检结果每天落盘可回读。不覆盖：已被下载到本地的旧文件、CDN 缓存副本。
- **实现路径**：FastAPI 中间件（签名校验）+ nginx 规则（autoindex off、敏感路径 404）+ 超脑 runbook（已有探针与邮件）。
- **验证**：过期链接 403、改一字节 403、蜜罐触发告警、巡检报告生成。
- **风险**：签名 URL 影响 CDN/缓存 → 下载类走独立 location，静态页不受影响。

### 创意 3：任务板 + worktree 并行 + 计划门（C1+C2+C3）
- **描述**：桌面端以任务为单位（四态 + Pin/Fork）；每个任务独立 worktree/分支；执行前先出计划，人工 approve；完成后 diff 评审再合并。
- **痛点**：并行任务互相踩文件；AI 上来就改；失败难回滚。
- **预期效果**：两个并行任务零文件冲突；任务中断可恢复；每次交付都有可审 diff。
- **实现路径**：复用现有 team/plan/checkpoint；worktree 用 `git worktree`；UI 先做 Office 模式任务板三车道 + Coding 模式 diff 评审。
- **验证**：同时跑两个改同一目录的任务（必须隔离）；kill 后恢复；diff 应用/回滚各一次。
- **风险**：worktree 磁盘占用 → 任务结束自动回收 + 保留 N 天。

---

## 八、被放弃的创意（存档）
- 全站 3D 首屏：性能与可维护性不划算，改用轻量插画 + 滚动动效。
- 自研 CMS/编辑器：偏离主线，数据文件 + 构建期渲染足够。
- 人脸/声纹登录：隐私与合规成本高，收益不明确。
- 把 BCA 做成独立子站：与官网品牌割裂，SEO 与维护都变差。

## 九、下一步行动
- [ ] A1：建 `website/bca.projects.json` 与构建期渲染脚本，先迁移现有 BCA 数据。
- [ ] A3：抽 motion tokens 到 `site-ds.css`，BCA 三个动效按 tokens 重写。
- [ ] B1：实现下载签名中间件（默认关闭，配置开启），先在安装包下载试运行。
- [ ] B2+B5：超脑巡检 runbook + 三个蜜罐路径 + 告警邮件。
- [ ] C1+C3：Office 模式任务板（四态）+ 计划审批门，接现有 `/task` 与 plan 数据。

## 十、来源
- [Codex App（百度百科）](https://baike.baidu.com/item/Codex%20App/67753542)
- [Codex 高级功能解析（CSDN）](https://m.blog.csdn.net/weixin_42576186/article/details/169339228)
- [Qoder CN 全貌（阿里云开发者社区）](https://developer.aliyun.com/article/1795874)
- [Qoder Quest 概览（官方文档）](https://docs.qoder.cn/user-guide/quest/overview)
- [Qoder CN IDE 更新日志（官方）](https://docs.qoder.cn/product-overview/qoder-cn-ide-update-log)
- [Trae Agent（百度百科）](https://baike.baidu.com/item/Trae%20Agent/66196557)
- [Trae Agent 开源说明](https://www.yjpoo.com/site/trae-agent.html)
- [t3code](https://t3code.org/) · [Orca](https://explainx.ai/blog/orca-stablyai-open-source-agent-orchestrator-worktrees-mobile-guide-2026) · [Multica](https://landscape.jimmysong.io/projects/multica/)
- [豆包会话：微信支付人工兜底实测与流程设计](https://www.doubao.com/thread/x4FGWZEnOAVjqr7Oe)（需登录，已读取）
