# Persona Charter Loader（接口草案）

> 状态：**草案，不接线**。本文件只定义接口、数据形状、失败语义与示例，不修改现有 prompt 组装，
> 也不触碰 `core/src/agent/*`、`core/src/team/*`、`core/src/orchestration/mod.rs`、`webui` 的 ChatView / ChatComposer / chat-view.css / base.css。

## 1. 目标与非目标

**目标**
- 从 `docs/persona/master-charter.yaml` 读取用户宪章。
- 每轮只取少量“可执行提示”（默认最多 3 条、每条 ≤240 字符）。
- 原始引文只用于审计，不进入 system prompt，避免隐私与 token 浪费。
- 解析失败时 fail-closed：不注入半份宪章。

**非目标**
- 不做 prompt 模板拼装；不替换现有 system prompt。
- 不做用户画像生成；不做会话检索。
- 不写任何文件；不联网；不调用模型。

## 2. 数据模型（Rust 草案）

```rust
pub struct Charter {
    pub version: String,
    pub generated_at: String,
    pub principles: Vec<Principle>,
    pub decision_rules: Vec<DecisionRule>,
    pub forbidden: Vec<ForbiddenRule>,
    pub acceptance_taste: AcceptanceTaste,
    pub language_style: LanguageStyle,
    pub workmanship: Vec<WorkmanshipStandard>,
    pub escalation_policy: EscalationPolicy,
    pub conflicts: Vec<ConflictNote>,
}

pub struct Principle {
    pub id: String,
    pub layer: String,          // "mind" | "decision" | "language"
    pub name: String,
    pub statement: String,
    pub operational_meaning: Vec<String>,
    pub evidence: Vec<Evidence>,
}

pub struct DecisionRule {
    pub id: String,
    pub condition: String,
    pub action: String,
    pub rationale: String,
    pub evidence_ids: Vec<String>,
    pub conflict_ref: Option<String>,
}

pub struct ForbiddenRule {
    pub id: String,
    pub rule: String,
    pub because: String,
    pub evidence_ids: Vec<String>,
    pub execution_points: Vec<ExecutionPoint>,
}

pub struct WorkmanshipStandard {
    pub id: String,
    pub text: String,
    pub metric: String,
    pub baseline: String,
    pub check: String,
    pub execution_points: Vec<ExecutionPoint>,
}

pub struct ExecutionPoint {
    pub file: String,
    pub lines: String,
    pub what: String,
}

pub struct Evidence {
    pub quote: String,          // 只审计，不注入
    pub source: String,
    pub locator: String,        // "<session>.jsonl#L<line>"
    pub date: String,
}

pub struct AcceptanceTaste {
    pub quality_bar: Vec<String>,
    pub completeness: Vec<String>,
    pub shippability: Vec<String>,
    pub performance_and_cost: Vec<String>,
    pub aesthetic: Vec<String>,
    pub observability: Vec<String>,
}

pub struct LanguageStyle {
    pub default_language: String,
    pub rules: Vec<LanguageRule>,
}

pub struct LanguageRule {
    pub id: String,
    pub rule: String,
    pub evidence_locators: Vec<String>,
}

pub struct EscalationPolicy {
    pub default: String,                 // "self_decide_and_report"
    pub must_confirm: Vec<String>,
    pub never_without_confirmation: Vec<String>,
    pub evidence_ids: Vec<String>,
    pub note: String,
}

pub struct ConflictNote {
    pub id: String,
    pub topic: String,
    pub earlier: String,
    pub later: String,
    pub resolution: String,              // "latest_wins" | "scenario_dependent" | ...
    pub note: String,
    pub evidence_locators: Vec<String>,
}
```

## 3. 加载器接口

```rust
pub enum CharterError {
    Io(String),
    Parse(String),
    UnsupportedVersion(String),
    Empty,
}

pub trait CharterSource {
    fn load(&self) -> Result<Charter, CharterError>;
}

pub struct FileCharterSource {
    pub path: std::path::PathBuf,
}

impl CharterSource for FileCharterSource {
    fn load(&self) -> Result<Charter, CharterError> {
        // 1. 只读打开；不写、不锁、不联网
        // 2. YAML -> Charter
        // 3. 校验 version == "1.0"；未知版本返回 UnsupportedVersion
        // 4. 校验 principles/decision_rules/forbidden 非空；空则 Empty
        // 5. 任一解析错误 -> Err(Parse)，不返回半份数据
        todo!()
    }
}
```

