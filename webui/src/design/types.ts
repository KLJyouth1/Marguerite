/**
 * 设计稿文档模型（与 `pyengine/src/opensquilla/gateway/design.py` 对齐）。
 *
 * 这里只有**类型与默认值**，没有合并逻辑；合并见 `crdt.ts`。
 * 颜色一律用**工作台语义令牌名**（`accent` / `text` / `bg-surface` …），
 * 渲染时再求值成 `var(--<name>)`，所以主题切换时设计稿跟着变。
 */

export type LayerKind = 'rect' | 'ellipse' | 'line' | 'text' | 'image' | 'group' | 'instance'

export type HConstraint = 'left' | 'right' | 'center' | 'stretch' | 'scale'
export type VConstraint = 'top' | 'bottom' | 'center' | 'stretch' | 'scale'

export interface FontSpec {
  size: number
  weight: number
  lineHeight: number
  letterSpacing?: number
  align?: 'left' | 'center' | 'right'
  family?: string
  /** 语义色名，如 `text`；空表示继承图层 fill。 */
  color?: string
}

export interface Constraints {
  horizontal: HConstraint
  vertical: VConstraint
}

export interface LayerRecord {
  id: string
  parent: string
  order: string
  kind: LayerKind
  name: string
  x: number
  y: number
  width: number
  height: number
  visible: boolean
  locked: boolean
  opacity: number
  rotation: number
  radius: number
  /** 语义色名或 `transparent`。 */
  fill: string
  stroke: string
  strokeWidth: number
  font?: FontSpec
  constraints?: Constraints
  imageUrl?: string
  componentId?: string
  /** 图层阴影档位：none / sm / lg（映射到 `--shadow-*`）。 */
  shadow?: string
}

/** 物化后的图层：多出正文与字符 id（字符级 CRDT 的产物）。 */
export interface MaterializedLayer extends LayerRecord {
  text: string
  textIds: string[]
  depth: number
  childIds: string[]
}

export interface DesignTokens {
  color: Record<string, string>
  fontSize: Record<string, number>
  space: Record<string, number>
  radius: Record<string, number>
  shadow: Record<string, string>
}

export interface ArtboardRecord {
  id: string
  name: string
  x: number
  y: number
  width: number
  height: number
  background: string
  order: string
}

export interface MaterializedDoc {
  artboards: ArtboardRecord[]
  layers: Map<string, MaterializedLayer>
  /** 父 id → 已按 (order, id) 排好的子 id。 */
  children: Map<string, string[]>
  tokens: DesignTokens
}

export type DesignOpKind = 'ins' | 'del' | 'mv' | 'set' | 'tok' | 'ab' | 'tins' | 'tdel'

interface OpBase {
  id: string
  actor: string
  clock: number
}

export type DesignOp =
  | (OpBase & { k: 'ins'; layer: LayerRecord })
  | (OpBase & { k: 'del'; lid: string })
  | (OpBase & { k: 'mv'; lid: string; parent: string; order: string })
  | (OpBase & { k: 'set'; lid: string; path: string; value: unknown })
  | (OpBase & { k: 'tok'; path: string; value: unknown })
  | (OpBase & { k: 'ab'; aid: string; path: string; value: unknown })
  | (OpBase & { k: 'tins'; lid: string; after: string | null; ids: string[]; chars: string[] })
  | (OpBase & { k: 'tdel'; lid: string; ids: string[]; deleted?: boolean })

/**
 * 提交前的 op：`id`/`actor`/`clock` 由 store 在发送时补齐。
 *
 * 必须**逐成员**做 Omit（分布式条件类型）。直接 `Omit<DesignOp, keyof OpBase>`
 * 会把联合类型压成公共键的交集（只剩 `k`），于是 `lid`/`layer` 等全部报错。
 */
export type PendingOp = DesignOp extends infer T ? (T extends DesignOp ? Omit<T, keyof OpBase> : never) : never

