# EQ-02 skillScenes 意图识别触发词缺口清单（2026-12-10 · 只出清单，不改代码）

> 台账落点：`artifacts/task-ledger-2026-12-10.md` §一B EQ-02（「意图识别→选 skills/插件/tools：扩展
> `skillScenes.ts` 触发词表（不新造分类器），同批改 `skillScenes.test.ts`」）；规划报告 S14
> （附件 :2138）与 Track C5 口径（附件 :36314）。
> 盘点对象：`webui/src/composables/skills/skillScenes.ts`（296 行）与 `skillScenes.test.ts`（184 行）。
> 所有 path:line 为 2026-12-10 实测；本轨零代码改动。

## 0. 现状基线（已实现什么）

- 8 场景 × 中英关键词表：`skillScenes.ts:206-246`（`INTENT_KEYWORDS_BY_SCENE`）。
- 机械命中：`detectIntentScenes`（:256-269，子串匹配 `text.includes`，命中数排序、同分按声明顺序）。
- 建议产出：`suggestSkillsForPrompt`（:278-296，只从 `RECOMMENDED_SKILLS` 取、场景必须被命中、上限 6）。
- 防漂移测试：`skillScenes.test.ts:92-120`（从 `skills/*.yaml` 重算场景映射与推荐名单）、:135-183（意图表非空、空输入空结果、确定性排序、限额）。

## 1. 触发词缺口清单（派工 EQ-02 时逐项吸收）

### G-1 目标维度缺口（最大结构性缺口）
台账意图是「选 **skills/插件/tools**」三维，现表只产 skills：
- **插件（MCP）无映射**：全文件无任何 intent→MCP 选择结构；官方 MCP 选品池在 `core/src/mcp/registry.rs`
  （台账 OSS-P2-2 记「预置 44 项目录」，本次未逐条核验条数）。关键词表里连 `'mcp'` 这个词都没有
  （:206-246 全表检索无命中）。
- **tools 无映射**：电脑操控/知识库/记忆/终端等核心工具面没有意图入口（部分被 automation/generation 场景
  的 skill 侧覆盖，如 `cli-anything-computer-use`，但它不在 `RECOMMENDED_SKILLS`，见 G-3）。

### G-2 plugins 场景 = 空建议死路
`SKILL_SCENE_BY_NAME` 的 plugins 成员（:128-135：codebuddy、dsh-market-* ×4、trae、trae-kb、workbuddy）
**无一进入** `RECOMMENDED_SKILLS`（:145-182 逐行核对）。命中「插件/技能包/市场/安装技能/dsh/market」等词后，
`suggestSkillsForPrompt` 必返回空数组——意图识别对 plugins 场景形同虚设。

### G-3 场景命中但推荐梯队断层的技能（关键词白配）
以下技能有场景登记、其场景有关键词，却不在推荐梯队，命中后推不出来：
`delivery-squad`（workflow）、`admin-console-design`（design）、`openmotion-director`（video）、
`blender-skills`/`blender3d`（generation）、`cli-anything-computer-use`/`fps`/`marguerite-desktop-control`/
`agent-browser-forensics`（automation）、`data-authenticity`/`deep-research-method`/`chinese-official-writing`/
`de-ai-writing`/`love-strategist`/`relationship-coach`（writing）。
其中 **`love-strategist`/`relationship-coach` 最刺眼**：writing 关键词专门收录了「恋爱/情感/约会」（:239），
但两个恋爱军师技能都不在推荐名单——与 PRS-02（恋爱军师二选一）直接相关，派工时须并轨决策。

### G-4 缺失的意图域（对照仓库已有能力，关键词表完全未收录）
| 域 | 仓库既有能力（证据） | 现表缺口 |
|---|---|---|
| 股票/金融/行情/回测/模拟盘 | 官方 MCP 9 工具（见 STK-03 清单 §1） | 「股票/行情/回测/基金/投资」零收录 |
| VM/沙箱/隔离/还原点 | `vm.ts` 路径 A（见 VM-01 记录） | 零收录 |
| 知识库/记忆/检索 | `core/src/kb/`、`core/src/memory/` | 「知识库/记忆/检索」零收录（「调研/研究」归 writing） |
| 模型/密钥/设置 | `models.*` RPC、设置页 | 零收录 |
| 翻译 | 未核实是否有对应技能 | 「翻译」零收录 |
| 测试（裸词） | coding 只收「单元测试」（:208）——「帮我写测试/跑测试」不命中 coding | 缺 `'测试'`、`'test'` |
| 调试（中文裸词/英文） | workflow 只收「调试纪律」（:213）；coding/workflow 均无 `'debug'` | 缺 `'调试'`、`'debug'` |

### G-5 子串匹配误报（英文短词）
匹配实现是 `text.includes(keyword)`（:261-263），英文短词会误命中：design 的 `'ui'`（:220）命中
「build/guide/quick」，coding 的 `'api'`（:210）命中「capital/mapid」类，plugins 的 `'market'`（:244）命中
「marketing」。中文无此问题（词长）。派工时建议：英文词加词边界（正则 `\b`）或改小写全词匹配——
**属判据行为变更，必须同批改 `skillScenes.test.ts`**（台账 EQ-02 验收原文）。

### G-6 无消费端（能力悬空）
`detectIntentScenes`/`suggestSkillsForPrompt` 在 `webui/src` 全库检索仅出现于定义文件与自身测试
（grep 实测：`skillScenes.ts` + `skillScenes.test.ts`，0 个组件/store 消费）。即「意图识别」当前是
**纯函数就绪、UI 未接线**——EQ-02 派工若只扩词表不接消费端，等于把 G-1~G-5 的缺口继续锁在无人读取的表里。

### G-7 触发词粒度（设计取舍，记录不裁定）
推荐资格判据用的是技能 YAML 描述里的「触发词：」标记（`skillScenes.test.ts:73`），而意图表是**场景级**
关键词，二者不同源：场景命中后同场景技能仅按字母序排（`skillScenes.ts:289`），不按「该技能自身触发词
与输入的重合度」排。台账说「扩展触发词表」——若指把 YAML 触发词升格为排序信号，属新机制；
本清单按最小口径理解为「扩 `INTENT_KEYWORDS_BY_SCENE`」，粒度问题留派工裁定。

## 2. 派工约束回执（不改代码，仅重申台账判据）

- 改表必须同批改 `skillScenes.test.ts`（:92-120 会重算比对；新增场景须补 :78-85 的 label key 断言与六语 locale）。
- `skillScenes.ts` 需在 `scripts/change-ownership.json` 新增登记（台账 EQ-02 验收原文）。
- 不新造分类器（S14 原文：一次模型调用=每次输入多一次往返与一份不可解释失败面）。
- 本清单本身零门禁接触面；`check_webui_test` 绿属后续实施轨。
