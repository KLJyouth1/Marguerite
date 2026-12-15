// 会话引用（`session_refs.*`）的类型化 RPC 入口。
//
// 后端：`core/src/gateway/session_refs/rpc.rs`。安全边界由后端把关：
// 外部消息/工具事件永远是 untrusted_data，物化只读内容寻址产物库。
// 这里只负责把参数名（camelCase）与返回形状固定下来，不做任何本地兜底，
// 也不把失败改写成成功 —— 写型调用一律 queue:false，避免断线重放产生重复副作用。

import { useRpcStore } from '@/stores/rpc';
import type { RpcCallOptions } from '@/lib/rpc';

export type SessionRefVariant = 'raw' | 'redacted';

export interface SessionRefFinding {
  id: string;
  category: string;
  messageId: string;
  field: string;
  rule?: string | null;
}

export interface SessionRefOmittedRange {
  fromMessageId?: string | null;
  toMessageId?: string | null;
  reason: string;
}

export interface SessionRefSelection {
  selectedMessageIds?: string[] | null;
  excludedMessageIds?: string[];
  selectedArtifactIds?: string[] | null;
  excludedArtifactIds?: string[];
  includeToolEvents?: boolean;
  truncated?: boolean;
  omittedRanges?: SessionRefOmittedRange[];
}

export interface SessionRefMessage {
  id: string;
  role: string;
  createdAt?: string | null;
  text: string;
  toolEvents?: unknown[];
}

export interface SessionRefArtifact {
  id: string;
  name: string;
  mime?: string | null;
  sizeBytes?: number;
  sha256?: string;
  relativePath?: string | null;
}

export interface SessionRefAccessGrant {
  subjects?: string[];
  scopes?: string[];
  readOnly?: boolean;
  notBefore?: string | null;
  expiresAt?: string | null;
  grantId?: string;
  authorizedAt?: string | null;
}

export interface SessionRefPermission {
  owner: string;
  subjects?: string[];
  scopes?: string[];
  readOnly?: boolean;
  sessionKey: string;
  workspaceId?: string | null;
  notBefore?: string | null;
  expiresAt?: string | null;
  grantId?: string;
  authorizedAt?: string | null;
  raw?: SessionRefAccessGrant | null;
  redacted?: SessionRefAccessGrant | null;
}

export interface SessionRefSource {
  product?: string;
  adapter?: string;
  adapterVersion?: string;
  importFormat?: string | null;
}

export interface SessionRefSession {
  externalId?: string;
  title?: string;
  startedAt?: string | null;
  endedAt?: string | null;
}

export interface SessionRefProvenance {
  exportedAt?: string | null;
  importedAt?: string;
  parser?: string;
  parserVersion?: string;
  warnings?: string[];
  sourceSha256?: string | null;
}

/** SessionRefPackage v1（后端 model.rs 的序列化形状）。 */
export interface SessionRefPackage {
  schema: string;
  schemaVersion: number;
  packageId: string;
  revision: number;
  variant: SessionRefVariant;
  rawSha256: string;
  packageSha256: string;
  derivedFrom?: string | null;
  createdAt?: string;
  updatedAt?: string;
  source?: SessionRefSource;
  session?: SessionRefSession;
  selection?: SessionRefSelection;
  messages?: SessionRefMessage[];
  artifacts?: SessionRefArtifact[];
  redaction?: {
    status?: string;
    ruleVersion?: string;
    rules?: string[];
    findings?: SessionRefFinding[];
  };
  permission?: SessionRefPermission;
  provenance?: SessionRefProvenance;
}

/** import/get/update/redact/authorize 共用的成功信封。 */
export interface SessionRefEnvelope {
  ok: boolean;
  schema?: string;
  package: SessionRefPackage;
  packageId: string;
  revision: number;
  variant: SessionRefVariant;
  rawSha256: string;
  packageSha256: string;
  grantId: string;
  permission: SessionRefPermission;
  findingCount: number;
  secretFindingCount: number;
  selectedMessageCount: number;
  selectedArtifactCount: number;
}

export interface SessionRefCapability {
  status: 'verified' | 'official-beta' | 'import-only' | 'unavailable' | string;
  integration?: string;
  reason?: string;
  evidence?: string[];
  /** 由 core sources.rs 写入；只有 true 才允许在输入框显示为已接通。 */
  margueriteEnabled?: boolean;
}

export interface SessionRefProduct {
  id: string;
  displayName: string;
  overallStatus?: string;
  lastReviewedAt?: string | null;
  lastRuntimeVerifiedAt?: string | null;
  delegation?: { enabled?: boolean; implementation?: string; reason?: string };
  capabilities?: Record<string, SessionRefCapability>;
}

