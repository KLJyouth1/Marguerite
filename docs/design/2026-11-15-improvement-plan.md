# Marguerite 改进总案（2026-11-15）

> 依据：本仓 `artifacts/matrix/matrix-report.md` 的历史缺陷 + 本轮渡轮短片的真实失败 + 三条外部调研。
> 原则：只记录**实测得出**的结论；能力缺口宁可写明，不用提示词去赌。

## 0. 一句话结论

Marguerite 的**生产链已经通了**（剧本→分镜→英文提示词→出片→拼接），
真正缺的是三件产品化能力：**质检闸门**、**角色一致性能力位**、**语义裁判**。
前两件本轮已动工（质检器已实现并验过真实素材），第三件是模型能力缺口，需要换供应商或上集群。

## 1. 本轮新增的硬证据

| 事实 | 读数 | 来源 |
|---|---|---|
| 三个生成 job 全 `succeeded`，第一版成片却是废片 | 换场景/漂移肉眼可见 | 抽帧联系表 |
| 全局清晰度**无法**区分「正常特写」与「脸崩」 | sh_1/sh_2/sh_3 尾部/峰值 = 0.44/0.33/0.33，三镜都掉 | `film_qc.py` 曲线 |
| 脸区清晰度**可以**给出可靠告警 | sh_3：0–7s 中位 145 → 8–10s 中位 55 | YuNet 探针 |
| 身份一致性其实是「偏弱」而非「换人」 | sh_1↔sh_3 = 0.377（OpenCV 阈值 0.363），sh_1↔sh_2 = 0.734 | SFace 探针 |
| 本机跑不动开源角色锁定模型 | RTX 3050 Ti **4GB**；HunyuanVideo/Phantom 需 24GB+ | 硬件探测 |
| 剪辑点可客观检出 | 成片切点 5.12s / 8.12s（真实 5.00/8.04，8fps 采样误差） | `film_qc.py` |

上一轮我口头说「换了个人」，**这里更正**：模型判定是同一人、但相似度贴阈值，属一致性偏弱。

## 2. 缺陷清单（按用户可感知程度排序）

### P0 — 直接影响成片可用性

1. **质检闸门缺失**（本轮已实现工具，未接入流水线）
   `scripts/film_qc.py`：`qc` / `window` / `identity` / `selftest`。
   现状：`selftest` PASS（冻结、跳切两项均为正负例验证）；对渡轮成片 QC PASS、单镜断言能拦切点。
   缺口：未接进 `verify.sh` 与 studio 的生成回调，仍是人工触发。
   边界：上述验证仅限冻结/跳切两项 selftest 与渡轮单成片样本，不覆盖其他素材与语义判定（VLM 裁判属能力缺口，见 P1-5）。

2. **「生成成功」语义误导**
   job 的 `succeeded` 只表示出片，不表示拍对。产品上应拆成
   `technicalSuccess`（落盘/规格/音轨）与 `creativeAccept`（人工或 VLM 判定），
   当前 UI 只显示前者。

3. **角色一致性没有能力位声明**
   `muse-spark` 档案只声明了 image/video，没有 `subject_reference`。
   结果：产品无法在生成前告诉用户「这个供应商不支持锁定角色」，只能事后发现漂移。

4. **i2v 链式续拍未产品化**
   脚本级已验证：抽末帧 → 注册资产 → 写 `firstFrameAssetId` → 提交。
   缺口：studio UI 没有一个「继承上一镜」动作，用户仍会逐镜独立生成（这正是 R1 废片的成因）。

### P1 — 影响产能与质量上限

5. **语义质检需要视觉语言模型裁判**
   现有信号只能判「技术缺陷」。要判「她回头了吗/眼神到了吗」，必须 VLM 打分。
   当前 chat 通道未经视觉能力验证，属**能力缺口**，不许用提示词假装。

6. **没有批量变体 + 客观排序**
   竞品（MoneyPrinterTurbo）强在「批量跑、多版本选优」。我们应做的是**带客观评分的批量**：
   一镜 4 条 → `film_qc` 打分排序 → 取最优，而不是靠人眼。
   **本轮已实现** `scripts/shot_rank.py`，并在真实候选上验过（见 §5.3）。

7. **子代理/编排的历史缺陷未闭环**
   `subagent team` 曾 exit 0 零交付（已加交付物门）、`--trellis` >7min 无心跳（未修）。

### P2 — 交付规格与体验

8. 720p 上限 vs 提示词 4K：属供应商规格，需在 UI 明示或在交付前做超分（现有 lanczos 会标注「非 AI」）。
9. 声音：成片只有上游底噪，没有对白/配乐设计；TTS + 混音是独立工序。
10. 悬浮层两套实现（Rust 自绘窗口 / 卡片坞 DOM）语义未统一。

## 3. 能力从哪来（四层，逐层给落点）

