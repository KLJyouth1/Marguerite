// @vitest-environment node
import { spawnSync } from 'node:child_process'
import { mkdtempSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { afterAll, expect, it } from 'vitest'
import { findPack } from './registry'

const root = mkdtempSync(join(process.env.PACK_SAMPLE_DIR || tmpdir(), 'offline-packs-'))
afterAll(() => { if (!process.env.PACK_SAMPLE_DIR) rmSync(root, { recursive: true, force: true }) })

it.each([
  ['image-design', 'cover.svg', 'image/svg+xml'],
  ['database-design', 'schema.sql', 'application/sql'],
  ['backend-dev', 'openapi.json', 'application/json'],
  ['frontend-dev', 'index.html', 'text/html'],
])('generates %s from the UI parameters without executing the output', (id, name, mime) => {
  const pack = findPack(id)!
  const params = { ...pack.defaults }
  if ('title' in params) params.title = '目录 <A&B>'
  const outputDir = join(root, id)
  mkdirSync(outputDir)
  const request = join(outputDir, 'request.json')
  const run = (action: string) => {
    writeFileSync(request, JSON.stringify({ packId: id, action, params, outputDir }))
    return spawnSync(process.env.PYTHON || (process.platform === 'win32' ? 'python' : 'python3'),
      [resolve('../scripts/packs/run_pack.py'), '--request', request], { encoding: 'utf8' })
  }
  const rejected = run('unknown')
  expect(JSON.parse(rejected.stdout)).toMatchObject({ ok: false, code: 'PACK_BAD_INPUT', files: [] })
  const result = run(pack.actions[0].id)
  expect(result.status, result.stderr || result.stdout).toBe(0)
  const path = join(outputDir, name)
  expect(JSON.parse(result.stdout).files).toEqual([{ name, mime, path, bytes: statSync(path).size }])
  const content = readFileSync(path, 'utf8')
  if (name === 'cover.svg') {
    expect(content).toContain('width="1024" height="1024"')
    expect(content).toContain('>目录 &lt;A&amp;B&gt;</text>')
  } else if (name === 'schema.sql') {
    expect(content).toBe('CREATE TABLE "items" (\n  "id" INTEGER,\n  "name" TEXT\n);\n')
  } else if (name === 'openapi.json') {
    expect(JSON.parse(content)).toMatchObject({ openapi: '3.1.0', info: { title: params.title }, paths: { '/items': { get: { responses: { '200': { description: 'OK' } } } } } })
  } else {
    expect(content).toContain('<main><h1>目录 &lt;A&amp;B&gt;</h1><p>Hello</p></main>')
  }
  expect(run(pack.actions[0].id).status).toBe(1)
  expect(readFileSync(path, 'utf8')).toBe(content)
})
