<!-- Viky 数字生命体 · 共享大脑视图
     PSI 意识引擎（Aris Brain）的前端具身面板：
       · 八维实时情感波动（valence/arousal/curiosity/confidence/connection/growth/certainty/existence）
       · Φ 自我存在感（0.999 封顶）
       · 相位节律（白天学习 / 夜间离线整合）
       · 因果推理引擎规模 + PSI 循环计数 + 学习计数
    全程只读真实引擎状态（brain.status），绝无模拟。
    另聚合「共享大脑」的本地资产规模：知识库页数 / 图谱节点边 / 记忆。

     瓣光 P2 重排：Φ 环 + 八维（两列刻度条）+ 相位带，全部走 --mv-* 令牌；
     无快照时走「三点 + 一句真话」空态，不用 0 值/50% 默认值冒充读数。
-->
<template>
  <div class="brain-view">
    <header class="brain-head">
      <p class="brain-eyebrow">SHARED BRAIN · PSI</p>
      <h1 class="brain-title">🧠 Viky · 共享大脑</h1>
      <p class="brain-sub">
        数字生命体意识引擎（PSI · 量子认知 · 全局工作空间）——LLM 是语言皮层，PSI 大脑循环先行。
      </p>
    </header>

    <p v-if="statusNotice" class="brain-notice brain-notice--warn">{{ statusNotice }}</p>

    <!-- 空态：等待态用三点 + 一句真话，不铺假进度条，也不留 0.000 假读数 -->
    <section v-if="!hasSnapshot" class="brain-empty" role="status">
      <span class="brain-empty__dots" aria-hidden="true"><i></i><i></i><i></i></span>
      <span class="brain-empty__text">无引擎快照，情感维度不展示（而非按 50% 默认值填充）。</span>
    </section>

    <template v-else>
      <!-- 速览：Φ 环（左） + 八维刻度（右） -->
      <section class="brain-mini" aria-label="Φ / 八维">
        <div class="brain-phi" :class="`brain-phi--${moodClass}`">
          <svg class="brain-phi__ring" viewBox="0 0 200 200" aria-hidden="true">
            <circle class="brain-phi__track" cx="100" cy="100" r="88" />
            <circle class="brain-phi__fill" cx="100" cy="100" r="88" :style="{ strokeDashoffset: phiOffset }" />
          </svg>
          <div class="brain-phi__readout">
            <b class="brain-phi__val">{{ phi.toFixed(3) }}</b>
            <span class="brain-phi__k">自我存在感 Φ</span>
          </div>
        </div>

        <div class="brain-dims">
          <div v-for="d in dims" :key="d.key" class="brain-dim">
            <span class="brain-dim__label">{{ d.emoji }} {{ d.label }}</span>
            <div class="brain-dim__track">
              <i class="brain-dim__fill" :style="{ width: `${Math.round(d.value * 100)}%` }" />
            </div>
            <span class="brain-dim__val">{{ Math.round(d.value * 100) }}%</span>
          </div>
        </div>
      </section>

      <!-- 运行读数：相位带 + 计数（刻度只编码数量，不做装饰） -->
      <section class="brain-card">
        <div class="brain-card__hd">
          <h2 class="brain-card__title">相位节律</h2>
          <span class="brain-card__meta">{{ circadian }}</span>
        </div>
        <div class="brain-scale" aria-hidden="true"><i v-for="n in 24" :key="n"></i></div>
        <div class="brain-readout">
          <span class="brain-readout__kv"><b>{{ cycleCount }}</b> 循环</span>
          <span class="brain-readout__kv"><b>{{ learnedCount }}</b> 学习</span>
          <span class="brain-readout__kv"><b>{{ causalEdges }}</b> 因果边</span>
          <span class="brain-readout__kv"><b>{{ dominantMood }}</b> 主导情绪</span>
        </div>
      </section>
    </template>

    <!-- 共享大脑 · 本地资产 -->
    <section class="brain-card">
      <div class="brain-card__hd">
        <h2 class="brain-card__title">共享大脑 · 本地知识资产</h2>
      </div>
      <div class="brain-assets">
        <div class="brain-asset" v-for="a in assets" :key="a.label">
          <div class="brain-asset__num">{{ a.count }}</div>
          <div class="brain-asset__label">{{ a.label }}</div>
        </div>
      </div>
      <p class="brain-assets-note">
        共享大脑 = 全本地知识库（kb BM25×向量混合检索）+ 记忆（感官/短时/长时三级）+ 关系图谱 + 代码智能索引。所有任务先经过 PSI 大脑循环，再由 LLM 语言皮层输出——大脑与执行层分离。
      </p>
    </section>

    <!-- 操作 -->
    <section class="brain-card brain-actions">
      <button class="brain-btn" :disabled="cycleBusy" @click="runPsiCycle">🔄 触发一次 PSI 循环</button>
      <button class="brain-btn" @click="refresh">🔄 刷新状态</button>
      <span v-if="cycleNotice" class="brain-notice">{{ cycleNotice }}</span>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'

