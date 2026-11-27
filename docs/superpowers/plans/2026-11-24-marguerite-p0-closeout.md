# Marguerite P0 收尾实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 闭环三工作台 P0：修复共享页归属契约，判定并修复 composer 金标，取得新鲜 e2e 与 `--clean --all` 全绿证据。

**Architecture:** 保持现有外壳、路由与 Agent 强度轴不变，只修导航契约与布局证据；P0 验证使用隔离 target/端口，按“先红后绿、整文件 e2e、全量清洁门禁”推进，不覆盖 P1+ 的 Canvas、Agent Dock 与知识层。

**Tech Stack:** Vue 3、Pinia、Vue Router、Vitest、Playwright、Bash、Python 3.14、Rust workspace。

**Spec:** `docs/superpowers/specs/2026-11-24-marguerite-improvement-design.md`

## Global Constraints

- 不 commit；不执行 `git checkout / restore / stash / reset / clean`。
- 只修改本计划点名文件；工作树现有约 1776 项未提交改动必须保留。
- 旧路由、旧页面、旧能力不删除；三模式只改变入口与组织。
- 工作台模式不得改写 `activeMode` 的 3×3 Agent 强度。
- 不改变主题令牌、品牌资产、回环监听或网关端口策略。
- e2e 使用 `WEBUI_E2E_WORKERS=1`、`WEBUI_E2E_PORT=18877`、`CARGO_TARGET_DIR=/e/cargo-target-e2e`。
- 全量门禁使用 `CARGO_TARGET_DIR=/e/cargo-target-full` 与 `bash scripts/verify.sh --clean --all`。
- 退出码直接采集；禁止用管道尾部状态替代。
- `[SKIP]` 永远不算通过；测试断言只能收紧，不能放宽。
- 原始证据写入本机 `artifacts/research/`；该目录被忽略、不随仓库发布，发布文档只记录命令与读数。原计划中的 `artifacts/research/` 路径未实际创建，执行证据以 `artifacts/research/` 下的同名日志为准。

---

### Task 1: 冻结基线并记录新鲜前端证据

**Files:**
- Read: `AGENTS.md`
- Read: `docs/agents/02-build-and-test.md`
- Read: `docs/agents/03-invariants.md`
- Read: `docs/agents/04-gotchas.md`
- Read: `docs/agents/08-kickoff-contract.md`
- Create/overwrite: `artifacts/research/p0-git-status-2026-11-24.txt`
- Create/overwrite: `artifacts/research/p0-diff-stat-2026-11-24.txt`
- Create/overwrite: `artifacts/research/p0-target-mtimes-2026-11-24.txt`
- Create/overwrite: `artifacts/research/p0-typecheck-2026-11-24.log`
- Create/overwrite: `artifacts/research/p0-unit-2026-11-24.log`
- Create/overwrite: `artifacts/research/p0-build-2026-11-24.log`

**Interfaces:**
- Consumes: 当前工作树。
- Produces: 后续归因用的状态、mtime、typecheck/unit/build 退出码。

- [x] **Step 1: 记录工作树与关键文件指纹**

```bash
git status --porcelain > artifacts/research/p0-git-status-2026-11-24.txt
git diff --stat > artifacts/research/p0-diff-stat-2026-11-24.txt
stat -c '%y %n' webui/src/stores/workspaceMode.ts webui/src/stores/workspaceMode.test.ts webui/src/components/workspace/WorkspaceModeSwitcher.vue webui/src/App.vue webui/src/components/chat/ChatComposer.vue webui/e2e/floating-composer.spec.ts > artifacts/research/p0-target-mtimes-2026-11-24.txt
```

- [x] **Step 2: 运行 typecheck**

```bash
cd webui
npm run typecheck > ../artifacts/research/p0-typecheck-2026-11-24.log 2>&1
code=$?
printf 'TYPECHECK_EXIT=%s\n' "$code"
exit "$code"
```

Expected: `TYPECHECK_EXIT=0`。

- [x] **Step 3: 运行全量单测**

```bash
cd webui
npm run test:unit > ../artifacts/research/p0-unit-2026-11-24.log 2>&1
code=$?
printf 'UNIT_EXIT=%s\n' "$code"
exit "$code"
```

