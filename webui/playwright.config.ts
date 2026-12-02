import { defineConfig, devices } from '@playwright/test'
import { fileURLToPath } from 'node:url'
import { bootOrchestraSeenStorage } from './e2e/bootSeen'
import { P0_GATEWAY_PORT, P0_MIN_PASS } from './e2e/gate-contract'

const chromiumExecutablePath = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH || undefined
// P0-0 约定：e2e 自起的隔离网关默认落 `18877`（`WEBUI_E2E_PORT` 可覆盖），与
// `scripts/verify.sh` 的 `check_webui_e2e` 同一端口族 —— 避开用户自己的 `18790`
// 常驻网关与开发用 `18791`。显式给了 `OPENSQUILLA_WEBUI_BASE_URL` 时以它为准。
const e2eGatewayPort = Number(process.env.WEBUI_E2E_PORT) || P0_GATEWAY_PORT
const baseURL =
  process.env.OPENSQUILLA_WEBUI_BASE_URL || `http://127.0.0.1:${e2eGatewayPort}`
const managedServer = process.env.OPENSQUILLA_PLAYWRIGHT_MANAGE_WEBUI || ''
// P0-0 棘轮守卫：谁把 `WEBUI_E2E_BASELINE` 传到配置层，都不许低于承诺下限 ——
// 棘轮只许收紧（现行基线在 scripts/verify.sh，当前 111）。
const baselineFromEnv = process.env.WEBUI_E2E_BASELINE
if (baselineFromEnv !== undefined && Number(baselineFromEnv) < P0_MIN_PASS) {
  throw new Error(
    `WEBUI_E2E_BASELINE=${baselineFromEnv} 低于 P0-0 承诺下限 ${P0_MIN_PASS}：棘轮只许收紧`,
  )
}
const repoRoot = fileURLToPath(new URL('..', import.meta.url))
const parsedBaseURL = new URL(baseURL)
const gatewayPort = Number(
  parsedBaseURL.port || (parsedBaseURL.protocol === 'https:' ? 443 : 80),
)
if (!Number.isInteger(gatewayPort) || gatewayPort < 1 || gatewayPort > 65_535) {
  throw new Error(`Invalid OPENSQUILLA_WEBUI_BASE_URL port: ${baseURL}`)
}
const webServer = managedServer === 'gateway'
  ? {
      command: `uv run opensquilla gateway run --bind 127.0.0.1 --port ${gatewayPort}`,
      cwd: repoRoot,
      url: `${baseURL.replace(/\/$/, '')}/control/`,
      reuseExistingServer: false,
      timeout: 120_000,
    }
  : managedServer === '1'
    ? {
        command: `npm run dev -- --host 127.0.0.1 --port ${gatewayPort} --strictPort`,
        url: `${baseURL.replace(/\/$/, '')}/control/`,
        reuseExistingServer: false,
        timeout: 120_000,
      }
    : undefined

// Every Playwright test gets a brand-new browser context, so without this seed
// the first-run boot orchestra (a full-screen `aria-modal` overlay held for at
// least 10 s — `src/components/boot/bootSequence.ts`) would mount in *every*
// spec and swallow clicks until its floor expires. Seed the same "already seen"
// flag a real launch writes after its first run. A spec that wants to exercise
// the boot sequence can still override `storageState` for its own context.
const bootOrchestraSeen = bootOrchestraSeenStorage(parsedBaseURL.origin)

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  // One local retry targets **infrastructure jitter**, not weak assertions: the
  // observed failures in the full gate (`scripts/verify.sh --all`, 28 checks in
  // parallel) are all `browser.newContext: Test ended` / `Test timeout … while
  // setting up "context"` — Chromium building a context on a loaded machine,
  // never an assertion mismatch. A genuinely wrong assertion stays red after the
  // retry (it fails twice and the run still exits non-zero); nothing here
  // relaxes or skips a check. CI keeps 2 retries on a single worker.
  retries: process.env.CI ? 2 : 1,
  workers: process.env.CI ? 1 : undefined,
  // e2e assertions themselves are fast (a click, a poll for a row); this budget
  // is head-room for the browser context / first frame / page setup, which is
  // what the 30 s default actually ran out of under gate load. The assertion
  // ceiling stays tight at 10 s below, so a slow assertion is still caught.
  timeout: 60_000,
  expect: { timeout: 10_000 },
  reporter: [['./e2e/three-state-reporter.mjs']],
  use: {
    baseURL,
    // 夹具语言必须钉死：不钉会跟随宿主/网关（中文 Windows 下是 zh，CI 下是 en），
    // 同一套断言在两种语言间随机红 —— 2026-11-09 全量实测 fail 数在 zh/en 间来回翻转。
    // 这里钉 **en-US**：全套 e2e 的交互定位器绝大多数以英文可访问名为准
    // （`Delete session` / `Stroke` / 主题菜单项等），钉 zh 会把十余条断言一起推翻；
    // 语言耦合的少数断言（pet.spec.ts 的皮肤名/属性行）改为中英双匹配，
    // 两种语言下都成立，而不是把断言放宽成「存在任意文本」。
    locale: 'en-US',
    storageState: bootOrchestraSeen,
    trace: 'on-first-retry',
    screenshot: 'only-on-failure',
  },
  webServer,
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        // devices['Desktop Chrome'] 自带 locale: 'en-US'，会覆盖上面的顶层 use，
        // 所以每个 project 里显式再钉一次（含 fold-on 项目）。
        locale: 'en-US',
        ...(chromiumExecutablePath
          ? { launchOptions: { executablePath: chromiumExecutablePath } }
          : {}),
      },
      // The fold-authoritative spec pins its flag explicitly and runs in the
      // dedicated project below. The ordinary project excludes that live-only
      // proof; production itself defaults to the fold unless explicitly set OFF.
      testIgnore: /fold-live-turn\.spec\.ts/,
    },
    {
      // Fold-authoritative proof: drive the live-stream paths with the fold authoritative
      // (opensquilla.chat.foldLiveTurn=1, set per-page in the spec). The spec
      // attaches the `[live-turn parity]` hard-fail, so this project is the
      // deterministic proof the ON path renders byte-faithfully to legacy.
      name: 'chromium-fold-on',
      use: {
        ...devices['Desktop Chrome'],
        locale: 'en-US',
        ...(chromiumExecutablePath
          ? { launchOptions: { executablePath: chromiumExecutablePath } }
          : {}),
      },
      testMatch: /fold-live-turn\.spec\.ts/,
    },
  ],
})
