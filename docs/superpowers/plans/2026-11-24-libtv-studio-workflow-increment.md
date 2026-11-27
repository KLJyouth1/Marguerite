# LibTV 启发的 Marguerite 制片工作流增量实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在保留现有制片台、设计稿、Skills 与工作流能力的前提下，补齐真实持久化、重启恢复、面板导航、技能发现、资产深链和场务 2D 可视化。

**Architecture:** 六个可独立验收的切片；数据仍由 Python StudioStore 持久化，Vue Studio/Design 只消费现有 REST/RPC。任务恢复放在路由注册前的一次性扫描中，媒体 token 只存在于短期 blob URL，CRDT 只保存稳定 `studio://` 引用。

**Tech Stack:** Python 3 + Starlette + pytest；Vue 3 + Pinia + Vue Router + vue-i18n；Vitest + happy-dom；Playwright + 真实隔离网关。

**Spec:** `docs/superpowers/specs/2026-11-24-libtv-studio-workflow-increment-design.md`

## Global Constraints

- 不 commit、不 `git checkout/restore/stash/reset/clean`，不删除未知文件，不移动用户工作树。
- 保留旧路由、旧页面与既有能力；不重做 assembly dock、不虚构通用工作流执行器、不声称 3DBOX 已实现。
- 每个生产行为先写失败测试并确认预期红态，再做最小实现。
- 禁止把 `assetUrl()` 的 token-bearing URL 写入 Design CRDT。
- 六语言 key set 必须一致；UI 不直接展示原始状态枚举。
- 验证退出码直接读取，不经 `cmd | tail` 取管道状态；`[SKIP]` 不算通过。
- 最终完成前重新运行 `CARGO_TARGET_DIR=/e/cargo-target-full bash scripts/verify.sh --clean --all`，不复用 P0 旧证据。
- 仓库文件在最终全量门禁运行期间不得再编辑。

---

## File Structure

### 切片 1：数据模型与恢复

- 修改 `pyengine/src/opensquilla/gateway/studio.py`：增加一次性恢复函数和路由注册调用。
- 修改 `pyengine/tests/test_gateway/test_studio.py`：恢复、幂等、纯读取回归。
- 修改 `webui/src/studio/model.ts`：`assembly` origin 与 `interrupted` job status。
- 修改 `webui/src/studio/store.ts`：视口保存与 interrupted 终态。
- 修改 `webui/src/studio/model.spec.ts`、`webui/src/studio/store.persistence.test.ts`：归一化与保存行为。
- 修改 `webui/src/studio/components/StudioPromptPanel.vue`：状态翻译和可重试终态。

### 切片 2：工作流可达性

- 修改 `webui/src/studio/components/StudioWorkflowPanel.vue`：复用 `useDialogA11y`，发出真实 inspector 导航事件。
- 修改 `webui/src/views/StudioView.vue`：消费节点事件并打开对应面板。
- 新增 `webui/src/studio/components/StudioWorkflowPanel.test.ts`：键盘、焦点、节点事件。
- 修改六语言 locale：新增工作流错误/状态文案。

### 切片 3：导演 Copilot Skills

- 修改 `webui/src/studio/components/StudioCopilotPanel.vue`：技能发现、搜索、指令插入、可见错误。
- 新增 `webui/src/studio/components/StudioCopilotPanel.test.ts`：真实列表归一化与失败可见性。
- 修改六语言 locale：新增 Copilot 技能入口文案。

### 切片 4：Studio → Design 深链

- 修改 `webui/src/studio/components/StudioAssetLibrary.vue`：真实资产深链入口。
- 修改 `webui/src/views/DesignView.vue`：消费 `project`/`asset` query 并展示错误。
- 修改 `webui/src/design/store.ts`：稳定、幂等引用图层。
- 新增 `webui/src/design/media.ts`：稳定引用解析与鉴权 blob URL 生命周期。
- 修改 `webui/src/design/components/LayerNode.vue`、`webui/src/design/export.ts`：统一媒体解析。
- 新增 `webui/src/design/media.spec.ts`、`webui/src/design/store.studio-link.spec.ts`。
- 修改六语言 locale：新增深链错误文案。

