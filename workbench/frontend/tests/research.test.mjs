import test from 'node:test';
import assert from 'node:assert/strict';
import React from 'react';
import renderer from 'react-test-renderer';
import { createServer } from 'vite';

test('project evidence round trip, safe links and research outcomes', async (t) => {
  const vite = await createServer({ optimizeDeps: { noDiscovery: true, include: [] }, server: { middlewareMode: true, hmr: false }, appType: 'custom' });
  t.after(() => vite.close());
  const { ResearchPanel } = await vite.ssrLoadModule('/src/features/ResearchPanel.tsx');
  const report = { query: 'topic', status: 'partial', synthesized: 'summary', sources: [{ source: 'index', status: 'failed', count: 0, http_status: 429 }],
    results: [{ title: 'local', url: '/local', snippet: 'one', content_kind: 'original_excerpt' },
      { title: 'paper', url: 'https://example.org/paper', snippet: 'two', evidence_kind: 'abstract', reference_id: 'ref-2', locator: { section: 'Introduction' }, quality: { decision: 'retain', reason: 'primary study' } },
      { title: 'catalog', url: '//example.org/catalog', snippet: '', content_kind: 'index' }],
    portals: [{ title: 'archive', url: 'https://example.org/archive', access: 'official_portal' }, { title: 'invalid', url: 'javascript:void(0)' }, { title: 'private', url: 'https://reader@example.org/' }] };
  let saved, requestBody, deleted = false;
  const json = (value) => Response.json(value);
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    const path = new URL(url).pathname;
    if (path === '/api/studio/projects') return json({ projects: [{ id: 'A', title: 'Alpha' }] });
    if (path === '/api/research') {
      requestBody = JSON.parse(init.body);
      return json(requestBody.use_history ? { ...report, status: 'failed', results: [] } : report);
    }
    if (path === '/api/research/history/A') {
      if (init.method === 'POST') { saved = JSON.parse(init.body); return json({ id: 'entry' }); }
      return json(saved && !deleted ? [{ id: 'entry', query: 'topic' }] : []);
    }
    if (path === '/api/research/history/A/entry') {
      if (init.method === 'DELETE') { deleted = true; return new Response(null, { status: 204 }); }
      return json({ ...saved, id: 'entry' });
    }
    throw Error(path);
  });
  let view;
  await renderer.act(async () => { view = renderer.create(React.createElement(ResearchPanel)); });
  t.after(() => view.unmount());
  const field = (label) => view.root.findAll(n => typeof n.type === 'string' && n.props['aria-label'] === label)[0];
  const change = (label, target) => renderer.act(async () => field(label).props.onChange({ target }));
  const click = (label) => renderer.act(async () => field(label).props.onClick());
  assert.ok(field('Research project'), 'project selector');
  await change('Research project', { value: 'A' });
  await change('Research query', { value: 'topic' });
  await click('Run research');
  assert.deepEqual(requestBody, { query: 'topic', mode: 'layered', project_id: 'A', use_history: false });
  assert.deepEqual(view.root.findAllByType('a').map(a => a.props.href).sort(), ['https://example.org/archive', 'https://example.org/paper']);
  assert.match(JSON.stringify(view.toJSON()), /partial/i);
  for (const text of ['Original excerpt', 'Abstract', 'Index · verify', 'ref-2', 'Introduction', 'retain', 'primary study', 'official_portal']) {
    assert.ok(JSON.stringify(view.toJSON()).includes(text), text);
  }
  await change('Select paper', { checked: true });
  await click('Save research');
  assert.deepEqual(saved, { result: report, selected_indices: [1] });
  await change('Use project history', { checked: true });
  await click('Run research');
  assert.equal(requestBody.use_history, true);
  assert.match(JSON.stringify(view.toJSON()), /Research failed/i);
  await click('Restore topic');
  assert.equal(field('Select paper').props.checked, true);
  assert.equal(field('Select local').props.checked, false);
  await click('Delete topic');
  assert.ok(deleted);
  assert.equal(field('Restore topic'), undefined);
});
