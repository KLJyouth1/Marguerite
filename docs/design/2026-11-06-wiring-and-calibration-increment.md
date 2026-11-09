# 接线漂移修复与离线标定契约 · 增量设计（2026-11-06 23:05）

> 轨道：**重构**（审计 → 映射 → 诊断 → 重构方案）。上一轮 `docs/design/2026-11-06-multitenant-quality-harness.md` 已是新建轨主设计并通过 15/15 结构自检；本轮是**增量**，按「复用优先、防双实现漂移」不再复制一份 15 章模板，故不把新建轨结构自检当作本文件的判据（工具错配，非内容缺失）。
>
> 设计台账：关键决策 **9** 项（D1–D9）· 未知区 **11** 项 · 独立评审 **通过 5 / 存疑 4（D1/D2/D5/D6）已一轮回修，见 §12** · 诚实线见 §11。

## 1. 本轮性质与范围

用户一句「继续」，按上一轮自己写下的硬顺序兑现，不回头追问已标注「不代拍」的产品决策：

| 上轮硬顺序 | 本轮处置 |
|---|---|
| ① `prompt_cache_audit` 接线（不得再延） | **侦察发现接线早已存在**，正确形态改为「修声明漂移 + 建对账守卫」，不再接一遍 |
| ② ρ 与 verifier 成本实测标定 | 需真实 LLM 运行（本沙箱无外网/无密钥）→ 本轮交付**可执行标定协议**，不做假测量 |
| ③ 离线基线三元组落 DDL/Schema | **已完成**，且遵守上轮「四侧同步，不得只改一侧」硬约束 |
| ④ 生产官网登录入口 | 并行会话正在改官网与 `docs/design/multitenant/`，本轮不抢 |
| ⑤ 真机 / ⑥ `--clean --all` | 并发 cargo 锁仍占用、上轮曾卡 1h05m → 有界验证替代，不声称全绿 |

**范围外**：不删不覆盖并行会话文件、不动 `server/` 代码、不碰生产官网页面、不新造 UI。

## 2. 第一性原理与 5 Why

**第一性原理**：token 是算力预算，不是目的；而**测量是唯一能把「契约」升级为「事实」的东西**。契约可以穷举、可以写满 DDL CHECK，事实必须由外部运行产生。本轮所有决策都由这一条推出。

| 层 | 追问 | 回答与证据 |
|---|---|---|
| Why 1 | 为什么「接线」欠账会以假完成形态存在？ | `core/src/model/prompt_cache_audit.rs` 头注释自称「尚未接线」，而 `prompt_contract.rs::PromptAssembly::diff()` 早已调用 `audit()` / `is_cache_stable()` / `CacheVerdict`。 |
| Why 2 | 为什么没人发现？ | 接线状态是自然语言，不是可判定事实；`scripts/audit-wiring.py` 的 A–G 七轴只审符号面，不审注释自述。 |
| Why 3 | 为什么符号面审不出「成本降没降」？ | 符号面只能证明「接了」，证明不了「有效」。有效性需要测量记录。 |
| Why 4 | 为什么测量记录长期缺席？ | `OPEN-DECISIONS.md`（2026-09-01）已定性 M2：「契约完成、runner 就绪、校验通过，但零 baseline/optimized 实测数据，属测量缺口，非代码缺口」。两代任务栽在同一处。 |
| Why 5 | 根因 | 造契约的成本远低于跑测量的成本，而完成判据长期偏向「有文件、有测试、有门禁」，没有一条门禁要求「宣称收益必须附实测记录」。 |

**推论**：本轮不新增「看起来能自证」的基准，而是把「谁产生数据、什么等级、允许说什么」写成硬规则 → 见 `docs/audit/2026-11-06-measurement-gap-register.md`。

## 3. 现状映射（六层 + 范式 P）

本轮只动其中三层的局部，其余保持不动（避免扩大爆炸半径）。

