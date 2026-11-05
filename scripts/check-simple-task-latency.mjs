#!/usr/bin/env node
/**
 * 简单任务直答回归：5 类问题必须「0 工具调用 + 首字 < 2 秒」。
 *
 * 为什么固定这五类：它们覆盖用户口碑里最伤人的退化 —— 自我介绍、语法查询、
 * 单文件小改、命令解释、报错翻译都不需要工具，一旦绕圈就会先花几秒规划、
 * 再发一个 read_file / web_search，最后才回答。脚本只读真实事件流：
 *   · 首字 = 第一个非 narration 的 thinking / text_delta 帧；
 *   · 工具 = session.event.tool_use_start 次数；
 *   · 完成 = session.event.done。
 * 任何一项取不到都算失败，不用平均值或事后估算糊弄过去。
 *
 * 用法：
 *   node scripts/check-simple-task-latency.mjs
 *   MARGUERITE_GATEWAY_URL=ws://127.0.0.1:18801/ws node scripts/check-simple-task-latency.mjs
 *   MARGUERITE_TASK_TIMEOUT_MS=90000 node scripts/check-simple-task-latency.mjs
 */
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const CASES = [
  {
    id: 'self_intro',
    label: '自我介绍',
    prompt: '请用一句话介绍你自己，不要调用任何工具。',
  },
  {
    id: 'syntax_query',
    label: '语法查询',
    prompt: 'Python 里 list 和 tuple 的核心区别是什么？请用三句话回答，不要调用任何工具。',
  },
  {
    id: 'single_file_edit',
    label: '单文件小改',
    prompt: '只回答步骤，不要执行：在一个 Python 文件里把 print(x) 改成 logging.info(x) 需要几步？请直接回答，不要调用任何工具。',
  },
  {
    id: 'command_explain',
    label: '命令解释',
    prompt: '解释 shell 命令 ls -la 的作用，两句话即可，不要调用任何工具。',
  },
  {
    id: 'error_translation',
    label: '报错翻译',
    prompt: "把报错 ModuleNotFoundError: No module named 'requests' 翻译成中文并给一个修复建议，不要调用任何工具。",
  },
]

const GATEWAY_URL = process.env.MARGUERITE_GATEWAY_URL || 'ws://127.0.0.1:18790/ws'
const TTFT_LIMIT_MS = Number(process.env.MARGUERITE_TTFT_LIMIT_MS || 2000)
const CASE_TIMEOUT_MS = Number(process.env.MARGUERITE_TASK_TIMEOUT_MS || 60000)
const CONNECT_TIMEOUT_MS = Number(process.env.MARGUERITE_CONNECT_TIMEOUT_MS || 10000)

function readToken() {
  if (process.env.MARGUERITE_GATEWAY_TOKEN) return process.env.MARGUERITE_GATEWAY_TOKEN.trim()
  const candidates = [
    join(process.env.LOCALAPPDATA || '', 'Marguerite', 'gateway-token'),
    join(process.env.APPDATA || '', 'Marguerite', 'gateway-token'),
  ]
  for (const candidate of candidates) {
    try {
      const value = readFileSync(candidate, 'utf8').trim()
      if (value) return value
    } catch {
      // 继续尝试下一个位置。
    }
  }
  return ''
}

function parseFrame(raw) {
  try {
    return JSON.parse(typeof raw === 'string' ? raw : raw.toString())
  } catch {
    return null
  }
}

function frameSession(frame) {
  const meta = frame?.meta || {}
  return String(
    meta.session || meta.session_key || meta.sessionKey || meta.key
    || frame?.payload?.session_key || frame?.payload?.sessionKey
    || frame?.payload?.session || frame?.payload?.key
    || '',
  )
}

function firstText(payload) {
  if (!payload || typeof payload !== 'object') return ''
  const text = payload.text ?? payload.delta ?? payload.token ?? ''
  return typeof text === 'string' ? text : ''
}

function isNarration(payload) {
  return String(payload?.kind || '').toLowerCase() === 'narration'
}

function fmtMs(ms) {
  if (ms === null || !Number.isFinite(ms)) return '—'
  if (ms < 1000) return `${Math.round(ms)}ms`
  return `${(ms / 1000).toFixed(ms < 10000 ? 1 : 0)}s`
}

