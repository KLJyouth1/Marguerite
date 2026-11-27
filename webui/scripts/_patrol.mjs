// 全路由真机巡检（临时取证，用完即删）
// 目的：给出「53 个视图是否真的可见与可用」的机械证据，替代"我以为"。
import { chromium } from 'playwright'
import { writeFileSync } from 'node:fs'

const token = process.env.TOK
const base = process.env.PATROL_BASE || 'http://localhost:5199/control'
const out = process.env.PATROL_OUT || 'D:/Downloads/Marguerite/artifacts/route-patrol-2026-11-13.json'

const ROUTES = process.env.PATROL_ROUTES
  ? JSON.parse(process.env.PATROL_ROUTES)
  : [
  '/', '/chat', '/chat/new', '/task', '/sessions', '/overview', '/usage', '/logs',
  '/approvals', '/agents', '/skills', '/channels', '/cron', '/changelog', '/health',
  '/computer-use', '/fleet', '/evolve', '/plugins', '/graph', '/poker', '/games',
  '/brain', '/engine', '/mcp', '/tools', '/ops', '/harness', '/tactics', '/team-board',
  '/artifacts', '/review', '/miniapp', '/rules', '/memory', '/expert-center', '/editor',
  '/browser-cockpit', '/app-control', '/terminal', '/ssh-collab', '/capabilities-hub',
  '/control-center', '/local-models', '/knowledge', '/island', '/island-game', '/pet',
  '/wallpaper', '/device-twin',
]

// 系统代理会拦 loopback 回 502，必须显式直连，否则巡检结论被污染
const browser = await chromium.launch({ proxy: { server: 'direct://', bypass: 'localhost,127.0.0.1' } })
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } })
const results = []

for (const route of ROUTES) {
  const page = await ctx.newPage()
  const errs = []
  page.on('console', (m) => { if (m.type() === 'error') errs.push(m.text().slice(0, 180)) })
  page.on('pageerror', (e) => errs.push('PAGEERROR: ' + String(e.message).slice(0, 180)))
  page.on('requestfailed', (r) => errs.push(`REQFAIL ${r.method()} ${r.url().slice(0, 110)} :: ${r.failure()?.errorText}`))
  page.on('response', (r) => {
    const s = r.status()
    if (s >= 400 && !r.url().includes('/splash/')) errs.push(`HTTP${s} ${r.url().slice(0, 110)}`)
  })

  const url = `${base}${route}${route.includes('?') ? '&' : '?'}token=${encodeURIComponent(token)}`
  let navStatus = 'ok'
  try {
    await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 30000 })
    await page.waitForTimeout(2200)
  } catch (e) {
    navStatus = 'nav_fail: ' + String(e.message).slice(0, 120)
  }

  const info = await page.evaluate(() => {
    const de = document.documentElement
    const app = document.querySelector('#app, #marguerite-app')
    const text = (document.body.innerText || '')
    let wsTokenPresent = false
    let wsTokenLen = 0
    try {
      const v = sessionStorage.getItem('marguerite.wsToken') || ''
      wsTokenLen = v.length
      wsTokenPresent = v.length > 0
    } catch { /* ignore */ }
    const injected = document.getElementById('Marguerite-data')
    return {
      title: document.title,
      finalPath: location.pathname,
      htmlLen: app ? app.innerHTML.length : 0,
      textLen: text.trim().length,
      overflowX: de.scrollWidth - de.clientWidth,
      blankish: app ? app.innerHTML.length < 500 : true,
      errorBoundary: /Something went wrong|渲染失败|Unexpected error|ErrorBoundary/i.test(text),
      wsTokenPresent,
      wsTokenLen,
      injectedToken: Boolean(injected?.getAttribute('data-ws-token')),
      head: text.replace(/\s+/g, ' ').trim().slice(0, 90),
    }
  }).catch(() => ({ evalFailed: true }))

  results.push({ route, navStatus, ...info, errors: errs.slice(0, 4) })
  await page.close()
}

await browser.close()

const summary = {
  total: results.length,
  renderedOk: results.filter((r) => !r.blankish && r.textLen > 40 && !r.errorBoundary).length,
  blank: results.filter((r) => r.blankish || r.textLen <= 40).map((r) => r.route),
  errorBoundary: results.filter((r) => r.errorBoundary).map((r) => r.route),
  navFailed: results.filter((r) => r.navStatus !== 'ok').map((r) => `${r.route}: ${r.navStatus}`),
  overflowX: results.filter((r) => (r.overflowX || 0) > 0).map((r) => `${r.route} (+${r.overflowX}px)`),
  withConsoleErrors: results.filter((r) => r.errors.length > 0).map((r) => ({ route: r.route, n: r.errors.length, first: r.errors[0] })),
}

writeFileSync(out, JSON.stringify({ summary, results }, null, 1), 'utf8')
console.log(JSON.stringify({ out, summary: {
  total: summary.total,
  renderedOk: summary.renderedOk,
  blank: summary.blank,
  errorBoundary: summary.errorBoundary,
  navFailed: summary.navFailed,
  overflowX: summary.overflowX,
  consoleErrorRoutes: summary.withConsoleErrors.length,
  topConsoleErrors: summary.withConsoleErrors.slice(0, 8),
} }, null, 2))
