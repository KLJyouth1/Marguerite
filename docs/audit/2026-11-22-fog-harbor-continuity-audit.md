# 《雾港来信》Muse 七镜成片连续性审计

- 日期：2026-11-22
- 审计对象：`st_d71ec45419`（“雾港来信 · Letters from the Fog Harbor”），7×10s Muse 概念长镜头，非 30 集正片
- 成片：`deliverables/media-1116/fog-harbor/雾港来信_Muse七镜成片_84s.mp4`
- 项目：`~/.marguerite/studio/projects/st_d71ec45419.json`（audit 时 revision 81）
- 检查器：`scripts/check-film-continuity.py`
- 项目契约：`scripts/video/fog_harbor_continuity.json`
- 机器回执：`artifacts/muse-fog-harbor/continuity-audit.json` / `.txt`

## 0. 结论

**这不是“模型画质不行”，而是制片台缺少连续性契约、资产锁定和门禁。**

模型每次收到的是一段人物形容词 + 上一镜末帧；它没有人物参考图、没有道具状态表，也没有“这一镜该不该接上一镜”的结构化信息。工作流只是六个状态节点，不是六道检查。剧本工具只校验标题/场景标题/对白结构，不校验人物、道具和连续性。声音只有 `audioNote` 文本，没有独立声轨。

检查器对真实项目跑出：

```text
FAIL project=st_d71ec45419 shots=7 assets=14 errors=19 warnings=3
```

19 个错误里，真正来自“生成质量”的只有 0 个；全部来自契约缺失或镜头计划自相矛盾：

| 类别 | 数量 | 说明 |
|---|---:|---|
| 人物/道具没有参考资产 | 2 | `CHAR_NO_REF`、`PROP_NO_REF`；脸和信封只靠文字描述 |
| 首帧链被当成转场 | 6 | 第 2–7 镜全部用上一镜末帧起手，但转场是硬切 |
| 首帧链跨地点 | 5 | 电台控制室→巷子→舞厅→电话亭→渡轮→黎明甲板 |
| 结构化字段与提示词矛盾 | 1 | 第 4 镜 action 写“读一张小 note”，提示词写“no note/no paper” |
| 道具保管链断裂 | 1 | 第 3 镜把信交给联络人，第 5 镜信又回到她手里被撕 |
| 道具状态与提示词矛盾 | 1 | 第 5 镜已撕信，第 7 镜提示词仍写“unsealed and empty envelope” |
| 工作流缺少闸 | 3 | 没有 continuity / sound / review 节点 |

另有 3 条警告：项目没有 `continuity` 契约块、所有资产没有 `role`、项目没有 `audio` 资产。

## 1. 用户看到的问题，对应哪条事实

| 观感 | 可复核事实 | 性质 |
|---|---|---|
| 人物脸型、发型、大衣在镜间漂移 | 7 个镜头只有文字描述和上一镜末帧；没有人物参考资产；6 次首帧都取自上一镜 9.94s 的 H.264 帧 | 资产/管线问题，不是单次抽卡 |
| 信封一会儿在怀里、一会儿在手上、撕完又完好 | 第 2 镜 prompt 要求“inside her coat”，目检信封在身前；第 3 镜已把信交给白西装男人；第 5 镜又撕信；第 7 镜又出现“unsealed and empty envelope” | 道具状态没有单一真源 |
| 第 4 镜手里像有纸，但 prompt 明确禁止纸 | `action` 仍写“reads a small note”，active prompt 写“HER HANDS HOLD ONLY THE RECEIVER: no envelope, no letter, no note...” | 两套真源：结构化字段 vs 提示词 |
| 第 7 镜从人脸特写切到空甲板，空间关系不对 | 首帧是第 6 镜的人脸特写；prompt 却写“Shen Yan is no longer on the empty ferry deck”；首帧链仍强制从人脸起手 | 首帧链跨主体/空间 |
| 转场生硬，都是硬切 | 成片用 `concat` 直接拼，无 `xfade`；7 个镜头之间没有转场设计；间幕/片头/片尾也是硬切 | 剪辑问题，不是模型转场能力 |
| 声音平、环境声跳、没有层次 | 每镜用源片音轨做 `loudnorm=I=-18`，片头/间幕/片尾复用同一音轨 `volume=0.32,lowpass=1800`；最终只有一条 AAC，无独立对白/音乐/音效 stems | 声音计划/混音问题，不是“模型不会配音” |

## 2. 根因分层

### 2.1 数据模型：没有人物、道具、地点实体