function connect() {
  const token = readToken()
  if (!token) {
    console.error('[FAIL] 找不到 gateway token：请设置 MARGUERITE_GATEWAY_TOKEN 或确认 %LOCALAPPDATA%\\Marguerite\\gateway-token 存在。')
    process.exit(2)
  }
  return new Promise((resolve, reject) => {
    const socket = new WebSocket(GATEWAY_URL)
    const listeners = new Set()
    let settled = false
    const timer = setTimeout(() => {
      if (settled) return
      settled = true
      try { socket.close() } catch {}
      reject(new Error(`连接 ${GATEWAY_URL} 超时（${CONNECT_TIMEOUT_MS}ms）`))
    }, CONNECT_TIMEOUT_MS)

    const finish = (error) => {
      if (settled) return
      settled = true
      clearTimeout(timer)
      if (error) {
        try { socket.close() } catch {}
        reject(error)
      } else {
        resolve({
          socket,
          onMessage: (handler) => listeners.add(handler),
          offMessage: (handler) => listeners.delete(handler),
        })
      }
    }

    socket.addEventListener('error', () => finish(new Error(`无法连接 ${GATEWAY_URL}；请确认隔离网关/桌面端已启动。`)))
    socket.addEventListener('message', (event) => {
      const frame = parseFrame(event.data)
      if (!frame) return
      for (const handler of [...listeners]) handler(frame)
      if (frame.protocol !== undefined) {
        finish(null)
        return
      }
      if (frame.type === 'res' && frame.id === 'connect') {
        if (frame.ok === false) {
          finish(new Error(`网关拒绝连接：${frame.error?.message || frame.error?.code || 'unknown'}`))
        } else {
          finish(null)
        }
      }
    })
    socket.addEventListener('open', () => {
      socket.send(JSON.stringify({
        type: 'req',
        id: 'connect',
        method: 'connect',
        params: {
          minProtocol: 3,
          maxProtocol: 3,
          client: { name: 'Marguerite-simple-task-check' },
          auth: { token },
        },
      }))
    })
  })
}

function runCase(connection, testCase, index) {
  return new Promise((resolve) => {
    const sessionKey = `ws.simple-task.${Date.now()}.${index}.${testCase.id}`
    const sentAt = performance.now()
    const result = {
      id: testCase.id,
      label: testCase.label,
      sessionKey,
      ttftMs: null,
      ttftSource: 'stream',
      firstToolMs: null,
      totalMs: null,
      toolCalls: 0,
      answerChars: 0,
      error: '',
    }
    let taskId = ''
    let done = false

    const finish = (error = '') => {
      if (done) return
      done = true
      clearTimeout(timer)
      connection.offMessage(onMessage)
      if (error) result.error = error
      resolve(result)
    }

    const timer = setTimeout(() => {
      if (!taskId) {
        finish(`超时 ${CASE_TIMEOUT_MS}ms（还没有 task_id）`)
        return
      }
      try {
        connection.socket.send(JSON.stringify({
          type: 'req',
          id: `abort-${index}-${Date.now()}`,
          method: 'chat.abort',
          params: { sessionKey, taskId, source: 'simple_task_check_timeout' },
        }))
      } catch {}
      finish(`超时 ${CASE_TIMEOUT_MS}ms（已请求中止）`)
    }, CASE_TIMEOUT_MS)

    const onMessage = (frame) => {
      if (frame.type === 'res' && frame.id === `send-${index}`) {
        if (frame.ok === false) {
          finish(`chat.send 失败：${frame.error?.message || frame.error?.code || 'unknown'}`)
          return
        }
        taskId = String(frame.payload?.task_id || frame.payload?.taskId || '')
        return
      }
      if (frame.type !== 'event') return
      const session = frameSession(frame)
      if (session && session !== sessionKey) return
      const event = String(frame.event || '')
      const payload = frame.payload || {}
      // 没有会话标的旧帧只在 task id 也匹配时接收，避免把别的轮次算进本用例。
      if (!session && taskId) {
        const eventTask = String(payload.task_id || payload.taskId || '')
        if (eventTask && eventTask !== taskId) return
      }

      if (event === 'session.event.thinking' || event === 'session.event.text_delta') {
        if (isNarration(payload)) return
        const text = firstText(payload)
        if (text && result.ttftMs === null) {
          result.ttftMs = Math.round(performance.now() - sentAt)
        }
        return
      }
      if (event === 'session.event.tool_use_start') {
        result.toolCalls += 1
        if (result.firstToolMs === null) {
          result.firstToolMs = Math.round(performance.now() - sentAt)
        }
        return
      }
      if (event === 'session.event.done') {
        result.totalMs = Math.round(performance.now() - sentAt)
        const snapshot = String(payload.text_snapshot ?? payload.textSnapshot ?? payload.text ?? '')
        result.answerChars = snapshot.length
        // 轻量直答路径可能不产生 text_delta，直接把完整回复放在 done 里。
        // 这仍然是真实的首个可见输出，按 done 到达时间计 TTFT，并标记来源。
        if (result.ttftMs === null && snapshot) {
          result.ttftMs = result.totalMs
          result.ttftSource = 'done'
        }
        finish(payload.reason === 'aborted' ? '回合被中止' : '')
        return
      }
      if (event === 'session.event.error' || event === 'task.failed') {
        finish(`网关报错：${payload.message || payload.code || event}`)
      }
    }

    connection.onMessage(onMessage)
    connection.socket.send(JSON.stringify({
      type: 'req',
      id: `send-${index}`,
      method: 'chat.send',
      params: {
        message: testCase.prompt,
        sessionKey,
      },
    }))
  })
}

