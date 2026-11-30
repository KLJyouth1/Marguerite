import { useEffect, useId, useState } from 'react';
import type { ResearchResult } from '../types/contract';
import { ErrorState } from '../components/ui/States';

function SourceTitle({ title, url }: { title: string; url?: string }) {
  if (url && /^https?:\/\/[^/\\\s]/i.test(url) && !/[\\\s]/.test(url)) {
    try {
      const parsed = new URL(url);
      if (!parsed.username && !parsed.password) {
        return <a className="research__link" href={parsed.href} target="_blank" rel="noopener noreferrer">{title}</a>;
      }
    } catch {
      return <strong>{title}</strong>;
    }
  }
  return <strong>{title}</strong>;
}

const kindLabels: Record<string, string> = {
  original: 'Original', original_excerpt: 'Original excerpt', abstract: 'Abstract',
  index: 'Index · verify against the original source', metadata: 'Index metadata',
};

function ExcerptBody({ chunkId, sha256 }: { chunkId: string; sha256: string }) {
  const [result, setResult] = useState<{ title: string; text: string } | { error: string } | null>(null);
  useEffect(() => {
    const controller = new AbortController();
    async function load() {
      const base = import.meta.env.VITE_API_BASE ?? 'http://localhost:8011/api';
      const url = `${base}/research/excerpts/${encodeURIComponent(chunkId)}?${new URLSearchParams({ sha256 })}`;
      try {
        const response = await fetch(url, { signal: controller.signal });
        if (response.status === 404) throw new Error('Original excerpt not found (404).');
        if (response.status === 409) throw new Error('Original excerpt has changed (409).');
        if (!response.ok) throw new Error(`Could not load original excerpt (${response.status}).`);
        const data = await response.json();
        if (data?.sha256 !== sha256) throw new Error('Original excerpt hash does not match.');
        if (typeof data.title !== 'string' || typeof data.text !== 'string') throw new Error('Invalid excerpt response.');
        if (!controller.signal.aborted) setResult({ title: data.title, text: data.text });
      } catch (error) {
        if (!controller.signal.aborted) setResult({ error: error instanceof Error ? error.message : 'Could not load original excerpt.' });
      }
    }
    void load();
    return () => controller.abort();
  }, [chunkId, sha256]);
  if (!result) return <p role="status">Loading original excerpt…</p>;
  if ('error' in result) return <p role="alert">{result.error}</p>;
  return <><strong>{result.title}</strong><blockquote className="research__text">{result.text}</blockquote></>;
}

function ExcerptDisclosure({ chunkId, sha256, title }: { chunkId: string; sha256: string; title: string }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  return <><button type="button" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
    {open ? 'Hide' : 'Show'} original excerpt for {title}
  </button><div id={id} hidden={!open}>{open && <ExcerptBody chunkId={chunkId} sha256={sha256} />}</div></>;
}

export function ResearchReport({ report, selected, toggle }: {
  report: ResearchResult; selected: number[]; toggle: (index: number, checked: boolean) => void;
}) {
  return <article className="research" aria-label="Research report">
    <h3>{report.query}</h3>
    {report.status === 'failed' && <ErrorState title="Research failed" message={report.synthesized || 'See source status below.'} />}
    {report.status !== 'failed' && report.synthesized && <section aria-label="Synthesized answer">
      <h4>Synthesis</h4><p className="research__text">{report.synthesized}</p>
    </section>}
    <section aria-label="Sources"><h4>Sources</h4>
      <p>Status: {report.status ?? 'unknown'}</p>
      {report.sources?.map((s, i) => <p key={i} className="filecard__muted">{s.source} · {s.layer} · {s.status} · {s.count} results {s.error} {s.http_status && `HTTP ${s.http_status}`}</p>)}
      {!report.results.length && <p>No evidence returned.</p>}
      <ul className="research__list">{report.results.map((r, i) => {
        const history = [r.source, r.layer, r.evidence_kind, r.content_kind].some(value => value && /histor(?:y|ical)/i.test(value));
        const kind = history ? 'History lead' : r.evidence_kind ?? r.content_kind;
        const locator = typeof r.locator === 'object' ? r.locator : undefined;
        const { chunk_id, sha256 } = locator ?? {};
        return <li key={i} className="research__item">
          <input type="checkbox" aria-label={`Select ${r.title}`} checked={selected.includes(i)} onChange={e => toggle(i, e.target.checked)} />{' '}
          <SourceTitle title={r.title} url={r.url} />
          <p className="filecard__muted">{[r.source, r.layer, kind && (kindLabels[kind] ?? kind)].filter(Boolean).join(' · ')}</p>
          <p className="research__snippet">{r.snippet}</p>
          {r.quality && <p>Quality: {r.quality.decision ?? 'unrated'}{r.quality.reason && ` · ${r.quality.reason}`}</p>}
          {r.reference_id && <p>Reference: {r.reference_id}</p>}
          {r.locator && <div>{history ? 'Lead location' : 'Original location'}: {typeof r.locator === 'string' ? r.locator : <dl>{Object.entries(r.locator).map(([key, value]) => <div key={key}><dt>{key}</dt><dd>{typeof value === 'object' ? JSON.stringify(value) : String(value)}</dd></div>)}</dl>}</div>}
          {r.source === 'kb' && !history && typeof chunk_id === 'string' && chunk_id.trim() !== '' && typeof sha256 === 'string' && sha256.trim() !== '' &&
            <ExcerptDisclosure key={JSON.stringify([chunk_id, sha256])} chunkId={chunk_id} sha256={sha256} title={r.title} />}
        </li>;
      })}</ul>
    </section>
    {!!report.portals?.length && <section aria-label="Portals"><h4>Portals</h4>
      {report.portals.map((p, i) => <p key={i}><SourceTitle title={p.title} url={p.url} /> {p.access}</p>)}
    </section>}
  </article>;
}
