import { useCallback, useEffect, useMemo, useState } from 'react';
import { api, ApiError } from '../api/client';
import type { AuditFinding, AuditSeverity, StudioAuditResponse } from '../types/contract';
import { Icon } from '../components/ui/icons';
import { useWorkbenchStore } from '../store/workbenchStore';

/**
 * 场务巡检（只读）。
 *
 * 每一条结论都是后端拿工程 JSON 和磁盘真实文件比对出来的事实：
 * 文件不在、字节数不符、选片指针悬空/指向别的镜、已生成未选片、任务失败、空工程。
 * 这里**不汇总成一个“健康分”**——分数会把「哪一条、在哪个工程」这种可行动信息抹平。
 */

const SEVERITY_LABEL: Record<AuditSeverity, string> = {
  error: '错误',
  warn: '待办',
  info: '提示',
};

const CODE_LABEL: Record<string, string> = {
  asset_missing: '资产缺文件',
  asset_size_mismatch: '字节数不符',
  asset_no_relpath: '资产缺路径',
  asset_path_escape: '路径越界',
  shot_firstframe_missing: '首帧悬空',
  shot_firstframe_foreign: '首帧跨镜',
  shot_firstframe_not_image: '首帧不是图片',
  shot_images_without_firstframe: '有图未设首帧',
  shot_clip_missing: '选片悬空',
  shot_clip_foreign: '选片跨镜',
  shot_clip_not_video: '选片不是视频',
  shot_clips_unselected: '多候选未选片',
  job_failed: '任务失败',
  project_bad_json: '工程损坏',
  project_no_assets: '无资产',
  project_no_shots: '无镜头',
};

const SEVERITY_ORDER: AuditSeverity[] = ['error', 'warn', 'info'];

function severityRank(severity: AuditSeverity): number {
  return SEVERITY_ORDER.indexOf(severity);
}

export function AuditPanel(): JSX.Element {
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [data, setData] = useState<StudioAuditResponse | null>(null);
  const [severity, setSeverity] = useState<'all' | AuditSeverity>('all');

  const focusStudioProject = useWorkbenchStore((state) => state.focusStudioProject);
  const focusAssets = useWorkbenchStore((state) => state.focusAssets);
  const pushToast = useWorkbenchStore((state) => state.pushToast);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setData(await api.getStudioAudit());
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

  const findings = data?.findings ?? [];

  // 按严重度排序、再按工程聚拢：同一工程的问题应该挨在一起看。
  const ordered = useMemo(() => {
    const list = [...findings];
    list.sort((a, b) => {
      const bySeverity = severityRank(a.severity) - severityRank(b.severity);
      if (bySeverity !== 0) return bySeverity;
      if (a.projectId !== b.projectId) return a.projectId.localeCompare(b.projectId);
      return a.code.localeCompare(b.code);
    });
    return list;
  }, [findings]);

  const visible = severity === 'all' ? ordered : ordered.filter((item) => item.severity === severity);
  const bySeverity = data?.bySeverity ?? { error: 0, warn: 0, info: 0 };

  const subtitle = data
    ? `${data.projects} 个工程 · ${findings.length} 条结论 · 错误 ${bySeverity.error} / 待办 ${bySeverity.warn} / 提示 ${bySeverity.info}`
    : '正在核对工程与磁盘';

  return (
    <div className="aud">
      <header className="aud__bar">
        <p className="aud__sub">{subtitle}</p>
        <button type="button" className="aud__refresh" onClick={() => void load()} disabled={loading}>
          <Icon name="spark" size={14} />
          {loading ? '核对中' : '重新巡检'}
        </button>
      </header>

      {error ? (
        <div className="aud__notice aud__notice--bad">
          <Icon name="alert" size={15} />
          <span>巡检失败：{error}</span>
        </div>
      ) : null}

      {!loading && !error && findings.length === 0 ? (
        <div className="aud__empty">
          <Icon name="check" size={20} />
          <p>没有发现问题。</p>
          <p className="aud__hint">
            这是实测结果：{data?.projects ?? 0} 个工程里，登记的文件都在盘、选片指针都落在本工程资产上。
          </p>
        </div>
      ) : null}

      {findings.length > 0 ? (
        <>
          <div className="aud__filters" role="tablist" aria-label="按严重度筛选">
            <button
              type="button"
              role="tab"
              aria-selected={severity === 'all'}
              className={`aud__chip ${severity === 'all' ? 'is-active' : ''}`}
              onClick={() => setSeverity('all')}
            >
              全部 <span className="aud__chipnum">{findings.length}</span>
            </button>
            {SEVERITY_ORDER.filter((id) => bySeverity[id] > 0).map((id) => (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={severity === id}
                className={`aud__chip aud__chip--${id} ${severity === id ? 'is-active' : ''}`}
                onClick={() => setSeverity(id)}
              >
                {SEVERITY_LABEL[id]} <span className="aud__chipnum">{bySeverity[id]}</span>
              </button>
            ))}
          </div>

          <ul className="aud__list">
            {visible.map((finding, index) => (
              <AuditRow
                key={`${finding.projectId}:${finding.code}:${finding.assetId ?? finding.shotId ?? finding.jobId ?? index}`}
                finding={finding}
                onDirector={() => {
                  focusStudioProject(finding.projectId);
                  pushToast('info', `已切换到导演台：${finding.projectTitle}`);
                }}
                onAssets={() => {
                  focusAssets(finding.projectId, finding.shotId ?? null);
                  pushToast('info', `资产库已筛到：${finding.shotTitle || finding.projectTitle}`);
                }}
              />
            ))}
          </ul>
        </>
      ) : null}
    </div>
  );
}

function AuditRow({
  finding,
  onDirector,
  onAssets,
}: {
  finding: AuditFinding;
  onDirector: () => void;
  onAssets: () => void;
}): JSX.Element {
  const refs: string[] = [];
  if (finding.projectTitle) refs.push(`工程 ${finding.projectTitle}`);
  if (finding.shotTitle) refs.push(`镜头 ${finding.shotTitle}`);
  if (finding.assetId) refs.push(`资产 ${finding.assetId}`);
  if (finding.jobId) refs.push(`任务 ${finding.jobId}`);
  if (finding.file) refs.push(`文件 ${finding.file}`);

  return (
    <li className={`aud__row aud__row--${finding.severity}`}>
      <span className={`aud__sev aud__sev--${finding.severity}`}>{SEVERITY_LABEL[finding.severity]}</span>
      <div className="aud__main">
        <p className="aud__msg">
          <span className="aud__code">{CODE_LABEL[finding.code] ?? finding.code}</span>
          {finding.message}
        </p>
        <p className="aud__refs" title={refs.join(' · ')}>{refs.join(' · ')}</p>
        {finding.relPath ? <p className="aud__path">{finding.relPath}</p> : null}
      </div>
      <div className="aud__actions">
        <button type="button" className="aud__act" onClick={onDirector} title="在导演台打开该工程">
          导演台
        </button>
        {finding.shotId || finding.assetId ? (
          <button type="button" className="aud__act" onClick={onAssets} title="在资产库只看该镜/该工程">
            资产库
          </button>
        ) : null}
      </div>
    </li>
  );
}
