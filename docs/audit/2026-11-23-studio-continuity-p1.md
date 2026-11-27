# Studio 连续性 P1：schema 与校验落地

- 日期：2026-11-23
- 范围：`pyengine/src/opensquilla/gateway/studio.py`、`webui/src/studio/model.ts`
- 上游审计：`docs/audit/2026-11-22-fog-harbor-continuity-audit.md`
- 状态：**P1 schema/校验、P2 首帧策略、P3 声音 stems、P4 语义门禁与 Studio 只读面板已落地；外部审片器未接入生成门禁，成片未重生成**

## 0. 这次改了什么

上一轮审计的结论是：人物、道具、地点在 Studio 里没有实体，连续性只能靠 prompt 文字。P1 先把“可判定的数据”补上，不碰生成、剪辑、声音和 UI。

新增/扩展字段：

| 层 | 字段 | 语义 |
|---|---|---|
| `StudioProject` | `continuity` | 人物/道具/地点契约块 |
| `StudioProject` | `continuityStatus` | `legacy`（无契约）或 `declared`（有契约） |
| `Asset` | `role` | `character/prop/location/wardrobe/reference/frame/clip/audio` |
| `Asset` | `subjectId` | 资产归属的连续性实体 id |
| `Asset` | `continuityId` | 可选的连续性实体关联 |
| `Shot` | `locationId` | 本镜地点，指向 `continuity.locations` |
| `Shot` | `transitionIn` | 进入本镜的转场；含 `type` / `fromShotId` |
| `Shot` | `firstFrameMode` | `none` / `explicit` / `previous_last` |
| `Shot` | `characters` / `props` | 本镜出现的人物/道具 id |
| `Shot` | `audioPlan` | `ambience/dialogue/music/sfx` 四轨计划 |
| `Shot` | `audioStems` | 独立音轨：`id/track/status/assetId`；`ready` 必须绑定 `role=audio` 的真实音频 |
| `Asset` | `review` | 复用既有审片结果模型（`runId/runDir/status/verdict/artifacts`） |

连续性块的最小形态：

```json
{
  "continuity": {
    "version": 1,
    "characters": [
      {"id": "char_shen", "name": "沈砚", "referenceAssetIds": ["as_char"]}
    ],
    "props": [
      {
        "id": "prop_letter",
        "name": "蜡封信",
        "referenceAssetIds": ["as_prop"],
        "states": [{"shotId": "sh_1", "state": "sealed"}],
        "custody": [{"shotId": "sh_1", "holder": "char_shen"}]
      }
    ],
    "locations": [
      {"id": "loc_room", "name": "电台控制室", "referenceAssetIds": ["as_loc"]}
    ]
  }
}
```

## 1. 校验规则

`validate_project()` 在原有场次/镜头/提示词/首帧/选片校验之外，新增：

1. `continuity` 必须是对象，`version` 只能是 `1`。
2. 人物/道具/地点 id 必须非空且全局唯一；重复 id 直接报错。
3. `referenceAssetIds` 必须指向真实资产，且资产 `kind` 只能是图片/视频。
4. `Asset.role` 必须在枚举内；`clip` 只接受视频，`audio` 只接受音频；`character/prop/location/wardrobe` 必须带 `subjectId`。
5. `Asset.subjectId` / `continuityId` 必须指向契约中存在的实体。
6. `Shot.locationId` 必须指向 `continuity.locations`。
7. `transitionIn.type` 必须在 `cut/match_cut/dissolve/fade/wipe/none` 内；`match_cut` 不能跨地点，首镜不能 `match_cut`。
8. `firstFrameMode=previous_last` 必须配 `match_cut`，且不能跨地点；`explicit` 必须给 `firstFrameAssetId`。
9. 道具 `states` / `custody` 的 `shotId` 必须存在；`holder` 必须指向人物或 `none` / `water`。
10. 道具状态不能从终态（`torn/empty/destroyed/lost`）回到非终态（`sealed/intact/handed_off/...`）。
11. `audioPlan` 只接受四轨；没有的轨写 `none`，不接受 `null` 或空字符串。
12. `continuityStatus` 只接受 `legacy/declared`；`declared` 必须真的有人物/道具/地点。
13. 镜头 `characters` / `props` 里的 id 必须存在于契约。
14. 已声明 `continuity` 的项目必须覆盖全片：至少一个人物/地点、实体的 `referenceAssetIds` 非空、每个镜头有 `locationId` / `firstFrameMode` / 四轨 `audioPlan`，第二个镜头起必须有 `transitionIn`。
15. `firstFrameMode=none` 时不能仍绑 `firstFrameAssetId`；`previous_last` 必须先抽上一镜末帧并落成资产，不能只写一个模式名。
16. `audioStems` 的 id 全局唯一，`track` 只能是四轨，`status` 只能是 `planned/ready`；`ready` 必须给 `assetId`，资产必须是 `kind=audio` 且 `role=audio`。
17. 已声明项目的非 `none` 声音轨必须有对应 `audioStems`；`audioPlan.<track>.stemId` 必须指向本镜存在的 stem。旧项目（无 `continuity` 块）不做这项强制。

## 2. 兼容与迁移