### 切片 5：场务 2D 示意图

- 新增 `webui/src/studio/stageMap.ts`：纯函数参数投影。
- 修改 `webui/src/studio/components/StudioStagePanel.vue`：SVG 2D 示意图。
- 新增 `webui/src/studio/stageMap.spec.ts`：位置、朝向、相机与主光投影。
- 修改六语言 locale：新增 2D 边界与标注文案。

### 切片 6：浏览器与最终验证

- 修改或新增 `webui/e2e/studio-selection.spec.ts` 相邻用例：真实浏览器验证工作流导航、技能插入、Design 深链和场务示意图。
- 证据写入 `artifacts/research/libtv-2026-11-24/`（被 gitignore，不随仓库发布）。
- 运行目标测试、typecheck/build、e2e 与新的 clean full gate。

---

### Task 1: 补齐 Studio 持久化与重启恢复

**Files:**
- Modify: `pyengine/src/opensquilla/gateway/studio.py`
- Test: `pyengine/tests/test_gateway/test_studio.py`
- Modify: `webui/src/studio/model.ts`
- Modify: `webui/src/studio/store.ts`
- Test: `webui/src/studio/model.spec.ts`
- Create: `webui/src/studio/store.persistence.test.ts`
- Modify: `webui/src/studio/components/StudioPromptPanel.vue`

**Interfaces:**
- Produces: `recover_interrupted_jobs(store: StudioStore) -> int`，返回本次恢复的任务数；无变化返回 0。
- Produces: `Asset.origin` 接受 `'assembly'`；`GenerationJob.status` 接受 `'interrupted'`。
- Consumes: 现有 `StudioStore.lock()`、`load()`、`save()`、`_set_shot_status()`、`_set_workflow()`。

- [ ] **Step 1: 写 Python 恢复失败测试**

在 `test_studio.py` 末尾追加：

```python
@pytest.mark.asyncio
async def test_recover_interrupted_jobs_is_one_time_and_pure_load_stays_read_only(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    project["jobs"] = [{
        "id": "jb_lost", "shotId": "sh_1", "status": "running",
        "attempts": 1, "createdAt": studio_mod._now_iso(),
        "updatedAt": studio_mod._now_iso(), "log": [],
    }]
    project["shots"][0]["status"] = "generating"
    project["workflow"] = {"nodes": [{
        "id": "wf_generate", "kind": "generate", "shotId": "sh_1", "status": "running"
    }], "edges": []}
    store.save(project)

    assert studio_mod.recover_interrupted_jobs(store) == 1
    recovered = store.load(pid)
    assert recovered["revision"] == project["revision"] + 1
    assert recovered["jobs"][0]["status"] == "interrupted"
    assert recovered["jobs"][0]["errorCode"] == "JOB_INTERRUPTED"
    assert recovered["jobs"][0]["log"][-1]["message"] == "进程重启：任务已中断，可重试"
    assert recovered["shots"][0]["status"] == "failed"
    assert recovered["workflow"]["nodes"][0]["status"] == "failed"
    assert recovered["workflow"]["nodes"][0]["error"] == "JOB_INTERRUPTED"

    snapshot = json.dumps(recovered, ensure_ascii=False, sort_keys=True)
    assert studio_mod.recover_interrupted_jobs(store) == 0
    assert json.dumps(store.load(pid), ensure_ascii=False, sort_keys=True) == snapshot

    project["jobs"] = [{"id": "jb_live", "shotId": "sh_1", "status": "running"}]
    store.save(project)
    assert store.load(pid)["jobs"][0]["status"] == "running"
```

- [ ] **Step 2: 运行确认红态**

Run: `cd pyengine && python -m pytest tests/test_gateway/test_studio.py::test_recover_interrupted_jobs_is_one_time_and_pure_load_stays_read_only -q`

Expected: `AttributeError: module ... has no attribute 'recover_interrupted_jobs'`。

- [x] **Step 3: 实现一次性恢复**

在 `_set_workflow()` 后增加同步函数。路由注册发生在服务接收请求之前，此时没有并发修改；不得把恢复放入普通 `load()`，否则运行中任务刷新项目会误伤真实任务，也不得在异步测试可能调用的注册函数中使用嵌套 `asyncio.run`。

