/**
 * 生成 `webui/public/splash-i18n.js`。
 *
 * 只从 `src/locales/*.json` 读取，不维护任何手写翻译表。
 * 用法：`node scripts/gen-splash-i18n.mjs`
 */
import fs from 'node:fs'
import path from 'node:path'
import {
  ARTIFACT_PATH,
  SPLASH_KEYS,
  SPLASH_LOCALES,
  collectSplashMessages,
  renderSplashArtifact,
} from './splash-i18n-keys.mjs'

let messages
try {
  messages = collectSplashMessages()
} catch (error) {
  console.error(`[gen-splash-i18n] ${error.message}`)
  process.exit(1)
}

const next = renderSplashArtifact(messages)
const previous = fs.existsSync(ARTIFACT_PATH) ? fs.readFileSync(ARTIFACT_PATH, 'utf8') : ''
fs.mkdirSync(path.dirname(ARTIFACT_PATH), { recursive: true })
fs.writeFileSync(ARTIFACT_PATH, next, 'utf8')

const verb = previous === next ? '未变化' : previous ? '已更新' : '已创建'
console.log(
  `[gen-splash-i18n] ${verb}：${path.relative(process.cwd(), ARTIFACT_PATH)}`
  + `（${SPLASH_LOCALES.length} 语言 × ${SPLASH_KEYS.length} key）`,
)
