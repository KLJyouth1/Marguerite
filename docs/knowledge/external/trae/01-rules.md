# Trae 规则系统（Rule）拆解 —— 与 Marguerite 的对照

> 来源：`https://docs.trae.ai/docs/rules`（2026-11-08 抓取全文）
> 本文是提炼 + 对照，不是原文搬运。凡属推断一律标注「推断」。

## 1 机制事实

**两类作用域**

- 全局规则：`~/.trae/user_rules`（Windows 为 `%userprofile%/.trae/user_rules`），对所有项目生效。
- 项目规则：`<项目>/.trae/rules/`，只在该项目生效。

**四种生效方式，与 front-matter 字段一一对应**

| 生效方式 | 字段 | 语义 |
|---|---|---|
| Always Apply | `alwaysApply: true` | 当前项目所有会话都注入 |
| Apply to Specific Files | `alwaysApply: false` + `globs` | 只有当会话里被提到的文件命中 glob（多个用逗号分隔）才激活 |
| Apply Intelligently | `alwaysApply: false` + `description` | 由模型按描述判断相关性后自行决定 |
| Apply Manually | `alwaysApply: false` | 只有用 `@Rule` 显式引用才生效 |

正文写在 `---` 之后，用 Markdown。

**嵌套与就近生效**

- `.trae/rules/` 下可建子目录，系统递归读取，**最多 3 层**；第 4 层明确不可读。
- 任意子目录都可以放 `.trae/rules/` 或 `AGENTS.md`：只有该目录下的文件被提到、或被 AI 在处理任务时读到，才会激活这些"该模块专属"规则。这一条解决的是大项目里"根目录堆一堆规则、彼此互相干扰"的问题。

**兼容既有约定**

- `AGENTS.md`、`CLAUDE.md`、`CLAUDE.local.md` 可作为项目规则复用，但要在 Import Settings 里打开 "Include AGENTS.md in the context" 开关。

**场景专用规则**

- 规则文件里加 `scene: git_message` 即成为「生成提交信息」专用规则；不论 `alwaysApply`/`globs`/`description` 怎么配，生成 commit message 时都遵守。多个文件都含该字段时全部遵守。
- 优先级：`@Rule` 引用最高，可以把原本靠 globs/description 判定的规则强制拉进本次会话。

**官方自陈的最佳实践**

- 单条规则别塞太多，保持聚焦。
- 规则之间不得互相冲突或覆盖。
- 路径用相对项目根，便于模型定位。
- 新建或修改规则后建议开新会话，避免历史上下文与新规则打架。
- 存量代码不合规时，模型会跟随既有风格而不是新规则——要显式声明"这是重构任务"。

## 2 与 Marguerite 的差距（已核实）

| 维度 | Trae | Marguerite 现状 | 判断 |
|---|---|---|---|
| 按文件激活 | `globs` 命中即激活 | 全仓检索 `globs`/`alwaysApply` **零命中**（`core/src`、`webui/src` 均无） | 缺一整个激活维度 |
| 激活判定 | 三种：确定性（globs）、模型判断（description）、人工（@Rule） | 只有关键词打分路由（`core/src/agent/sparse_activation.rs`） | 缺确定性与人工两条 |
| 层级 | 子目录就近生效，深度 ≤3 | 无深度上限概念 | 大项目会失控 |
| 复用既有约定 | 直接吃 AGENTS.md / CLAUDE.md | 自身以 AGENTS.md 为准，但不吃 `.trae/rules`、`CLAUDE.md` | 迁移成本高 |
| 场景专用 | `scene: git_message` | 提交信息走固定提示 | 缺注入通道 |

## 3 可落地的三件事

1. **给技能/规则加载补 `globs` 维度**：确定性命中优先于打分，避免"该用的没被选中"。这一层的价值不是聪明，是**可预测** —— 用户能自己验证为什么这条规则进来了。
2. **声明扫描深度上限**并写进文档：无上限 = 启动耗时不可控，且用户搬进来一个巨型仓库就退化。
3. **场景位（scene）**：提交信息、发版说明这类"只在特定动作时生效"的规则，不该占用每轮注入预算。

> 推断（未经实测）：规则变更后若 system 前缀未失效，前缀缓存会继续复用旧规则。Trae 用"开新会话"绕开，我们用 prompt cache 时必须主动失效，否则规则改了但模型仍按旧规则走。