export interface DocMeta {
  schemaVersion: number
  id: string
  title: string
  createdAt: string
  updatedAt: string
  rev: number
  lamport: number
  actors: Record<string, ActorRecord>
}

export type ActorKind = 'human' | 'agent'
export type ActorStatus = 'active' | 'paused' | 'taken_over' | 'terminated'

export interface ActorRecord {
  id: string
  label: string
  kind: ActorKind
  /** 0..3，对应桌面可视化层的层级色。 */
  level: number
  color?: string
  status: ActorStatus
  taskId?: string
  joinedAt?: number
  updatedAt?: number
  statusBy?: string
  statusAt?: number
}

/**
 * 光标锚：世界坐标点相对某个图层左上角的偏移（文档单位）。
 *
 * presence 里只存世界坐标的话，别人把图层拖走之后，我的光标就钉在旧位置了；
 * 存锚之后由 `presence.ts` 在渲染时按图层当前位置反解，光标跟着图层走。
 */
export interface CursorAnchor {
  lid: string
  dx: number
  dy: number
}

export interface PresenceRecord {
  actor: string
  cursor: { x: number; y: number } | null
  /** 锚定的图层（旧客户端 / 指针在空白处时为 null）。 */
  anchor?: CursorAnchor | null
  selection: string[]
  editing: { lid: string; path: string } | null
  tool: string
  paused: boolean
  status: ActorStatus
  at: number
  serverTime: number
  stale?: boolean
  ageMs?: number
}

export interface VersionRecord {
  rev: number
  opCount: number
  label: string
  author: string
  createdAt: string
  createdAtMs: number
}

export const DEFAULT_TOKENS: DesignTokens = {
  color: {
    accent: 'accent',
    text: 'text',
    textMuted: 'text-muted',
    surface: 'bg-surface',
    border: 'border',
    ok: 'ok',
    warn: 'warn',
    danger: 'danger',
  },
  fontSize: { xs: 12, sm: 14, md: 16, lg: 20, xl: 24, '2xl': 32, display: 48 },
  space: { xs: 4, sm: 8, md: 16, lg: 24, xl: 32, '2xl': 48 },
  radius: { none: 0, sm: 4, md: 8, card: 18, pill: 999 },
  shadow: {
    sm: '0 1px 3px rgba(0,0,0,.18)',
    lg: '0 18px 48px rgba(0,0,0,.32)',
  },
}

/** 图层字段 → op 路径。属性面板与智能体共用这张表，避免两套命名。 */
export const LAYER_PATHS = {
  x: 'x',
  y: 'y',
  width: 'width',
  height: 'height',
  rotation: 'rotation',
  radius: 'radius',
  opacity: 'opacity',
  fill: 'fill',
  stroke: 'stroke',
  strokeWidth: 'strokeWidth',
  name: 'name',
  visible: 'visible',
  locked: 'locked',
  imageUrl: 'imageUrl',
  fontSize: 'font.size',
  fontWeight: 'font.weight',
  lineHeight: 'font.lineHeight',
  letterSpacing: 'font.letterSpacing',
  align: 'font.align',
  color: 'font.color',
  family: 'font.family',
} as const

export type LayerPathKey = keyof typeof LAYER_PATHS

export function newLayerId(kind: LayerKind): string {
  const rand = Math.random().toString(36).slice(2, 8)
  return `L${kind[0]}${rand}${Date.now().toString(36).slice(-4)}`
}

export function emptyLayer(overrides: Partial<LayerRecord> & { id: string; parent: string; order: string }): LayerRecord {
  return {
    kind: 'rect',
    name: '图层',
    x: 0,
    y: 0,
    width: 120,
    height: 120,
    visible: true,
    locked: false,
    opacity: 1,
    rotation: 0,
    radius: 0,
    fill: 'accent',
    stroke: '',
    strokeWidth: 0,
    shadow: 'none',
    ...overrides,
  }
}