interface BrainSnapshot {
  emotion?: Record<string, number>
  dominant_mood?: string
  circadian?: string
  phi_existence?: string | number
  cycle_count?: number
  learned_count?: number
  causal_edges?: number
  last_broadcast?: number
}

const rpc = useRpcStore()
const brain = ref<BrainSnapshot | null>(null)
const cycleBusy = ref(false)
const cycleNotice = ref('')
let timer: ReturnType<typeof setInterval> | null = null

const DIMS: { key: string; label: string; emoji: string }[] = [
  { key: 'valence', label: '愉悦', emoji: '😊' },
  { key: 'arousal', label: '唤醒', emoji: '⚡' },
  { key: 'curiosity', label: '好奇', emoji: '🔍' },
  { key: 'confidence', label: '自信', emoji: '💪' },
  { key: 'connection', label: '连接', emoji: '💞' },
  { key: 'growth', label: '成长', emoji: '🌱' },
  { key: 'certainty', label: '确定感', emoji: '🧭' },
  { key: 'existence', label: '存在感', emoji: '✨' },
]

const phi = computed(() => {
  const v = parseFloat(String(brain.value?.phi_existence ?? '0.5'))
  return Number.isFinite(v) ? v : 0.5
})
const dominantMood = computed(() => brain.value?.dominant_mood ?? '—')
const circadian = computed(() => brain.value?.circadian ?? '—')
const cycleCount = computed(() => brain.value?.cycle_count ?? 0)
const learnedCount = computed(() => brain.value?.learned_count ?? 0)
const causalEdges = computed(() => brain.value?.causal_edges ?? 0)

/** Φ 环周长（r=88 → 2πr ≈ 552.9），用 dashoffset 表示占比，不画第二套读数。 */
const PHI_CIRCUMFERENCE = 552
const phiOffset = computed(() => {
  const ratio = Math.max(0, Math.min(1, phi.value))
  return `${(PHI_CIRCUMFERENCE * (1 - ratio)).toFixed(1)}`
})

const dims = computed(() =>
  DIMS.map((d) => ({
    ...d,
    value: Number(brain.value?.emotion?.[d.key] ?? 0.5),
  })),
)

const moodClass = computed(() => {
  const m = dominantMood.value.toLowerCase()
  if (m.includes('positive') || m.includes('joy') || m.includes('happy')) return 'happy'
  if (m.includes('sad') || m.includes('negative')) return 'sad'
  if (m.includes('anxious') || m.includes('fear')) return 'anxious'
  if (m.includes('confused') || m.includes('curious')) return 'curious'
  return 'neutral'
})

const assets = ref<{ label: string; count: number }[]>([])
/** 数据可用性 + 探测失败原因：空面板必须说清「为什么空」，绝不显示成 0 值事实。 */
const hasSnapshot = ref(false)
const statusNotice = ref('')

async function refresh(): Promise<void> {
  statusNotice.value = ''
  if (rpc.state !== 'connected') {
    // 未连接时不再静默：否则面板会拿默认值（Φ=0.000、情感 50%）当真实读数展示。
    statusNotice.value = '网关未连接，暂无法读取大脑状态'
    hasSnapshot.value = false
  } else if (!rpc.supportsMethod('brain.status')) {
    statusNotice.value = '本部署未提供 brain.status（PSI 引擎未装入）'
    hasSnapshot.value = false
  } else {
    try {
      const res = await rpc.call<{ ok?: boolean; brain?: BrainSnapshot }>('brain.status', {})
      brain.value = res?.brain ?? null
      hasSnapshot.value = brain.value !== null
      if (!hasSnapshot.value) {
        statusNotice.value = 'brain.status 已响应但未返回引擎快照'
      }
    } catch (e) {
      // 此前这里是静默 catch：引擎报错时面板照旧显示 0 值/50% 默认态，
      // 而文件头又写着「绝无模拟」——自相矛盾。现在如实报错。
      statusNotice.value = `读取大脑状态失败：${e instanceof Error ? e.message : String(e)}`
      hasSnapshot.value = false
    }
  }
  await loadAssets()
}