| 层 | 现状 | 本轮动作 |
|---|---|---|
| **E 环境** | Rust `core/` + Python `server/` FastAPI + Tauri + Vue webui；`E:\cargo-target` 锁被并行会话占用 | 只读；有界验证用 `rustc --test` 单文件直编绕开锁 |
| **T 任务** | 任务 = 「关闭接线欠账 + 补齐标定契约」 | 拆成 5 个落地件，见 §5 |
| **C 协作/控制** | `harness/mod.rs` 的 `HookRunner` / `PreToolCall` / `HookDecision::Abort` 是既有回调挂点 | 不动；本轮不新增 RPC、不改 Agent 循环 |
| **S 状态** | `quality_gate.rs::CalibrationState { Uncalibrated, Calibrated { quality_floor_bp, baseline_receipt_id } }` | **四侧同步**：DDL 加 `calibration_baselines` 表 + 回执三列，Schema 加三字段，守卫加四项，验收脚本加用例 |
| **L 学习/记忆** | `session-asset-architecture.md` 红线已被 U1 supersede；`OPEN-DECISIONS.md` 为决策台账 | 追加双实现收敛待裁决项与证据更正指针（不改历史） |
| **V 验证** | `verify.sh --clean --all` 为权威档；静态门禁若干 | 本轮新增 `check_wiring_claims.py`、`calibrate_quality_gate.py`；统一有界验证见 §11 |
| **P 范式** | 用户 U1 拍板：单机桌面 + 静态官网 → 多租户后端 | **本轮更正部署拓扑前提**：`server/` 已有 FastAPI，应复用而非从零建；裁决登记见收敛文档 |

## 4. 诊断（四类漂移）

| # | 漂移 | 证据 | 危险度 |
|---|---|---|---|
| X1 | **声明 ↔ 实现（2 处；独立评审后仍只算部分关闭）** | ① `prompt_cache_audit.rs` 注释「尚未接线」vs `prompt_contract.rs:41-44` 的 `use` + `:766` 的 `audit()`；② **宿主 `prompt_contract.rs:32-34` 自己也写「尚未接线 / 不提供开关」**，但同文件 `FEATURE_ENV` 与 `gateway/chat.rs:3109-3113` 的读取点真实存在、且 `unwrap_or(false)` 默认关 | 高：不仅让 P0 欠账被误判，更把「有调用关系」误当成「运行时生效」；`--scan` 另有 4 个候选未核实 |
| X2 | **判定层 ↔ 存储层** | `CalibrationState` 在 Rust 里有，`quality_floor_bp` / `baseline_receipt_id` / `calibration_state` 在 DDL 与 Schema 里没有（§15 第 9 项自登记） | 高：在线判定与落盘证据对不上，回执无法审计 |
| X3 | **契约 ↔ 事实** | M2 −40%、ρ=30%、ΔQ +218.6bp 分别停在 E0/E0/E1 | 最高：容易被当成「已完成」对外宣称 |
| X4 | **两套权威** | 我的 `multitenant-v1.sql` 十表 vs 并行会话 `docs/design/multitenant/00–08` 的 `mt_*` 表，同一概念两套主键 | 高：提交后串户、双真相源 |

## 5. 重构方案（五个落地件）

| 件 | 文件 | 作用 |
|---|---|---|
| ① 诚实线 | `core/src/model/prompt_cache_audit.rs` | 头注释改为 `WIRING_STATE: wired`，写明「已接线到 `PromptAssembly::diff()`，本模块自身仍是纯诊断、不持有开关」 |
| ② 对账守卫 | `scripts/check_wiring_claims.py`（新） | 具名契约表 + 机器标记 + 生产引用扫描 + 锚点绊线 + selftest；声明与引用不一致即红 |
| ③ I4 四侧同步 | `multitenant-v1.sql` / `quality-receipt-v1.schema.json` / `check_quality_gate.py` / `verify_multitenant_ddl.py` | 基线表 + 三元组列 + CHECK + 视图 + 守卫 + 非法写入验收 |
| ④ 标定协议 | `scripts/calibrate_quality_gate.py`（新） | 只校验外部实测报告；严拒 synthetic、样本不足、Actor 自评、verifier 贵于预算；无输入恒为 `Uncalibrated` |
| ⑤ 台账与裁决登记 | `measurement-gap-register.md` / `multitenant-design-convergence.md`（新）+ 主设计文档头部更正 | 统一证据等级与禁止宣称线；双实现只登记不合并 |