```python
def recover_interrupted_jobs(store: StudioStore) -> int:
    recovered = 0
    for path in sorted(store.projects.glob("st_*.json")):
        try:
            project = store.load(path.stem)
        except (FileNotFoundError, json.JSONDecodeError, StudioValidationError):
            continue
        changed = False
        for job in project.get("jobs") or []:
            if job.get("status") not in {"queued", "running"}:
                continue
            now = _now_iso()
            job.update(
                status="interrupted",
                updatedAt=now,
                errorCode="JOB_INTERRUPTED",
                errorMessage="进程重启：任务已中断，可重试",
            )
            job.setdefault("log", []).append(
                {"at": now, "message": "进程重启：任务已中断，可重试"}
            )
            _set_shot_status(project, job.get("shotId"), "failed")
            _set_workflow(project, job.get("shotId"), "generate", "failed", "JOB_INTERRUPTED")
            recovered += 1
            changed = True
        if changed:
            project["revision"] = int(project.get("revision") or 0) + 1
            store.save(project)
    return recovered
```

在 `register_studio_routes()` 中 `studio_store` 创建后、`runner` 创建前调用一次 `recover_interrupted_jobs(studio_store)`。第二次扫描无 queued/running 任务时自然返回 0，无需额外注册表。

- [ ] **Step 4: 写 TS 归一化失败测试**

在 `model.spec.ts` 的 `normalizeProject` describe 中追加：

```ts
it('保留 assembly 资产来源和 interrupted 任务终态', () => {
  const project = normalizeProject({
    assets: [{ id: 'as_1', kind: 'video', origin: 'assembly' }],
    jobs: [{ id: 'jb_1', shotId: 'sh_1', status: 'interrupted', errorCode: 'JOB_INTERRUPTED' }],
  })
  expect(project.assets[0].origin).toBe('assembly')
  expect(project.jobs[0].status).toBe('interrupted')
  expect(project.jobs[0].errorCode).toBe('JOB_INTERRUPTED')
})
```

Run: `cd webui && npm run test:unit -- src/studio/model.spec.ts`

Expected: `expected 'upload' to be 'assembly'` 或 status 断言失败。

- [ ] **Step 5: 扩展 TS 枚举**

在 `model.ts` 把 origin 枚举改为 `'generation' | 'upload' | 'trim' | 'frame' | 'assembly'`，把 job status 改为 `'queued' | 'running' | 'succeeded' | 'failed' | 'interrupted'`，并同步 `pickEnum`/`JOB_STATUSES`。

- [ ] **Step 6: 写视口保存失败测试**

创建 `store.persistence.test.ts`，使用 Pinia、happy-dom 和 fake timers，mock `studioApi.saveProject`；断言 `setViewport({ x: 18, y: 24, zoom: 1.5 })` 后 600ms 内调用保存，payload 的 `canvas.viewport` 为新值，返回项目 revision 后 `baseRevision` 前进。

Run: `cd webui && npm run test:unit -- src/studio/store.persistence.test.ts`

Expected: 保存 mock 未被调用。

- [ ] **Step 7: 最小实现视口保存与终态**

- 在 `setViewport()` 合并后调用 `touch()`。
- `pollOnce()` 的 `finished` 条件加入 `job.status === 'interrupted'`。
- `StudioPromptPanel.vue` 对 failed/interrupted 显示重试；原始 status 改为 `t(\`studio.job.status.${job.status}\`)`。

- [ ] **Step 8: 六语言补 job status 文案**

在 `en.json`、`zh-Hans.json`、`ja.json`、`fr.json`、`de.json`、`es.json` 的 `studio` 下增加同结构：

```json
"job": {
  "status": {
    "queued": "Queued",
    "running": "Running",
    "succeeded": "Succeeded",
    "failed": "Failed",
    "interrupted": "Interrupted"
  }
}
```

其他语言使用对应译文，不得复制英文占位。

- [ ] **Step 9: 验证切片 1**

Run:

```bash
cd pyengine && python -m pytest tests/test_gateway/test_studio.py tests/test_gateway/test_studio_assembly.py -q
cd ../webui && npm run test:unit -- src/studio/model.spec.ts src/studio/store.persistence.test.ts src/studio/store.generate.test.ts
```

Expected: 全部通过；assembly 后端测试仍证明 `origin == "assembly"`。

---

### Task 2: 工作流节点打开真实 inspector

**Files:**
- Modify: `webui/src/studio/components/StudioWorkflowPanel.vue`
- Modify: `webui/src/views/StudioView.vue`
- Create: `webui/src/studio/components/StudioWorkflowPanel.test.ts`
- Modify: 六语言 locale

**Interfaces:**
- Produces: `defineEmits<{ inspect: [payload: { shotId: string; kind: string }] }>()`。
- Consumes: `useDialogA11y(rootRef, open, onClose)` 与现有 `StudioView` 的 `onCanvasModule()`。

- [ ] **Step 1: 写组件失败测试**

使用 native `createApp`、Pinia、测试 i18n 挂载组件。断言：

1. 点击“规划工作流”后 `document.activeElement` 位于 `.flow-modal__panel` 内。
2. 按 Escape 后模态关闭，焦点回到触发按钮。
3. 在非连线模式点击 `data-testid="studio-workflow-node-prompt"`，组件 emit `inspect`，payload 含真实 `shotId` 和 `kind="prompt"`，模态关闭。
4. 连线模式点击两个节点不 emit `inspect`，仍调用真实 `connectWorkflow`。

Run: `cd webui && npm run test:unit -- src/studio/components/StudioWorkflowPanel.test.ts`

Expected: 初始失败，因为组件既没有统一模态栈，也没有 emit inspect。

- [ ] **Step 2: 实现统一模态**

- 引入 `useDialogA11y`。
- 增加 `const modalRef = ref<HTMLElement | null>(null)`，在 `<section ref="modalRef">` 绑定。
- 用 `useDialogA11y(modalRef, open, closeFlow)` 替换 window keydown 监听。
- 增加 `const emit = defineEmits<{ inspect: [payload: { shotId: string; kind: string }] }>()`。
- 非连线模式 `pickNode()` 直接：

```ts
if (!connectMode.value) {
  if (!node.shotId) return
  emit('inspect', { shotId: node.shotId, kind: node.kind })
  closeFlow()
  return
}
```

- [ ] **Step 3: 宿主接入真实面板**

在 `StudioView.vue`：

```vue
<StudioWorkflowPanel
  v-if="leftPanels.workflow"
  @inspect="onCanvasModule"
/>
```

若 TypeScript 对事件 payload 更严格，给 `onCanvasModule` 参数改为 `{ shotId: string; kind: string }`，其余逻辑不变。

- [ ] **Step 4: 验证节点映射与旧能力**

Run:

```bash
cd webui && npm run test:unit -- src/studio/components/StudioWorkflowPanel.test.ts src/studio/components/StudioContinuityPanel.test.ts src/studio/store.canvas-dedup.test.ts
```

Expected: 全部通过；规划、连线、删边、continuity 既有行为不回归。

---

### Task 3: Copilot 接入真实 Skills 发现

**Files:**
- Modify: `webui/src/studio/components/StudioCopilotPanel.vue`
- Create: `webui/src/studio/components/StudioCopilotPanel.test.ts`
- Modify: 六语言 locale

**Interfaces:**
- Consumes: `rpc.call<{ skills: Skill[]; disabledSkills?: string[] }>('skills.list')`。
- Consumes: `normalizeSkill` from `webui/src/composables/skills/useSkillsCatalog.ts`。
- Produces: `loadSkills(): Promise<void>`、`insertSkill(skill: Skill): void`、`skillsError`、`historyError`。

- [ ] **Step 1: 写失败测试**

在组件测试中 mock RPC，验证：

1. 首次展开技能区调用一次 `skills.list`，渲染 RPC 返回的技能名。
2. 输入搜索词只显示匹配技能。
3. 点击技能只更新 textarea 草稿为 `使用技能 <name>：<description>\n`，不调用 `chat.send`。
4. `skills.list` reject 时出现 `role="alert"`，包含重试按钮，`console.error` 被调用。
5. `chat.history` reject 时出现 `role="alert"`，不清空成静默空线程。