export interface SessionRefCapabilityRegistry {
  schema?: string;
  reviewedAt?: string;
  products?: SessionRefProduct[];
  capabilityKeys?: string[];
}

export interface SessionRefFormatsResult {
  ok: boolean;
  formats: string[];
  inputEncodings: string[];
  externalAccess: string;
  sourceProducts?: Array<Partial<SessionRefProduct> & { id: string; displayName: string }>;
  capabilityRegistry?: SessionRefCapabilityRegistry;
}

export interface SessionRefParsePreview {
  source?: SessionRefSource;
  session?: SessionRefSession;
  messageCount: number;
  selectedMessageCount: number;
  artifactCount: number;
  characterCount: number;
  startedAt?: string | null;
  endedAt?: string | null;
  warnings?: string[];
  importSummary?: unknown;
}

export interface SessionRefParseResult {
  ok: boolean;
  dryRun: boolean;
  format: string;
  fileCount: number;
  unparsedMessageCount: number;
  attachmentReferenceCount: number;
  codeBlockCount: number;
  toolEventCount: number;
  preview: SessionRefParsePreview;
  findings: SessionRefFinding[];
  findingCount: number;
  secretFindingCount: number;
  /** 解析出的完整包，可直接交给 `session_refs.import` / scan / validate。 */
  package: SessionRefPackage;
}

/** `session_refs.list` 只返回元数据（不含消息正文）。 */
export interface SessionRefListItem {
  packageId: string;
  variant: SessionRefVariant;
  available: boolean;
  revision: number;
  rawSha256?: string | null;
  currentPackageSha256?: string | null;
  updatedAt?: string;
  source?: SessionRefSource;
  session?: SessionRefSession;
  messageCount: number;
  artifactCount: number;
  selectedMessageCount: number;
  selectedArtifactCount: number;
  redaction?: {
    status?: string;
    ruleVersion?: string;
    findingCount?: number;
    secretFindings?: number;
  };
  permission?: {
    readOnly?: boolean;
    sessionKey?: string;
    workspaceId?: string | null;
    expiresAt?: string | null;
    contextScopes?: string[];
    variantGrantId?: string | null;
    variantExpiresAt?: string | null;
  };
  current?: boolean;
}

export interface SessionRefListResult {
  ok: boolean;
  packages: SessionRefListItem[];
  count: number;
}

export interface SessionRefValidateResult {
  ok: boolean;
  valid: boolean;
  packageSha256: string;
  revision: number;
  messageCount: number;
  artifactCount: number;
}

export interface SessionRefScanResult {
  ok: boolean;
  findings: SessionRefFinding[];
  count: number;
  secretCount: number;
  redactionRuleVersion: string;
  rules: string[];
  scannedAt: string;
}

export interface SessionRefRenderResult {
  ok: boolean;
  packageId: string;
  revision: number;
  packageSha256: string;
  grantId: string;
  rendered: string;
  chars: number;
  selectedMessageCount: number;
  omittedRanges: SessionRefOmittedRange[];
  truncated: boolean;
}

export interface SessionRefMaterializedArtifact {
  artifactId: string;
  name: string;
  path: string;
  sha256: string;
  sizeBytes: number;
  dedup: boolean;
  untrusted: boolean;
}

export interface SessionRefMaterializeResult {
  ok: boolean;
  packageId: string;
  workspaceId: string;
  artifacts: SessionRefMaterializedArtifact[];
  count: number;
}

export interface ParseSessionRefParams {
  text: string;
  format?: string;
  filename?: string;
  sourceProduct?: string;
  externalId?: string;
  title?: string;
}

export interface ImportSessionRefContentParams extends Omit<ParseSessionRefParams, 'text'> {
  /** text 与 dataBase64 二选一；二进制文件/ ZIP 走 base64。 */
  text?: string;
  sessionKey: string;
  workspaceId?: string;
  reimport?: boolean;
  /** 二进制文件（含 ZIP）使用标准 base64；与 text 二选一。 */
  dataBase64?: string;
}

/** 写型调用：断线立即失败，避免重放导致重复导入/修订。 */
const WRITE_OPTIONS: RpcCallOptions = { queue: false };

function rpc() {
  return useRpcStore();
}

export function sessionRefFormats(): Promise<SessionRefFormatsResult> {
  return rpc().call<SessionRefFormatsResult>('session_refs.formats', {});
}

/** 只解析预览，不落盘（`dryRun=true`）。 */
export function parseSessionRefContent(
  params: ParseSessionRefParams,
): Promise<SessionRefParseResult> {
  return rpc().call<SessionRefParseResult>('session_refs.parse', { ...params });
}

/** 文本导入：服务端解析后直接入库（JSON / Markdown / TXT / JSONL / ZIP base64）。 */
export function importSessionRefContent(
  params: ImportSessionRefContentParams,
): Promise<SessionRefEnvelope> {
  return rpc().call<SessionRefEnvelope>(
    'session_refs.importContent',
    { ...params },
    WRITE_OPTIONS,
  );
}