| 层 | 能干什么 | 落点/候选 | 现实性 |
|---|---|---|---|
| 本机确定性工具 | 质检、剪辑、抽帧、拼接、资产索引 | ffmpeg + numpy + cv2 + `film_qc.py` | **已具备** |
| 本地轻模型 | 人脸检测/识别（YuNet+SFace，CPU 可跑） | `~/.marguerite/models/*.onnx`（38.7MB+0.2MB） | **已具备** |
| 远端 API | 出片、多镜叙事、角色扮演 | Muse（现状 720p）/ Wan2.6 角色模式（闭源，需账号） | 需商务/账号 |
| 集群 GPU | 开源角色锁定：Phantom、HunyuanCustom、Wan2.2 | SCNet 作业（scnet_* 工具可提交） | 需选型+镜像 |

**判断**：本机 4GB 显存是硬约束，重模型不要在本机硬塞。
角色一致性要么买（Wan2.6 角色模式），要么上集群（Phantom/HunyuanCustom）。中间路线不存在。

## 4. 借力清单（GitHub / 开源 → 我们的落点）

| 来源 | 借什么 | 落到哪 |
|---|---|---|
| `harry0703/MoneyPrinterTurbo`（MIT，10 万星） | 流水线编排 + 多入口（WebUI/API/CLI/Agent）+ 断点续跑思路 | studio 生成编排、批量变体 |
| `Phantom-video/Phantom` | 多主体一致性（单/多参考图） | 作为「角色锁定」提供商接进能力位 |
| 腾讯 `HunyuanCustom` | 主体一致性（开源） | 同上，集群侧候选 |
| `opencv_zoo` YuNet / SFace | 人脸检测与身份嵌入 | **已接入** `film_qc.py identity` |
| ComfyUI 工作流 | 图/视频节点编排、放大节点 | 已有 `comfyui-pipeline` 技能，待接质检节点 |

## 5. 验收标准（可执行、有读数）

| 项 | 命令 | 期望 |
|---|---|---|
| 质检器自检 | `py scripts/film_qc.py selftest` | 两行 PASS，exit 0 ✅ 已验证 |
| 成片体检 | `py scripts/film_qc.py qc <film> --fail-on freeze,black,lowSharp` | `QC PASS`，打印切点 ✅ 已验证 |
| 单镜断言 | `... --assert-single-shot` | 有切点即 exit 1 ✅ 已验证 |
| 跨镜身份 | `... identity a.mp4 b.mp4 c.mp4` | 输出 cosine + 判定 ✅ 已验证 |
| 最佳窗口 | `... window <clip> --length 2` | 给出 top3 区间与分数 ✅ 已验证 |
| 接入门禁（待做） | `verify.sh` 新增 `--media` 段 | 对 `artifacts/` 样例跑 qc，失败即红 |
| 媒体交付门禁 | `py scripts/media_gate.py <file|dir> --min-width 1280 --require-audio` | 正例 9 项 PASS/exit 0；黑场片 3 项 FAIL/exit 1；三镜成片加 `--single-shot` 被拦 |

## 5.1 `scripts/media_gate.py`（本轮新增，已验证两个方向）

与 `film_qc.py` 分工：qc 是体检仪（出读数），media_gate 是闸门（只回答 PASS/FAIL，退出码给 CI）。
只判可判死的项：文件存在非空、可解码、时长/宽度下限、冻结、黑场/全糊、闪变、单镜内跳切；语义项不判。

实测：

```
[PASS] ferry-10s.mp4  (9 项)                     --require-audio --min-width 1280   exit 0
[FAIL] bad-black.mp4  冻结 1.38s / 清晰度 0.0                                      exit 1
[FAIL] ferry-10s.mp4  单镜无跳切：切点 [5.12, 8.12]                                 exit 1
```

## 5.2 为什么本轮**没有**改 `verify.sh`

`verify.sh`（2342 行）的模式块只调 `check_*` 函数，且 `--all` 的检查数量是治理层单一真源
（`scripts/gate-facts.json` = 58，被 `check-gate-facts.py` 从脚本重算并与六处文档对账）。
新增模式必须同时跑 `bash scripts/verify.sh --clean --all` 才能证明没漂移 —— 本轮没跑，就不宣布已接入。

而且治理层**当前就是红的**，原因与本轮改动无关：

```
[FAIL] 未登记在基线里的孤儿: check-build-edition.py
[FAIL] 门禁覆盖审计 (check-gate-coverage.py)  (rc=1, 1s)
```

查证结果（2026-11-15）：`scripts/check-build-edition.py` 是**未跟踪文件**（`?? `，mtime 11/15 10:06），
且 `scripts/package_full.cmd` L473 已在调用它（`--channel ... --path ...`）。
基线政策写明「只缩不增，不得为新孤儿登记」→ 正确解法是**把它接进 verify.sh 的执行链**，
但那是发布打包链路（必须在 `cargo tauri build` 之后跑），改错会让 `--release` 闸门误红，且本轮无法实测。
结论：这个孤儿属于该文件的作者，不该由我隐式接管。