**缓存建议**：按 `(path, mtime, size)` 缓存解析结果；文件变更才重读。不要在每轮都做 YAML 解析。

**实现约定**：`serde(default)` + 忽略未知字段；`quote_policy`、`acceptance_evidence`、`source_scope` 等只作审计元数据，不进入渲染面。

## 4. 渲染“可执行提示”

```rust
pub struct TurnContext {
    pub task_kind: String,      // "chat" | "code" | "release" | "research" | ...
    pub has_tool_results: bool,
    pub is_long_task: bool,
}


pub struct CharterHint {
    pub id: String,
    pub layer: String,
    pub text: String,
}

pub fn render_hints(charter: &Charter, ctx: &TurnContext) -> Vec<CharterHint> {
    // 硬规则：
    // - 最多 3 条
    // - 每条 <= 240 字符
    // - 只取 statement / condition+action / forbidden.rule / language rule
    // - 不取 evidence.quote
    // - 优先级：forbidden > decision_rules > principles > language_style
    // - 同层按 id 升序，保证确定性
    todo!()
}
```

**示例输出**（不是最终 prompt，只是 hints）：

```text
[宪章] 证据本位：不得以“已完成”通知作为完成证据；必须附命令、退出码、产物回读。
[宪章] 自主边界：可逆的本地决策自行拍板并报告；不可逆/外部动作先确认。
[宪章] 汇报：中文、直接、给进度与下一步；未验证的必须写“未验证”。
```

## 5. 使用示例（仅示例，未接线）

```rust
let charter = FileCharterSource {
    path: std::path::PathBuf::from("docs/persona/master-charter.yaml"),
}
.load()?;

let ctx = TurnContext {
    task_kind: "code".into(),
    has_tool_results: false,
    is_long_task: true,
};

let hints = render_hints(&charter, &ctx);
// 未来由调用方决定把 hints 放到 system prompt 的哪个位置；
// 本草案不提供、也不修改该调用方。
```

**YAML 侧最小示例**：

```yaml
principles:
  - id: "P1"
    name: "证据本位"
    statement: |
      任何完成声明必须有新鲜的机械证据；没有证据的“已完成”视为未完成。
decision_rules:
  - id: "D1"
    condition: "看到“已完成/已修复/已通过”的声明"
    action: "先要命令、退出码、测试计数、产物路径与回读结果"
forbidden:
  - id: "F1"
    rule: "不得编造、虚假实现、用空壳冒充完成。"
```

## 6. 失败语义与隐私

| 情况 | 行为 |
|---|---|
| 文件不存在 | `Err(Io)`；调用方可回退到空 hints，但必须记录“宪章未加载” |
| YAML 语法错 | `Err(Parse)`；**不注入半份宪章** |
| 版本不识别 | `Err(UnsupportedVersion)`；不猜测字段 |
| `principles` 为空 | `Err(Empty)`；视为配置错误 |
| 引文含本机路径/敏感信息 | 默认不注入；只保留 `evidence` 供审计 |
| 文件被并发改写 | 按 mtime/size 缓存失效重读；读到半行则 `Err(Parse)` |

**隐私**：加载器只读本地文件；不上传、不写日志、不截图。原始引文可能含用户名/路径，默认排除在注入面。

## 7. 未来接线点（本次不做）

- 由后续会话决定在何处调用 `render_hints`；本草案不指定文件、不改现有 prompt 组装。
- 若要接入，建议先做“旁路观察”：只记录“本轮会注入哪些 hints”，不改变输出；验证 2–3 个任务后再真正注入。
- 验收最小集：
  1. YAML 能解析出至少 9 条原则 / 14 条决策 / 8 条红线 / 5 条表达 / 4 条作品标准（当前实际为 15 / 17 / 10 / 7 / 4）。
  2. `render_hints` 最多 3 条、每条 ≤240 字符、不含 `evidence.quote`。
  3. 解析失败时返回 `Err`，不返回部分数据。
  4. 同一输入两次渲染结果字节一致（确定性）。
