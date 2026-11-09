# 测量缺口登记台账（2026-11-06）

> 定位：本仓反复出现同一种病 —— **契约/骨架/守卫写完，却没有任何真实测量记录**，于是「做完了」和「证明有效」被混为一谈。这份台账把散落在 OPEN-DECISIONS、设计文档、基准脚本里的同类缺口统一登记，给出证据等级、禁止宣称线与关闭条件。
>
> 权威关系：本文是**登记**，不改写任何既有结论；`OPEN-DECISIONS.md` 的 M2 历史结论、`docs/design/2026-11-06-multitenant-quality-harness.md` §15 的未知区条款仍然有效。

## 1. 为什么单独立这份台账（5 Why）

| 层 | 追问 | 回答（证据） |
|---|---|---|
| Why 1 | 为什么 `prompt_cache_audit` 会被当成「未接线」欠账，写进上一轮 P0？ | 因为它自己的头注释写着「**尚未接线**」，而 `prompt_contract.rs::PromptAssembly::diff()` 早已在调用它 —— 声明面没人对账。 |
| Why 2 | 为什么声明与实现会漂这么久？ | 接线状态是**自然语言**，不是可判定的机器事实；`audit-wiring.py` 的 A–G 七轴只审符号面（方法名/枚举/模块名），不审注释自述。 |
| Why 3 | 为什么符号面审不出「成本到底降没降」这类更重的债？ | 符号面只能证明「接了」，证明不了「有效」。而有效性需要测量记录，测量记录在本仓长期缺席。 |
| Why 4 | 为什么测量记录会缺席？ | `OPEN-DECISIONS.md`（2026-09-01）已定性：M2「契约完成、`bench-30.json` 与 runner 就绪、校验通过，但**零 baseline/optimized 实测数据**，属**测量缺口，非代码缺口**」。两代任务（M2 降本 / HarnessMM 决策复用）都栽在同一处。 |
| Why 5 | 根因是什么？ | **造契约的成本远低于跑测量的成本**，而仓库的完成判据长期偏向「有文件、有测试、有门禁」。没有一条门禁要求「宣称收益必须附实测记录」。 |

第一性原理结论：**测量是唯一能把「契约」升级为「事实」的东西**。契约可以穷举，事实必须由外部运行产生。因此本轮不新增「看起来能自证」的基准，而是把「谁产生数据、什么等级、允许说什么」写成硬规则。

## 2. 证据等级（本仓统一口径）

| 等级 | 含义 | 允许的表述 | 禁止的表述 |
|---|---|---|---|
| **E0 契约** | 只有类型、DDL、Schema、守卫、单测 | 「约束已编码」「非法写入会被拒」 | 「省了 X%」「质量提高了」 |
| **E1 合成** | 由脚本内构造数据跑出的基准/演示 | 「判据在合成轨迹上按预期拒绝/放行」 | 「实测」「在真实任务上有效」 |
| **E2 实测** | 外部带真实 LLM / 真实工具的对照运行，有可追溯报告 | 才可谈收益数字，且必须标注条件（模型、任务集、样本数、日期） | 把条件性数字当通用宣称 |

> **E2 硬规则（独立评审回修）**：`actor_q_bp_samples` 必须来自**外部真实 LLM / 真实工具的双轨对照轨迹**。离线合成轨迹（含上一轮主设计 §1.3 曾用的「离线合成 / 双轨对照」措辞）产出的基线一律是 **E1**，必须标 `provenance=synthetic`，不得标 `measured`、不得进入 `Calibrated`。`provenance` 只是上游**声明标签**，与数据结构无绑定；人工审核须核对真实 LLM 运行日志与 `report_ref` 可追溯性，**而非只核报告格式** —— 否则 E1 基线可冒充 E2 并切开自动复用，违背 U2。

## 3. 台账

