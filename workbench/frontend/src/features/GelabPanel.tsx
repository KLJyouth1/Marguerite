import { useEffect, useState } from 'react';
import type { GelabMcpStatus, GelabStatus, GelabTaskSubmission } from '../api/gelab';
import { gelabApi } from '../api/gelab';
import { useAsync } from '../hooks/useAsync';
import { useWorkbenchStore } from '../store/workbenchStore';
import { Button } from '../components/ui/Button';
import { EmptyState, ErrorState, LoadingState } from '../components/ui/States';
import {
  isSubmitEnabled,
  overallLabel,
  submitDisabledReason,
  toPanelState,
} from './gelabStatus';

/**
 * Android 设备面板（GELab-Zero 集成骨架）。
 *
 * 形态（已核实，不许改口径）：需一台电脑跑推理 + 一台 Android 真机开 USB
 * 调试；App 前端只发任务、看轨迹，不存在“把模型内置进 App 脱离桌面端跑”
 * 的形态。面板只显示后端真实探测到的状态，没有的诚实标“未接通/待部署”，
 * 任务提交按钮在未接通时禁用；提交成功也只显示“已排队（未执行）”，
 * 绝不显示“已执行/已完成”。
 */
export function GelabPanel(): JSX.Element {
  const statusState = useAsync<GelabStatus>();
  const mcpState = useAsync<GelabMcpStatus>();
  const submitState = useAsync<GelabTaskSubmission>();
  const [instruction, setInstruction] = useState('');
  const [deviceId, setDeviceId] = useState<string | null>(null);
  const pushToast = useWorkbenchStore((s) => s.pushToast);

  useEffect(() => {
    void statusState.run(() => gelabApi.getStatus());
    void mcpState.run(() => gelabApi.getMcp());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const status = statusState.data;
  const panelState = toPanelState(status, statusState.error);
  const canSubmit = isSubmitEnabled(status, instruction);
  const disabledReason = submitDisabledReason(status, instruction);

  const handleRefresh = () => {
    void statusState.run(() => gelabApi.getStatus());
    void mcpState.run(() => gelabApi.getMcp());
  };

  const handleSubmit = async () => {
    if (!canSubmit || !status) return;
    try {
      const res = await submitState.run(() =>
        gelabApi.submitTask(instruction.trim(), deviceId ?? status.devices[0] ?? null),
      );
      // queued 是占位：只证明任务单合法、服务就绪、设备在位，手机上不会发生任何操作。
      pushToast(
        res.status === 'queued' ? 'success' : 'info',
        res.status === 'queued'
          ? `任务 ${res.id} 已排队（占位，未执行）`
          : `任务未提交：${res.detail}`,
      );
      if (res.status === 'queued') setInstruction('');
    } catch (err) {
      pushToast('error', err instanceof Error ? err.message : '提交失败');
    }
  };

  return (
    <div className="feature">
      <p className="feature__lede">
        GELab-Zero-4B-preview（基底 Qwen3-VL-4B-Instruct）操控 Android 真机。
        形态是后端服务化：需一台电脑跑推理（Ollama 或 vLLM）+ 一台 Android 真机开 USB 调试；
        App 前端只发任务、看轨迹，模型不在 App 内运行，也没有不依赖桌面端的“内置”形态。
      </p>

      {/* ---------- 状态区：只显示后端真实探测结果 ---------- */}
      {panelState === 'loading' ? <LoadingState label="正在探测 GELab-Zero 状态…" /> : null}
      {panelState === 'error' ? (
        <ErrorState
          title="后端未接通"
          message={statusState.error ?? '无法读取 GELab-Zero 状态'}
          onRetry={handleRefresh}
        />
      ) : null}
      {status ? (
        <div className="adapter-grid">
          <article className="adapter-card">
            <h3 className="adapter-card__name">推理服务 · {overallLabel(status.overall)}</h3>
            <p>
              {status.provider} · {status.endpoint}
            </p>
            <p>{status.detail}</p>
            <p>
              模型 {status.model_present === null ? '未探测' : status.model_present ? '已在列表中' : '不在列表中'}
              （{status.model}）
            </p>
          </article>
          <article className="adapter-card">
            <h3 className="adapter-card__name">
              Android 设备 · {status.devices.length > 0 ? `已发现 ${status.devices.length} 台` : '未接通'}
            </h3>
            {status.devices.length === 0 ? (
              <p>未发现 ADB 设备：请接好真机、开开发者模式 + USB 调试，并在手机上点“允许 USB 调试”。</p>
            ) : (
              <ul>
                {status.devices.map((d) => (
                  <li key={d}>
                    <label>
                      <input
                        type="radio"
                        name="gelab-device"
                        checked={(deviceId ?? status.devices[0]) === d}
                        onChange={() => setDeviceId(d)}
                      />{' '}
                      <span className="chip chip--mono">{d}</span>
                    </label>
                  </li>
                ))}
              </ul>
            )}
          </article>
          <article className="adapter-card">
            <h3 className="adapter-card__name">
              GUI-MCP · {mcpState.data ? (mcpState.data.status === 'not_connected' ? '未接通' : '待验证') : '待部署'}
            </h3>
            {mcpState.data ? (
              <>
                <p>{mcpState.data.detail}</p>
                <p>{mcpState.data.privacy_notice}</p>
              </>
            ) : (
              <p>待部署：MCP Server 配置尚未读取。</p>
            )}
          </article>
        </div>
      ) : null}

      {/* ---------- 任务提交：未接通时禁用 ---------- */}
      <h3>提交任务</h3>
      <p>
        任务只进内存队列占位（queued ≠ 已执行）：执行器尚未实现，提交后手机上不会发生任何操作。
        轨迹查看待执行器落地后接。
      </p>
      <label>
        任务描述
        <textarea
          value={instruction}
          onChange={(e) => setInstruction(e.target.value)}
          placeholder="例如：打开设置，查看 WLAN 是否已连接"
          rows={3}
          disabled={panelState !== 'ready'}
        />
      </label>
      {!canSubmit ? <p>{disabledReason}</p> : null}
      <Button variant="primary" icon="send" onClick={handleSubmit} disabled={!canSubmit || submitState.loading}>
        {submitState.loading ? '提交中…' : '提交任务（占位，未执行）'}
      </Button>
      <Button variant="secondary" onClick={handleRefresh}>
        重新探测
      </Button>

      {submitState.data && submitState.data.status === 'queued' ? (
        <p>
          任务 {submitState.data.id} 已排队（占位，未执行）。{submitState.data.detail}
        </p>
      ) : null}
      {submitState.data && submitState.data.status === 'not_connected' ? (
        <EmptyState icon="alert" title="任务未提交" hint={submitState.data.detail} />
      ) : null}
    </div>
  );
}