Run: `cd webui && npm run test:unit -- src/studio/components/StudioCopilotPanel.test.ts`

Expected: 技能按钮/错误态不存在，测试失败。

- [ ] **Step 2: 实现技能区**

- 增加 `skillsOpen`、`skillsLoading`、`skillsLoaded`、`skillsError`、`skillQuery`、`skills`。
- 用 `normalizeSkill` 归一化列表；只展示 `skill.name` 非空且启用项。
- 搜索在 description/name/triggers 上做小写包含匹配。
- 点击调用 `insertSkill()`，只更新现有 `draft`/textarea 模型，不发送。

```ts
function insertSkill(skill: Skill) {
  const instruction = `使用技能 ${skill.name}：${skill.description || ''}\n`
  draft.value = draft.value.trimEnd()
    ? `${draft.value.trimEnd()}\n${instruction}`
    : instruction
}
```

- [ ] **Step 3: 消除静默失败**

- `skills.list` 失败：`skillsError.value = studioErrorText(error)`，`console.error('[studio-copilot] skills.list failed', error)`。
- `chat.history` 失败：`historyError.value = studioErrorText(error)`，`console.error('[studio-copilot] chat.history failed', error)`，不执行 `messages.value = []`。
- 项目切换时增加请求序号；只有当前项目请求可以写 `messages`/`historyError`。
- 加载失败显示重试按钮，点击重新调用对应 load 函数。

- [ ] **Step 4: 增加六语言文案**

在 `studio.copilot` 下增加同 key：

- `skillsTitle`
- `skillsSearch`
- `skillsEmpty`
- `skillsLoadFailed`
- `skillsRetry`
- `skillsInsertHint`
- `historyLoadFailed`
- `historyRetry`

- [ ] **Step 5: 验证 Copilot 回归**

Run:

```bash
cd webui && npm run test:unit -- src/studio/components/StudioCopilotPanel.test.ts src/studio/copilot.spec.ts src/i18n/i18n.test.ts
```

Expected: 全部通过；本地创建分镜与 Chat 发送路径不回归。

---

### Task 4: 安全建立 Studio 资产到 Design 深链

**Files:**
- Modify: `webui/src/studio/components/StudioAssetLibrary.vue`
- Modify: `webui/src/views/DesignView.vue`
- Modify: `webui/src/design/store.ts`
- Create: `webui/src/design/media.ts`
- Modify: `webui/src/design/components/LayerNode.vue`
- Modify: `webui/src/design/export.ts`
- Create: `webui/src/design/media.spec.ts`
- Create: `webui/src/design/store.studio-link.spec.ts`
- Modify: 六语言 locale

**Interfaces:**
- Produces: `parseStudioAssetRef(value: string): { projectId: string; assetId: string } | null`。
- Produces: `resolveLayerMedia(imageUrl: string): Promise<string>`，非 `studio://` 原值返回；稳定引用鉴权 fetch 后返回 blob URL。
- Produces: `releaseLayerMedia(source: string): void`，仅 revoke 本模块创建的 blob URL。
- Produces: `useDesignStore.addStudioReference({ projectId, assetId, name, kind, width?, height? }): string`。

- [ ] **Step 1: 写 media 失败测试**

创建 `media.spec.ts`：

```ts
it('解析稳定 Studio 引用，不把 token 拼进引用', () => {
  expect(parseStudioAssetRef('studio://st_abc123/as_1')).toEqual({ projectId: 'st_abc123', assetId: 'as_1' })
  expect(parseStudioAssetRef('studio://st_abc123/as_1?token=secret')).toBeNull()
  expect(parseStudioAssetRef('https://example.invalid/a.png')).toBeNull()
})

it('鉴权 fetch 后返回 blob URL，并只撤销本模块创建的 URL', async () => {
  const createObjectURL = vi.fn(() => 'blob:studio-1')
  const revokeObjectURL = vi.fn()
  vi.stubGlobal('URL', { createObjectURL, revokeObjectURL })
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(new Blob(['image'], { type: 'image/png' }))))

  const resolved = await resolveLayerMedia('studio://st_abc123/as_1')
  expect(resolved).toBe('blob:studio-1')
  expect(fetch).toHaveBeenCalledWith('/api/studio/media/st_abc123/as_1', expect.objectContaining({ credentials: 'same-origin' }))
  releaseLayerMedia(resolved)
  expect(revokeObjectURL).toHaveBeenCalledWith('blob:studio-1')
})
```

