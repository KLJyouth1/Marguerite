/**
 * GELab-Zero 面板纯逻辑（无 React 依赖，可被 Node harness 直接测）。
 *
 * 三态就是后端三档状态的原样映射，不加第四态、不“美化”：
 * - not_configured → 未接通（没配好）
 * - unreachable → 未接通（配好了但服务没起来 / 模型不在列表中）
 * - ready → 就绪（endpoint 可达且模型在列表中）
 *
 * 提交按钮只在一种情况下可用：状态 ready **且** 至少有一台 ADB 设备
 * **且** 任务描述非空。其他任何情况都禁用——禁用时按钮文案写清原因，
 * 不让用户对着一个点不动的按钮猜。
 */
import type { GelabOverall, GelabStatus } from '../api/gelab';

export type PanelState = 'loading' | 'not_configured' | 'unreachable' | 'ready' | 'error';

export function toPanelState(status: GelabStatus | null, error: string | null): PanelState {
  if (error !== null) return 'error';
  if (status === null) return 'loading';
  if (status.overall === 'ready') return 'ready';
  if (status.overall === 'unreachable') return 'unreachable';
  return 'not_configured';
}

export function overallLabel(overall: GelabOverall): string {
  if (overall === 'ready') return '就绪';
  if (overall === 'unreachable') return '未接通';
  return '未配置';
}

export function isSubmitEnabled(status: GelabStatus | null, instruction: string): boolean {
  if (status === null) return false;
  if (status.overall !== 'ready') return false;
  if (status.devices.length === 0) return false;
  return instruction.trim().length > 0;
}

export function submitDisabledReason(status: GelabStatus | null, instruction: string): string {
  if (status === null) return '正在探测状态…';
  if (status.overall === 'not_configured') return '未配置：请先在电脑上配好 Ollama / vLLM 与模型权重';
  if (status.overall === 'unreachable') return '未接通：推理服务不可达或模型不在列表中';
  if (status.devices.length === 0) return '无设备：未发现 ADB 设备，请接好 Android 真机并开 USB 调试';
  if (instruction.trim().length === 0) return '请先写任务描述';
  return '';
}