async function loadAssets(): Promise<void> {
  const next: { label: string; count: number }[] = []
  let failed = 0
  try {
    if (rpc.supportsMethod('pages.list')) {
      const p = await rpc.call<{ pages?: unknown[] }>('pages.list', {})
      next.push({ label: '知识页', count: p?.pages?.length ?? 0 })
    }
  } catch { failed += 1 }
  try {
    if (rpc.supportsMethod('kb.graph.view')) {
      const g = await rpc.call<{ entity_count?: number; edge_count?: number }>('kb.graph.view', {})
      next.push({ label: '图谱实体', count: g?.entity_count ?? 0 })
      next.push({ label: '图谱关系', count: g?.edge_count ?? 0 })
    }
  } catch { failed += 1 }
  assets.value = next
  if (failed > 0) {
    // 静默失败的后果是「资产面板少几格，用户以为是 0」→ 如实标注探测失败项数。
    const note = `有 ${failed} 项资产探测失败（对应格子不展示，勿当 0 计数）`
    statusNotice.value = statusNotice.value ? `${statusNotice.value}；${note}` : note
  }
}

async function runPsiCycle(): Promise<void> {
  cycleBusy.value = true
  cycleNotice.value = ''
  try {
    const res = await rpc.call<{ ok?: boolean; chosen?: string; reason?: Record<string, unknown> }>(
      'brain.psi_cycle',
      { input: '用户在共享大脑面板主动触发的一次思考' },
    )
    cycleNotice.value = res?.ok
      ? `决策：「${res.chosen ?? '—'}」`
      : 'PSI 循环未返回结果'
  } catch (e) {
    cycleNotice.value = `触发失败：${String(e)}`
  } finally {
    cycleBusy.value = false
    await refresh()
  }
}

onMounted(() => {
  void refresh()
  timer = setInterval(() => void refresh(), 4000)
})
onUnmounted(() => {
  if (timer) clearInterval(timer)
  timer = null
})
</script>

<style scoped>
/* 瓣光 P2 · 超脑速览：Φ 环 + 八维 + 相位带。
   颜色 / 圆角 / 时长全部走 --mv-* 令牌（零新增色相），阴影方向统一来自左上。 */
.brain-view {
  display: flex;
  flex-direction: column;
  gap: var(--mv-sp-4);
  margin: 0 auto;
  max-width: 56rem;
  padding: var(--mv-gutter) var(--mv-gutter) var(--mv-sp-6);
}

.brain-head {
  display: flex;
  flex-direction: column;
  gap: var(--mv-sp-1);
}
.brain-eyebrow {
  color: var(--mv-text-ghost);
  font-family: var(--mv-font-mono);
  font-size: var(--mv-fs-micro);
  letter-spacing: var(--mv-track-eyebrow);
  margin: 0;
  text-transform: uppercase;
}
.brain-title {
  font-family: var(--mv-font-display);
  font-size: var(--mv-fs-2xl);
  font-weight: 500;
  letter-spacing: var(--mv-track-display);
  line-height: var(--mv-lh-tight);
  margin: 0;
}
.brain-sub {
  color: var(--mv-text-low);
  font-size: var(--mv-fs-sm);
  margin: 0;
  max-width: 62ch;
}

/* 空态：三点 + 一句真话（与对话屏同一语态，状态不靠动画单独传达）。 */
.brain-empty {
  align-items: center;
  animation: brain-rise var(--mv-dur-enter) var(--mv-ease-out) both;
  background: color-mix(in srgb, var(--mv-lamina) 42%, transparent);
  border: 1px dashed var(--mv-hairline-strong);
  border-radius: var(--mv-petal);
  color: var(--mv-text-low);
  display: flex;
  font-size: var(--mv-fs-sm);
  gap: var(--mv-sp-3);
  padding: var(--mv-sp-5) var(--mv-sp-4);
}
.brain-empty__dots {
  display: inline-flex;
  flex: none;
  gap: var(--mv-sp-1);
}
.brain-empty__dots i {
  animation: brain-dot var(--mv-dur-beat) var(--mv-ease-standard) infinite;
  background: var(--mv-chan-queued);
  border-radius: var(--mv-r-pill);
  display: block;
  height: var(--mv-sp-1);
  opacity: 0.35;
  width: var(--mv-sp-1);
}
.brain-empty__dots i:nth-child(2) { animation-delay: var(--mv-dur-fast); }
.brain-empty__dots i:nth-child(3) { animation-delay: var(--mv-dur-base); }

/* Φ 环 + 八维：两栏，容器查询优先（抽屉宽度下自动落成单栏）。 */
.brain-mini {
  align-items: center;
  background: var(--mv-lamina);
  border: 1px solid var(--mv-hairline);
  border-radius: var(--mv-petal);
  box-shadow: var(--mv-elev-1);
  container-type: inline-size;
  display: grid;
  gap: var(--mv-sp-5);
  grid-template-columns: 12.5rem minmax(0, 1fr);
  padding: var(--mv-sp-5);
}