`pyengine/src/opensquilla/gateway/studio.py:904-931` 的资产结构只有：

```python
{
  "id", "kind", "name", "relPath", "bytes", "sha256",
  "width", "height", "durationSec", "probe", "createdAt",
  "origin", "tags", "text", "lineage"
}
```

没有 `role`（character / prop / location / wardrobe / reference），没有 `subjectId`，没有 `continuityId`。项目资产因此只能是“视频/图片/音频/其他”四类，无法回答“这张图是不是沈砚的锁定脸”“这个信封是不是同一只”。

`webui/src/studio/model.ts:213-233` 的 `Asset` 接口同样没有角色/道具字段。`model.ts:137-138` 虽然已经类型化了：

```ts
identityPolicy?: Record<string, unknown>
bible?: { project_id?: string; bible_hash?: string; characters?: unknown[] }
```

但真实项目里 `spec=None`、`identityPolicy=None`、`bible=None`。类型先到了，数据没有落地。

### 2.2 项目：所有镜头共用一个 scene，sceneId 不是地点

`st_d71ec45419.json` 只有一个 scene：`sc_mh01`。7 个镜头全部 `sceneId=sc_mh01`，但实际地点是：

1. 电台控制室
2. 车站外窄巷
3. 烟雾舞厅
4. 雨打玻璃电话亭
5. 雾中渡轮甲板
6. 渡轮栏杆（近景）
7. 黎明空甲板

`sceneId` 相同，导致任何“跨场景”检查都失效。地点只存在于 `action` 和 prompt 的自然语言里。没有 location 实体，就没有“这个镜头在哪个空间”“上一镜和这一镜是不是同一空间”的可判定事实。

### 2.3 镜头计划：首帧链被当成万能转场

`scripts/video/muse_fog_harbor.py:260-268` 对第 2 个镜头之后的每一个镜头都建一条边：

```python
if index:
    prev = shots[index - 1]["id"]
    edges.append({
        "id": f"edge_chain_{prev}_{shot['id']}",
        "from": f"wf_{prev}_asset",
        "to": f"wf_{shot['id']}_generate",
    })
```

`:362-375` 的 `ensure_first_frame` 同样无条件：

```python
if shot.get("firstFrameAssetId"):
    return project
index = [s["id"] for s in project["shots"]].index(shot["id"])
if index == 0:
    return project
previous = project["shots"][index - 1]
source = previous.get("selectedClipAssetId")
...
result = studio.first_frame_from(project["id"], source, shot["id"])
```

`:126-130` 的抽帧固定取 `atSec: "end"`。真实项目里 6 张首帧全部是 `atSec=9.94`，父资产正好是上一镜的成片：

| 首帧资产 | 父资产（上一镜成片） | atSec |
|---|---|---:|
| `as_38795dbc1b` | `as_0e472e687f`（sh1） | 9.94 |
| `as_55cf034891` | `as_4e4602d52a`（sh2） | 9.94 |
| `as_0c3982ee31` | `as_010099f951`（sh3） | 9.94 |
| `as_95ac8143c4` | `as_8b4cd83a03`（sh4 v2） | 9.94 |
| `as_1974fef902` | `as_542f6a47cb`（sh5） | 9.94 |
| `as_e3765dda51` | `as_6661e7c819`（sh6） | 9.94 |

首帧链本身不是错。错在**把首帧链当成了剪辑转场**：

- 同空间、同主体、同动作的 match cut，可以用上一镜末帧；
- 跨地点、换主体、时间跳跃，应该用新地点的首帧/空镜/遮挡/溶解，而不是把上一镜最后一帧塞给模型；
- 每传一次 1280×720 的 H.264 帧，就多一次压缩和模型重解释，人物身份会累积漂移。

第 7 镜尤其典型：首帧是第 6 镜的人脸特写，prompt 却要求“Shen Yan is no longer on the empty ferry deck”。模型只能从一张人脸开始，硬把人物“变没”，空间关系必然不对。

### 2.4 工作流：只有状态节点，没有门禁

`studio.py:1801-1820` 的 `_set_workflow` 只做一件事：找到 `(shotId, kind)` 节点，改 `status`、`lastRunAt`、`error`；没有就追加一个节点。它不校验前置条件，不阻断下游，不要求连续性/声音/审片通过。

`webui/src/studio/model.ts:384-401` 把工作流类型固定为：

```ts
export type WorkflowKind = 'script' | 'shot' | 'prompt' | 'generate' | 'asset' | 'canvas'
export const WORKFLOW_KINDS = [...]
```

