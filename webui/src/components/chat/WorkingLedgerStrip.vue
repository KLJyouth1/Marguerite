<!-- 回合账本条（Working Ledger Strip）：把「本回合已核验到哪」摊成一行。
     与会话顶部的 WorkEvidenceStrip 分工明确：那条数的是**活动量**（步数 / 失败 /
     在跑工具），这条数的是**已核验进度**（验收点覆盖 / 核验项 / 未解项 / 下一步）。
     竞品的状态芯片停在「处理中 4/8」这类进度计数；这条的差异点是 verified 槽只收
     带验证者的条目 —— 门禁放行不等于已核验，所以 gate_passed 与 verified 分开标，
     只有契约级覆盖（coverage）出现时才是绿色。
     纪律：没有账本就不渲染（fast 档回合、新会话、网关重启后都是 null）；默认折叠成
     一行，展开才显示五槽；不加 aria-live（回合收口已有状态播报，这里不重复刷屏）。 -->
<template>
  <div
    v-if="ledger"
    class="working-ledger"
    :data-status="ledger.ledger.status"
    data-testid="working-ledger"
  >
    <button
      type="button"
      class="working-ledger__toggle"
      :aria-expanded="expanded"
      :aria-controls="panelId"
      :title="t('chat.workingLedger.toggleTitle')"
      data-testid="working-ledger-toggle"
      @click="expanded = !expanded"
    >
      <Icon name="shield" :size="13" class="working-ledger__icon" />
      <span class="working-ledger__title">{{ t('chat.workingLedger.title') }}</span>
      <span class="working-ledger__tier" data-testid="working-ledger-tier">{{ tierLabel }}</span>
      <span
        class="working-ledger__chip"
        :class="`working-ledger__chip--${tone}`"
        data-testid="working-ledger-status"
      >
        <span class="working-ledger__dot" aria-hidden="true" />
        {{ statusLabel }}
      </span>
      <span
        v-if="ledger.ledger.coverage"
        class="working-ledger__metric"
        data-testid="working-ledger-coverage"
      >
        {{
          t('chat.workingLedger.coverage', {
            verified: ledger.ledger.coverage.verified,
            required: ledger.ledger.coverage.required,
          })
        }}
      </span>
      <span
        v-else-if="ledger.ledger.verified.length"
        class="working-ledger__metric"
        data-testid="working-ledger-verified-count"
      >
        {{ t('chat.workingLedger.verifiedCount', { count: ledger.ledger.verified.length }) }}
      </span>
      <span
        v-if="ledger.ledger.open.length"
        class="working-ledger__metric working-ledger__metric--open"
        data-testid="working-ledger-open"
      >
        {{ t('chat.workingLedger.openCount', { count: ledger.ledger.open.length }) }}
      </span>
      <Icon
        name="chevronDown"
        :size="12"
        class="working-ledger__chevron"
        :class="{ 'working-ledger__chevron--open': expanded }"
      />
    </button>

    <div
      v-if="expanded"
      :id="panelId"
      class="working-ledger__panel"
      role="region"
      :aria-label="t('chat.workingLedger.title')"
      data-testid="working-ledger-panel"
    >
      <p
        v-if="ledger.ledger.status === 'gate_passed'"
        class="working-ledger__note"
        data-testid="working-ledger-note"
      >
        {{ t('chat.workingLedger.gateNote') }}
      </p>
      <dl class="working-ledger__slots">
        <div class="working-ledger__row">
          <dt class="working-ledger__label">{{ t('chat.workingLedger.slots.goal') }}</dt>
          <dd class="working-ledger__value" data-testid="working-ledger-goal">{{ ledger.ledger.goal }}</dd>
        </div>
        <div class="working-ledger__row">
          <dt class="working-ledger__label">{{ t('chat.workingLedger.slots.core') }}</dt>
          <dd class="working-ledger__value">
            <ul v-if="ledger.ledger.core.length" class="working-ledger__list">
              <li v-for="(item, index) in ledger.ledger.core" :key="`core-${index}`" class="working-ledger__item">
                {{ item }}
              </li>
            </ul>
            <template v-else>{{ t('chat.workingLedger.none') }}</template>
          </dd>
        </div>
        <div class="working-ledger__row">
          <dt class="working-ledger__label">{{ t('chat.workingLedger.slots.verified') }}</dt>
          <dd class="working-ledger__value">
            <ul v-if="ledger.ledger.verified.length" class="working-ledger__list">
              <li
                v-for="(entry, index) in ledger.ledger.verified"
                :key="`verified-${index}`"
                class="working-ledger__item"
              >
                {{ entry.summary }}
                <span class="working-ledger__meta">{{ entry.checker }} · {{ entry.coverage }}</span>
              </li>
            </ul>
            <template v-else>{{ t('chat.workingLedger.none') }}</template>
          </dd>
        </div>
        <div class="working-ledger__row">
          <dt class="working-ledger__label">{{ t('chat.workingLedger.slots.open') }}</dt>
          <dd class="working-ledger__value">
            <ul v-if="ledger.ledger.open.length" class="working-ledger__list">
              <li v-for="(item, index) in ledger.ledger.open" :key="`open-${index}`" class="working-ledger__item">
                {{ item }}
              </li>
            </ul>
            <template v-else>{{ t('chat.workingLedger.none') }}</template>
          </dd>
        </div>
        <div class="working-ledger__row">
          <dt class="working-ledger__label">{{ t('chat.workingLedger.slots.next') }}</dt>
          <dd class="working-ledger__value" data-testid="working-ledger-next">
            {{ ledger.ledger.next || t('chat.workingLedger.none') }}
          </dd>
        </div>
      </dl>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type {
  LedgerProgress,
  LedgerTier,
  WorkingLedgerSnapshot,
} from '@/composables/chat/useWorkingLedger'