## 5.3 `scripts/shot_rank.py`：机器挑片的真实边界（本轮新增）

用渡轮的两组真实候选验证「客观排序能不能替代人挑」：

| 组 | 候选 | 身份 cosine | 结果 |
|---|---|---|---|
| sh_2 | R1 独立 t2v / R2 图生视频 | 0.558 / **0.734** | 选中 R2 ✅（与人选一致） |
| sh_3 | R1 酒吧场景 / R2 图生视频 | 0.292 / **0.377** | R1 被**身份门淘汰**，取 R2 并标「弱一致」✅ |

过程中拫掉两个设计错误（都有读数）：

1. **身份不能当权重项**。第一版把身份当 0.20 权重的软项，结果 sh_3 选了「画质更稳但换到酒吧」的 R1。
   改成硬门禁（cosine < 0.363 直接淘汰）后才与人选一致。
2. **技术分只能组内相对**。第一版拿参考镜的绝对清晰度做归一，导致两镜 technical 均为 0（跨镜绝对清晰度不可比，
   前面已用三镜数据证过）。改成候选组内 min-max 后恢复判别力。

剩余边界：0.377 只比阈值高 0.014，所以输出里固定打「弱一致，需人工确认」——不把「刚过线」包装成「通过」。

## 5.4 `scripts/shot_pipeline.py`：闭环已写完，生成段被 provider 阻断

闭环设计：生成 N 条候选 → 身份锚点排序 → 最佳窗口裁剪 → 回写 `shot.selectedAssetId`；
默认 dry-run（零成本、不写工程），真实生成必须显式 `--confirm`，单次上限 4 条。

实测进展：

| 阶段 | 结果 |
|---|---|
| dry-run（渡轮 sh_3 两条真实候选） | R1 身份 0.153 **被门禁淘汰**；R2 0.294 **弱一致**；排序 exit 0 |
| dry-run（sh_1 单候选） | 参考镜正确为「无」；技术分 0.5（单候选不再伪造 0） |
| 真实双候选 | 两条均 `NETWORK_ERROR`，管道 fail-closed exit 1，无资产——**Muse 未在线** |
| 裁剪 + 回写 | **未验**（依赖上一步产出） |

过程中抖出两个真错误（都已改）：

1. **身份锚点不能用「上一镜」**。改成上一镜后，换场景的 R1 身份分从 0.292 抬到 0.420（越过 0.363 门禁），
   因为参照物在漂、漂移被链式掩盖。锚点必须是同场次 **index 最小的一镜**，整段恒定。
2. **单候选时组内归一化退化**。min==max 使技术分恒为 0，会把唯一候选误判成低分；改为单候选取中位 0.5。

阻塞原因：Muse 是单轮生命周期服务，本轮已离线（`127.0.0.1:1314` 不可用）；
同时本轮后段 **shell 不可用**（`No PowerShell executable found`），无法重启服务或重跑，故不声称闭环已验证。

## 6. 下一步执行顺序（我拍板）

0. **先恢复环境**：起 Muse（muse2api）→ `shot_pipeline --confirm` 跑 2 条候选 → 验证裁剪与回写，
   并把证据视频落到 `artifacts/shot-pipeline/`。此项未完成前，闭环只能算「代码就绪、未验」。

1. **把质检器接进流水线**：studio 生成完成回调里跑 `qc`，把 `advisory` 写进 job.log；门禁加 `--media`（不改 studio 实现，只加脚本与门禁）。
2. **能力位落地**：provider 档案新增 `capabilities.subject_reference` / `max_resolution`，生成前提示；这是纯配置 + UI 提示，不动引擎。
3. **批量变体 + 客观排序**：一镜 N 条 → `qc` 打分 → 取优；先把 N=2 跑通（成本可控）。
4. **角色锁定选型**：并行验证 Wan2.6 角色模式（API）与集群跑 Phantom（需镜像），用同一段三镜脚本对比「跨镜身份 cosine」，指标说了算。
5. **语义裁判**：先测 chat 通道是否支持图像输入；不支持就明确列入「不可做」，不写假实现。

## 7. 本轮已完成 / 未做

- 已完成：`scripts/film_qc.py`（qc/window/identity/selftest）、`scripts/media_gate.py`（PASS/FAIL 闸门）、
  `scripts/shot_rank.py`（候选排序，含身份硬门）+ 真实素材验证 + 上述全部读数。
  边界：「全部读数」仅限 §1 表中本轮渡轮素材的单机实测，不覆盖跨素材/跨模型泛化；剩余范围见下两条「未做 / 未改」。
- 未做：`verify.sh --media` 接入（治理层红：他人未跟踪的 `check-build-edition.py` 孤儿 + 需 `--clean --all` 取证）、
  provider 能力位、角色锁定选型、语义裁判。
- 未改：`pyengine/.../studio.py`、`webui/src/studio/**`（属 `trae-studio` 认领范围），仅只读调用其存储与校验。
