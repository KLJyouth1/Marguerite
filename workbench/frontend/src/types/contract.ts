/**
 * Typed mirror of the Marguerite File Intelligence Workbench API contract.
 * Source of truth: api-contract-marguerite-file-intel-2026-08-14.md
 * Every shape below is consumed by the typed API client (src/api/client.ts).
 */

export type SectionKind = 'heading' | 'function' | 'class' | 'block' | 'raw';

export interface FileSection {
  id: string;
  title: string | null;
  start_line: number;
  end_line: number;
  kind: SectionKind;
  collapsed: boolean;
  /** First ~12 lines, shown while the section is folded. */
  preview: string;
  /** Full body; null when the section is collapsed. */
  full: string | null;
}

export interface FileCard {
  file_id: string;
  path: string;
  language: string | null;
  size_bytes: number;
  sha256: string;
  sections: FileSection[];
  meta: Record<string, unknown>;
}

export interface FileDisplay {
  /** Pre-rendered, syntax-highlighted HTML from the backend. */
  html: string;
  language: string;
}

export interface ModifyResult {
  new_content: string;
  diff: string;
  backup_ref: string;
  applied: boolean;
}

export interface Citation {
  text?: string;
  source?: string;
  line?: number;
  [key: string]: string | number | undefined;
}

export interface AskResult {
  answer: string;
  citations: Citation[];
}

export interface InteractResult {
  reply: string;
  session_id: string;
}

export interface MemoryLayerInfo {
  layer: string;
  name: string;
  count: number;
  capacity: number;
}

export interface MemoryItem {
  id: string;
  layer: string;
  kind: string;
  content: string;
  embedding: number[] | null;
  created_at: string;
  refs: string[];
}

export interface MemoryItemInput {
  layer: string;
  kind: string;
  content: string;
  embedding?: number[] | null;
  refs?: string[];
}

export interface ExpertSkill {
  name: string;
  description: string;
  procedure: string[];
}

export interface ExpertRole {
  role: string;
  title: string;
  team?: string | null;
  distilled_from: string[];
  problem_solving_template: string;
  skills: ExpertSkill[];
  experience_notes: string;
}

/** One of the 9 canonical expert modes: 3 intensities × 3 working modes. */
export interface ExpertMode {
  id: string;
  intensity: 'minimal' | 'standard' | 'extreme';
  working: 'ask' | 'plan' | 'doit';
  label_zh: string;
  label_en: string;
  description: string;
}

/** Grouped expert team for the selector page. */
export interface ExpertTeamMember {
  role: string;
  title: string;
  kind: string; // lead | member | core
}

export interface ExpertTeam {
  team: string;
  name: string;
  category: string;
  lead_role: string | null;
  members: ExpertTeamMember[];
}

/** A plan step produced by the Plan working mode. */
export interface ExpertPlanStep {
  step: number;
  action: string;
  milestone: string | null;
}

/** The (side-effect-free) execution intent produced by the DoIt working mode. */
export interface ExpertExecution {
  role: string;
  intent: Array<{ action: string }>;
  dispatched: boolean;
  note: string;
}

export type Verdict = 'pass' | 'conditional' | 'fail';

export interface ExpertAnalysis {
  role: string;
  verdict: Verdict;
  findings: string[];
  recommendations: string[];
  confidence: number;
  mode?: string;
  intensity?: 'minimal' | 'standard' | 'extreme';
  working?: 'ask' | 'plan' | 'doit';
  notes?: string[];
  plan?: ExpertPlanStep[];
  execution?: ExpertExecution;
}

/** Result of the chat endpoint: resolves @mentions and analyzes each under a mode. */
export interface ExpertChatResult {
  mentioned: string[];
  mode: string;
  analyses: ExpertAnalysis[];
  note?: string;
}

export interface HarnessAdapter {
  id: string;
  name: string;
  available: boolean;
  command: string | null;
  best_practices: string[];
}

export interface HarnessResult {
  adapter: string;
  task: string;
  steps: string[];
  diffs: string[];
  status: string;
  duration_ms: number;
}

