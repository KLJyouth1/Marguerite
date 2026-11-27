/**
 * 启动页 i18n 的唯一键清单与序列化规则。
 *
 * 真源：`webui/src/locales/*.json` 的 `splashPage.*`。
 * 生成：`scripts/gen-splash-i18n.mjs` → `webui/public/splash-i18n.js`。
 * 门禁：`scripts/check-splash-i18n.mjs`（生成物与 locales 不一致即红）。
 */
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

export const SPLASH_LOCALES = ['en', 'de', 'ja', 'fr', 'es', 'zh-Hans']

/** 启动页静态文案（`splashPage.<key>`）。 */
export const SPLASH_SCALAR_KEYS = [
  'channelInternal',
  'wakingUp',
  'preparingPreflight',
  'securityTip',
  'enterPending',
  'enterReady',
  'preflightPassedTip',
  'stageRunningTip',
  'stageBlockedTip',
  'statusLine',
]

/** 进度阶段名（`splashPage.stage.<key>`），与壳侧 stage id 一一对应。 */
export const SPLASH_STAGE_KEYS = [
  'collect',
  'fingerprint',
  'cold_backup',
  'verify_backup',
  'sqlite_check',
  'source_validation',
  'repair_l1',
  'repair_l2',
  'repair_l3',
  'reused_backup',
  'complete',
]

export const SPLASH_KEYS = [
  ...SPLASH_SCALAR_KEYS.map(key => `splashPage.${key}`),
  ...SPLASH_STAGE_KEYS.map(key => `splashPage.stage.${key}`),
]

const here = path.dirname(fileURLToPath(import.meta.url))
export const LOCALES_DIR = path.resolve(here, '../src/locales')
export const ARTIFACT_PATH = path.resolve(here, '../public/splash-i18n.js')

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, ''))
}

/**
 * 读取并校验 6 个语言包，返回 `{ locale: { fullKey: value } }`。
 * 缺 key / 多 key / 值非字符串都会抛错，错误里带语言与 key。
 */
export function collectSplashMessages() {
  const messages = {}
  const errors = []
  for (const locale of SPLASH_LOCALES) {
    const file = path.join(LOCALES_DIR, `${locale}.json`)
    if (!fs.existsSync(file)) {
      errors.push(`${locale}: 语言包不存在 ${file}`)
      continue
    }
    const json = readJson(file)
    const page = json.splashPage
    if (!page || typeof page !== 'object' || Array.isArray(page)) {
      errors.push(`${locale}: 缺少 splashPage 对象`)
      continue
    }
    const values = {}
    for (const key of SPLASH_SCALAR_KEYS) {
      const value = page[key]
      if (typeof value !== 'string' || !value.trim()) errors.push(`${locale}: splashPage.${key} 缺失或为空`)
      else values[`splashPage.${key}`] = value
    }
    const stages = page.stage
    if (!stages || typeof stages !== 'object' || Array.isArray(stages)) {
      errors.push(`${locale}: 缺少 splashPage.stage 对象`)
    } else {
      const actual = Object.keys(stages).sort()
      const expected = [...SPLASH_STAGE_KEYS].sort()
      const missing = expected.filter(key => !actual.includes(key))
      const extra = actual.filter(key => !expected.includes(key))
      if (missing.length) errors.push(`${locale}: splashPage.stage 缺 key ${missing.join(', ')}`)
      if (extra.length) errors.push(`${locale}: splashPage.stage 多出 key ${extra.join(', ')}`)
      for (const key of SPLASH_STAGE_KEYS) {
        const value = stages[key]
        if (typeof value !== 'string' || !value.trim()) errors.push(`${locale}: splashPage.stage.${key} 缺失或为空`)
        else values[`splashPage.stage.${key}`] = value
      }
    }
    messages[locale] = values
  }
  if (errors.length) {
    const error = new Error(`启动页文案源校验失败：\n- ${errors.join('\n- ')}`)
    error.details = errors
    throw error
  }
  return messages
}

/** 生成物文本（确定性：语言顺序、key 顺序固定）。 */
export function renderSplashArtifact(messages) {
  const lines = [
    '// 自动生成，请勿手改。',
    '// 源：webui/src/locales/*.json 的 splashPage.*；生成器：webui/scripts/gen-splash-i18n.mjs',
    'window.__SPLASH_I18N__ = {',
  ]
  for (const locale of SPLASH_LOCALES) {
    lines.push(`  ${JSON.stringify(locale)}: {`)
    for (const key of SPLASH_KEYS) {
      lines.push(`    ${JSON.stringify(key)}: ${JSON.stringify(messages[locale][key])},`)
    }
    lines.push('  },')
  }
  lines.push('}', '')
  return lines.join('\n')
}