关键接口（全部已落盘，非示意）：

```rust
// core/src/harness/quality_gate.rs
pub enum CalibrationState { Uncalibrated, Calibrated { quality_floor_bp: i32, baseline_receipt_id: String } }
pub fn auto_reuse_enabled(state: &CalibrationState) -> bool;
pub fn evaluate_with_calibration(state: &CalibrationState, ev: &QualityEvidence, policy: &Policy) -> ReuseVerdict;
```

```sql
-- docs/design/multitenant-v1.sql（节选）
CHECK (calibration_state <> 'Calibrated' OR (
    provenance = 'measured' AND sample_count >= 30
    AND report_ref <> '' AND verifier_kind <> 'DeterministicRule'));
CHECK (provenance <> 'synthetic' OR calibration_state = 'Uncalibrated');
CHECK (verdict <> 'VerifiedReuse' OR (... AND calibration_state = 'Calibrated'
    AND baseline_receipt_id <> '' AND reuse_q_bp >= quality_floor_bp));
```

## 6. 经济性三视角（每份设计必答）

**成本（C 层）**：本轮**不新增任何运行时 LLM 调用**，边际推理 token = 0。新增开销全是静态/存储侧：Python 守卫毫秒级、SQLite CHECK 微秒级、DDL 建表一次性。必须付而本轮**未付**的成本是 G2/G3 的真实对照测量运行（外部带 LLM），已显式登记为欠账而不是隐去 —— 但**记录不等于处理**（独立评审回修）：本沙箱无外网 / 无密钥、无 CI 触发外部测量，从 `Uncalibrated` 到 `Calibrated` 目前**没有本仓可达步骤**，U2 在线闭环存在无限后延风险，属待决产品依赖（台账 G2/G3/G8 的关闭条件为外部依赖占位）。ρ 标定的判定条件 `verifier_cost_tokens ≤ saved_tokens_median × ρ` 把「验收付不付得起」变成准入条件，避免机制空转或净节省归零。

**缓存（E 层）**：接线漂移修复**不改变任何缓存命中路径** —— `prompt_cache_audit` 是诊断层，不是缓存层；装配与指纹仍归 `prompt_layout` / `prefix_scope`，命中口径仍三分 `ExactHit` / `SemanticHit` / `CallbackBypass`，禁止相加。I4 的作用是让「能否自动复用」有一个**可落盘、可审计**的前提（`calibration_state` 快照 + 版本三元组），但**标定前不产生任何新的 bypass**：`Uncalibrated → RecommendOnly`，原生推理照常执行。运行时缓存命中路径未改（本轮未动 Rust 缓存代码）；但 `v_quality_guard` 新增 `calibration_state='Calibrated'` 过滤、回执新增三列属**对账口径变更**，已单独登记，不再把「结构就绪」当成「行为不变」的证据。

**体感（T 层）**：**用户可见行为零改变** —— 无新 UI、无新开关、无新提示、无新增等待。唯一的体感影响是「自动复用继续关闭」，其价值是避免误复用带来错误产出（负向体验不出现）。`--scan`、守卫、标定协议都在开发者面，不占交互路径；断网行为沿用上轮「本地全功能、只把自动复用降为仅推荐、I1/I2/I3 不放宽」，本轮追加 I4 后同样不放宽。

## 7. 可编码三门槛自查

本轮操作化定义（不为凑模板硬套术语）：