.brain-phi {
  display: grid;
  height: 12.5rem;
  place-items: center;
  position: relative;
  width: 12.5rem;
  --brain-tone: var(--mv-chan-queued);
}
.brain-phi__ring {
  inset: 0;
  position: absolute;
  transform: rotate(-90deg);
}
.brain-phi__track {
  fill: none;
  stroke: var(--mv-ink-300);
  stroke-width: 1.5;
}
.brain-phi__fill {
  fill: none;
  stroke: var(--brain-tone);
  stroke-dasharray: 552;
  stroke-linecap: round;
  stroke-width: 2.5;
  transition: stroke-dashoffset var(--mv-dur-base) var(--mv-ease-out);
  filter: drop-shadow(0 0 6px color-mix(in srgb, var(--brain-tone) 60%, transparent));
}
.brain-phi__readout {
  display: flex;
  flex-direction: column;
  gap: 2px;
  text-align: center;
}
.brain-phi__val {
  font-family: var(--mv-font-display);
  font-size: var(--mv-fs-3xl);
  font-variant-numeric: tabular-nums;
  font-weight: 500;
  line-height: 1;
}
.brain-phi__k {
  color: var(--mv-text-ghost);
  font-size: var(--mv-fs-micro);
  letter-spacing: var(--mv-track-eyebrow);
}
/* 情绪只换环的色调（取自光谱通道），不换背景、不新造颜色。 */
.brain-phi--happy { --brain-tone: var(--mv-chan-ok); }
.brain-phi--sad { --brain-tone: var(--mv-chan-danger); }
.brain-phi--anxious { --brain-tone: var(--mv-chan-warn); }
.brain-phi--curious { --brain-tone: var(--mv-chan-info); }
.brain-phi--neutral { --brain-tone: var(--mv-chan-queued); }

