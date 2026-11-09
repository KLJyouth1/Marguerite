import { defineConfig, devices } from '@playwright/test'
import { fileURLToPath } from 'node:url'
import { bootOrchestraSeenStorage } from './e2e/bootSeen'

const chromiumExecutablePath = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH || undefined
const baseURL = process.env.OPENSQUILLA_WEBUI_BASE_URL || 'http://127.0.0.1:18791'
const managedServer = process.env.OPENSQUILLA_PLAYWRIGHT_MANAGE_WEBUI || ''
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
        ...(chromiumExecutablePath
          ? { launchOptions: { executablePath: chromiumExecutablePath } }
          : {}),
      },
      testMatch: /fold-live-turn\.spec\.ts/,
    },
  ],
})