type Tone = 'ok' | 'warn' | 'danger' | 'info'

// 键名逐条写死，既让 check-i18n 的源码扫描看得见，也避免拼错键时静默渲染原始 key。
const STATUS_LABEL_KEYS: Record<LedgerProgress, string> = {
  verified: 'chat.workingLedger.status.verified',
  partial: 'chat.workingLedger.status.partial',
  unverified: 'chat.workingLedger.status.unverified',
  gate_passed: 'chat.workingLedger.status.gate_passed',
  blocked: 'chat.workingLedger.status.blocked',
}

// 只有契约级覆盖才是绿色；门禁放行是 info，未核验与部分核验是 warn。
const STATUS_TONES: Record<LedgerProgress, Tone> = {
  verified: 'ok',
  partial: 'warn',
  unverified: 'warn',
  gate_passed: 'info',
  blocked: 'danger',
}

const TIER_LABEL_KEYS: Record<LedgerTier, string> = {
  full: 'chat.workingLedger.tier.full',
  loop: 'chat.workingLedger.tier.loop',
}

const { t } = useI18n()
const props = defineProps<{
  ledger: WorkingLedgerSnapshot | null
}>()
const expanded = ref(false)
const panelId = useId()

const data = computed(() => props.ledger?.ledger ?? null)
const statusLabel = computed(() =>
  data.value ? t(STATUS_LABEL_KEYS[data.value.status]) : '',
)
const tone = computed<Tone>(() => (data.value ? STATUS_TONES[data.value.status] : 'info'))
const tierLabel = computed(() => (data.value ? t(TIER_LABEL_KEYS[data.value.passTier]) : ''))
</script>

<style scoped>
.working-ledger {
  background: color-mix(in srgb, var(--bg-elevated) 55%, transparent);
  border-top: 1px solid var(--hairline);
  color: var(--text-muted);
  flex: 0 0 auto;
  font-size: var(--fs-xs);
}

.working-ledger__toggle {
  align-items: center;
  background: none;
  border: 0;
  color: inherit;
  cursor: pointer;
  display: flex;
  flex-wrap: wrap;
  font: inherit;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-4);
  text-align: left;
  width: 100%;
}

.working-ledger__toggle:hover {
  color: var(--text);
}

.working-ledger__toggle:focus-visible {
  border-radius: var(--radius-control);
  box-shadow: var(--focus-ring);
  outline: none;
}

.working-ledger__icon,
.working-ledger__title {
  color: var(--text);
  flex: 0 0 auto;
}

.working-ledger__title {
  font-weight: 600;
  white-space: nowrap;
}

.working-ledger__tier {
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-dim);
  flex: 0 0 auto;
  line-height: 1;
  padding: var(--sp-1) var(--sp-2);
  white-space: nowrap;
}

.working-ledger__chip {
  align-items: center;
  border-radius: var(--radius-pill);
  display: inline-flex;
  flex: 0 0 auto;
  gap: var(--sp-1);
  line-height: 1;
  padding: var(--sp-1) var(--sp-2);
  white-space: nowrap;
}

.working-ledger__chip--ok {
  background: color-mix(in srgb, var(--ok) 14%, transparent);
  color: var(--ok);
}

.working-ledger__chip--warn {
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  color: var(--warn);
}

.working-ledger__chip--danger {
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
}

.working-ledger__chip--info {
  background: color-mix(in srgb, var(--info) 14%, transparent);
  color: var(--info);
}

.working-ledger__dot {
  background: currentColor;
  border-radius: var(--radius-full);
  height: var(--sp-1);
  width: var(--sp-1);
}

.working-ledger__metric {
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.working-ledger__metric + .working-ledger__metric::before {
  color: var(--text-dim);
  content: '·';
  margin-right: var(--sp-2);
}

.working-ledger__metric--open {
  color: var(--warn);
}

.working-ledger__chevron {
  color: var(--text-dim);
  flex: 0 0 auto;
  margin-left: auto;
  transition: transform var(--dur-fast) var(--ease-standard);
}

.working-ledger__chevron--open {
  transform: rotate(180deg);
}

.working-ledger__panel {
  border-top: 1px solid var(--hairline);
  display: grid;
  gap: var(--sp-2);
  padding: var(--sp-3) var(--sp-4);
}

.working-ledger__note {
  color: var(--info);
  margin: 0;
}

.working-ledger__slots {
  display: grid;
  gap: var(--sp-2);
  margin: 0;
}

.working-ledger__row {
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: max-content minmax(0, 1fr);
}

.working-ledger__label {
  color: var(--text-dim);
  line-height: 1.6;
  white-space: nowrap;
}

.working-ledger__value {
  color: var(--text);
  line-height: 1.6;
  min-width: 0;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.working-ledger__list {
  display: grid;
  gap: var(--sp-1);
  list-style: none;
  margin: 0;
  padding: 0;
}

.working-ledger__item::before {
  color: var(--text-dim);
  content: '•';
  margin-right: var(--sp-2);
}

.working-ledger__meta {
  color: var(--text-dim);
  font-family: var(--font-mono);
  margin-left: var(--sp-2);
}

@media (max-width: 480px) {
  .working-ledger__row {
    gap: var(--sp-1);
    grid-template-columns: 1fr;
  }
}

@media (prefers-reduced-motion: reduce) {
  .working-ledger__chevron {
    transition: none;
  }
}
</style>
