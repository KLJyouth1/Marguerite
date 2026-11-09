import EdgDecisionWorkbench from './EdgDecisionWorkbench.vue'

type Props = InstanceType<typeof EdgDecisionWorkbench>['$props']
type Emit = InstanceType<typeof EdgDecisionWorkbench>['$emit']

const asset: Props['asset'] = {
  id: 'edg-typecheck',
  name: '类型核对夹具',
  tags: ['typecheck'],
  summary: '仅用于隔离编译，不连接宿主。',
  author: 'typecheck',
  visibility: 'personal',
  version: '1.0.0',
  depends_on_plugins: [{ name: 'fixture-plugin', version: '1.0.0' }],
  guard_schema: { guard_version: 'edg-guard/v1' },
  success_rate: null,
  token_saved_est: null,
  verification_status: 'unverified',
  source_trace_ref: null,
  share_link: null,
  highRiskTools: ['process.exec'],
  autoReuseEligible: false,
  demo: true,
  nodes: [],
}

const validCard: Props['deliverables'][number] = {
  id: 'card-typecheck',
  artifactRef: 'mock://artifact/typecheck',
  name: '类型核对产物',
  summary: '仅检查事件 payload。',
  filename: 'typecheck.txt',
  mime: 'text/plain',
  bytes: 0,
  quality: 'passed',
  execution: { completed: true },
  mandatorySteps: { total: 1, completed: 1 },
  verificationSteps: { total: 1, passed: 1 },
}

const validProps: Props = {
  asset,
  trace: [],
  threads: [],
  deliverables: [validCard],
  quality: {
    observedHitCount: 0,
    qualityPairedHitCount: 0,
    pairedStepCount: 0,
    pairedNativeTokens: 0,
    pairedCachedTokens: 0,
    netTokenSavedEst: null,
    note: '类型核对，不是指标。',
  },
  standardMessages: [],
  initialCacheEnabled: false,
  initialLayer: 'delivery',
  busy: false,
}

const emit = null as unknown as Emit
emit('cache-update', true)
emit('layer-change', 'trace')
emit('download', validCard)
emit('high-risk-confirm', { assetId: asset.id, context: 'reuse' })
emit('retry-native', { assetId: asset.id, text: '走标准路径' })

// @ts-expect-error 故意传错缓存 payload，必须由类型系统拒绝。
emit('cache-update', 'true')
// @ts-expect-error 故意使用不存在的视图层，必须由类型系统拒绝。
emit('layer-change', 'outside')
// @ts-expect-error 故意传错高危确认的 assetId，必须由类型系统拒绝。
emit('high-risk-confirm', { assetId: 1, context: 'reuse' })
// @ts-expect-error 故意使用不存在的 initialLayer，必须由类型系统拒绝。
const invalidProps: Props = { ...validProps, initialLayer: 'outside' }

void validProps
void invalidProps
