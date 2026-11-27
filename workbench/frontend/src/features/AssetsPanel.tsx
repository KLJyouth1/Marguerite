import { useCallback, useEffect, useMemo, useState } from 'react';
import { api, ApiError } from '../api/client';
import type { StudioAssetRow, StudioAssetsResponse } from '../types/contract';
import { Icon } from '../components/ui/icons';
import { useWorkbenchStore } from '../store/workbenchStore';

/**
 * 资产库（跨工程）。
 *
 * 数据来自 `/api/studio/assets`：后端把每个 studio 工程里的 assets 摊平，并对
 * **真实文件**做一次 stat。因此这里是唯一可以说「这条资产还在不在磁盘上」的地方——
 * `exists=false` 不是错误，是工程引用了被外部删掉/没拷全的文件，必须原样显示，
 * 不能假装成 0 字节的正常资产。
 */

const KIND_LABELS: Record<string, string> = {
  video: '视频',
  image: '图片',
  audio: '音频',
  cover: '封面',
  poster: '海报',
  script: '剧本',
};

function kindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? (kind || '未知');
}

/** 人类可读字节数。基数 1024，保留一位小数；不换算时给整数 B。 */
function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${Math.round(value)} B` : `${value.toFixed(1)} ${units[unit]}`;
}

function formatWhen(value: string | null | undefined): string {
  if (!value) return '—';
  return value.replace('T', ' ').slice(0, 16);
}

export function AssetsPanel(): JSX.Element {
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [data, setData] = useState<StudioAssetsResponse | null>(null);
  const [kind, setKind] = useState<string>('all');
  // 从导演台跳过来时带上「哪个工程/哪一镜」；只读一次，随后由用户点「清除筛选」控制。
  const [focus, setFocus] = useState(() => useWorkbenchStore.getState().consumeAssetFocus());

  const focusStudioProject = useWorkbenchStore((state) => state.focusStudioProject);
  const pushToast = useWorkbenchStore((state) => state.pushToast);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setData(await api.getStudioAssets());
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

  const assets: StudioAssetRow[] = data?.assets ?? [];

  // 先按跳转进来的工程/镜 缩范围，再在该范围内分类型——否则 chip 上的数字与实际行数对不上。
  const scoped = useMemo(() => {
    if (!focus) return assets;
    return assets.filter(
      (asset) =>
        asset.projectId === focus.projectId &&
        (!focus.shotId || asset.shotId === focus.shotId),
    );
  }, [assets, focus]);

  const counts = useMemo(() => {
    const byKind: Record<string, number> = {};
    let present = 0;
    let missing = 0;
    let bytes = 0;
    for (const asset of scoped) {
      byKind[asset.kind || 'unknown'] = (byKind[asset.kind || 'unknown'] ?? 0) + 1;
      if (asset.exists) {
        present += 1;
        bytes += asset.sizeBytes;
      } else {
        missing += 1;
      }
    }
    return { byKind, present, missing, bytes };
  }, [scoped]);

  const kinds = useMemo(
    () => Object.keys(counts.byKind).sort((a, b) => counts.byKind[b] - counts.byKind[a]),
    [counts.byKind],
  );

  const visible = kind === 'all' ? scoped : scoped.filter((asset) => (asset.kind || 'unknown') === kind);

  const focusProjectLabel =
    (focus && (scoped[0]?.projectTitle || assets.find((a) => a.projectId === focus.projectId)?.projectTitle)) ||
    focus?.projectId ||
    '';
  const focusShotLabel =
    (focus?.shotId && (scoped[0]?.shotTitle || focus.shotId)) || '';

  return (
    <div className="ast">
      <header className="ast__bar">
        <p className="ast__sub">
          {data
            ? focus
              ? `${scoped.length} 条（已筛到「${focusProjectLabel}」${focus.shotId ? '的单镜' : ''}）· 已落盘 ${counts.present} · 缺失 ${counts.missing} · 合计 ${formatBytes(counts.bytes)}`
              : `${assets.length} 条 · 已落盘 ${counts.present} · 缺失 ${counts.missing} · 合计 ${formatBytes(counts.bytes)}`
            : '正在读取资产索引'}
        </p>
        <button type="button" className="ast__refresh" onClick={() => void load()} disabled={loading}>
          <Icon name="layers" size={14} />
          {loading ? '读取中' : '刷新'}
        </button>
      </header>

      {error ? (
        <div className="ast__notice ast__notice--bad">
          <Icon name="alert" size={15} />
          <span>读取失败：{error}</span>
        </div>
      ) : null}

      {!loading && !error && data && scoped.length === 0 && focus ? (
        <div className="ast__empty">
          <Icon name="layers" size={20} />
          <p>「{focusProjectLabel}」{focus.shotId ? ' 的这一镜' : ''}没有登记资产。</p>
          <p className="ast__hint">这是真实结果：工程文件里没有指向该工程/该镜的资产，而不是加载失败。</p>
          <button type="button" className="ast__chip" onClick={() => setFocus(null)}>
            清除筛选
          </button>
        </div>
      ) : null}

      {!loading && !error && assets.length === 0 && !focus ? (
        <div className="ast__empty">
          <Icon name="layers" size={20} />
          <p>没有可索引的资产。</p>
          <p className="ast__hint">
            资产由制片台的工程文件登记；工作台只按工程 JSON 里的 relPath 去磁盘核对，不会自行扫描或补建。
          </p>
        </div>
      ) : null}

      {scoped.length > 0 ? (
        <>
          {focus ? (
            <div className="ast__scopebar">
              <span className="ast__scopetag">
                工程 {focusProjectLabel}
                {focusShotLabel ? ` · 镜头 ${focusShotLabel}` : ''}
              </span>
              <button type="button" className="ast__clearbtn" onClick={() => setFocus(null)}>
                <Icon name="close" size={12} /> 清除筛选
              </button>
            </div>
          ) : null}
          <div className="ast__filters" role="tablist" aria-label="按类型筛选">
            <button
              type="button"
              role="tab"
              aria-selected={kind === 'all'}
              className={`ast__chip ${kind === 'all' ? 'is-active' : ''}`}
              onClick={() => setKind('all')}
            >
              全部 <span className="ast__chipnum">{scoped.length}</span>
            </button>
            {kinds.map((id) => (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={kind === id}
                className={`ast__chip ${kind === id ? 'is-active' : ''}`}
                onClick={() => setKind(id)}
              >
                {kindLabel(id)} <span className="ast__chipnum">{counts.byKind[id]}</span>
              </button>
            ))}
          </div>

          <div className="ast__tablewrap">
            <table className="ast__table">
              <colgroup>
                <col />
                <col style={{ width: 56 }} />
                <col style={{ width: 74 }} />
                <col style={{ width: 128 }} />
                <col style={{ width: 190 }} />
                <col style={{ width: 112 }} />
                <col style={{ width: 44 }} />
              </colgroup>
              <thead>
                <tr>
                  <th>资产</th>
                  <th>类型</th>
                  <th className="is-num">大小</th>
                  <th>所属工程</th>
                  <th>镜头</th>
                  <th>登记时间</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {visible.map((asset) => (
                  <tr key={`${asset.projectId}:${asset.id}`} className={asset.exists ? '' : 'is-missing'}>
                    <td>
                      <span className="ast__idline">
                        <span className="ast__id">{asset.id || '（无 id）'}</span>
                        {asset.exists ? (
                          <span className="ast__ok" title="磁盘上存在该文件">在盘</span>
                        ) : (
                          <span className="ast__bad" title="工程登记了该资产，但磁盘上没有这个文件">
                            缺失
                          </span>
                        )}
                      </span>
                      {/* 路径只在缺失时露出来：说明它到底该在哪儿，而不是把完整的噪音铺给每一条 */}
                      {!asset.exists ? (
                        <span className="ast__path" title={asset.relPath || '未登记路径'}>
                          {asset.relPath || '未登记路径'}
                        </span>
                      ) : null}
                    </td>
                    <td>{kindLabel(asset.kind)}</td>
                    <td className="is-num is-mono">{formatBytes(asset.sizeBytes)}</td>
                    <td>
                      <span className="ast__proj" title={asset.projectTitle || asset.projectId}>
                        {asset.projectTitle || asset.projectId}
                      </span>
                    </td>
                    <td className="ast__shotcell">
                      <span className="ast__shot" title={asset.shotTitle || asset.shotId || ''}>
                        {asset.shotTitle || asset.shotId || '—'}
                      </span>
                    </td>
                    <td className="is-mono ast__when">{formatWhen(asset.createdAt)}</td>
                    <td>
                      <button
                        type="button"
                        className="ast__jump"
                        title={`在导演台打开：${asset.projectTitle || asset.projectId}`}
                        aria-label={`在导演台打开 ${asset.projectTitle || asset.projectId}`}
                        onClick={() => {
                          focusStudioProject(asset.projectId);
                          pushToast('info', `已切换到导演台：${asset.projectTitle || asset.projectId}`);
                        }}
                      >
                        <Icon name="eye" size={13} />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          {data && data.errors.length > 0 ? (
            <div className="ast__notice ast__notice--warn">
              <Icon name="alert" size={15} />
              <span>
                {data.errors.length} 个工程文件无法解析，其资产未计入：
                {data.errors.map((e) => e.file).join('、')}
              </span>
            </div>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
