# Task 12 · 恋爱军师技能包与生活工具边界 — 完成报告

- 日期：2026-12-05
- 规格：`.trae/specs/official-mcp-persona-2026-12-04/tasks.md` Task 12
- 前置：Task 11（persona 动态人格）已完成

## 1. 技能包位置与装载路径

仓库里四处与技能有关的目录，各自用途（先定位，再选位）：

| 目录 | 是否受跟踪 | 用途 |
|---|---|---|
| `skills/` | ✅ 受跟踪（3673 文件） | **产品技能源（真源）**，随桌面端分发 |
| `gui/src-tauri/skills/` | ❌ gitignore（`.gitignore:35`） | 打包时同步副本，Tauri 资源（`tauri.conf.json:80` `bundle.resources` 含 `"skills"`） |
| `docs/agents/skills/` | ✅ 受跟踪 | 项目技能源，安装到 `.trae/skills/`，由 `scripts/check-skill-manifest.py` 校验 |
| `.trae/skills/` | ❌ gitignore（`.gitignore:150`） | 本机安装副本 |

**结论**：产品技能的真源在 **`skills/`**（受跟踪），由 `scripts/package_full.cmd:150`（`syncing all skills to gui/src-tauri/skills`）在打包时同步到 `gui/src-tauri/skills/` 再被 Tauri 打进安装包。装载方式为**目录自动发现**：`core/src/skills/loader.rs` 递归扫描技能根（YAML 与 `SKILL.md`，最大深度 6），按 frontmatter 的 `name`/`description`/`intent` 建立索引，无需登记进任何清单。

本任务交付到 **`skills/relationship-coach/`**（中性名，与现有目录型产品技能如 `chinese-official-writing`、`agent-browser-forensics` 一致），并同步了一份到 gitignored 的 `gui/src-tauri/skills/relationship-coach/`（与既有技能的双处镜像一致）。

## 2. 交付文件清单

```
skills/relationship-coach/
  SKILL.md                          # 主技能：使命、不可违反边界、意图路由、执行协议、输出契约
  references/signal-rules.md        # 证据等级（已确认/高概率/待核实/仅供存档）、兴趣/风险信号、关系阶段
  references/reply-style.md         # 生成顺序（先判断要不要回→读局势→选策略→出一条主回复）、文风约束（短句/≤50字/先接话留钩子）
  references/date-and-gift.md       # 礼物/约会方案：预算/城市/距离/偏好/确认 + 天气/地图/价格工具边界
  references/scenarios.md           # 12 个脱敏固定场景 fixture
scripts/check-relationship-coach-skill.py   # 只读自检脚本（B1–B4）
gui/src-tauri/skills/relationship-coach/    # 打包同步副本（gitignored，内容与 skills/ 逐字节一致）
audit/persona-task12-2026-12-05/REPORT.md   # 本报告
```

来源（只读）仅用于提炼方法论，未把任何个人资料写入仓库：来源里的 `data/relationship_profile.md`、`data/chat_history*.json`、`examples/sample_chat.txt`、`app/desktop_ui.py`、DeepSeek 脚本 `scripts/analyze_chat.py` 均未迁移、未引用。

## 3. 脱敏核对（grep 命中数 = 0）

对 `skills/relationship-coach/` 全量扫描：

```
# 本机路径 / 来源服务 / 密钥 / 来源技能 / 个人资料文件名 —— 命中 0
grep -rniE 'Doubao|doubao|豆包|DeepSeek|deepseek|DEEPSEEK|flirt-skills|love-strategist|AppData|Program Files|/Users/|relationship_profile|chat_history|api_key|DEEPSEEK_API_KEY|sk-[A-Za-z0-9]{8,}|Bearer [A-Za-z0-9]|[A-Za-z]:[\/]' skills/relationship-coach/ | wc -l
# => 0

# 学校名 —— 命中 0
grep -rniE '大学|学院|中学|小学|幼儿园' skills/relationship-coach/ | wc -l
# => 0
```

另有 `scripts/check-relationship-coach-skill.py` 的 B4 断言用同一黑名单（含盘符绝对路径、AppData、DeepSeek/豆包、来源技能名、`relationship_profile`/`chat_history`、`sk-` 密钥、学校名）对整包逐行扫描，输出 `forbidden_hits=0`。

**个人姓名/地点/聊天原文**：技能包只使用通用指代（对方 / 你 / 我 / 他 / 她 / TA）与自拟的示例回复，不含任何真实姓名、学校、地点或聊天原文；`scenarios.md` 首行即声明「不出现任何姓名、学校、地点、聊天原文或关系档案内容」。

## 4. 12 场景清单（`references/scenarios.md`）

1. 暧昧升温
2. 对方冷淡
3. 表白时机
4. 冲突
5. 异地
6. 礼物
7. 约会
8. 拒绝
9. 红旗
10. 复联
11. 误会
12. 分手后边界

每个场景均含「场景（脱敏）/ 已确认事实 / 推测·待核实 / 建议回复（一条主回复）/ 为什么 / 下一步」，区分事实与推测；跟踪、操控、威胁、PUA、拒绝后纠缠在场景 8/9/12 中被拒绝并给出健康替代（尊重边界、止损、寻求可信赖支持）。

## 5. 自检输出

```
$ python scripts/check-relationship-coach-skill.py > /tmp/task12-selfcheck.log 2>&1; echo SELFCHECK_EXIT=$?
SKILL name=relationship-coach desc_len=141 intent=18 refs=4 scenarios=12 forbidden_hits=0
[PASS] relationship-coach：frontmatter 完整、触发词命中、12 场景齐全、脱敏 0 命中
SELFCHECK_EXIT=0
```

```
$ python scripts/check-skill-manifest.py > /tmp/task12-skillmanifest.log 2>&1; echo MANIFEST_EXIT=$?
... SELF_CHECK=PASS (8/8)
SCANNED skills=9 docs=867 refs=48 violations=0 max_similarity=0.069
[PASS] 技能清单 9 个：...
MANIFEST_EXIT=0
```

说明：`check-skill-manifest.py` 只扫 `docs/agents/skills/`（项目技能源），不覆盖 `skills/` 产品技能，故另配 `check-relationship-coach-skill.py` 覆盖产品技能目录；两者均绿。

## 6. 未登记原因（i18n / 打包清单）

仓库**没有**需要登记的产品技能 i18n 清单或打包清单：`skills/` 下不存在 index / catalog / manifest / registry 文件，桌面端由 `core/src/skills/loader.rs` 递归扫描技能根自动发现，无需额外登记。因此未做任何清单登记。

## 7. 遗留 / 待办

- **Task 13（人格路由前端可见控制）未做**：当前画像标签、选择原因、覆盖/恢复入口与盲评留待 Task 13（TR-11.2 / TR-13.x），不在本任务范围。
- **预存在的 `skills/love-strategist/`（未跟踪）与 `gui/src-tauri/skills/love-strategist/`（gitignored）**：系本任务此前的脱敏草稿（无 12 场景、非中性名、缺自检与报告）。本任务按「不删除他人文件」硬约束未触碰它；建议 owner 在确认后将其并入 `relationship-coach` 或移除，避免两个近义技能在桌面端抢触发。
- 未跑 `verify.sh --clean --all`：本任务产物为纯数据/文档技能包，不触编译栈，且 core/、server/、webui/ 等正由他人修改，全仓门禁留待父任务收口（Task 14）。