Run: `cd webui && npm run test:unit -- src/design/media.spec.ts`

Expected: 模块不存在或函数未定义。

- [ ] **Step 2: 实现安全媒体解析**

`media.ts` 从 `webui/src/studio/api.ts` 引入 `authHeaders()`；请求使用 `credentials: 'same-origin'` 和 Bearer header，不得调用会把 token query 写入持久化引用的 `assetUrl()`。使用模块级 `Set<string>` 记录自己创建的 blob URL，`releaseLayerMedia()` 只 revoke Set 内 URL。组件卸载与 export 完成后必须释放。

- [ ] **Step 3: 写幂等图层失败测试**

在 `store.studio-link.spec.ts` 复用现有 design store mock 风格：

```ts
it('同一 Studio 资产重复打开只创建一个稳定 id 图层', async () => {
  const store = await bootDesign()
  const first = store.addStudioReference({ projectId: 'st_1', assetId: 'as_1', name: '镜头', kind: 'image' })
  const second = store.addStudioReference({ projectId: 'st_1', assetId: 'as_1', name: '镜头', kind: 'image' })
  expect(first).toBe('ref:studio:st_1:as_1')
  expect(second).toBe(first)
  expect(store.selection.value).toEqual([first])
  expect(store.crdt.allOps().filter(op => op.k === 'ins')).toHaveLength(1)
})
```

Run: `cd webui && npm run test:unit -- src/design/store.studio-link.spec.ts`

Expected: `addStudioReference` 不存在。

- [ ] **Step 4: 实现幂等引用图层**

- `addStudioReference()` 先按固定 id 查 `doc.layers`；存在则只更新 selection/presence。
- 图片：`kind='image'`、`imageUrl='studio://st_1/as_1'`、`name` 用真实资产名。
- 视频/音频/其他：`kind='rect'` 或 text 引用卡，`name` 和 text 含真实资产名/kind，不伪造缩略图。
- 不调用现有随机 id `addLayer()` 作为引用层主路径；提交真实 `ins` op。

- [ ] **Step 5: 渲染与导出接入解析**

- `LayerNode.vue` 增加 `resolvedImage`，watch `layer.imageUrl`，调用 `resolveLayerMedia()`；失败设置 `data-media-error` 与可见错误态。
- `export.ts` 在绘制 image 前 await `resolveLayerMedia()`，`finally` 释放解析出的 blob URL。
- `studio://` 字符串不直接交给 `<img src>` 或 canvas。

- [ ] **Step 6: Studio 入口与 Design query**

- `StudioAssetLibrary.vue` 每个真实资产增加按钮，点击：

```ts
router.push({ name: 'design', query: { project: projectId, asset: asset.id } })
```

- `DesignView.vue` 引入 `useRoute`；`store.open()` 后读取 `route.query.project/asset`，调用真实 Studio API 获取项目与资产，再 `store.addStudioReference()`。
- 成功后 `router.replace({ query: { ...route.query, project: undefined, asset: undefined } })`，避免刷新重复消费。
- 失败设置 `linkError` 并 `console.error`，不创建假图层。
- 六语言增加 `studio.assets.openInDesign` 与 `design.studioLink.*` 错误 key。

- [ ] **Step 7: 验证安全与回归**

Run:

```bash
cd webui && npm run test:unit -- src/design/media.spec.ts src/design/store.studio-link.spec.ts src/design/store.spec.ts src/design/export.spec.ts src/studio/components/StudioAssetLibrary.test.ts src/i18n/i18n.test.ts
```

Expected: 全部通过；搜索 `token=` 不得出现在新增 store 测试的持久化 layer/imageUrl 断言中。

