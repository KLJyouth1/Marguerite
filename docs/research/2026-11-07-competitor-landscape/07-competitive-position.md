# Marguerite 一页纸竞争站位判断

> 日期：2026-11-07  
> 依据：[Qoder 官网](01-qoder-website.md)、[Qoder 449 条版本记录](03b-qoder-evolution.md)、[Trae 182 条 IDE 版本记录](03-trae-evolution.md)、[国际商业矩阵](02a-commercial-devtools.md)、[国内与创作商业矩阵](02b-commercial-cn-creator.md)、[知识生态](05-knowledge-ecosystem.md)、[Claude 承载](04-claude-carrier-fit.md)、[本地基线](00-local-baseline.md)。外部页面访问日期均为 2026-11-07。

## 1. 结论

**不做“另一个通用 AI IDE／Cloud Agent”，做本地优先、跨模型、跨任务类型的高价值工作台：让用户把敏感资料和长任务交给它，离开再回来仍能看清执行、恢复、知识、成本与交付证据。**

商业上保持 **MIT 软件与本地/BYOK 低门槛**，托管模型和平台自动化按真实用量收费，组织为私有资产、知识权限、审计、部署与支持付费；先证明任务价值，再发展消费积分、社区与伙伴，不用补贴和现金返利伪装产品市场匹配。

## 2. 不与谁正面打

| 不打的战场 | 事实依据 | 判断 |
|---|---|---|
| **通用 IDE／Agent 的功能与版本速度** | Qoder CN 已有 449 条版本记录，覆盖 Desktop、IDE、CLI、Mobile、SDK、Cloud、Wake；Trae 国际 IDE 也有 182 条，并已从 Builder 演进到统一 Agent 窗口。 | 大厂能用更多人手和分发持续堆功能。Marguerite 不应以“也有聊天、补全、多 Agent、更多模式”求胜，而以任务终态和证据求胜。 |
| **基础模型质量、窗口和价格补贴** | Qoder CN 为 ¥59/169/559，Trae 国际为 US$0–200，GitHub Copilot 以 AI Credits 计量，Claude/Kimi 同时提供订阅和 API。 | 同一上游模型大家都能采购，窗口和 token 单价不是独立工作台护城河。Claude 规格承接要做，但不能变成“替某一家模型站队”。 |
| **Replit／Lovable／Bolt 的云端首个 demo 与渠道激励** | Bolt 公开 15% 现金推荐，Lovable 企业伙伴达 0/10/15/20%，Replit 同时有订阅、校园、推荐和伙伴。 | 云基础设施、品牌、支付与渠道规模都不对等。Marguerite 应把端到端真实工作和本地资产做深，而不是抢“几秒生成一个网页”的泛流量。 |
| **GitHub／Cursor 的插件数量与社区规模** | Cursor 有 Marketplace、Ambassadors、Campus；GitHub 有 Spaces、MCP、Education 和企业分发。 | 插件数、头衔和 ambassador 数都不是起点优势。先做少量可审核、可迁移、真能完成工作的资产。 |

## 3. 靠什么赢

### 3.1 赢在长任务可信度，而不是首轮演示

Marguerite 已有审批、交付回执、Meta DAG、媒体段缓存、turn checkpoint、UsageLedger、授权与私有资产零件。[本地基线](00-local-baseline.md) 证明这些不是空白。应把它们收敛为一条可审计承诺：

```text
意图 → 预演 → 审批 → 执行 → 等待 → 恢复 → 对账 → 交付证据
```

Qoder 的 `/verify` 改为仅用户显式调用、企业可禁用 Auto/YOLO，Trae 从固定 Proposal 转向自动化与审查并存，说明行业并不是“越自动越好”。Marguerite 可以把**风险分级自动化 + 可恢复 + 独立验证**做成识别度，而不是再添加 Agent 名称。

### 3.2 赢在敏感资料与知识生命周期

Qoder 区分 Memory、Repo Wiki、Knowledge Base；Copilot 用 Spaces 替代旧 Knowledge Bases；Trae 停用 Indexing & Docs；Windsurf 明示团队文档可绕过个人 Drive 权限。[知识生态](05-knowledge-ecosystem.md) 说明“知识库”不是简单向量检索。

