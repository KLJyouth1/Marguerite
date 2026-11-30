import test from 'node:test';
import assert from 'node:assert/strict';
import React from 'react';
import renderer from 'react-test-renderer';
import { createServer } from 'vite';

test('KB disclosures bind content to the requested revision and ignore late replies', async t => {
  const vite = await createServer({ optimizeDeps: { noDiscovery: true, include: [] }, server: { middlewareMode: true, hmr: false }, appType: 'custom' });
  t.after(() => vite.close());
  const { ResearchReport } = await vite.ssrLoadModule('/src/features/ResearchReport.tsx');
  const sha256 = 'a'.repeat(64);
  const entry = { source: 'kb', title: 'paper', snippet: 'preview', locator: { chunk_id: 'part#1', sha256 } };
  const results = [entry, { ...entry, source: 'project_history', evidence_kind: 'original_excerpt' },
    { ...entry, locator: { chunk_id: 'incomplete' } }, { ...entry, locator: { sha256 } }, { ...entry, source: 'web' }];
  const pending = [];
  t.mock.method(globalThis, 'fetch', (url, init) => new Promise(resolve => pending.push({ url, init, resolve })));
  let view;
  await renderer.act(async () => { view = renderer.create(React.createElement(ResearchReport, {
    report: { query: 'query', results }, selected: [], toggle() {},
  })); });
  t.after(() => view.unmount());
  const button = () => view.root.findByType('button');
  const toggle = () => renderer.act(async () => button().props.onClick());
  assert.equal(button().props['aria-expanded'], false);
  assert.equal(view.root.findByProps({ id: button().props['aria-controls'] }).props.hidden, true);
  assert.match(JSON.stringify(view.root.findAllByType('li')[1].children.map(n => n.children?.filter(c => typeof c === 'string'))), /History lead/);
  assert.equal(pending.length, 0);
  await toggle();
  assert.equal(button().props['aria-expanded'], true);
  assert.equal(new URL(pending[0].url).pathname, '/api/research/excerpts/part%231');
  assert.equal(new URL(pending[0].url).searchParams.get('sha256'), sha256);
  assert.equal(pending[0].init.method ?? 'GET', 'GET');
  await toggle();
  await toggle();
  const reply = (text, hash = sha256) => Response.json({ title: 'Returned title', text, sha256: hash });
  await renderer.act(async () => pending[1].resolve(reply('current text')));
  await renderer.act(async () => pending[0].resolve(reply('stale text')));
  assert.deepEqual(view.root.findByType('blockquote').children, ['current text']);
  assert.match(JSON.stringify(view.toJSON()), /Returned title/);
  for (const [response, expected] of [[new Response(null, { status: 409 }), /changed.*409/],
    [new Response(null, { status: 404 }), /not found.*404/], [reply('wrong revision', 'b'.repeat(64)), /hash/]]) {
    await toggle();
    await toggle();
    await renderer.act(async () => pending.at(-1).resolve(response));
    assert.match(view.root.findByProps({ role: 'alert' }).children.join(''), expected);
    assert.equal(view.root.findAllByType('blockquote').length, 0);
  }
});
