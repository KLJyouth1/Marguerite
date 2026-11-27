import { useCallback, useEffect, useState } from 'react';
import { api, ApiError } from '../api/client';
import type { StudioProjectDetail, StudioProjectsResponse, StudioProjectSummary } from '../types/contract';
import { Icon } from '../components/ui/icons';
import { useWorkbenchStore } from '../store/workbenchStore';

/**
 * 导演台只读视图。
 *
 * 数据来自后端 `/api/studio/projects`，后端只读解析
 * `~/.marguerite/studio/projects/*.json`。这里**不推算也不补全**任何字段：
 * 没选中的镜头就写「未选」，坏工程文件就原样列出错误，空目录就是空态。
 */
function jobTone(status: string | null | undefined): string {
  switch (status) {
    case 'succeeded':
      return 'is-ok';
    case 'failed':
    case 'cancelled':
      return 'is-bad';
    case 'running':
      return 'is-live';
    case 'queued':
      return 'is-wait';
    default:
      return '';
  }
}

function formatWhen(value: string | null | undefined): string {
  if (!value) return '—';
  // 后端给的是 `2026-11-16T08:39:21+0800`；直接取前 16 位，不做时区换算以免编造。
  return value.replace('T', ' ').slice(0, 16);
}

export function DirectorPanel(): JSX.Element {
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [data, setData] = useState<StudioProjectsResponse | null>(null);
  const [selectedId, setSelectedId] = useState<string | null>(() =>
    // 资产库可以在点「导演台」时指定要打开的工程；懒初始化保证它在首帧就生效，
    // 也让随后 load() 的 `current ?? 第一项` 链不会把它覆盖掉。
    useWorkbenchStore.getState().consumeStudioFocus(),
  );
  const focusAssets = useWorkbenchStore((state) => state.focusAssets);
  const pushToast = useWorkbenchStore((state) => state.pushToast);
  const [detail, setDetail] = useState<StudioProjectDetail | null>(null);
  const [detailError, setDetailError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const payload = await api.getStudioProjects();
      setData(payload);
      setSelectedId((current) => current ?? payload.projects[0]?.id ?? null);
    } catch (err) {
      setData(null);
      setError(err instanceof ApiError ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (!selectedId) {
      setDetail(null);
      return;
    }
    let alive = true;
    setDetailError(null);
    api
      .getStudioProject(selectedId)
      .then((payload) => {
        if (alive) setDetail(payload);
      })
      .catch((err) => {
        if (alive) {
          setDetail(null);
          setDetailError(err instanceof ApiError ? err.message : String(err));
        }
      });
    return () => {
      alive = false;
    };
  }, [selectedId]);

  const projects: StudioProjectSummary[] = data?.projects ?? [];
  const active = detail ?? projects.find((p) => p.id === selectedId) ?? null;

  return (
    <div className="dir">
      <header className="dir__bar">
        <div>
          <h3 className="dir__title">制片台工程</h3>
          <p className="dir__sub">
            {data ? `${projects.length} 个工程 · ${data.root}` : '正在读取工程目录'}
          </p>
        </div>
        <button type="button" className="dir__refresh" onClick={() => void load()} disabled={loading}>
          <Icon name="spark" size={14} />
          {loading ? '读取中' : '刷新'}
        </button>
      </header>

      {error ? (
        <div className="dir__notice dir__notice--bad">
          <Icon name="alert" size={15} />
          <span>读取失败：{error}</span>
        </div>
      ) : null}

      {!loading && !error && projects.length === 0 ? (
        <div className="dir__empty">
          <Icon name="file" size={20} />
          <p>该目录下没有 studio 工程。</p>
          <p className="dir__hint">
            工程由制片台写入 `~/.marguerite/studio/projects`；工作台只读，不会代你新建工程。
          </p>
        </div>
      ) : null}

      {projects.length > 0 ? (
        <div className="dir__cols">
          <ul className="dir__list">
            {projects.map((project) => (
              <li key={project.id}>
                <button
                  type="button"
                  className={`dir__card ${project.id === selectedId ? 'is-active' : ''}`}
                  aria-current={project.id === selectedId ? 'true' : undefined}
                  onClick={() => setSelectedId(project.id)}
                >
                  <span className="dir__cardtop">
                    <span className="dir__cardtitle">{project.title || project.id}</span>
                    <span className={`dir__chip ${jobTone(project.lastJob?.status)}`}>
                      {project.lastJob?.status ?? '无任务'}
                    </span>
                  </span>
                  <span className="dir__cardmeta">
                    {project.shotCount} 镜 · {project.assetCount} 资产 · rev {project.revision ?? '—'}
                  </span>
                  <span className="dir__cardid">{formatWhen(project.updatedAt)}</span>
                </button>
              </li>
            ))}
          </ul>

          <section className="dir__detail">
            {detailError ? (
              <div className="dir__notice dir__notice--bad">
                <Icon name="alert" size={15} />
                <span>工程详情读取失败：{detailError}</span>
              </div>
            ) : null}

            {active ? (
              <>
                <header className="dir__detailhead">
                  <h4>{active.title || active.id}</h4>
                  <span className="dir__mono">{active.id}</span>
                </header>

                <dl className="dir__stats">
                  <div>
                    <dt>场 / 镜</dt>
                    <dd>
                      {active.sceneCount} / {active.shotCount}
                    </dd>
                  </div>
                  <div>
                    <dt>资产</dt>
                    <dd>{active.assetCount}</dd>
                  </div>
                  <div>
                    <dt>任务</dt>
                    <dd>
                      {Object.entries(active.jobCounts)
                        .map(([k, v]) => `${k} ${v}`)
                        .join(' · ') || '—'}
                    </dd>
                  </div>
                  <div>
                    <dt>更新</dt>
                    <dd>{formatWhen(active.updatedAt)}</dd>
                  </div>
                </dl>

                <table className="dir__table">
                  <thead>
                    <tr>
                      <th>#</th>
                      <th>镜头</th>
                      <th>状态</th>
                      <th className="is-num">秒</th>
                      <th className="is-num">资产</th>
                      <th>首帧</th>
                      <th>选片</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {active.shots.map((shot) => (
                      <tr key={shot.id}>
                        <td className="is-mono">{shot.index ?? '—'}</td>
                        <td>{shot.title || shot.id}</td>
                        <td>
                          <span className={`dir__chip ${jobTone(shot.status)}`}>{shot.status || '—'}</span>
                        </td>
                        <td className="is-num">{shot.durationSec ?? '—'}</td>
                        <td className="is-num">{shot.assetCount}</td>
                        <td className="is-mono">{shot.firstFrameAssetId ?? '未设'}</td>
                        <td className="is-mono">{shot.selectedClipAssetId ?? '未选'}</td>
                        <td>
                          <button
                            type="button"
                            className="dir__link"
                            title="在资产库中只看这一镜的资产"
                            onClick={() => {
                              focusAssets(active.id, shot.id);
                              pushToast('info', `资产库已筛到：${shot.title || shot.id}`);
                            }}
                          >
                            资产库
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>

                {data && data.errors.length > 0 ? (
                  <div className="dir__notice dir__notice--warn">
                    <Icon name="alert" size={15} />
                    <span>
                      {data.errors.length} 个工程文件无法解析：
                      {data.errors.map((e) => e.file).join('、')}
                    </span>
                  </div>
                ) : null}
              </>
            ) : (
              <p className="dir__hint">选择左侧工程查看镜头与出片状态。</p>
            )}
          </section>
        </div>
      ) : null}
    </div>
  );
}