---

### Task 5: 增加参数驱动的 2D 场务示意图

**Files:**
- Create: `webui/src/studio/stageMap.ts`
- Create: `webui/src/studio/stageMap.spec.ts`
- Modify: `webui/src/studio/components/StudioStagePanel.vue`
- Modify: 六语言 locale

**Interfaces:**
- Produces:

```ts
export interface StageMapProjection {
  subject: { x: number; y: number; facingAngle: number }
  camera: { x: number; y: number; label: string }
  keyLight: { x: number; y: number; label: string }
  blocking: Array<{ id: string; x: number; y: number; facingAngle: number; distanceM: number }>
}
export function projectStageMap(stage: StageParams): StageMapProjection
```

- Consumes: 现有 `StageParams`，不新增持久化字段。

- [ ] **Step 1: 写纯函数失败测试**

创建 `stageMap.spec.ts`：

```ts
it('把 blocking 位置和朝向投影到 2D 坐标', () => {
  const stage = defaultStage()
  stage.blocking = [{ actor: 'lead', position: 'right_third', facing: 'toward', distanceM: 2 }]
  const map = projectStageMap(stage)
  expect(map.blocking[0].x).toBeGreaterThan(map.subject.x)
  expect(map.blocking[0].facingAngle).toBe(0)
})

it('相机距离和主光方位变化会改变投影', () => {
  const stage = defaultStage()
  const near = projectStageMap({ ...stage, cameraDistanceM: 1, keyAzimuthDeg: -45 })
  const far = projectStageMap({ ...stage, cameraDistanceM: 4, keyAzimuthDeg: 45 })
  expect(near.camera).not.toEqual(far.camera)
  expect(near.keyLight).not.toEqual(far.keyLight)
})
```

Run: `cd webui && npm run test:unit -- src/studio/stageMap.spec.ts`

Expected: 模块不存在。

- [ ] **Step 2: 实现纯投影**

- 固定 0..1 归一化坐标；subject/blocking x 由 `left_third/center/right_third` 映射到 0.28/0.5/0.72。
- facing：`toward=0°`、`three_quarter=-45°`、`away=180°`。
- camera y 由 `cameraDistanceM` 归一化；camera x/y 叠加 yaw 的有限旋转。
- keyLight 以 subject 为圆心，按 azimuth 映射 x/y；elevation 影响离圆心距离。
- label 使用真实 `cameraHeightM`、`cameraDistanceM`、`focalLengthMm`、`apertureF`、`dof`、`cameraMove`。

- [ ] **Step 3: 在真实面板渲染 SVG**

在 `StudioStagePanel.vue` 增加：

```ts
const stageMap = computed(() => (stage.value ? projectStageMap(stage.value) : null))
```

SVG 只消费 `stageMap`；加标题与固定边界文案 `2D 俯视示意 · 非 3D viewport`。不引入 three.js，不读取 LibTV 静态素材。

- [ ] **Step 4: 六语言增加标注**

在 `studio.stage.map` 下增加 `title`、`boundary`、`camera`、`keyLight`、`blocking`、`empty`。

- [ ] **Step 5: 验证场务回归**

Run:

```bash
cd webui && npm run test:unit -- src/studio/stageMap.spec.ts src/studio/model.spec.ts src/studio/components/StudioStagePanel.test.ts src/i18n/i18n.test.ts
```

Expected: 全部通过；`compilePrompt` 与 `applyStageToShotPlan` 行为不变。

---

### Task 6: 真实浏览器验证与新的清洁全量门禁

**Files:**
- Modify: `webui/e2e/studio-selection.spec.ts` 或新增同夹具 spec
- Evidence: `artifacts/research/libtv-2026-11-24/`

**Interfaces:**
- Consumes: 既有真实隔离网关 Playwright fixture；`WEBUI_E2E_PORT=18877`、`CARGO_TARGET_DIR=/e/cargo-target-e2e`。
- Produces: 浏览器 trace/screenshot/log 与新的 clean full gate 日志。

- [ ] **Step 1: 增加真实浏览器用例**

覆盖：

