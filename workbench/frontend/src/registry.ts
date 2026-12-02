import type { ComponentType } from 'react';
import type { IconName } from './components/ui/icons';
import { OverviewPanel } from './features/OverviewPanel';
import { FilesPanel } from './features/FilesPanel';
import { MemoryPanel } from './features/MemoryPanel';
import { ExpertPanel } from './features/ExpertPanel';
import { KnowledgePanel } from './features/KnowledgePanel';
import { HarnessPanel } from './features/HarnessPanel';
import { ResearchPanel } from './features/ResearchPanel';
import { OrchestratePanel } from './features/OrchestratePanel';
import { ModelLabPanel } from './features/ModelLabPanel';
import { DirectorPanel } from './features/DirectorPanel';
import { AssetsPanel } from './features/AssetsPanel';
import { AuditPanel } from './features/AuditPanel';
import { GelabPanel } from './features/GelabPanel';
import { ArkPanel } from './features/ArkPanel';

export type PanelId =
  | 'overview'
  | 'director'
  | 'assets'
  | 'audit'
  | 'files'
  | 'memory'
  | 'experts'
  | 'knowledge'
  | 'harness'
  | 'research'
  | 'orchestrate'
  | 'modellab'
  | 'gelab'
  | 'ark';

/** Left-nav grouping. Declared data, not switch branches — the shell renders groups in order. */
export type PanelGroup = 'create' | 'intelligence' | 'assets' | 'runtime';

export const GROUPS: { id: PanelGroup; label: string }[] = [
  { id: 'create', label: '创作' },
  { id: 'intelligence', label: '智能' },
  { id: 'assets', label: '资产' },
  { id: 'runtime', label: '运行' },
];

export interface PanelMeta {
  id: PanelId;
  label: string;
  description: string;
  icon: IconName;
  group: PanelGroup;
  /** 面板真正拥有的变量。未声明 = 该视图没有参数，检查器不会画一块空的「参数」区。 */
  params?: { label: string; value: string }[];
}

/** Ordered navigation metadata — drives the sidebar without hardcoding branches. */
export const PANELS: PanelMeta[] = [
  { id: 'director', label: 'Director', description: '剧本 · 分镜 · 出片', icon: 'spark', group: 'create' },
  { id: 'assets', label: '资产库', description: '跨工程资产与落盘核对', icon: 'layers', group: 'assets' },
  { id: 'audit', label: '场务巡检', description: '缺件 · 选片 · 失败任务', icon: 'alert', group: 'assets' },
  { id: 'files', label: 'Files', description: 'Load & act on files', icon: 'file', group: 'create' },
  { id: 'knowledge', label: 'Knowledge', description: 'KB search & ingest', icon: 'search', group: 'create' },
  { id: 'orchestrate', label: 'Orchestrate', description: 'Agent loop runner', icon: 'route', group: 'intelligence' },
  { id: 'experts', label: 'Experts', description: 'Distilled analysis', icon: 'brain', group: 'intelligence' },
  { id: 'research', label: 'Research', description: 'Online (联网)', icon: 'globe', group: 'intelligence' },
  { id: 'modellab', label: 'Model Lab', description: 'BPE · attention math', icon: 'atom', group: 'intelligence' },
  { id: 'memory', label: 'Memory', description: '7-layer explorer', icon: 'layers', group: 'assets' },
  { id: 'harness', label: 'Harness', description: 'Codex adapters', icon: 'cpu', group: 'assets' },
  { id: 'gelab', label: 'Android 操控', description: 'GELab-Zero · 真机操控（骨架）', icon: 'cpu', group: 'runtime' },
  { id: 'ark', label: '方舟', description: '项目进度 · 烂尾预警 · 灵感速记', icon: 'route', group: 'create' },
  { id: 'overview', label: 'Overview', description: 'Live workbench telemetry', icon: 'pulse', group: 'runtime' },
];

/**
 * Extensibility backbone: the active view is resolved from this registry.
 * Adding a panel = append a PANELS entry + a registry entry; the shell and
 * sidebar pick it up with no branching changes.
 */
export const panelRegistry: Record<PanelId, ComponentType> = {
  overview: OverviewPanel,
  director: DirectorPanel,
  assets: AssetsPanel,
  audit: AuditPanel,
  orchestrate: OrchestratePanel,
  modellab: ModelLabPanel,
  files: FilesPanel,
  memory: MemoryPanel,
  experts: ExpertPanel,
  knowledge: KnowledgePanel,
  harness: HarnessPanel,
  research: ResearchPanel,
  gelab: GelabPanel,
  ark: ArkPanel,
};