- **旧项目不报错**：没有 `continuity` 块的项目继续通过 `validate_project()`。
- `StudioStore.load()` 读取旧项目时按内容派生 `continuityStatus`；`save()` 也按内容重算，不接受调用方自称“已完成”。
- 规格导入的 `spec.identityPolicy` / `spec.bible.characters` 视为已有契约来源，不会误标成 `legacy`。
- 真实项目 `st_d71ec45419`（7 镜）实测：`validate_project` 通过，派生状态 `legacy`；仍未补契约，也未重生成成片。

## 3. 验证记录

- 新增 `pyengine/tests/test_gateway/test_studio_continuity.py`：**28 个用例**，覆盖 legacy、合规契约、悬空引用、role/kind 冲突、`previous_last` 配错、跨地点 `match_cut`、道具状态倒退、未知声音轨、首帧模式/端点、声音 stem 结构、声明项目覆盖度，以及生成/重试/后台执行的阻断。
- Studio 相关五个测试文件：**55 passed**。
- `webui` 的 `npm run typecheck`：通过（架构守卫 + `vue-tsc --noEmit`）。
- `webui` 的 `workflow.test.ts` + `StudioContinuityPanel.test.ts`：**6 passed**。
- 完整 `tests/test_gateway` 在加 P4 阻断用例前的一次运行：**2996 passed / 105 failed / 11 skipped**；抽样失败为 Starlette `TestClient(client=...)` 兼容性（`test_origin_guard.py` 等既有路由用例），与本次 Studio 改动无关；本次以 Studio 定向用例为准，不把它包装成“全绿”。

## 4. P4 最小阻断（2026-11-23 追加）

`create_job`、`retry_job` 和 `StudioGeneration._run` 现在都会在真正调用 provider 前执行 `validate_project(project)`：

- 声明了 `continuity` 但存在悬空引用、首帧/转场矛盾、道具状态倒退等问题的项目，API 直接 **400**，不会 append job，也不会启动后台任务；
- 重试同样被拦住，不会绕过首次创建时的校验；
- 即使有人绕过 API 直接向 `StudioGeneration` 投递任务，后台入口也会把任务标成 `failed` / `PROJECT_INVALID`，不访问 provider；
- 没有 `continuity` 块的旧项目仍按 `legacy` 放行，不制造“为了新 schema 连旧项目都不能生成”的假阻断。

新增 4 个接口/后台用例；Studio 定向五个文件共 **55 passed**。

### 4.1 语义门禁（2026-11-23 追加）

`validate_project()` 现在不只检查字段类型，还检查“声明了契约就必须覆盖全片”：

- 实体参考资产不能为空；每个镜头必须有地点、首帧策略、四轨声音计划；
- 第二个镜头起必须有进入转场；
- 非 `none` 声音轨必须有独立 stem，`ready` stem 必须绑定真实 `role=audio` 资产；
- `firstFrameMode=none` 与残留首帧资产互斥，`previous_last` 不能只写模式名。

这些错误会在 `create_job` / `retry_job` 返回 400，并在 `StudioGeneration._run` 落成 `PROJECT_INVALID`，仍不访问 provider。旧项目没有 `continuity` 块时不做覆盖度强制，避免把历史项目一并锁死。

## 5. 边界

- 已加 `StudioContinuityPanel`（嵌入现有 `StudioView` 左栏，不新增页面/路由/导航）：显示契约状态、实体计数、当前镜头地点/转场/首帧、四轨声音与 stem 状态、审片状态/报告链接，以及本地缺失字段提示。面板明确写明“服务端保存/生成时校验”，不把本地提示当作通过。
- 工作流节点已扩展为 `script → shot → prompt → continuity → sound → generate → asset → review → canvas`；节点状态只从真实项目字段推导，不是“点一下就变绿”的假门禁。
- 生成入口已接 `validate_project` 的语义阻断；但**没有**调用外部 `check-film-continuity.py`，因此“契约自洽”不等于“人物/道具连续性全部通过”。
- 没有重跑《雾港来信》；真实项目仍是 `legacy`，仍缺连续性契约/声音 stems，不能宣称已修复成片。
- 完整 `tests/test_gateway` 的 105 个既有失败未修；它们是 Starlette 测试客户端兼容性问题，不是本次改动引入。
- 成片重生成需要外部付费/耗时生成，未执行。

### 5.1 重生成评估（未执行）

《雾港来信》不能只靠改代码修好：现有 7 条成片本身带着人物漂移、道具状态矛盾和跨地点首帧链。要得到连续性一致的版本，至少需要：

1. 给 `st_d71ec45419` 补 `continuity` 契约和 7 镜的 `locationId/firstFrameMode/transitionIn/audioPlan/audioStems`；
2. 人物、信封、地点各有可引用的参考资产；
3. 按新首帧策略重生成 7×10s（`none` 与 `explicit` 为主，只有同空间 match cut 才用 `previous_last`）；
4. 重新选片、审片、拼片；旧的 7 条任务不能直接复用为“已修复”。

这是 7 次外部生成（另加可能的失败重试），会消耗 Muse 配额和时间；本轮没有执行，需要单独确认后再跑。