| 门槛 | 自查 |
|---|---|
| ① 接口签名与数据结构完整可枚举 | `CalibrationState` / `calibration_baselines` 14 列 / Schema 15 required 字段 / 标定报告 16 必填字段，全部有类型与取值范围 |
| ② 判定逻辑可单测 | `calibrate_quality_gate.py --selftest` 覆盖 7 类（合法 measured / synthetic / 样本不足 / verifier 超预算 / Actor 自评 / 规则裁判 / 缺字段）；`check_wiring_claims.py --selftest` 覆盖两种漂移方向；`rustc --test` 直编 `quality_gate.rs` |
| ③ 失败路径可回归验收 | `verify_multitenant_ddl.py` 真在内存 SQLite 建表，逐条尝试非法写入并断言被 `IntegrityError` 拒；守卫任何一项缺失即 exit 1，不静默跳过 |

## 8. 决策台账（D1–D9）

| ID | 决策 | 依据 | 代价 / 未知 |
|---|---|---|---|
| D1 | **不再「接线」**，改修声明 + 建对账 | 调用关系已存在（`prompt_contract.rs:766`），再接一次 = 双实现漂移 | 本轮零新增运行时收益；**独立评审判定「假完成」**：宿主模块自身也有同样漂移、灰度默认关、开启率无遥测、5 个候选只登记 1 个。已回修：两处头注释更正 + 具名契约表增至 2 个模块 + G6 降级为「声明面已对账，运行时生效未证实」+ G8 登记剩余 4 候选 |
| D2 | 对账守卫独立成脚本，不扩展 `audit-wiring.py` | **技术事实成立**：加轴会改 `RATCHET_KEYS` 与 `--update-baseline` payload；且本轴是声明面而非符号面。「需主控裁决」是**协作约定而非成文规则**（AGENTS.md 无此条，独立评审指出） | **独立评审判定「零权威」**：4 个新脚本在 `verify.sh` 中零引用，靠一次性人工执行，改回声明时 `--all` 全绿也不会发现。已如实标注「硬闸当前无持续强制力」，并登记 G9 待主控裁决接入门禁 |
| D3 | 用 `WIRING_STATE: wired\|unwired` 机器标记，不扫自然语言 | 同一份正确注释里合理出现「例如有人重新写回『尚未接线』」，裸子串会误判（本脚本第一版实测反例） | 未登记模块不进硬闸，由 `--scan` 列 INFO |
| D4 | I4 四侧同步，不得只改一侧 | 上轮 §15 第 9 项自定硬约束 | 任一侧漏改即守卫/验收红 |
| D5 | `calibration_baselines` **不建外键** | **独立评审指出原理由用了不存在的反例**：本 schema 无归档列 / 归档机制，基线表同样 append-only。真实理由只是「本轮选择简化：回执是 append-only 历史证据，外键会强制所有历史回执绑定到现存基线行」 | 引用有效性只能由标定协议与守卫做应用层校验；**这是能力退让，不是优势**，已如实标注 |
| D6 | 合成数据永不标定 | DDL CHECK + 标定协议双重拒绝；`quality_reuse_bench.py` 是 E1 合成证据 | **独立评审判定边界漏了一半**：双重拒绝只挡「标签 = synthetic」，挡不住「离线合成轨迹 + 标签 = measured」。已回修：台账 §2 加 E2 硬规则（合成轨迹产出的一律 E1 / synthetic）、G3 关闭条件补人工核对真实 LLM 日志、主设计 §1.3 措辞改为「离线真实 LLM 双轨对照」、协议 docstring 写明人工审核须核运行日志而非报告格式。`sample_count ≥ 30` 仍是工程占位 |
| D7 | 标定协议**不产生测量数据** | 只校验外部输入；无输入恒 `Uncalibrated`（exit 2），不伪造数字 | 真实测量必须外部带 LLM 运行，本沙箱做不到 |
| D8 | 双实现只登记裁决，不合并、不删除 | 裁决前合并只会制造第三份权威 | 待主控拍板 4 项（租户主键 / 验证预算并入方式 / 前五表去留 / 支付与权益窗口） |
| D9 | 本轮不跑 `verify.sh --clean --all` | 并发 cargo 锁占用 + 上轮卡 1h05m + 用户要求「改完统一执行」 | 按 AGENTS.md §8 不声称完成/通过；有界验证替代 |