.brain-dims {
  display: grid;
  gap: var(--mv-sp-2) var(--mv-sp-5);
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.brain-dim {
  align-items: center;
  color: var(--mv-text-mid);
  display: grid;
  font-size: var(--mv-fs-xs);
  gap: var(--mv-sp-2);
  grid-template-columns: 4.75rem minmax(0, 1fr) 2.25rem;
}
.brain-dim__label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.brain-dim__track {
  background: var(--mv-ink-300);
  border-radius: var(--mv-r-xs);
  height: 3px;
  overflow: hidden;
}
.brain-dim__fill {
  background: linear-gradient(90deg, var(--mv-chan-info), var(--brain-tone, var(--mv-chan-queued)));
  border-radius: var(--mv-r-xs);
  display: block;
  height: 100%;
  transition: width var(--mv-dur-base) var(--mv-ease-out);
}
.brain-dim__val {
  color: var(--mv-text-ghost);
  font-family: var(--mv-font-mono);
  font-size: var(--mv-fs-micro);
  font-variant-numeric: tabular-nums;
  text-align: end;
}

@container (max-width: 40rem) {
  .brain-mini {
    grid-template-columns: minmax(0, 1fr);
    justify-items: center;
  }
  .brain-dims {
    grid-template-columns: minmax(0, 1fr);
    width: 100%;
  }
}

.brain-card {
  background: var(--mv-lamina);
  border: 1px solid var(--mv-hairline);
  border-radius: var(--mv-r-card);
  box-shadow: var(--mv-elev-1);
  padding: var(--mv-sp-4);
}
.brain-card__hd {
  align-items: baseline;
  display: flex;
  gap: var(--mv-sp-2);
  margin-bottom: var(--mv-sp-3);
}
.brain-card__title {
  font-family: var(--mv-font-display);
  font-size: var(--mv-fs-lg);
  font-weight: 500;
  margin: 0;
}
.brain-card__meta {
  color: var(--mv-text-ghost);
  font-family: var(--mv-font-mono);
  font-size: var(--mv-fs-micro);
  margin-left: auto;
}

/* 相位带：24 格刻度，每 6 格加长——只编码时间，不做装饰。 */
.brain-scale {
  align-items: end;
  border-bottom: 1px solid var(--mv-hairline);
  display: grid;
  grid-auto-flow: column;
  height: var(--mv-sp-5);
}
.brain-scale i {
  background: var(--mv-hairline-strong);
  display: block;
  height: var(--mv-sp-1);
  width: 1px;
}
.brain-scale i:nth-child(6n + 1) {
  height: var(--mv-sp-2);
}

.brain-readout {
  color: var(--mv-text-low);
  display: flex;
  flex-wrap: wrap;
  font-size: var(--mv-fs-xs);
  gap: var(--mv-sp-2) var(--mv-sp-5);
  margin-top: var(--mv-sp-3);
}
.brain-readout__kv {
  align-items: baseline;
  display: inline-flex;
  gap: 6px;
}
.brain-readout__kv b {
  color: var(--mv-text-hi);
  font-family: var(--mv-font-mono);
  font-size: var(--mv-fs-sm);
  font-variant-numeric: tabular-nums;
  font-weight: 500;
}

.brain-assets {
  display: flex;
  flex-wrap: wrap;
  gap: var(--mv-sp-3);
}
.brain-asset {
  background: color-mix(in srgb, var(--mv-chan-queued) 10%, transparent);
  border-radius: var(--mv-r-sm);
  flex: 1 1 7.5rem;
  padding: var(--mv-sp-3);
  text-align: center;
}
.brain-asset__num {
  color: var(--mv-text-hi);
  font-family: var(--mv-font-display);
  font-size: var(--mv-fs-xl);
  font-variant-numeric: tabular-nums;
  font-weight: 500;
  line-height: 1.1;
}
.brain-asset__label {
  color: var(--mv-text-low);
  font-size: var(--mv-fs-xs);
  margin-top: 2px;
}
.brain-assets-note {
  color: var(--mv-text-low);
  font-size: var(--mv-fs-xs);
  line-height: var(--mv-lh-body);
  margin: var(--mv-sp-3) 0 0;
}

.brain-actions {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--mv-sp-3);
}
.brain-btn {
  background: color-mix(in srgb, var(--mv-chan-queued) 12%, var(--mv-lamina));
  border: 1px solid var(--mv-hairline-strong);
  border-radius: var(--mv-r-control);
  color: var(--mv-text-hi);
  cursor: pointer;
  font: inherit;
  font-size: var(--mv-fs-sm);
  font-weight: 500;
  padding: var(--mv-sp-2) var(--mv-sp-4);
  transition:
    background var(--mv-dur-fast) var(--mv-ease-standard),
    border-color var(--mv-dur-fast) var(--mv-ease-standard);
}
.brain-btn:hover {
  background: color-mix(in srgb, var(--mv-chan-queued) 22%, var(--mv-lamina));
}
.brain-btn:active {
  transform: scale(0.975);
}
.brain-btn:focus-visible {
  box-shadow: var(--mv-focus-ring);
  outline: none;
}
.brain-btn:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

.brain-notice {
  color: var(--mv-chan-info);
  font-size: var(--mv-fs-xs);
}
/* 状态/探测失败提示：用警示色，避免和「操作成功」提示混淆 */
.brain-notice--warn {
  background: color-mix(in srgb, var(--mv-chan-warn) 12%, transparent);
  border: 1px solid color-mix(in srgb, var(--mv-chan-warn) 32%, transparent);
  border-radius: var(--mv-r-sm);
  color: var(--mv-chan-warn);
  margin: 0;
  padding: var(--mv-sp-2) var(--mv-sp-3);
}

@keyframes brain-dot {
  0%,
  100% {
    opacity: 0.28;
  }

  50% {
    opacity: 1;
  }
}

@keyframes brain-rise {
  from {
    opacity: 0;
    transform: translateY(var(--mv-sp-1));
  }

  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .brain-empty,
  .brain-empty__dots i {
    animation: none;
  }
  .brain-btn:active {
    transform: none;
  }
}

/* 移动端伴侣（PWA）≤560px：超脑页单栏 —— Φ 环居顶、八维逐条、动作按钮整宽。
   卡片内的容器查询（40rem）已能塌成单栏，这里按视口再兜一层：
   窄屏先收缩卡片内边距，避免行宽被 padding 吃掉。 */
@media (max-width: 560px) {
  .brain-view {
    gap: var(--mv-sp-3);
    padding: var(--mv-sp-3) var(--mv-sp-3) var(--mv-sp-5);
  }
  .brain-title {
    font-size: var(--mv-fs-xl);
  }
  .brain-mini {
    gap: var(--mv-sp-3);
    grid-template-columns: minmax(0, 1fr);
    justify-items: stretch;
    padding: var(--mv-sp-3);
  }
  .brain-phi {
    height: 10rem;
    margin-inline: auto;
    width: 10rem;
  }
  .brain-dims {
    grid-template-columns: minmax(0, 1fr);
  }
  .brain-actions .brain-btn {
    flex: 1 1 100%;
  }
}
</style>