Expected: `UNIT_EXIT=0`，日志含 Vitest 测试文件与用例计数。

- [x] **Step 4: 构建生产产物**

```bash
cd webui
npm run build > ../artifacts/research/p0-build-2026-11-24.log 2>&1
code=$?
printf 'BUILD_EXIT=%s\n' "$code"
exit "$code"
```

Expected: `BUILD_EXIT=0`，`webui/dist` 被重新生成。

---

### Task 2: 修复共享页归属矛盾（先红后绿）

**Files:**
- Modify: `webui/src/stores/workspaceMode.ts:38-98,122-133,172-174`
- Modify: `webui/src/stores/workspaceMode.test.ts:16-67`
- Test: `webui/src/stores/workspaceMode.test.ts`

**Interfaces:**
- Consumes: `WorkspaceModeId`、`WORKSPACE_MODES`、`useWorkspaceModeStore`。
- Produces: `ownsPath(path, id?)` 对共享页返回 `false`，对非本模式前缀返回 `false`；`workspaceModeForPath()` 对共享页继续返回 `null`。

- [x] **Step 1: 添加失败测试**

在 `describe('workspace modes', ...)` 内、`falls back` 测试前加入：

```ts
it('never treats shared surfaces as owned by a workbench', () => {
  const store = useWorkspaceModeStore()
  const shared = [
    '/chat',
    '/artifacts',
    '/market',
    '/capabilities-hub',
    '/settings',
    '/account',
  ]
  for (const id of ['megvideo', 'work', 'code'] as const) {
    for (const path of shared) {
      expect(store.ownsPath(path, id), `${id} must not own ${path}`).toBe(false)
    }
  }
})

it('matches owned route prefixes on segment boundaries', () => {
  const store = useWorkspaceModeStore()
  expect(store.ownsPath('/task', 'work')).toBe(true)
  expect(store.ownsPath('/task/123', 'work')).toBe(true)
  expect(store.ownsPath('/task-archive', 'work')).toBe(false)
  expect(store.ownsPath('/editor', 'code')).toBe(true)
  expect(store.ownsPath('/editor-old', 'code')).toBe(false)
})
```

- [x] **Step 2: 运行测试确认红**

```bash
cd webui
npm run test:unit -- src/stores/workspaceMode.test.ts > ../artifacts/research/p0-workspace-mode-red-2026-11-24.log 2>&1
code=$?
printf 'WORKSPACE_MODE_RED_EXIT=%s\n' "$code"
exit "$code"
```

Expected: exit 1；失败明确指出共享页或 `/task-archive` / `/editor-old` 被错误拥有。

- [x] **Step 3: 收敛共享路由与路径匹配实现**

将 Work 的 `ownedPrefixes` 改为：

```ts
ownedPrefixes: ['/task', '/sessions', '/skills', '/cron', '/knowledge'],
```

将 Code 的 `ownedPrefixes` 改为：

```ts
ownedPrefixes: [
  '/editor',
  '/terminal',
  '/browser-cockpit',
  '/computer-use',
  '/mcp',
  '/tools',
  '/plugins',
  '/harness',
],
```

在 `STORAGE_KEY` 后加入：

```ts
const SHARED_ROUTE_PREFIXES = [
  '/chat',
  '/artifacts',
  '/market',
  '/capabilities-hub',
  '/settings',
  '/account',
]

function matchesRoutePrefix(path: string, prefix: string): boolean {
  return path === prefix || path.startsWith(`${prefix}/`)
}
```

将 `workspaceModeForPath()` 改为：

```ts
export function workspaceModeForPath(path: string): WorkspaceModeId | null {
  if (SHARED_ROUTE_PREFIXES.some(prefix => matchesRoutePrefix(path, prefix))) return null
  const code = WORKSPACE_MODES[2].ownedPrefixes
  const megvideo = WORKSPACE_MODES[0].ownedPrefixes
  const work = WORKSPACE_MODES[1].ownedPrefixes
  if (code.some(prefix => matchesRoutePrefix(path, prefix))) return 'code'
  if (megvideo.some(prefix => matchesRoutePrefix(path, prefix))) return 'megvideo'
  if (work.some(prefix => matchesRoutePrefix(path, prefix))) return 'work'
  return null
}
```

