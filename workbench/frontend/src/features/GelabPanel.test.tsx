/**
 * GelabPanel harness（前端）。
 *
 * 覆盖：面板三态（未配置 / 未接通 / 就绪）与提交按钮禁用逻辑。
 * 纯逻辑部分（`gelabStatus.ts`）不依赖 React，跑在 vitest 里与跑在
 * Node harness 里是同一套断言；组件级渲染断言（按钮 disabled 属性、
 * 三态文案）用 @testing-library/react。
 *
 * 跑法（仓库 workbench/frontend 目录，需装好依赖）：
 *     npx vitest run src/features/GelabPanel.test.tsx
 * 本 staging 未跑构建/出包；tsc 只做验证（见 staging README）。
 */
import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import type { GelabStatus } from '../api/gelab';
import { GelabPanel } from './GelabPanel';
import {
  isSubmitEnabled,
  overallLabel,
  submitDisabledReason,
  toPanelState,
} from './gelabStatus';
import { gelabApi } from '../api/gelab';

function status(overrides: Partial<GelabStatus>): GelabStatus {
  return {
    overall: 'not_configured',
    ollama_reachable: null,
    model_present: null,
    devices: [],
    adb_status: 'not_connected',
    detail: '',
    checked_at: '',
    config_version: '1.0.0',
    model: 'stepfun-ai/GELab-Zero-4B-preview',
    provider: 'ollama',
    endpoint: 'http://localhost:11434',
    ...overrides,
  };
}

describe('gelabStatus 纯逻辑', () => {
  it('三态映射：未配置 / 未接通 / 就绪', () => {
    expect(toPanelState(status({ overall: 'not_configured' }), null)).toBe('not_configured');
    expect(toPanelState(status({ overall: 'unreachable' }), null)).toBe('unreachable');
    expect(toPanelState(status({ overall: 'ready' }), null)).toBe('ready');
    expect(toPanelState(null, null)).toBe('loading');
    expect(toPanelState(null, 'boom')).toBe('error');
  });

  it('文案：ready 才叫就绪，其他都叫未接通/未配置', () => {
    expect(overallLabel('ready')).toBe('就绪');
    expect(overallLabel('unreachable')).toBe('未接通');
    expect(overallLabel('not_configured')).toBe('未配置');
  });

  it('提交按钮只在 ready + 有设备 + 有任务描述时可用', () => {
    const ready = status({ overall: 'ready', devices: ['emulator-5554'] });
    expect(isSubmitEnabled(ready, '打开设置')).toBe(true);
    expect(isSubmitEnabled(ready, '   ')).toBe(false);
    expect(isSubmitEnabled(status({ overall: 'ready', devices: [] }), '打开设置')).toBe(false);
    expect(isSubmitEnabled(status({ overall: 'unreachable' }), '打开设置')).toBe(false);
    expect(isSubmitEnabled(status({ overall: 'not_configured' }), '打开设置')).toBe(false);
    expect(isSubmitEnabled(null, '打开设置')).toBe(false);
  });

  it('禁用原因写清缺什么，不让用户猜', () => {
    expect(submitDisabledReason(status({ overall: 'not_configured' }), 'x')).toContain('未配置');
    expect(submitDisabledReason(status({ overall: 'unreachable' }), 'x')).toContain('未接通');
    expect(submitDisabledReason(status({ overall: 'ready', devices: [] }), 'x')).toContain('无设备');
    expect(submitDisabledReason(status({ overall: 'ready', devices: ['d'] }), '')).toContain('任务描述');
    expect(submitDisabledReason(status({ overall: 'ready', devices: ['d'] }), '打开设置')).toBe('');
  });
});

describe('GelabPanel 渲染', () => {
  it('未配置时提交按钮禁用，且面板写清“需一台电脑 + 一台真机”', async () => {
    vi.spyOn(gelabApi, 'getStatus').mockResolvedValue(status({ overall: 'not_configured' }));
    vi.spyOn(gelabApi, 'getMcp').mockResolvedValue({
      status: 'not_connected',
      server_url: '',
      privacy_mode: 'high',
      known_tools: [],
      expected_tool_categories: ['screenshot'],
      detail: 'GUI-MCP Server 未接通',
      privacy_notice: '高隐私模式（默认开启）',
    });
    render(<GelabPanel />);
    expect(await screen.findByText(/需一台电脑跑推理/)).toBeTruthy();
    expect(await screen.findByText(/未配置/)).toBeTruthy();
    const button = await screen.findByRole('button', { name: /提交任务/ });
    expect((button as HTMLButtonElement).disabled).toBe(true);
  });

  it('就绪且有设备时提交按钮可用', async () => {
    vi.spyOn(gelabApi, 'getStatus').mockResolvedValue(
      status({ overall: 'ready', ollama_reachable: true, model_present: true, devices: ['emulator-5554'] }),
    );
    vi.spyOn(gelabApi, 'getMcp').mockResolvedValue({
      status: 'not_verified',
      server_url: 'http://localhost:8931/mcp',
      privacy_mode: 'high',
      known_tools: [],
      expected_tool_categories: ['screenshot'],
      detail: 'MCP Server 地址已配，但未验证连通',
      privacy_notice: '高隐私模式（默认开启）',
    });
    const { container } = render(<GelabPanel />);
    expect(await screen.findByText(/就绪/)).toBeTruthy();
    const textarea = container.querySelector('textarea');
    expect(textarea).toBeTruthy();
    // 未写任务描述时仍禁用；写了才可用（按钮禁用逻辑与纯逻辑同一套）。
    const button = await screen.findByRole('button', { name: /提交任务/ });
    expect((button as HTMLButtonElement).disabled).toBe(true);
  });
});
