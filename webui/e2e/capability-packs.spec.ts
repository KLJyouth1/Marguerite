import { expect, test } from '@playwright/test'
import { execFileSync, spawn } from 'node:child_process'
import {
  createWriteStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  statSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const CONTROL_URL = '/control/'
const SESSION_KEY = 'agent:main:webchat:e2epacks'
const repoRoot = fileURLToPath(new URL('../..', import.meta.url))
const baseUrl = process.env.OPENSQUILLA_WEBUI_BASE_URL || 'http://127.0.0.1:18791'
const gatewayPort = Number(new URL(baseUrl).port)
const evidenceRoot = mkdtempSync(join(tmpdir(), 'marguerite-packs-e2e-'))
const dataDir = join(evidenceRoot, 'data')
const gatewayLog = join(evidenceRoot, 'gateway.log')
const inputAudio = join(evidenceRoot, 'tone-60s.mp3')
let gateway: ReturnType<typeof spawn> | null = null

function gatewayDiagnostics(): string {
  try {
    return readFileSync(gatewayLog, 'utf8').slice(-4000)
  } catch {
    return '(网关日志尚不可用)'
  }
}

async function stopGateway(): Promise<void> {
  if (!gateway) return
  const child = gateway
  gateway = null
  child.kill()
  await new Promise(resolve => setTimeout(resolve, 200))
}

async function waitForGateway(): Promise<void> {
  for (let attempt = 0; attempt < 300; attempt += 1) {
    if (gateway?.exitCode !== null && gateway?.exitCode !== undefined) {
      throw new Error(`隔离网关提前退出（code=${gateway.exitCode}）：${gatewayDiagnostics()}`)
    }
    try {
      const response = await fetch(`http://127.0.0.1:${gatewayPort}/api/health`)
      if (response.ok) return
    } catch {
      // 启动窗口内继续等待；最终失败会带网关日志，不用 mock 顶替。
    }
    await new Promise(resolve => setTimeout(resolve, 100))
  }
  throw new Error(`隔离网关 30s 内未就绪：${gatewayDiagnostics()}`)
}

test.beforeAll(async () => {
  // 本地生成 60s 音频；无需外网、付费服务或模型 API。
  execFileSync('ffmpeg', [
    '-nostdin', '-y', '-f', 'lavfi', '-i', 'sine=frequency=440:duration=60',
    '-c:a', 'libmp3lame', inputAudio,
  ], { stdio: 'pipe' })

  const binary = process.env.MARGUERITE_CORE_BIN
  if (!binary) {
    throw new Error('未能取得：MARGUERITE_CORE_BIN 未设置，无法启动含 packs.execute 的隔离网关')
  }
  if (!existsSync(binary)) {
    throw new Error(`未能取得：隔离网关二进制不存在：${binary}`)
  }
  if (!Number.isInteger(gatewayPort) || gatewayPort < 1) {
    throw new Error(`未能取得：OPENSQUILLA_WEBUI_BASE_URL 端口无效：${baseUrl}`)
  }
  mkdirSync(dataDir, { recursive: true })
  mkdirSync(join(evidenceRoot, 'config'), { recursive: true })
  mkdirSync(join(dataDir, 'pyengine-home'), { recursive: true })
  mkdirSync(join(dataDir, 'pyengine-state'), { recursive: true })
  const log = createWriteStream(gatewayLog, { flags: 'a' })
  gateway = spawn(binary, ['gateway', '--port', String(gatewayPort)], {
    cwd: evidenceRoot,
    env: {
      ...process.env,
      MARGUERITE_API_KEY: 'pack-e2e-not-a-real-secret',
      DEEPSEEK_API_KEY: '',
      OPENAI_API_KEY: '',
      ANTHROPIC_API_KEY: '',
      OPENROUTER_API_KEY: '',
      OPENSQUILLA_API_KEY: '',
      MARGUERITE_BASE_URL: 'http://127.0.0.1:1',
      MARGUERITE_NETWORK_RECOVERY_MAX_WAIT_MS: '0',
      MARGUERITE_NETWORK_RECOVERY_MAX_ATTEMPTS: '0',
      MARGUERITE_CONFIG_DIR: join(evidenceRoot, 'config'),
      MARGUERITE_DATA_DIR: dataDir,
      MARGUERITE_TURN_CHECKPOINT_DB: join(evidenceRoot, 'turn-checkpoints.db'),
      MARGUERITE_PYENGINE_SRC: join(evidenceRoot, 'no-python-sidecar'),
      MARGUERITE_SIDECAR_LOG_DIR: join(evidenceRoot, 'sidecar-logs'),
      OPENSQUILLA_HOME: join(dataDir, 'pyengine-home'),
      OPENSQUILLA_STATE_DIR: join(dataDir, 'pyengine-state'),
      HOME: join(evidenceRoot, 'home'),
      USERPROFILE: join(evidenceRoot, 'home'),
      LOCALAPPDATA: join(evidenceRoot, 'home', 'AppData', 'Local'),
      APPDATA: join(evidenceRoot, 'home', 'AppData', 'Roaming'),
      MARGUERITE_PACK_RUNNER: resolve(repoRoot, 'scripts/packs/run_pack.py'),
      MARGUERITE_WEBUI_DIST: resolve(repoRoot, 'webui/dist'),
      HTTP_PROXY: '',
      HTTPS_PROXY: '',
      ALL_PROXY: '',
      NO_PROXY: '127.0.0.1,localhost',
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  gateway.stdout?.pipe(log)
  gateway.stderr?.pipe(log)
  try {
    await waitForGateway()
  } catch (error) {
    await stopGateway()
    throw error
  }
})

test.afterAll(async () => {
  await stopGateway()
})

test.describe('capability packs inside the conversation', () => {
  test('"cut this audio to 30 seconds" selects, runs and previews in-chat', async ({ page }) => {
    const token = readFileSync(join(dataDir, 'gateway-token'), 'utf8').trim()
    await page.addInitScript(value => {
      sessionStorage.setItem('marguerite.wsToken', value)
    }, token)

    let packRequestId = ''
    let packResponse: any = null
    page.on('websocket', ws => {
      ws.on('framesent', frame => {
        try {
          const data = JSON.parse(String(frame.payload))
          if (data.method === 'packs.execute') packRequestId = String(data.id || '')
        } catch {
          // 非 JSON 帧与本用例无关。
        }
      })
      ws.on('framereceived', frame => {
        try {
          const data = JSON.parse(String(frame.payload))
          if (packRequestId && data.id === packRequestId) packResponse = data
        } catch {
          // 非 JSON 帧与本用例无关。
        }
      })
    })

    await page.goto(CONTROL_URL + 'chat?session=' + encodeURIComponent(SESSION_KEY))
    await expect(page.locator('.chat-textarea')).toBeVisible({ timeout: 20_000 })
    await expect(page.locator('.workspace-rail__nav').first().getByRole('button')).toHaveCount(3)
    await expect(page.locator('.sidebar-core')).toHaveCount(0)

    const before = page.url()
    await page.locator('.chat-textarea').fill('把这段音频剪成 30 秒')
    await page.locator('.chat-textarea').press('Enter')

    const panel = page.getByTestId('pack-panel')
    await expect(panel).toBeVisible({ timeout: 10_000 })
    await expect(page.getByTestId('pack-item-audio-editing')).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByTestId('pack-why')).toContainText('剪成')
    await expect(page.getByTestId('pack-why')).toContainText(/Chosen at session start|会话开始时选定/)
    await page.getByTestId('pack-param-source').fill(inputAudio)
    page.on('response', response => {
      if (response.url().includes('/api/v1/artifacts/')) {
        console.log(`[pack-e2e] artifact HTTP ${response.status()} ${response.url()}`)
      }
    })

    await page.getByTestId('pack-run').click()
    await expect.poll(() => packResponse !== null, { timeout: 30_000 }).toBe(true)

    const body = packResponse.payload && typeof packResponse.payload === 'object'
      ? packResponse.payload
      : packResponse
    const ok = body.ok ?? packResponse.ok
    const code = String(body.code ?? body.error?.code ?? packResponse.error?.code ?? '')
    const message = String(body.error ?? body.error?.message ?? packResponse.error?.message ?? '')
    if (!ok) {
      if (['NOT_IMPLEMENTED', 'METHOD_NOT_FOUND', 'UNKNOWN_METHOD'].includes(code)) {
        throw new Error(`RPC_METHOD_MISSING: ${code}: ${message}`)
      }
      if (code.startsWith('PACK_')) {
        throw new Error(`PACK_EXEC_FAILED: ${code}: ${message}`)
      }
      throw new Error(`RPC_FAILED: ${code || 'UNKNOWN'}: ${message}`)
    }

    const files = Array.isArray(body.files) ? body.files : []
    expect(files.length, '真实 packs.execute 必须返回至少一个产物').toBeGreaterThan(0)
    const outputPath = String(files[0].path || '')
    expect(existsSync(outputPath), `产物必须真实存在：${outputPath}`).toBe(true)
    const bytes = statSync(outputPath).size
    expect(bytes, '产物必须非空').toBeGreaterThan(0)

    const probe = JSON.parse(execFileSync('ffprobe', [
      '-v', 'error', '-show_entries', 'format=duration', '-of', 'json', outputPath,
    ], { encoding: 'utf8' }))
    const duration = Number(probe.format.duration)
    // 允许 ±0.20s：MP3 帧与容器元数据的舍入误差；不断言手写文件名或字节数。
    expect(Math.abs(duration - 30), `ffprobe 实测时长=${duration}s`).toBeLessThanOrEqual(0.20)
    console.log(`[pack-e2e] real RPC output: bytes=${bytes} ffprobeDurationSec=${duration}`)

    await expect(page.getByTestId('pack-file')).toBeVisible()
    await page.getByTestId('pack-audio-load').click()
    await expect(page.getByTestId('pack-result-audio')).toBeVisible({ timeout: 10_000 })
    await expect(page.getByTestId('pack-result-audio')).toHaveAttribute('src', /^blob:/)

    expect(page.url()).toContain('/control/chat')
    expect(page.url().startsWith(before.split('?')[0])).toBe(true)
    await expect(page.locator('.chat-textarea')).toBeVisible()
  })
})