将 `ownsPath()` 改为：

```ts
function ownsPath(path: string, id: WorkspaceModeId = mode.value): boolean {
  if (SHARED_ROUTE_PREFIXES.some(prefix => matchesRoutePrefix(path, prefix))) return false
  return workspaceModeDef(id).ownedPrefixes.some(prefix => matchesRoutePrefix(path, prefix))
}
```

- [x] **Step 4: 运行测试确认绿**

```bash
cd webui
npm run test:unit -- src/stores/workspaceMode.test.ts > ../artifacts/research/p0-workspace-mode-green-2026-11-24.log 2>&1
code=$?
printf 'WORKSPACE_MODE_GREEN_EXIT=%s\n' "$code"
exit "$code"
```

Expected: exit 0；8 条测试全部通过。

- [x] **Step 5: 复核切换器无需额外改动**

确认 `WorkspaceModeSwitcher.vue` 仍使用：

```ts
if (!store.ownsPath(route.path, id)) {
  const target = WORKSPACE_MODES.find(mode => mode.id === id)
  if (target) void router.push(target.defaultRoute)
}
```

Expected: 共享页现在返回 `false`，因此切换模式会导航；点击当前模式仍由前置 `if (current.value === id) return` 保持 no-op。

---

### Task 3: 用真实隔离网关判定 composer A/B

**Files:**
- Read: `webui/e2e/floating-composer.spec.ts:236-305`
- Read: `webui/src/components/chat/ChatComposer.vue:36-60,1744-1795`
- Read: `webui/src/views/ChatView.vue` 中 composer dock 与 thread 布局相关段
- Create/overwrite: `artifacts/research/verify-e2e-shell4.log`
- Create/overwrite: `artifacts/research/p0-floating-composer-decision-2026-11-24.md`

**Interfaces:**
- Consumes: 新鲜 `webui/dist`、当前 core 源码、隔离 e2e target。
- Produces: `threadHeight` 的 confirmed 读数与 A/B 结论。

- [x] **Step 1: 运行完整确定性 e2e 启动链**

```bash
WEBUI_E2E_WORKERS=1 \
CARGO_TARGET_DIR=/e/cargo-target-e2e \
bash scripts/verify.sh --e2e \
  > artifacts/research/verify-e2e-shell4.log 2>&1
code=$?
printf 'E2E_EXIT=%s\n' "$code" >> artifacts/research/verify-e2e-shell4.log
exit "$code"
```

Expected: 记录真实 `SUMMARY`、失败用例与 exit code；若 `floating-composer` 失败，读取 `Expected/Received` 几何值。

- [x] **Step 2: 采集 composer 子元素几何并做单变量 A/B**

在目标 spec 中临时记录 `composerHeight`、`threadHeight`、`.chat-input-actions--left` 与 `.chat-delivery-squad` 的几何；仅在运行时隐藏 `.chat-delivery-squad`，再次读取相同几何，然后恢复按钮。A/B 通过 Task 3 Step 1 的 `verify.sh --e2e` 隔离网关执行，不依赖仓库外诊断脚本；日志写入本机临时目录。

Expected: 隐藏按钮后三档 composer 从 266 降至 230；1440 档 thread 从 513 回到 549。若不一致，继续归因，不得修改金标。

- [x] **Step 3: 修复工具簇换行，保留交付团功能**

修改 `webui/src/components/chat/ChatComposer.vue` 的 `.chat-delivery-squad`：固定 `width: 30px`、`height: 30px`、`padding: 0`、`justify-content: center`；给文字节点加 `.chat-delivery-squad__label`，仅隐藏该节点，不得使用会匹配 `Icon` 根 `span.icon` 的宽泛选择器。保留现有 `aria-label`、`title`、点击行为与激活态，删除仅用于移动端的重复紧凑样式。

- [x] **Step 4: 收紧布局回归断言并清理诊断**

修改 `webui/e2e/floating-composer.spec.ts`：移除临时几何日志与运行时隐藏实验；保留展开 549、收起 683，并新增：

