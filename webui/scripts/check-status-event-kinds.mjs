import { readFileSync, readdirSync } from 'node:fs'
import { join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const webuiRoot = fileURLToPath(new URL('..', import.meta.url))
const args = process.argv.slice(2)
function option(name, fallback) {
  const index = args.indexOf(name)
  return index >= 0 && args[index + 1] ? resolve(args[index + 1]) : fallback
}
const coreRoot = option('--core-root', join(webuiRoot, '..', 'core', 'src'))
const handlerPath = option(
  '--handler',
  join(webuiRoot, 'src', 'composables', 'chat', 'useChatRpcEventHandlers.ts'),
)

function walk(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(entry => {
    const path = join(dir, entry.name)
    return entry.isDirectory() ? walk(path) : entry.name.endsWith('.rs') ? [path] : []
  })
}

function stripTestModules(source) {
  let out = source
  for (;;) {
    const cfg = out.indexOf('#[cfg(test)]')
    if (cfg < 0) return out
    const open = out.indexOf('{', cfg)
    if (open < 0) return out.slice(0, cfg)
    const close = matchingDelimiter(out, open, '{', '}')
    if (close < 0) return out.slice(0, cfg)
    out = out.slice(0, cfg) + out.slice(close + 1)
  }
}

function matchingDelimiter(source, open, left, right) {
  let depth = 0
  let quote = false
  let escaped = false
  let lineComment = false
  let blockComment = 0
  for (let i = open; i < source.length; i += 1) {
    const c = source[i]
    const next = source[i + 1]
    if (lineComment) {
      if (c === '\n') lineComment = false
      continue
    }
    if (blockComment > 0) {
      if (c === '/' && next === '*') { blockComment += 1; i += 1 }
      else if (c === '*' && next === '/') { blockComment -= 1; i += 1 }
      continue
    }
    if (quote) {
      if (escaped) escaped = false
      else if (c === '\\') escaped = true
      else if (c === '"') quote = false
      continue
    }
    if (c === '/' && next === '/') { lineComment = true; i += 1; continue }
    if (c === '/' && next === '*') { blockComment = 1; i += 1; continue }
    if (c === '"') { quote = true; continue }
    if (c === left) depth += 1
    if (c === right) {
      depth -= 1
      if (depth === 0) return i
    }
  }
  return -1
}

function splitArguments(source) {
  const parts = []
  let start = 0
  const stack = []
  let quote = false
  let escaped = false
  let lineComment = false
  let blockComment = 0
  for (let i = 0; i < source.length; i += 1) {
    const c = source[i]
    const next = source[i + 1]
    if (lineComment) {
      if (c === '\n') lineComment = false
      continue
    }
    if (blockComment > 0) {
      if (c === '/' && next === '*') { blockComment += 1; i += 1 }
      else if (c === '*' && next === '/') { blockComment -= 1; i += 1 }
      continue
    }
    if (quote) {
      if (escaped) escaped = false
      else if (c === '\\') escaped = true
      else if (c === '"') quote = false
      continue
    }
    if (c === '/' && next === '/') { lineComment = true; i += 1; continue }
    if (c === '/' && next === '*') { blockComment = 1; i += 1; continue }
    if (c === '"') { quote = true; continue }
    if ('({['.includes(c)) stack.push(c)
    else if (')}]'.includes(c)) stack.pop()
    else if (c === ',' && stack.length === 0) {
      parts.push(source.slice(start, i))
      start = i + 1
    }
  }
  parts.push(source.slice(start))
  return parts
}

const produced = new Map()
const failures = []
function declare(kind, file, line) {
  if (!produced.has(kind)) produced.set(kind, `${file}:${line}`)
}

for (const path of walk(coreRoot)) {
  const source = stripTestModules(readFileSync(path, 'utf8'))
  const file = relative(coreRoot, path).replace(/\\/g, '/')
  for (const match of source.matchAll(/\bEnvelope::new\s*\(/g)) {
    const open = match.index + match[0].lastIndexOf('(')
    const close = matchingDelimiter(source, open, '(', ')')
    if (close < 0) continue
    const line = source.slice(0, match.index).split('\n').length
    const args = splitArguments(source.slice(open + 1, close))
    if (args.length < 2) continue
    const first = args[0].trim()
    // A non-literal event type can also resolve to Status (for example etype or
    // envelope_type(kind)); force those sites to declare their kind contract too.
    const statusCandidate = first.includes('EventType::Status')
      || first === 'etype'
      || first.includes('envelope_type')
    if (!statusCandidate) continue
    const payload = args[1]
    const literalKinds = [...payload.matchAll(/"kind"\s*:\s*"([A-Za-z0-9_.-]+)"/g)].map(m => m[1])
    const tags = [...payload.matchAll(/\/[/*]\s*status-kind:\s*([^\n*]+)/g)]
      .flatMap(m => m[1].split(',').map(v => v.trim()).filter(Boolean))
    const hasNone = tags.includes('none')
    if (hasNone && (literalKinds.length > 0 || tags.length > 1)) {
      failures.push(`${file}:${line}: status-kind:none cannot coexist with concrete kinds`)
    }
    for (const kind of literalKinds) declare(kind, file, line)
    for (const kind of tags.filter(v => v !== 'none')) declare(kind, file, line)
    if (literalKinds.length === 0 && tags.length === 0) {
      const visiblyKindless = payload.includes('json!') && !payload.includes('"kind"')
      if (!visiblyKindless) {
        failures.push(
          `${file}:${line}: unresolved EventType::Status payload; add // status-kind: <kind> or // status-kind: none in argument 2`,
        )
      }
    }
  }
}

const handler = readFileSync(handlerPath, 'utf8')
const whitelistMatch = handler.match(/SESSION_STATUS_KIND_WHITELIST\s*=\s*new Set(?:<string>)?\s*\(\s*\[([\s\S]*?)\]\s*\)/)
if (!whitelistMatch) {
  failures.push('frontend SESSION_STATUS_KIND_WHITELIST is missing')
}
const consumed = new Set(whitelistMatch
  ? [...whitelistMatch[1].matchAll(/'([A-Za-z0-9_.-]+)'/g)].map(m => m[1])
  : [])
if (!handler.includes('SESSION_STATUS_KIND_WHITELIST.has(kind)')) {
  failures.push('frontend handler does not consult SESSION_STATUS_KIND_WHITELIST.has(kind)')
}
const missingConsumers = [...produced.keys()].filter(kind => !consumed.has(kind)).sort()
const staleConsumers = [...consumed].filter(kind => !produced.has(kind)).sort()
if (missingConsumers.length > 0) failures.push(`backend kinds without frontend consumer: ${missingConsumers.join(', ')}`)
if (staleConsumers.length > 0) failures.push(`frontend consumers without backend producer: ${staleConsumers.join(', ')}`)

if (failures.length > 0) {
  console.error(failures.join('\n'))
  console.error(`Status kind guard failed: ${produced.size} backend / ${consumed.size} frontend.`)
  process.exit(1)
}
console.log(`Status kind guard passed: ${produced.size} backend kinds == ${consumed.size} frontend consumers.`)