Marguerite 应提供：本地默认、按源授权、来源权限与空间权限分离、逐条引用、TTL/删除、停用迁移、团队共享审计。**能被删除、被纠正、被迁移的知识，才适合进入企业长期工作流。**

### 3.3 赢在跨模型与真实工作，而非模型品牌

Claude 基础 Messages、工具、缓存和 usage 可以承载，但 Opus 的 Adaptive/Extended 思考不能被模型名 heuristic 混为一谈。[Claude 承载](04-claude-carrier-fit.md) 给出的路线是 dated model spec + 真实验收。由此形成的用户价值是：任务按成本、隐私、模态和难度选模型，供应商变化时工作区、知识、审批和证据不必重写。

### 3.4 赢在高价值工作的连续性

Qoder 正把 Quest、QoderWork 和其他入口向 Desktop 收敛，Trae 也把独立 Work 与 TraeCode 融合；统一 Credits 和数据迁移反复出现。Marguerite 不应另起一个孤立“通用工作”产品，而应让编码、科研、办公、媒体与自动化共享同一工作区、任务事实、知识权限和资产版本。

## 4. 能力取舍

| 必须自建 | 必须借 | 做了也没有护城河 |
|---|---|---|
| 持久 Run/Step 与外部副作用账本；审批→结果→交付因果链；独立质量门与配对评测；本地/跨模型执行与恢复；型号规格和真实型号验收；知识 ACL、引用、TTL、删除与迁移；套餐—计量—订单—权益统一事实源；本地安装、升级和数据迁移；真实客户案例。 | Claude/Kimi/Gemini/DeepSeek 等基础模型；PSP、税务/发票与退款通道；邮件和可选 SSO/IdP；必要的云沙箱/GPU；监控/status 基础设施；推荐归因与结算服务；签名/供应链标准与生态协议。 | “也接某模型”、更大窗口、Agent 人设数量、通用聊天皮肤、向量库本身、静态价格更低、免费 Credits、插件数量、泛化大使头衔、未经授权的案例 Logo、普通 SSO/RBAC 勾选框。 |

**核心判断：模型和渠道都可以借，任务事实、用户信任与迁移成本不能外包。**

## 5. 商业推进顺序

1. **W0：合同先行**——套餐/区域/价格版本、完整模型规格、隐私与数据流、计量与超额规则。
2. **W1：真实闭环**——免费层、Usage、真实支付、退款与权益、组织成员和首次部署；随后完成官网各 CTA。
3. **W2：生态证据**——共享知识、真实资产市场、可复现客户案例、服务账号、邀请积分与弃用迁移。
4. **W3：规模化选项**——大使、校园、现金伙伴与更完整企业采购；以真实成交和单位经济决定，不预设比例。

可排期细项、原文摘录、现状文件和退出证据见 [22 条 backlog](06-improvement-backlog.md)。

## 6. 不确定的地方

- **用户与付费意愿**：尚无留存、付费转化、组织采购或单位经济数据，不能证明“高价值长任务”一定是最大付费市场；需要真实客户访谈与小额交易验证。
- **效果证据**：Marguerite 的 bare vs harness 真实模型对照仍为 NOT_RUN，不能声称完成率、token 或 TTFT 已优于竞品。
- **竞品价格最终应付**：Trae CN、Replit、Bolt 等存在营销页与文档/年付口径冲突；报告没有用“低至”价格代替 checkout 价。
- **Qoder 未披露字段**：会员卡规则、独立 Contact Sales/Blog/Activities 内容、大使返利/结算/归因期均未核实；QoderWork 停运原因也未披露。
- **Claude 逐型号能力**：本路只引用另一路规格结论，未独立核实全部型号、账户级长上下文条件、Adaptive wire、真实账单与延迟。
- **知识隐私与安全**：厂商的“只留向量”“不训练”“删除”均是官方口径，不是独立审计；Marguerite 自己的云端向量、数据删除 SLA 和跨境/税务/商用条款仍需法务确认。
- **生态需求**：免费资产是否有足够作者与采用，组织是否需要完整 Cloud Agents/SSO/SCIM，均未通过真实客户验证，不应提前大规模投入。
