<template>
  <section class="budget">
    <div v-if="!budget" class="budget__empty" data-testid="formation-budget-empty">
      <strong>{{ phase === 'disconnected' ? C.budget.emptyDisconnected : C.budget.empty }}</strong>
      <p>{{ C.budget.unitNote }}</p>
    </div>

    <template v-else>
      <div class="control-stat-grid" data-testid="formation-budget-kpi">
        <div class="control-stat control-stat--static">
          <span class="control-stat__label">{{ C.budget.limit }}</span>
          <span class="control-stat__value control-stat__value--mono" data-testid="formation-budget-limit">
            {{ budget.limit === null ? C.budget.noData : formatNumber(budget.limit) }}
          </span>
          <span class="control-stat__hint">{{ budget.unit }} · {{ budget.limitSource }}</span>
        </div>
        <div class="control-stat control-stat--static">
          <span class="control-stat__label">{{ C.budget.used }}</span>
          <span class="control-stat__value control-stat__value--mono" data-testid="formation-budget-used">
            {{ budget.used === null ? (budget.started ? C.budget.noData : C.budget.notStarted) : formatNumber(budget.used) }}
          </span>
          <span class="control-stat__hint">{{ budget.unit }}</span>
        </div>
        <div class="control-stat control-stat--static">
          <span class="control-stat__label">{{ C.budget.remaining }}</span>
          <span class="control-stat__value control-stat__value--mono" data-testid="formation-budget-remaining">
            {{ budget.remaining === null ? (budget.started ? C.budget.noData : C.budget.notStarted) : formatNumber(budget.remaining) }}
          </span>
          <span class="control-stat__hint">{{ budget.unit }}</span>
        </div>
        <div class="control-stat control-stat--static">
          <span class="control-stat__label">{{ C.budget.released }}</span>
          <span class="control-stat__value control-stat__value--mono" data-testid="formation-budget-released">
            {{ budget.released === null ? C.budget.noData : formatNumber(budget.released) }}
          </span>
          <span class="control-stat__hint">{{ budget.unit }}</span>
        </div>
      </div>

      <p class="budget__unit-note">{{ C.budget.unitNote }}</p>

      <div class="control-stat-grid budget__tokens" data-testid="formation-token-kpi">
        <div class="control-stat control-stat--static">
          <span class="control-stat__label">{{ C.budget.totalTokens }}</span>
          <span class="control-stat__value control-stat__value--mono" data-testid="formation-token-total">
            {{ tokens === null || tokens.total === null ? C.budget.noData : formatTokens(tokens.total) }}
          </span>
          <span class="control-stat__hint">{{ C.session.tokensLabel }}</span>
        </div>
        <div class="control-stat control-stat--static">
          <span class="control-stat__label">{{ C.budget.cacheRead }}</span>
          <span class="control-stat__value control-stat__value--mono" data-testid="formation-token-cache">
            {{ tokens === null || tokens.cacheRead === null ? C.budget.noData : formatTokens(tokens.cacheRead) }}
          </span>
          <span class="control-stat__hint">{{ C.budget.cacheFormula }}</span>
        </div>
        <div class="control-stat control-stat--static">
          <span class="control-stat__label">{{ C.budget.cacheRate }}</span>
          <span class="control-stat__value control-stat__value--mono" data-testid="formation-cache-rate">
            {{ tokens === null || tokens.cacheHitRate === null ? C.budget.cacheUnknown : formatPercent(tokens.cacheHitRate) }}
          </span>
          <span class="control-stat__hint">{{ C.budget.cacheFormula }}</span>
        </div>
      </div>

      <section class="control-panel" data-testid="formation-budget-roles">
        <header class="control-panel__head">
          <div>
            <span class="control-panel__eyebrow">ROLES</span>
            <h2 class="control-panel__title">{{ C.budget.rolesTitle }}</h2>
          </div>
        </header>
        <div class="budget-table budget-table--roles" role="table" :aria-label="C.budget.rolesTitle">
          <div class="budget-table__head" role="row">
            <span role="columnheader">{{ C.budget.colRole }}</span>
            <span role="columnheader">{{ C.budget.colShare }}</span>
            <span role="columnheader">{{ C.budget.colGranted }}</span>
            <span role="columnheader">{{ C.budget.colUsed }}</span>
            <span role="columnheader">{{ C.budget.colRemaining }}</span>
            <span role="columnheader">{{ C.budget.colReleased }}</span>
          </div>
          <div v-for="row in budget.roles" :key="row.role" class="budget-table__row" role="row">
            <div class="cell cell--agent" role="cell">
              <span class="cell__ident">
                <span class="cell__label-name">{{ row.role }}</span>
              </span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ row.shareBp === null ? C.budget.noData : formatPercent(row.shareBp / 10000) }}</span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ row.granted === null ? C.budget.noData : formatNumber(row.granted) }}</span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ row.used === null ? C.budget.notStarted : formatNumber(row.used) }}</span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ row.remaining === null ? C.budget.notStarted : formatNumber(row.remaining) }}</span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ row.released === null ? C.budget.noData : formatNumber(row.released) }}</span>
            </div>
          </div>
        </div>
      </section>

      <section class="control-panel" data-testid="formation-node-usage">
        <header class="control-panel__head">
          <div>
            <span class="control-panel__eyebrow">PER NODE</span>
            <h2 class="control-panel__title">{{ C.budget.nodesTitle }}</h2>
          </div>
        </header>
        <div class="budget-table budget-table--nodes" role="table" :aria-label="C.budget.nodesTitle">
          <div class="budget-table__head" role="row">
            <span role="columnheader">{{ C.budget.colNode }}</span>
            <span role="columnheader">{{ C.budget.colStatus }}</span>
            <span role="columnheader">{{ C.budget.colTokens }}</span>
            <span role="columnheader">{{ C.budget.colCost }}</span>
            <span role="columnheader">{{ C.budget.colCache }}</span>
          </div>
          <div v-for="node in nodes" :key="node.id" class="budget-table__row" role="row" :data-testid="`formation-node-usage-${node.id}`">
            <div class="cell cell--agent" role="cell">
              <span class="cell__mark" aria-hidden="true">{{ ROLE_META[node.kind].mark }}</span>
              <span class="cell__ident">
                <span class="cell__label-name">{{ node.id }}</span>
                <span class="cell__role">{{ node.role }}</span>
              </span>
            </div>
            <div class="cell" role="cell">
              <span class="control-pill" :class="STATUS_META[node.state].pill">{{ STATUS_META[node.state].label }}</span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ node.tokensUsed === null ? C.budget.noData : formatTokens(node.tokensUsed) }}</span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ node.costUnits === null ? C.budget.noData : formatNumber(node.costUnits) }}</span>
            </div>
            <div class="cell" role="cell">
              <span class="cell__num">{{ node.cacheReadTokens === null || node.tokensUsed === null ? C.budget.cacheUnknown : formatPercent(node.cacheReadTokens / Math.max(1, node.tokensUsed)) }}</span>
            </div>
          </div>
        </div>
      </section>

      <section class="control-panel" data-testid="formation-releases">
        <header class="control-panel__head">
          <div>
            <span class="control-panel__eyebrow">IDLE RETURN</span>
            <h2 class="control-panel__title">{{ C.budget.released }}</h2>
          </div>
        </header>
        <ul v-if="releases.length" class="release-list">
          <li v-for="release in releases" :key="`${release.role}-${release.poolAfter}`" class="release-row">
            <span class="release-row__role">{{ release.role }}</span>
            <span class="release-row__value">{{ formatNumber(release.returned) }}</span>
            <span class="release-row__pool">{{ C.budget.pool }} {{ formatNumber(release.poolAfter) }}</span>
          </li>
        </ul>
        <p v-else class="release-empty">{{ C.budget.noData }}</p>
      </section>
    </template>
  </section>