## 9. 四侧同步契约矩阵

| 侧 | 文件 | 本轮新增内容 |
|---|---|---|
| 存储 | `docs/design/multitenant-v1.sql` | `calibration_baselines` 表（14 列、2 CHECK、2 trigger、1 index、RLS 注释）、`quality_receipts` 三列 + I4 CHECK、`v_quality_guard` 三列 |
| 契约 | `docs/design/quality-receipt-v1.schema.json` | 3 字段、required 12→15、VerifiedReuse allOf 三约束、Uncalibrated 规则、跨字段约束的**能力边界声明** |
| 守卫 | `scripts/check_quality_gate.py` | required 15、I4 四项守卫（基线表 / 合成不得标定 / 三层要求标定 / 三侧齐平），总 14→18 |
| 验收 | `scripts/verify_multitenant_ddl.py` | 列 17→20、十表、5 类基线非法 + 3 类回执非法 + 2 类基线 append-only + 视图三元组断言 |

> JSON Schema 2020-12 无 `$data`，`reuse_q_bp >= quality_floor_bp` 这类跨字段比较**无法在 Schema 侧强制**，已在 Schema 里显式声明由 DDL CHECK / Rust / 验收脚本三层承担 —— 不假装能强制。

## 10. 未知区（11 项）

1. ρ 与独立模型 verifier 相对 Actor 的成本量级（沿用上轮「证据不足」）。
2. 离线基线真实数值为空；`calibration_baselines` 目前只有验收用的种子行，不是业务数据。
3. `sample_count ≥ 30` 无统计功效依据。
4. `server/tests/multitenant/` 的测试本轮未运行，B 设计的真实可用性未验证。
5. 双实现裁决未拍板（4 项见 D8）。
6. 真实 LLM 对照测量运行无法在本沙箱执行（无外网 / 无密钥）。
7. `prompt_cache_audit` 灰度开关 `MARGUERITE_FEATURE_PROMPT_CONTRACT` 的**实际开启率无遥测**：注释声明由 `gateway/chat.rs` 读取，本轮只确认装配调用存在，未实测开关路径与分桶命中。
8. `verify.sh --clean --all` 未跑，core 集成 e2e 的真实状态未知。
9. **标定报告的 `provenance` 标签可被上游伪造**：`calibrate_quality_gate.py` 只能做结构与量级校验，防不住数据造假（与 HarnessMM certificate「不证明语义正确」同构）。因此切换 `CalibrationState::Calibrated` 保留为人工入口，系统无自动切换；报告可追溯性需人工审核（**须核真实 LLM 运行日志，而非报告格式**）。
10. **新守卫无持续强制力**（独立评审 D2）：`check_wiring_claims.py` / `calibrate_quality_gate.py` / `check_quality_gate.py` / `verify_multitenant_ddl.py` 均未接入 `verify.sh` 任何模式；本轮全部「硬闸」结论只在一次性人工执行中成立。接入共享门禁需主控裁决，已登记台账 G9。
11. **U2 在线闭环无本仓可达关闭路径**（独立评审第 3 个危险问题）：真实 LLM 对照测量需外部执行者与触发条件，当前均未定义；`Uncalibrated → Calibrated` 存在无限后延风险。这是产品 / 基础设施依赖，不是本轮代码缺陷，但**不得被「欠账已登记」掩盖**。

## 11. 验证策略与诚实线