`StudioWorkflowPanel.vue:3` 的注释直接写明：

```text
Workflow: `Script -> Shot -> Prompt -> Generate -> Asset -> Canvas`.
```

真实项目的工作流节点就是这六种：

```text
['asset', 'canvas', 'generate', 'prompt', 'script', 'shot']
```

没有 continuity、sound、review。所谓“工作流”是**进度看板**，不是**准入闸**。即使人物已经漂移、道具已经矛盾，generate 仍然可以跑，asset 仍然可以入库，canvas 仍然可以亮。

### 2.5 剧本：只校验结构，不校验连续性

`scripts/screenplay_tool.py:45-75` 的 `validate` 只做这些：

- `title` 非空；
- `scenes` 非空；
- 每个 scene 有 `heading`，且符合 `INT./EXT./内景/外景 + 地点 - 时间`；
- 每个 scene 有 `beats`；
- beat 类型只能是 `action/dialogue/transition/parenthetical`；
- 对白有 `character` 和 `text`，动作有 `text`。

没有 `characters`、`props`、`continuity`、`location`、`transitionIn`、`audioPlan` 这些字段。剧本可以写“她把信交给他”，下一场写“她撕了信”，工具仍然全绿。

`skills/screenplay-studio.yaml` 也只讲 YAML/Fountain 结构和镜头衔接，没有人物/道具圣经。它甚至把“校验”描述成“拦：缺 title、场景标题不合规、beats 为空、对白缺角色/正文、未知 beat 类型”——这就是它的全部边界。

### 2.6 声音：只有一段文字，没有声音设计

`webui/src/studio/model.ts:163` 的 `Shot` 只有 `audioNote: string`；`studio.py:919` 把 `audioNote` 拼进资产的 `text` 字段，用于检索。除此之外没有：

- `ambience`（环境声）
- `dialogue`（对白/画外音）
- `music`（配乐）
- `sfx`（点音效）
- 独立的 audio asset / stem
- 镜头间的 room tone 连续性
- 转场的声音设计

本次成片的构建方式（临时脚本 `C:\temp\build_fog_harbor.py`，未入库）是：

- 每镜源片音轨 `loudnorm=I=-18:TP=-1.5:LRA=9`（`:71-74`）；
- 片头/间幕/片尾复用某一镜音轨，`volume=0.32,lowpass=1800`（`:118-122`）；
- 最终 `concat` 直接拼，视频 `-c:v copy`，音频再做一次 `loudnorm=I=-16`（`:196-217`）。

结果是：响度指标合格，但**声音没有叙事层次**。环境声随镜头硬切跳变；间幕没有独立的过渡音；没有一条可替换的配乐或音效轨；最终只有一条 AAC。`ffprobe` 看到的是单条 48kHz stereo 192kbps AAC，这不是“混音完成”，只是“一条音轨被规范化了”。

### 2.7 审片：技术验收通过，不等于连续性通过

本次成片确实通过了：

- 83.739s，1280×720，24fps，2009 帧；
- H.264 High/yuv420p，AAC-LC 48k stereo 192kbps；
- `ebur128`：I=-16.0 LUFS，TP=-0.7 dBFS，LRA 5.2 LU；
- `freezedetect` 只命中片头/间幕/片尾静止卡，无黑场，无 >2s 静音。

这些证明“文件可播放、响度达标、没有意外静帧”，不证明“人物是同一个人、信封是同一只、空间关系成立”。技术验收和连续性验收是两套量具，不能互相代替。

## 3. 逐镜证据

| 镜 | 计划事实 | 审计发现 |
|---|---|---|
| sh_mh01 | 电台控制室，袖中抽出蜡封信，看向控制室玻璃 | 人物/信封均无参考资产；第 1 镜没有首帧，靠纯文字起手 |
| sh_mh02 | 车站外窄巷，撑黑伞走向镜头 | prompt 要求信封“inside her coat”，目检信封在身前/手部附近；首帧来自室内控制室末帧，跨地点 |
| sh_mh03 | 烟雾舞厅，把信递给白西装男人 | 道具保管权在此离开沈砚；首帧来自巷子末帧，跨地点 |
| sh_mh04 | 电话亭，读一张小 note，下巴收紧 | `action` 与 active prompt 直接矛盾：prompt 明确 `no note/no paper`，action 仍写 note；首帧来自舞厅末帧，跨地点 |
| sh_mh05 | 渡轮甲板，把信撕一次，碎片落入黑水 | 信在第 3 镜已交出，第 5 镜又回到她手里；没有归还/夺回镜头；首帧来自电话亭末帧，跨地点 |
| sh_mh06 | 从栏杆转向镜头，眼睛充满画面 | 首帧来自第 5 镜宽景末帧；同地点但仍是硬切，不是 match cut；人物脸在此被推到最大，漂移最明显 |
| sh_mh07 | 从眼睛拉远到黎明空甲板，未封口的空信封浮在水上 | 第 5 镜已把信撕成碎片，第 7 镜又写“unsealed and empty envelope”；首帧是第 6 镜人脸特写，却要求“沈砚已不在空甲板”；主体/空间/道具三重矛盾 |