</template>

<script setup lang="ts">
import { C, ROLE_META, STATUS_META } from '../copy'
import { formatPercent, formatTokens } from '../format'
import type {
  FormationBudget,
  FormationNode,
  FormationRelease,
  FormationTokenTotals,
} from '../types'

defineProps<{
  budget: FormationBudget | null
  tokens: FormationTokenTotals | null
  nodes: FormationNode[]
  releases: FormationRelease[]
  phase: 'disconnected' | 'compiling' | 'ready' | 'running' | 'done' | 'error'
}>()

function formatNumber(value: number): string {
  return value.toLocaleString('en-US')
}
</script>

<style scoped>
.budget {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.budget__empty {
  background: var(--bg-surface);
  border: 1px dashed var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-4) var(--sp-5);
}

.budget__empty strong {
  color: var(--text);
  font-size: var(--fs-sm);
}

.budget__empty p {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
}

.budget__unit-note {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
  margin: 0;
}

.budget__tokens {
  margin-top: var(--sp-1);
}

.budget-table {
  display: flex;
  flex-direction: column;
}

.budget-table__head,
.budget-table__row {
  align-items: center;
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: minmax(150px, 1.6fr) 92px 72px minmax(110px, 1fr) 84px 88px;
}

.budget-table--roles .budget-table__head,
.budget-table--roles .budget-table__row {
  grid-template-columns: minmax(140px, 1.4fr) 80px 100px 100px 100px 100px;
}

.budget-table--nodes .budget-table__head,
.budget-table--nodes .budget-table__row {
  grid-template-columns: minmax(140px, 1.4fr) 110px 100px 110px 100px;
}

.budget-table__head {
  border-bottom: 1px solid var(--hairline);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  padding-bottom: var(--sp-2);
}

.budget-table__row {
  border-bottom: 1px solid var(--hairline);
  padding: var(--sp-2) 0;
}

.budget-table__row:last-child {
  border-bottom: 0;
}

.cell {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  min-width: 0;
}

.cell__mark {
  background: var(--bg-elevated);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-xs);
  color: var(--text-muted);
  flex: 0 0 auto;
  font-size: var(--fs-2xs);
  font-weight: 700;
  line-height: 1;
  padding: var(--sp-1);
}

.cell__ident {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.cell__label-name {
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cell__role {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.cell__num {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.release-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  list-style: none;
  margin: 0;
  padding: 0;
}

.release-row {
  align-items: baseline;
  border-top: 1px dashed var(--hairline);
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: minmax(0, 1fr) 84px 160px;
  padding-top: var(--sp-2);
}

.release-row:first-child {
  border-top: 0;
  padding-top: 0;
}

.release-row__role {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  overflow-wrap: anywhere;
}

.release-row__value {
  color: var(--ok);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  text-align: right;
}

.release-row__pool {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  text-align: right;
}

.release-empty {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
}

@media (max-width: 1100px) {
  .budget-table__head {
    display: none;
  }

  .budget-table__row {
    align-items: flex-start;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-sm);
    grid-template-columns: repeat(2, minmax(0, 1fr));
    margin-bottom: var(--sp-2);
    padding: var(--sp-3);
    row-gap: var(--sp-2);
  }

  .budget-table--roles .budget-table__row,
  .budget-table--nodes .budget-table__row {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .cell--agent {
    grid-column: 1 / -1;
  }
}

@media (max-width: 640px) {
  .control-stat-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