```ts
const deliverySquadBox = await page.getByTestId('chat-delivery-squad').boundingBox()
expect(deliverySquadBox?.width, '交付团快捷键不得撑宽工具条').toBeCloseTo(30, 0)
await expect(page.getByTestId('chat-delivery-squad').locator('.icon').first()).toBeVisible()
await expect(page.getByTestId('chat-delivery-squad').locator('.chat-delivery-squad__label')).toBeHidden()
```

继续保留 thread 增量等于 composer 让出高度、dock 零缝隙、列宽/列左不变等断言。先在旧选择器下运行并确认图标断言为 `Received: hidden`，再改文字专属选择器复跑。

- [x] **Step 5: 重建 WebUI 并整文件复跑 floating composer**

构建与整文件复跑统一使用 Task 3 Step 7 的隔离网关命令；先运行 `npm run build`，再执行该文件 6 条用例。Expected: 6 passed，`FLOATING_E2E_EXIT=0`。

- [x] **Step 6: 写入决策记录**

决策记录必须包含 A/B 前后几何、隐藏按钮的单变量结果、30px 图标修复、549/683 金标保留理由，以及目标 spec 与完整 e2e 日志路径。不得再把 `auto_1m` 条件渲染当作 36px 回归的单一归因。

- [x] **Step 7: 整文件复跑 floating composer**

```bash
cd webui
OPENSQUILLA_WEBUI_BASE_URL=http://127.0.0.1:18877 \
MARGUERITE_E2E_HOME=<verify.sh 本次创建的隔离 home> \
npx playwright test e2e/floating-composer.spec.ts --retries=0 --workers=1 \
  > ../artifacts/research/p0-floating-composer-final-2026-11-24.log 2>&1
code=$?
printf 'FLOATING_E2E_EXIT=%s\n' "$code"
exit "$code"
```

Expected: 6 passed；若无法复用隔离 home，则直接重跑 Task 3 Step 1 并在完整 e2e 日志中确认该文件全绿，不绕过网关启动链。

---

### Task 4: 复跑完整 WebUI e2e 门禁

**Files:**
- Create/overwrite: `artifacts/research/verify-e2e-shell4.log`

**Interfaces:**
- Consumes: Task 2 的导航契约、Task 3 的布局修复、新鲜 dist 与 core。
- Produces: `PASS >= 98`、`FAILED=0`、`SKIPPED<=2`、`E2E_EXIT=0`。

- [x] **Step 1: 运行单 worker 隔离 e2e**

```bash
WEBUI_E2E_WORKERS=1 \
CARGO_TARGET_DIR=/e/cargo-target-e2e \
bash scripts/verify.sh --e2e \
  > artifacts/research/verify-e2e-shell4.log 2>&1
code=$?
printf 'E2E_EXIT=%s\n' "$code" >> artifacts/research/verify-e2e-shell4.log
exit "$code"
```

- [x] **Step 2: 核对三态汇总**

Expected: `SUMMARY PASS >= 98`、`FAILED=0`、`SKIPPED<=2`、`E2E_EXIT=0`；`floating-composer.spec.ts` 全部通过。

- [x] **Step 3: 若失败，按三分类归因**

真回归：修源码并补复发测试；量具问题：证明判据失真并用已知违规夹具验证；环境问题：修启动链/依赖后重跑。未归因不得改断言。

---

### Task 5: 运行全量清洁门禁

**Files:**
- Create/overwrite: `artifacts/research/verify-all-2026-11-24-final-rerun-3.log`
- Modify only if the guard is proven wrong: `scripts/check-hardcoded-values.py`
- Modify only to prune proven stale entries: `scripts/hardcoded-baseline.json`
- Read: `scripts/verify.sh`
- Read: `scripts/gate-facts.json`

**Interfaces:**
- Consumes: 当前完整工作树、隔离 `/e/cargo-target-full`。
- Produces: 每条 `[PASS]`、`FAILED=0`、`VERIFY_EXIT=0` 的全量证据。

- [x] **Step 1: 确认没有另一份 verify/e2e 在运行**

检查 Task 3/4 已结束，且端口 18877 无本次遗留监听。不要按镜像名杀 `marguerite-gui` / `marguerite-core`。