1. `/control/studio` 打开工作流，键盘 Escape 关闭且焦点回触发按钮；点击 prompt 节点打开真实 Prompt inspector。
2. 打开 Copilot 技能区，点击技能只填草稿；`skills.list` 失败时 alert 可见。
3. 资产卡片点击 Design 深链，URL 含 `project`/`asset`；Design 出现真实引用层；刷新不重复建层。
4. 场务面板修改 blocking 位置后 SVG 节点坐标变化，页面有“非 3D viewport”边界文案。
5. 页面无 console error；网络失败用例单独断言可见错误。

- [ ] **Step 2: 运行隔离 e2e**

Run:

```bash
cd webui
WEBUI_E2E_WORKERS=1 WEBUI_E2E_PORT=18877 \
  npx playwright test e2e/studio-selection.spec.ts --project=chromium \
  > ../artifacts/research/libtv-2026-11-24/studio-e2e.log 2>&1
code=$?
printf 'STUDIO_E2E_EXIT=%s\n' "$code" >> ../artifacts/research/libtv-2026-11-24/studio-e2e.log
exit "$code"
```

Expected: 0 failed，直接退出码 0；截图/trace 证明真实 DOM 与交互，不以静态原型替代。

- [ ] **Step 3: 运行 WebUI 全量回归**

Run:

```bash
cd webui
npm run test:unit > ../artifacts/research/libtv-2026-11-24/webui-unit.log 2>&1
code=$?
printf 'WEBUI_UNIT_EXIT=%s\n' "$code" >> ../artifacts/research/libtv-2026-11-24/webui-unit.log
exit "$code"
```

随后运行 `npm run build`，保存直接退出码。

- [ ] **Step 4: 运行 Python Studio 回归**

Run:

```bash
cd pyengine
python -m pytest tests/test_gateway/test_studio.py tests/test_gateway/test_studio_assembly.py -q \
  > ../artifacts/research/libtv-2026-11-24/studio-python.log 2>&1
code=$?
printf 'STUDIO_PYTHON_EXIT=%s\n' "$code" >> ../artifacts/research/libtv-2026-11-24/studio-python.log
exit "$code"
```

- [ ] **Step 5: 代码审查**

按标准轴与规格轴分别检查本增量 diff；重点核查：

- CRDT 是否含 token-bearing URL；
- 恢复是否误伤普通 `load()`；
- 是否新增假工作流执行或假 3D；
- 是否改变旧路由/assembly/continuity 行为；
- 六语言是否同 key；
- 用户触发失败是否可见。

发现问题先写失败测试，再最小修复。

- [ ] **Step 6: 运行新的清洁全量门禁**

确认没有编辑任务后运行：

```bash
CARGO_TARGET_DIR=/e/cargo-target-full bash scripts/verify.sh --clean --all \
  > artifacts/research/libtv-2026-11-24/verify-all.log 2>&1
code=$?
printf 'VERIFY_EXIT=%s\n' "$code" >> artifacts/research/libtv-2026-11-24/verify-all.log
exit "$code"
```

Expected: `FAILED=0`、`UNVERIFIED=0`、`NOT_RUN=0`、直接 `VERIFY_EXIT=0`；任何 `[SKIP]` 单独列出且不得表述为通过。

- [ ] **Step 7: 交付证据**

只做只读检查：目标文件存在且非空、e2e 日志退出码、full gate 结论、`git status --short` 中本增量文件清单。将实际结果与“未实现边界（3DBOX）”写入最终交付说明，不 commit。

---

## Self-Review

- 规格 §4.1 对应 Task 1；§4.2 对应 Task 2；§4.3 对应 Task 3；§4.4 对应 Task 4；§4.5 对应 Task 5；§6 全局验收对应 Task 6。
- 所有新增函数均在前置任务定义签名；任务间不依赖隐式命名。
- 恢复函数若实际注册上下文为运行中的 event loop，必须使用现有 lifespan，不得嵌套 `asyncio.run`；这是实现前的强制上下文检查，不是可忽略的占位。
- 用户“立即执行、不 commit、不清理工作树”约束覆盖通用计划中的 commit/worktree 步骤。
