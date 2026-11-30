import { useEffect, useState } from 'react';
import { researchModes, type ResearchMode, type ResearchResult } from '../types/contract';
import { api } from '../api/client';
import { useAsync } from '../hooks/useAsync';
import { Button } from '../components/ui/Button';
import { ResearchReport } from './ResearchReport';
import { EmptyState, ErrorState, LoadingState } from '../components/ui/States';

export function ResearchPanel(): JSX.Element {
  const [project, setProject] = useState('');
  const projects = useAsync<Awaited<ReturnType<typeof api.getStudioProjects>>>();
  const { run } = projects;
  const load = () => run(api.getStudioProjects).catch(() => undefined);
  useEffect(() => { void run(api.getStudioProjects).catch(() => undefined); }, [run]);
  return <div className="feature"><label>Project{' '}
    <select aria-label="Research project" value={project} onChange={e => setProject(e.target.value)}>
      <option value="">No project</option>
      {projects.data?.projects.map(p => <option key={p.id} value={p.id}>{p.title || p.id}</option>)}
    </select></label>
    {projects.loading && <LoadingState label="Loading projects…" />}
    {projects.error && <><ErrorState title="Could not load projects" message={projects.error} /><Button onClick={load}>Retry projects</Button></>}
    {projects.data?.errors?.map(e => <p role="alert" key={e.file}>{e.file}: {e.message}</p>)}
    {projects.data?.projects.length === 0 && <p>No projects available.</p>}
    <ProjectResearch key={project} project={project} />
  </div>;
}

function ProjectResearch({ project }: { project: string }) {
  const [q, setQ] = useState('');
  const [mode, setMode] = useState<ResearchMode>('layered');
  const [report, setReport] = useState<ResearchResult | null>(null);
  const [selected, setSelected] = useState<number[]>([]);
  const [useHistory, setUseHistory] = useState(false);
  const [openId, setOpenId] = useState('');
  const [pending, setPending] = useState('');
  const [error, setError] = useState('');
  const history = useAsync<Awaited<ReturnType<typeof api.researchHistory>>>();
  const { run: list } = history;
  const reload = () => list(() => api.researchHistory(project)).catch(() => undefined);
  useEffect(() => {
    if (project) void list(() => api.researchHistory(project)).catch(() => undefined);
  }, [project, list]);

  const perform = async (label: string, action: () => Promise<void>) => {
    if (pending) return;
    setError('');
    setPending(label);
    try {
      await action();
    } catch (err) {
      setError(`${label}: ${err instanceof Error ? err.message : 'Request failed'}`);
    } finally {
      setPending('');
    }
  };
  const runResearch = () => q.trim() && perform('Research', async () => {
    setReport(null);
    setOpenId('');
    const result = await api.research(q.trim(), mode, project || undefined, useHistory);
    setReport(result);
    setSelected(result.results.flatMap((r, i) => r.selected === true ? [i] : []));
  });

  return (
    <div className="feature">
      {project && <section aria-label="Project history"><h3>Project history</h3>
        {history.loading ? <LoadingState label="Loading history…" /> : history.error ? <><ErrorState title="Could not load history" message={history.error} /><Button onClick={reload}>Retry history</Button></> : history.data?.length === 0 ? <p>No saved research in this project.</p> : history.data?.map(h => <div key={h.id}>
          <span>{h.query}</span>{' '}
          <Button disabled={!!pending} aria-label={`Restore ${h.query}`} onClick={() => perform('Read history', async () => {
            const record = await api.restoreResearch(project, h.id);
            setOpenId(h.id); setReport(record.result); setSelected(record.selected_indices); setQ(record.result.query);
          })}>Read</Button>{' '}
          <Button disabled={!!pending} aria-label={`Delete ${h.query}`} onClick={() => perform('Delete history', async () => {
            await api.deleteResearch(project, h.id);
            if (openId === h.id) { setOpenId(''); setReport(null); setSelected([]); }
            await reload();
          })}>Delete</Button>
        </div>)}
        <label><input type="checkbox" aria-label="Use project history" checked={useHistory} onChange={e => setUseHistory(e.target.checked)} /> Include previously selected evidence in this research</label>
      </section>}

      <div className="filecard__form--inline">
        <input
          className="input input--grow"
          placeholder="Ask the web…"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void runResearch();
          }}
          aria-label="Research query"
        />
        <label className="filecard__muted">Mode{' '}
          <select value={mode} onChange={(e) => setMode(e.target.value as ResearchMode)} aria-label="Research mode">
            {researchModes.map((item) => <option key={item} value={item}>{item}</option>)}
          </select>
        </label>
        <Button variant="primary" icon="globe" onClick={runResearch} disabled={!!pending || !q.trim()} aria-label="Run research">
          Research
        </Button>
      </div>

      {pending && <LoadingState label={`${pending}…`} />}
      {error && <ErrorState title="Request failed" message={error} />}
      {report && <><ResearchReport report={report} selected={selected} toggle={(i, checked) => setSelected(previous => checked ? [...previous, i] : previous.filter(x => x !== i))} />
        {project && <Button aria-label="Save research" disabled={!!pending || history.loading} onClick={() => perform('Save history', async () => {
          const saved = await api.saveResearch(project, report, selected);
          setOpenId(saved.id);
          await reload();
        })}>Save report · {selected.length} selected</Button>}
      </>}
      {!report && !pending && !error && <EmptyState icon="globe" title="No research yet" hint="Run a query or read a saved report." />}
    </div>
  );
}