- [x] **Step 2: 运行清洁全量门禁**

```bash
CARGO_TARGET_DIR=/e/cargo-target-full \
bash scripts/verify.sh --clean --all \
  > artifacts/research/verify-all-2026-11-24-final-rerun-3.log 2>&1
code=$?
printf 'VERIFY_EXIT=%s\n' "$code" >> artifacts/research/verify-all-2026-11-24-final-rerun-3.log
exit "$code"
```

Expected: `VERIFY_EXIT=0`，无 `[FAIL]`，无 `[SKIP]` 被计作通过。

- [x] **Step 3: 失败归因并修复**

读取首个失败检查及其上下文；区分真回归、量具问题、环境问题。修改后重跑受影响的隔离检查，再重新执行本任务完整命令；不得只跑 `--fast` 后声称全量通过。

---

### Task 6: 对账文档、基线与交付证据

**Files:**
- Modify if test count changes: `README.md`
- Modify if test count changes: `README.zh-Hans.md`
- Modify: `docs/prd/2026-11-23-workspace-shell-three-modes.md` 的 P0 验收段
- Read: `scripts/check-test-baselines.py`

**Interfaces:**
- Consumes: Task 1–5 的实测日志与退出码。
- Produces: PRD/README/代码一致的交付记录。

- [x] **Step 1: 检查测试数量是否变化**

若新增/删除测试，运行：

```bash
C:/Python314/python.exe scripts/check-test-baselines.py --axis webui --webui-log artifacts/research/p0-unit-final-2026-11-24.log
```

根据脚本输出的精确计数同步 `README.md` 与 `README.zh-Hans.md`，再重跑同一命令直到 exit 0。

- [x] **Step 2: 更新三模式 PRD 的 P0 验收段**

追加：

```markdown
### 2026-11-24 P0 收尾复验

- 命令：`npm run typecheck`、`npm run test:unit`、`npm run build`，均 exit 0
- 共享页归属回归：先红后绿，目标测试 8/8
- composer A/B：隐藏按钮后 composer 266→230、1440 档 thread 513→549；保留 549/683 金标
- composer 整文件 e2e：6 passed，exit 0
- 完整隔离 e2e：PASS 102 / FAILED 0 / UNVERIFIED 0 / SKIPPED 2，exit 0
- 全量第三轮：`bash scripts/verify.sh --clean --all`，PASS 65 / FAILED 0 / UNVERIFIED 0 / NOT_RUN 0 / VERIFY_EXIT 0；文档回填后以最终一次同命令结果为准
- 原始日志：仅存本机 `artifacts/research/`，不随仓库发布
- 未验证项：逐项列出只做静态核验或未运行的路径；没有时写“无”
```

- [x] **Step 3: 运行文档与基线门禁**

```bash
C:/Python314/python.exe scripts/check-test-baselines.py --axis webui --webui-log artifacts/research/p0-unit-final-2026-11-24.log
bash scripts/verify.sh --governance > artifacts/research/p0-governance-final-2026-11-24.log 2>&1
code=$?
printf 'GOVERNANCE_EXIT=%s\n' "$code"
exit "$code"
```

Expected: 两条命令均 exit 0；治理检查只作为文档/守卫补充证据，不替代 Task 5。

- [x] **Step 4: 最终 diff 复核**

```bash
git status --short
git diff -- webui/src/stores/workspaceMode.ts webui/src/stores/workspaceMode.test.ts webui/e2e/floating-composer.spec.ts docs/prd/2026-11-23-workspace-shell-three-modes.md README.md README.zh-Hans.md
```

Expected: 只包含本计划授权修改；不 commit，不清理其他未提交文件。

---

## 完成定义

只有以下全部满足才可报告 P0 完成：

- 共享页归属测试先红后绿，切换器行为符合契约。
- `floating-composer.spec.ts` 整文件 6/6 通过。
- e2e `PASS >= 98`、`FAILED=0`、`SKIPPED<=2`、exit 0。
- `verify.sh --clean --all` 每条 `[PASS]`、`FAILED=0`、exit 0。
- PRD、README 基线、日志与实际修改一致。
- 工作树未提交状态保留，未执行任何禁止的清理/回退命令。