视觉复核材料：

- 联系表：`deliverables/media-1116/fog-harbor/雾港来信_Muse七镜成片_contact.png`
- 边界抽帧：`C:\temp\fog-boundaries.png`、`fog-transition-14s.png`、`fog-15.0.png`、`fog-15.8.png`
- 逐镜联系表：`artifacts/muse-fog-harbor/sh01-contact.png` … `sh07-contact.png`

目检可见：脸型、下颌线、发际线、大衣领口在镜间有漂移；第 2 镜信封位置与 prompt 不一致；第 7 镜信封状态与第 5 镜撕信动作不一致。这里不做人脸识别打分，只报告可直接看见的事实。

## 4. 为什么“再加几句 prompt”修不好

1. **文字不是资产锁**：同一段“26-year-old Chinese woman, shoulder-length black bob...”在 7 个 prompt 里重复，模型仍会每次重新解释“black bob”的长度、卷度、刘海。参考图/角色嵌入才是锁。
2. **首帧链会累积误差**：第 2 镜从第 1 镜末帧起手，第 3 镜从第 2 镜末帧起手……第 7 镜离第 1 镜已经隔了 6 次重生成。每一次都在上一次的“近似脸”上再近似。
3. **道具状态不是提示词能记住的**：第 3 镜交出、第 5 镜撕毁、第 7 镜又完好，这是剧本/资产层的状态机问题。prompt 里写“the same envelope”不会让模型知道它已经不在她手里。
4. **工作流不阻断**：即使检查器报 19 个错，generate 仍然能跑。没有 gate，错误只会被带到下一镜。
5. **声音不是后期响度**：`loudnorm` 只统一响度，不会制造环境声层次、不会设计转场、不会把对白/音乐/音效分开。

## 5. 修复路线

### P0：本轮已落地（不冒充已修好成片）

- 新增 `scripts/check-film-continuity.py`：标准库，支持 `--project/--bible/--json/--strict/--self-test`；内置正反例，反例能逐条抓到首帧链、跨地点、道具保管链、道具状态、字段矛盾、工作流缺闸。
- 新增 `scripts/video/fog_harbor_continuity.json`：把本次 7 镜的人物/道具/地点/转场/声音计划写成可审计契约；它故意保留失败项，不美化。
- 新增 `skills/film-continuity-supervisor.yaml`：给严工/制片智能体的连续性监工流程。
- 升级 `skills/screenplay-studio.yaml`：剧本阶段必须产出人物/道具/连续性 bible，不能只交 YAML。
- 更新严工人设：把“先契约、再生成、后门禁”写进主智能体的判断规则。
- 本次成片**没有重生成**。这份审计是修复依据，不是“已修复”的声明。

### P1：产品 schema（下一批，需要改代码）

> 2026-11-23 补记：P1 schema/校验、P2 首帧策略、P3 声音 stems、P4 语义门禁与 Studio 只读面板已落地（`studio.py` + `webui/src/studio/model.ts` + 28 个定向用例），详见 [Studio 连续性 P1](2026-11-23-studio-continuity-p1.md)。仍有边界：没有调用外部 `check-film-continuity.py` 作为生成门禁，真实项目仍未补契约，成片未重生成。

1. `StudioProject` 增加 `continuity` 块：
   ```json
   {
     "characters": [{"id", "name", "identityAnchors", "referenceAssetIds", "wardrobe"}],
     "props": [{"id", "name", "referenceAssetIds", "states": {"shotId": "sealed|handed_off|torn|..."}, "custody": {"shotId": "characterId|none|water"}}],
     "locations": [{"id", "name", "referenceAssetIds"}]
   }
   ```