| # | 项 | 声称值 / 现状 | 等级 | 缺口类型 | 启用开关 | 关闭条件 |
|---|---|---|---|---|---|---|
| G1 | **M2 −40% 降耗**（历史） | 契约完成；`bench-30.json` 30 条 / 25 编程，`bench-30-runner.cjs --validate` 通过 | **E0** | 零 baseline/optimized 实测数据 | 无 | 真实 LLM 对照跑出 baseline 与 optimized 两组 token/质量，附报告与日期，回填 OPEN-DECISIONS |
| G2 | **HarnessMM ρ 与 verifier 成本量级** | `ρ=30%` 是配置占位；独立模型 verifier 是另一次完整 LLM 推理，不比被跳过的 Actor 便宜 | **E0**（独立评审判「证据不足：知识库无对照物」） | 无成本量级实测；`ρ` 抬到 100% 会令净节省趋零 | `CalibrationState::Uncalibrated` → 自动复用恒关 | `scripts/calibrate_quality_gate.py` 收到 `provenance=measured` 报告，且 `verifier_cost_tokens ≤ saved_tokens_median × ρ` |
| G3 | **离线基线三元组** `quality_floor_bp` / `baseline_receipt_id` / `calibration_state` | 本轮已四侧同步落 DDL / Schema / 守卫 / 验收脚本，**但没有任何一条真实基线行** | **E0** | 结构就绪、数值为空 | `calibration_baselines` 的 CHECK 拒绝合成/无报告/样本不足的 `Calibrated` | 外部**真实 LLM** 双轨对照 + 独立裁判产出 `actor_q_bp_samples` → 标定协议判定 → **人工核对真实运行日志与 `report_ref` 可追溯性**（防 E1 冒充 E2）→ 人工切换 |
| G4 | **`sample_count ≥ 30` 工程下限** | 本轮新引入的统计下限 | **E0** | 不是统计功效计算结果 | 已登记为占位常量 | 标定协议实测确定样本量后回填，并在 DDL 与本表同步 |
| G5 | **`quality_reuse_bench.py` 的 ΔQ 均值 +218.6bp / 净节省 457123** | 134 个**合成**决策点、5 个「高节省但降质」被拦下 | **E1** | 合成轨迹，非真实任务 | 无 | 不可用合成数字关闭 U2；只能作为「判据按预期工作」的证据 |
| G6 | **接线声明漂移（2 处）** | `prompt_cache_audit` 与宿主 `prompt_contract` 头注释均曾自称「尚未接线」，而引用点真实存在 | **声明面已对账（本轮）；运行时生效未证实**（独立评审回修降级） | 声明漂移 + 灰度默认关 + 开启率无遥测 | `check_wiring_claims.py`（**2026-11-07 已接入 `verify.sh` 并纳入具名清单，见 G9**） | ① 两处头注释更正 + 具名契约表（已做）；② `MARGUERITE_FEATURE_PROMPT_CONTRACT` 分桶命中遥测；③ 守卫接入共享门禁 |
| G7 | **`verify.sh --clean --all` 权威全量门禁** | 上上轮跑 1h05m 卡在 core 集成 e2e 被终止；本轮仍受并发 cargo 锁占用 | **未执行** | 环境 / 并发 | 不声称全绿（AGENTS.md §8） | 并发会话释放 `E:\cargo-target` 锁后，独立 `CARGO_TARGET_DIR` 重跑并落 log + exit |
| G8 | **`--scan` 剩余接线声明候选** | 泛扫列出 5 个含「尚未接线 / 不提供开关」头注释但无机器标记的模块；回修后 `prompt_contract.rs` 已纳入硬闸，**仍有 4 个候选**（`memory/projection.rs`、`memory/temporal.rs`、`model/capability_matrix.rs` 等） | **E0** | 状态未逐项核实；可能确实未接线，也可能与 G6 同族 | `--scan` 只列 INFO，不自动判绿 / 判红 | 逐项具名核实后加入契约表；尤其 `gateway/chat.rs::prompt_contract_enabled()` 默认 `unwrap_or(false)`，需遥测证明运行时生效，而非仅凭「有调用关系」 |
| G9 | **新守卫未接入共享门禁** | 原描述「四脚本在 `verify.sh` 零引用」**已于 2026-11-07 失效**：四守卫已挂 `--fast`/`--core`/`--all` 前置段（硬编码门禁之前），并新增 `--governance` 单档 | **已收口（本机执行链层；经独立评审一轮回修）** | 真根因比原登记深三层：L2 `check-gate-coverage.py` 只认 `check-` 前缀导致审计失明、L3 前置「失败即停」会短路后置守卫、L4 四脚本 untracked 令提交一致性审计由绿转红（**接线制造**，非既有隐藏缺陷） | `gate-guard-manifest.json` 具名清单（含 `dispatch`）+ 覆盖审计**双条件**判据（真实执行行 ∧ `--all` dispatch）+ index 缩水棘轮 + 自检 12/12 + 三条基于真实 `verify.sh` 文本的内存反例（摘真实调用 / 摘 dispatch / 缩清单，均判红，未改仓库文件）+ `--governance` exit 0（5/5） | 无；证据见 [治理层接线重构](../design/2026-11-07-governance-gate-wiring.md) §8/§12。**残余**：5 个文件只进 index 未 commit（HEAD 与 fresh clone 仍无守卫及 `verify.sh` 改动）；新增下划线守卫仍需人工登记清单；第 4 个守卫只跑形状自检、无外部强制面且 selftest 与 evaluate 同文件；U2 在线标定未关闭（G1–G3） |