export interface KBChunk {
  text: string;
  score: number;
  source: string;
}

export const researchModes = ['layered', 'academic', 'code', 'offline', 'outline', 'legacy'] as const;
export type ResearchMode = typeof researchModes[number];

export interface ResearchEntry {
  selected?: boolean;
  title: string;
  url: string;
  snippet: string;
  source?: string;
  layer?: string;
  content_kind?: string;
  evidence_kind?: string;
  reference_id?: string;
  locator?: string | Record<string, unknown>;
  quality?: { decision?: string; reason?: string };
}

export interface ResearchResult {
  portals?: { title: string; url?: string; access?: string }[];
  query: string;
  results: ResearchEntry[];
  synthesized: string;
  status?: string;
  sources?: { source: string; layer?: string; status: string; count: number; error?: string; http_status?: number }[];
}

export interface KBIngestInput {
  text: string | null;
  path: string | null;
  doc_id: string;
}

export interface KBIngestResult {
  indexed_chunks: number;
}

/* ---------- Overview dashboard (real backend introspection) ---------- */

export interface HealthStatus {
  status: string;
  service: string;
}

export interface MemoryBackendInfo {
  active: 'core' | 'local';
  is_core_store: boolean;
  fallback: boolean;
  db_path: string | null;
  backend: string;
}

export interface NativeCapabilities {
  memory_7layer: boolean;
  file_intel: boolean;
  knowledge_base: boolean;
  distilled_experts: boolean;
  research: boolean;
  expert_count: number;
  bridge_version: string;
}

export interface CapabilitiesInfo {
  service: string;
  memory_backend: MemoryBackendInfo;
  layers: Record<string, { name: string; capacity: number }>;
  native_capabilities: NativeCapabilities;
}

/* ---------- Agent loop (支柱C) / TTC (支柱B) / LLMLab (支柱A) ---------- */

export interface StepRecord {
  index: number;
  state: string;
  tool: string | null;
  args: Record<string, unknown>;
  ok: boolean;
  detail: Record<string, unknown>;
  error: string | null;
  duration_ms: number;
  is_repair: boolean;
  repaired_index: number | null;
}

export interface AgentRunResult {
  task: string;
  status: 'completed' | 'failed';
  answer: string;
  steps: StepRecord[];
  session_id: string;
  events_file: string;
  rounds_used: number;
}

export interface AgentToolInfo {
  name: string;
  required_args: string[];
  safe_resolve_guarded: boolean;
}

export interface TtcResult {
  strategy: string;
  engine: string;
  answer: string;
  candidates: string[];
  votes: Record<string, number>;
  scores: number[];
  agreement: number;
  meta: Record<string, unknown>;
}

export interface BudgetPlan extends Record<string, unknown> {
  difficulty: string;
  n_candidates: number;
  max_rounds: number;
  effort: string;
}

export interface TokenizeResult {
  ids: number[];
  n_tokens: number;
  trace: Array<{ pair: [number, number]; new_id: number; tokens_before: number; tokens_after: number }>;
  compression: number;
  vocab_size: number;
  decoded_roundtrip_ok: boolean;
}

export interface ForwardResultDTO {
  config: { vocab_size: number; dim: number; n_heads: number; n_layers: number; block_size: number };
  tokens: number[];
  loss: number | null;
  logits_head: number[];
  attention: number[][][][]; // [layer][head][query][key]
}

/* ---------- Studio (制片台) read-only index ---------- */
export interface StudioShotSummary {
  id: string;
  index: number | null;
  title: string;
  status: string;
  durationSec: number | null;
  assetCount: number;
  /** 唯一的镜头-资产持久指针（studio schema v1）；UI 里那个 selectedAssetId 只是临时 ref。 */
  firstFrameAssetId: string | null;
  /** 导演为本镜选定的成片（studio 新增字段）；未选为 null，不补默认值。 */
  selectedClipAssetId: string | null;
}