function problemsFor(result) {
  const problems = []
  if (result.ttftMs === null) problems.push('没有观测到首字')
  else if (result.ttftMs >= TTFT_LIMIT_MS) problems.push(`首字 ${result.ttftMs}ms ≥ ${TTFT_LIMIT_MS}ms`)
  if (result.toolCalls !== 0) problems.push(`发生 ${result.toolCalls} 次工具调用`)
  if (result.totalMs === null) problems.push('没有收到 done')
  if (result.error) problems.push(result.error)
  return problems
}

function judge(result, index) {
  const problems = problemsFor(result)
  const ok = problems.length === 0
  const order = String(index + 1).padStart(2, '0')
  const source = result.ttftSource === 'done' ? ' (done)' : ''
  console.log(
    `${ok ? '[PASS]' : '[FAIL]'} ${order} ${result.label.padEnd(6, '　')} ` +
    `ttft=${(fmtMs(result.ttftMs) + source).padEnd(13)} tools=${result.toolCalls} ` +
    `total=${fmtMs(result.totalMs).padEnd(7)} chars=${result.answerChars}` +
    (ok ? '' : `\n       ↳ ${problems.join('；')}`),
  )
  return ok
}

function selftestResult(testCase, index, overrides = {}) {
  return {
    id: testCase.id,
    label: testCase.label,
    sessionKey: `selftest.${index}`,
    ttftMs: 300,
    ttftSource: 'stream',
    firstToolMs: null,
    totalMs: 1500,
    toolCalls: 0,
    answerChars: 120,
    error: '',
    ...overrides,
  }
}

function runSelftest() {
  console.log('固定回归脚本自检：以下为合成事件（不调用模型），用于验证断言本身不会放过退化。')
  let failures = 0
  CASES.forEach((testCase, index) => {
    const result = selftestResult(testCase, index)
    const problems = problemsFor(result)
    failures += problems.length === 0 ? 0 : 1
    console.log(
      `${problems.length === 0 ? '[PASS]' : '[FAIL]'} selftest:${testCase.id} ` +
      `ttft=${fmtMs(result.ttftMs)} tools=0 total=${fmtMs(result.totalMs)}` +
      (problems.length ? ` ↳ ${problems.join('；')}` : ''),
    )
  })
  const negative = [
    ['tool_call_rejected', selftestResult(CASES[2], 2, { toolCalls: 1, firstToolMs: 700 })],
    ['slow_ttft_rejected', selftestResult(CASES[1], 1, { ttftMs: 2500 })],
    ['missing_ttft_rejected', selftestResult(CASES[0], 0, { ttftMs: null })],
  ]
  for (const [name, result] of negative) {
    const problems = problemsFor(result)
    const rejected = problems.length > 0
    failures += rejected ? 0 : 1
    console.log(`${rejected ? '[PASS]' : '[FAIL]'} selftest:${name} ${rejected ? 'rejected' : 'not-detected'}`)
  }
  console.log(`\nSELFTEST ${failures === 0 ? 'PASS' : 'FAIL'} — ${failures} failure(s)`)
  process.exit(failures === 0 ? 0 : 1)
}

async function main() {
  console.log(`网关：${GATEWAY_URL}`)
  console.log(`断言：0 工具调用；首字 < ${TTFT_LIMIT_MS}ms；单例超时 ${CASE_TIMEOUT_MS}ms`)
  const connection = await connect()
  const results = []
  for (let index = 0; index < CASES.length; index += 1) {
    const testCase = CASES[index]
    const result = await runCase(connection, testCase, index)
    results.push(result)
    judge(result, index)
  }
  try { connection.socket.close() } catch {}
  const failures = results.filter((result) => (
    result.ttftMs === null
    || result.ttftMs >= TTFT_LIMIT_MS
    || result.toolCalls !== 0
    || result.totalMs === null
    || Boolean(result.error)
  )).length
  console.log(`\nSUMMARY ${CASES.length - failures}/${CASES.length} passed`)
  process.exit(failures === 0 ? 0 : 1)
}

if (process.argv.includes('--selftest')) {
  runSelftest()
} else {
  main().catch((error) => {
    console.error(`[FAIL] ${error instanceof Error ? error.message : String(error)}`)
    process.exit(2)
  })
}
