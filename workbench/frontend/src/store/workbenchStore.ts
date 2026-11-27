import { create } from 'zustand';
import type { PanelId } from '../registry';

export type ToastKind = 'info' | 'success' | 'error';

export interface Toast {
  id: string;
  kind: ToastKind;
  message: string;
}

interface WorkbenchState {
  activePanel: PanelId;
  setActivePanel: (panel: PanelId) => void;

  toasts: Toast[];
  pushToast: (kind: ToastKind, message: string) => void;
  dismissToast: (id: string) => void;

  theme: 'light' | 'dark';
  toggleTheme: () => void;

  /** Cross-panel handoff: a panel (e.g. 资产库) asks the Director to open one
   *  project. It is consumed once — the Director clears it on mount so a later
   *  visit does not silently re-select an old project. */
  studioFocus: string | null;
  focusStudioProject: (projectId: string) => void;
  consumeStudioFocus: () => string | null;

  /** 反向跳转：导演台的某一镜 → 资产库，并只显示该工程/该镜的资产。 */
  assetFocus: { projectId: string; shotId?: string | null } | null;
  focusAssets: (projectId: string, shotId?: string | null) => void;
  consumeAssetFocus: () => { projectId: string; shotId?: string | null } | null;
  clearAssetFocus: () => void;
}

function makeId(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) {
    return crypto.randomUUID();
  }
  return `t_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

function applyTheme(theme: 'light' | 'dark'): void {
  if (typeof document !== 'undefined') {
    document.documentElement.setAttribute('data-theme', theme);
  }
}

export const useWorkbenchStore = create<WorkbenchState>((set, get) => ({
  activePanel: 'overview',
  setActivePanel: (panel) => set({ activePanel: panel }),

  toasts: [],
  pushToast: (kind, message) => {
    const id = makeId();
    set((state) => ({ toasts: [...state.toasts, { id, kind, message }] }));
    if (typeof window !== 'undefined') {
      window.setTimeout(() => get().dismissToast(id), 4200);
    }
  },
  dismissToast: (id) =>
    set((state) => ({ toasts: state.toasts.filter((toast) => toast.id !== id) })),

  theme: 'light',
  toggleTheme: () => {
    const next: 'light' | 'dark' = get().theme === 'light' ? 'dark' : 'light';
    applyTheme(next);
    set({ theme: next });
  },

  studioFocus: null,
  focusStudioProject: (projectId) =>
    set({ studioFocus: projectId, activePanel: 'director' }),
  consumeStudioFocus: () => {
    const pending = get().studioFocus;
    if (pending !== null) set({ studioFocus: null });
    return pending;
  },

  assetFocus: null,
  focusAssets: (projectId, shotId) =>
    set({ assetFocus: { projectId, shotId: shotId ?? null }, activePanel: 'assets' }),
  consumeAssetFocus: () => get().assetFocus,
  clearAssetFocus: () => set({ assetFocus: null }),
}));
