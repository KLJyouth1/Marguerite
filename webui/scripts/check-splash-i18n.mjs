/**
 * 启动页 i18n 门禁：`public/splash-i18n.js` 必须与 `src/locales/*.json` 完全一致。
 *
 * 红的条件（任一）：
 *   - 语言包缺 splashPage 文案 / 阶段名，或多出未登记的阶段名；
 *   - 生成物缺 key、多 key、值与 locales 不同（即改完 locales 忘了重新生成）。
 *
 * 用法：`node scripts/check-splash-i18n.mjs`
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
  console.error(`[check-splash-i18n] FAILED — ${error.message}`)
  process.exit(1)
}

const expected = renderSplashArtifact(messages)
if (!fs.existsSync(ARTIFACT_PATH)) {
  console.error(
    `[check-splash-i18n] FAILED — 生成物不存在：${path.relative(process.cwd(), ARTIFACT_PATH)}\n`
    + '运行 `node scripts/gen-splash-i18n.mjs` 生成后再提交。',
  )
  process.exit(1)
}

const actual = fs.readFileSync(ARTIFACT_PATH, 'utf8')
if (actual !== expected) {
  const expectedLines = expected.split('\n')
  const actualLines = actual.split('\n')
  const max = Math.max(expectedLines.length, actualLines.length)
  const diffs = []
  for (let index = 0; index < max && diffs.length < 8; index += 1) {
    if (expectedLines[index] !== actualLines[index]) {
      diffs.push(
        `第 ${index + 1} 行\n  期望: ${expectedLines[index] ?? '<无>'}\n  实际: ${actualLines[index] ?? '<无>'}`,
      )
    }
  }
  console.error(
    '[check-splash-i18n] FAILED — 生成物与 locales 不一致（改了 locales 但没重新生成，或手改了生成物）。\n'
    + `${diffs.join('\n')}\n`
    + '修复：运行 `node scripts/gen-splash-i18n.mjs`。',
  )
  process.exit(1)
}

console.log(
  `[check-splash-i18n] OK — ${SPLASH_LOCALES.length} 语言 × ${SPLASH_KEYS.length} key，`
  + `生成物与 locales 一致（${path.relative(process.cwd(), ARTIFACT_PATH)}）`,
)