2. `Asset` 增加 `role`、`subjectId`、`continuityId`；`role` 至少覆盖 `character/prop/location/wardrobe/reference/frame/clip/audio`。
3. `Shot` 增加 `locationId`、`transitionIn`、`audioPlan`（ambience/dialogue/music/sfx）、`characters`、`props`。
4. `validate_project` 增加跨字段校验：
   - 人物/道具引用的资产必须存在且类型正确；
   - 道具状态只能单调，`handed_off` 后没有归还镜头不能回到原主；
   - `firstFrame.mode=previous_last` 时，必须 `transitionIn.type=match_cut` 且同 location；
   - 有对白就必须有 dialogue 轨；有 prop 就必须有 reference asset 或明确的“无参考”豁免。
5. 迁移旧项目：`spec=None`、`identityPolicy=None` 的项目标记为 `continuityStatus=legacy`，检查器给 warning 而不是假装通过。

### P2：生成管线

1. 首帧策略显式三选一：`none`（新地点/新主体）、`explicit`（指定首帧资产）、`previous_last`（仅 match cut/同空间连续）。> 2026-11-23：已接入 `create_job` / `retry_job` / `_first_frame_data_uri`；`none` 会清空首帧，`previous_last` 强制要求落成上一镜末帧资产。
2. 人物参考图：每个角色至少一张正面、一张 3/4 侧；生成时作为 identity reference 传入（provider 支持多图就多图，不支持就用锁定 seed + 首帧参考，不假装有 identity lock）。
3. 道具参考图：信封/封蜡/撕口状态各一张；第 5 镜撕信后，第 7 镜只能用水面碎片/空镜，不能回到完整信封。
4. 镜头覆盖：跨地点时补空镜/遮挡/插入镜，不要求单镜完成“从人脸到空甲板”的时空跳跃。
5. prompt 由 bible 结构化字段拼装，`action`/`dialogue`/`props` 与 prompt 同源；禁止两套真源。

### P3：声音

1. 每镜至少四条计划：ambience / dialogue / music / sfx；没有就显式写 `none`，不能留空。
2. 单独生成/挑选 audio stems，入 `audio` 资产；视频轨只保留参考音，最终混音用 stems。
3. 转场声音设计：硬切也要有 room tone 延续或一帧静音/吸气/环境声桥；间幕用独立过渡音，不复用某镜音轨低通。
4. 终混指标：对白 LUFS、整体 LUFS、TP、LRA 分开验收；保留 5.1/立体声版本时明确交付哪个。

### P4：门禁与审片

1. `check-film-continuity.py` 进 `verify.sh` 或制片台“生成前检查”；有 error 不允许批量生成。> 2026-11-23：`--self-test` 已进 `verify.sh --core`；生成阻断只覆盖经 Studio `create_job/retry_job/_run` 且声明了 `continuity` 的项目，不覆盖旧项目、直接调用 provider 或外部剪辑软件。
2. 工作流增加 `continuity`、`sound`、`review` 三个节点，且它们是**阻断型**，不是状态展示。> 2026-11-23：节点已加；阻断由服务端 `validate_project` 承担，节点状态只是真实字段的投影。
3. 审片除了技术指标，增加：
   - 人物联系表（每镜同角度抽帧）人工/嵌入比对；
   - 道具状态时间线；
   - 转场表（每对镜头：同空间？同主体？用什么转场？）；
   - 声音事件表（环境声/对白/音乐/音效/静默）。
4. 验收口径：`check-film-continuity` 0 error + 联系表复核 + 声音 stems 齐全 + 转场表签字，才叫“连续性通过”。

## 6. 本次审计的边界

- 审计对象是 7×10s 概念长镜头，不是 30 集正片；不把概念片的问题外推成“30 集都无法做”。
- 人物漂移是目检结论，不是人脸识别相似度分数；没有把“看起来不像”包装成精确指标。
- 没有重新生成成片。Studio schema/校验、P2 首帧、P3 声音 stems、P4 语义门禁与只读面板已于 2026-11-23 落地；外部审片器接入成片重生成仍是后续工程。
- 旧的全量会话蒸馏文件存在证据边界问题，另见 `docs/agent-lessons/` 下的修订说明；本报告不拿它当本机事实来源。

## 7. 复现命令

```powershell
$env:PYTHONIOENCODING='utf-8'
python scripts\check-film-continuity.py --self-test
python scripts\check-film-continuity.py `
  --project "$env:USERPROFILE\.marguerite\studio\projects\st_d71ec45419.json" `
  --bible scripts\video\fog_harbor_continuity.json `
  --json
```

预期：`--self-test` 输出 `SELFTEST PASS`；真实项目输出 `FAIL ... errors=19 warnings=3`。这不是检查器坏了，是项目本来就有 19 个可判定缺口。