/** 包导入：把 parse 预览里的 v1 包原样入库。 */
export function importSessionRef(params: {
  sessionKey: string;
  package: SessionRefPackage;
  workspaceId?: string;
}): Promise<SessionRefEnvelope> {
  return rpc().call<SessionRefEnvelope>(
    'session_refs.import',
    {
      sessionKey: params.sessionKey,
      package: params.package,
      workspaceId: params.workspaceId,
    },
    WRITE_OPTIONS,
  );
}

export function listSessionRefs(params: {
  sessionKey: string;
  variant?: SessionRefVariant;
}): Promise<SessionRefListResult> {
  return rpc().call<SessionRefListResult>('session_refs.list', {
    sessionKey: params.sessionKey,
    variant: params.variant,
  });
}

export function getSessionRef(params: {
  sessionKey: string;
  packageId: string;
  variant?: SessionRefVariant;
}): Promise<SessionRefEnvelope> {
  return rpc().call<SessionRefEnvelope>('session_refs.get', {
    sessionKey: params.sessionKey,
    packageId: params.packageId,
    variant: params.variant,
  });
}

export function updateSessionRefSelection(params: {
  sessionKey: string;
  packageId: string;
  expectedRevision: number;
  expectedPackageSha256: string;
  selection: Record<string, unknown>;
}): Promise<SessionRefEnvelope> {
  return rpc().call<SessionRefEnvelope>(
    'session_refs.update',
    {
      sessionKey: params.sessionKey,
      packageId: params.packageId,
      expectedRevision: params.expectedRevision,
      expectedPackageSha256: params.expectedPackageSha256,
      selection: params.selection,
    },
    WRITE_OPTIONS,
  );
}

export function redactSessionRef(params: {
  sessionKey: string;
  packageId: string;
  expectedRevision: number;
  expectedPackageSha256: string;
  rules?: string[];
}): Promise<SessionRefEnvelope> {
  return rpc().call<SessionRefEnvelope>(
    'session_refs.redact',
    {
      sessionKey: params.sessionKey,
      packageId: params.packageId,
      expectedRevision: params.expectedRevision,
      expectedPackageSha256: params.expectedPackageSha256,
      rules: params.rules,
    },
    WRITE_OPTIONS,
  );
}

export function authorizeSessionRef(params: {
  sessionKey: string;
  packageId: string;
  expectedRevision: number;
  expectedPackageSha256: string;
  permission: Record<string, unknown>;
}): Promise<SessionRefEnvelope> {
  return rpc().call<SessionRefEnvelope>(
    'session_refs.authorize',
    {
      sessionKey: params.sessionKey,
      packageId: params.packageId,
      expectedRevision: params.expectedRevision,
      expectedPackageSha256: params.expectedPackageSha256,
      permission: params.permission,
    },
    WRITE_OPTIONS,
  );
}

export function validateSessionRef(pkg: SessionRefPackage): Promise<SessionRefValidateResult> {
  return rpc().call<SessionRefValidateResult>('session_refs.validate', { package: pkg });
}

export function scanSessionRef(pkg: SessionRefPackage): Promise<SessionRefScanResult> {
  return rpc().call<SessionRefScanResult>('session_refs.scan', { package: pkg });
}

export function renderSessionRef(params: {
  sessionKey: string;
  packageId: string;
  variant?: SessionRefVariant;
  expectedRevision: number;
  expectedPackageSha256: string;
  grantId: string;
  workspaceId: string;
}): Promise<SessionRefRenderResult> {
  return rpc().call<SessionRefRenderResult>('session_refs.render', {
    sessionKey: params.sessionKey,
    packageId: params.packageId,
    variant: params.variant,
    expectedRevision: params.expectedRevision,
    expectedPackageSha256: params.expectedPackageSha256,
    grantId: params.grantId,
    workspaceId: params.workspaceId,
  });
}

export function materializeSessionRef(params: {
  sessionKey: string;
  packageId: string;
  variant?: SessionRefVariant;
  expectedRevision: number;
  expectedPackageSha256: string;
  grantId: string;
  workspaceId: string;
  artifactIds?: string[];
}): Promise<SessionRefMaterializeResult> {
  return rpc().call<SessionRefMaterializeResult>(
    'session_refs.materialize',
    {
      sessionKey: params.sessionKey,
      packageId: params.packageId,
      variant: params.variant,
      expectedRevision: params.expectedRevision,
      expectedPackageSha256: params.expectedPackageSha256,
      grantId: params.grantId,
      workspaceId: params.workspaceId,
      artifactIds: params.artifactIds,
    },
    WRITE_OPTIONS,
  );
}