export interface StudioProjectSummary {
  id: string;
  file: string;
  title: string;
  schemaVersion: number | null;
  revision: number | null;
  createdAt: string | null;
  updatedAt: string | null;
  sceneCount: number;
  shotCount: number;
  assetCount: number;
  jobCounts: Record<string, number>;
  lastJob: { id: string; status: string; progress: number | null; errorCode: string | null } | null;
  shots: StudioShotSummary[];
}

export interface StudioAssetRef {
  id: string;
  kind: string;
  shotId: string | null;
  relPath: string;
  createdAt: string | null;
}

export interface StudioProjectsResponse {
  root: string;
  projects: StudioProjectSummary[];
  errors: Array<{ file: string; message: string }>;
}

/** One row of the cross-project asset library. `exists`/`sizeBytes` are measured
 *  by the backend against the real file — a row with `exists:false` means the
 *  project references something that is no longer on disk. */
export interface StudioAssetRow {
  id: string;
  kind: string;
  projectId: string;
  projectTitle: string;
  shotId: string | null;
  shotTitle: string;
  relPath: string;
  createdAt: string | null;
  sizeBytes: number;
  exists: boolean;
}

export interface StudioAssetsResponse {
  root: string;
  assets: StudioAssetRow[];
  errors: Array<{ file: string; message: string }>;
}

export type AuditSeverity = 'error' | 'warn' | 'info';

/** 一条巡检结论。每条都对应一个可核对的事实（文件不在、指针悬空、任务失败…）。 */
export interface AuditFinding {
  code: string;
  severity: AuditSeverity;
  message: string;
  projectId: string;
  projectTitle: string;
  shotId?: string | null;
  shotTitle?: string | null;
  assetId?: string;
  relPath?: string;
  jobId?: string;
  firstFrameAssetId?: string;
  selectedClipAssetId?: string;
  declaredBytes?: number;
  actualBytes?: number;
  file?: string;
}

export interface StudioAuditResponse {
  root: string;
  projects: number;
  findings: AuditFinding[];
  bySeverity: Record<AuditSeverity, number>;
}

export interface StudioProjectDetail extends StudioProjectSummary {
  assets: StudioAssetRef[];
}

/* ---------- 智能体协作看板（agent-board）---------- */

/** 看板任务状态：提交 → 领取 → 交付 → 验收（退回后可再领；取消为终态）。 */
export type BoardTaskStatus =
  | 'submitted'
  | 'claimed'
  | 'delivered'
  | 'accepted'
  | 'rejected'
  | 'cancelled';

/** 验收四态，与 harness.ledger.verdict 同口径。 */
export type BoardVerdict = 'passed' | 'failed' | 'unverified' | 'unknown';

export interface BoardAcceptance {
  verdict: BoardVerdict;
  note: string;
  reviewedBy: string;
  reviewedAt: number;
}

export interface BoardDeliverable {
  answer?: string;
  artifact?: string | null;
  deliveredAt?: number;
  deliveredBy?: string;
  persisted?: boolean | null;
  lastRun?: {
    status: string;
    answer: string;
    sessionId: string;
  } | null;
}

export interface BoardExpertRun {
  role: string;
  mode: string;
  verdict: BoardVerdict | string;
  confidence: number;
  findings: string[];
  recommendations: string[];
  ranAt: number;
}

export interface BoardAgentRun {
  sessionId: string;
  status: string;
  steps: number;
  roundsUsed: number;
  eventsFile: string;
  ranAt: number;
}

export interface BoardTask {
  id: string;
  title: string;
  description: string;
  status: BoardTaskStatus;
  priority: number;
  submittedBy: string;
  claimedBy: string | null;
  deliverable: BoardDeliverable | null;
  acceptance: BoardAcceptance | null;
  reviews: BoardAcceptance[];
  expertRuns: BoardExpertRun[];
  agentRuns: BoardAgentRun[];
  revision: number;
  createdAt: number;
  updatedAt: number;
}

export interface BoardTasksResponse {
  tasks: BoardTask[];
  errors: Array<{ file: string; message: string }>;
  counts: Record<string, number>;
}