## 4. 禁止宣称线（可直接当评审清单用）

1. 不得把 **HarnessMM 87.93%** 当 Marguerite 的收益：它只在 DeepSeek Harness × HumanEval 一格成立；Codex 同基准 29.54%，MBPP × Codex 成功率 91.83%→**90.66%（下降）**；论文自述 token ≠ 美元 ≠ 运行时间，certificate 不证明语义正确。
2. 不得把 **G5 合成基准** 说成「省 token 且质量提高已实现」。
3. 不得把 **DDL CHECK 全绿** 说成「业务质量已守恒」——CHECK 只证明非法写入被拒，不证明线上有合法流量。
4. 不得在 **G2/G3 未关闭** 时把 `CalibrationState` 切成 `Calibrated`，或把 `RecommendOnly` 悄悄改成 `VerifiedReuse`。
5. 不得把 **本轮接线漂移修复** 说成「P0 欠账已产生运行时收益」：接线本就存在，本轮只恢复诚实线并加对账，收益是零新增代码路径；更不得说成「漂移已关闭」—— 灰度默认关、开启率无遥测、仍有 4 个候选未核实（G6/G8）。
6. 不得把「离线合成轨迹产出的 Actor 打分」+ `provenance=measured` 标签当作 **E2 实测基线**；也不得把「欠账已登记」说成「根因已处理」—— 记录不等于处理，U2 在线闭环在本仓当前无可达关闭路径（外部真实测量依赖未定义执行者与触发条件）。

## 5. 关闭顺序（依赖关系）

```
G6（**降级：仅声明面已对账**）→ G8 逐项核实剩余 4 个候选 + 灰度遥测
  → G9 守卫接入 verify.sh（2026-11-07 已完成并经评审回修：具名清单 + 双条件覆盖审计 + 缩水棘轮 + 三档前置挂载 + --governance 档；clone 可见性仍需统一提交）
  → G1/G2 真实对照测量（**外部依赖**：本沙箱无外网 / 无密钥、无 CI 触发；
     当前未定义执行者与触发条件，属待决产品依赖，不是本仓可达步骤）
  → calibrate_quality_gate.py --measurements <实测报告> 判 Calibrated
  → G3 落真实基线行 + 人工核对真实 LLM 运行日志 → G4 回填样本下限
  → 人工切 CalibrationState::Calibrated（唯一入口，无自动切换）
  → G7 独立 target 目录重跑 --clean --all
```

任何一步跳过前一步，后面全部是 E0 契约，不得升级为收益宣称。**诚实边界（独立评审回修）**：从 `Uncalibrated` 到 `Calibrated` 目前**没有本仓可达步骤**，U2 在线闭环存在无限后延风险；本台账只负责把这个外部依赖写清楚，不假装已经解决。

## 6. 相关文件

- `docs/decisions/OPEN-DECISIONS.md`（M2 历史结论出处）
- `docs/design/2026-11-06-multitenant-quality-harness.md` §1.3 / §15 / §19（ρ 未标定与诚实线）
- `docs/design/2026-11-06-decision-reuse-refactor.md`（上上轮独立评审的「收益前提」回修）
- `scripts/bench/quality_reuse_bench.py`（G5 合成基准）
- `scripts/calibrate_quality_gate.py`（G2/G3 启用开关）
- `scripts/check_wiring_claims.py`（G6 对账守卫）
- `docs/audit/2026-11-06-multitenant-design-convergence.md`（并行设计收敛裁决登记）