- **统一有界验证**（所有文件写完后一次执行）：`rustc --test` 直编 `quality_gate.rs` / `decision_guard.rs`、两个 Python 守卫 selftest、标定协议 selftest + dry-run、DDL 真建表 + 非法写入拒绝、JSON Schema 结构、版本门禁、文档链接、交付物齐备。
- **不跑** `--clean --all`（D9），**不声称全绿**。
- **「硬闸」的准确含义**（独立评审 D2 回修）：本轮 4 个守卫脚本**未接入 `verify.sh`**，结论只在本次人工执行中成立，**不具备持续强制力**；接入共享门禁待主控裁决（台账 G9）。
- **不把以下说成已做到**：省 token 且质量提高的在线闭环、−40% 降耗、任何基于合成基准的收益数字、多租户后端已上线、**接线漂移已关闭**（实为声明面已对账、运行时生效未证实）、**欠账已登记 = 根因已处理**（记录不等于处理）。
- **并行会话造成的红项**（官网硬数字漂移、`#tactics` 超时、`docs/design/harnessmm/` 坏链）如实归因，不背锅也不擅自修他人文件。

## 12. 独立评审（已执行 · 一轮回修 · 未复审第二轮）

按 `references/production-checklist.md` 由独立上下文子智能体只读抽查 §4 诊断、§6 经济性三视角、§8 的 D1–D9、§10 未知区、§11 诚实线。**判定：通过 5（D3/D4/D7/D8/D9）/ 存疑 4（D1/D2/D5/D6）/ 证据不足 0**。

三个最危险的问题（均已回修，不复审第二轮）：

1. **D1 假完成**：只读实测 `gateway/chat.rs:3110-3112` 的 `prompt_contract_enabled()` 默认 `unwrap_or(false)`、`:3531` 注释「关闭时 plan=Disabled」，且 `prompt_contract.rs:32-34` 自述「尚未接线」——有调用关系 ≠ 运行时生效；`--scan` 5 个候选只登记 1 个。回修：两处头注释更正、`prompt_contract` 纳入具名契约表、G6 降级、G8 登记剩余 4 候选、头注释写明 `wired` 只表示「有生产引用点」。
2. **D2 零权威**：4 个新脚本在 `verify.sh` 中零引用，「硬闸」只有一次性人工强制力；「需主控裁决」在 AGENTS.md 无成文依据。回修：D2 代价列、守卫 docstring、§11 诚实线、台账 G9 全部如实标注。
3. **U2 启用条件「不可达 ∪ 不可信」**：本沙箱无外网 / 无密钥、无 CI 触发外部测量 → 无本仓可达关闭步骤；`provenance` 只是字符串标签，合成轨迹 + `measured` 可绕过结构校验（E1 冒充 E2）。回修：台账 §2 加 E2 硬规则、G3 补人工核对真实 LLM 日志、主设计 §1.3 措辞、协议 docstring、§6 成本段删「这正是根因的处理方式」、未知区新增第 11 项。

另：D5 原理由用了本 schema 不存在的「已归档基线」反例（已改为如实说明是简化取舍、能力退让）；§6 缓存段把「结构就绪」当「行为不变」证据（已改为注明 `v_quality_guard` 对账口径变更）。用户已拍板项（U1/U2/U3）未被建议推翻，只标注其外部依赖。按工作流**最多回修一轮，不发起第二轮复审**；仍存疑的部分已进 §10 未知区与台账 G8/G9。

## 13. 相关文件

- `docs/design/2026-11-06-multitenant-quality-harness.md`（新建轨主设计，头部已加证据更正）
- `docs/design/2026-11-06-decision-reuse-refactor.md`（上上轮重构轨设计）
- `docs/audit/2026-11-06-measurement-gap-register.md`（G1–G7 台账）
- `docs/audit/2026-11-06-multitenant-design-convergence.md`（双实现裁决登记）
- `artifacts/research/harnessmm-frontier-scan-2026-11-06.md`（前沿核查）
- `scripts/audit-wiring.py` + `scripts/wiring-baseline.json`（既有符号面棘轮，本轮未改）
