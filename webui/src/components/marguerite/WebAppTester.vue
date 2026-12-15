<!--
  WebAppTester.vue — CodingWorkspace 里的 web 应用测试。
  流程：打开 web 应用 → 按断言清单逐项检查 → 出报告（通过 / 失败 /
  跳过计数 + 每项实际结果 + 时间戳）。

  诚实边界：
  - 测试执行器（真实浏览器驱动或后端命令）尚未实现。没有注入
    `runner` 时，`运行测试` 只会显示“测试执行器未接线”，报告为
    null，断言全部保持 `not-run`——绝不写成通过或失败。
  - 注入 runner 后才真正跑：runner 返回的结果按断言 id 校验映射，
    未返回的断言标 `not-run`，未知 id 的结果丢弃；runner 抛错时
    runState 为 `error` 并原样显示错误信息，不编造通过数。
-->
<template>
  <section
    class="web-tester"
    :data-mode="mode"
    :data-run-state="runState"
    :style="cssVars"
    :aria-label="t('webAppTester.x129')"
  >
    <header class="web-tester__header">
      <h3 class="web-tester__title">{{ t('webAppTester.x130') }}</h3>
      <p v-if="targetUrl" class="web-tester__target" data-testid="tester-target">
{{ t('expertCenter.rerunGoalOnly') }} {{ targetUrl }}
      </p>
      <p v-else class="web-tester__target" data-testid="tester-target">
{{ t('webAppTester.x131') }}
      </p>
    </header>

    <p
      v-if="!runner"
      class="web-tester__not-wired"
      data-testid="tester-not-wired"
      role="note"
    >
{{ t('webAppTester.x132') }}
{{ t('webAppTester.x133') }}
    </p>
    <p
      v-if="runState === 'error' && lastError"
      class="web-tester__error"
      data-testid="tester-error"
      role="alert"
    >
{{ t('webAppTester.x134') }} {{ lastError }}
    </p>

    <ul class="web-tester__assertions" :aria-label="t('webAppTester.x135')">
      <li
        v-for="assertion in assertions"
        :key="assertion.id"
        class="web-tester__assertion"
        :data-testid="`tester-assertion-${assertion.id}`"
        :data-assertion-status="resultOf(assertion.id).status"
      >
        <span
          class="web-tester__assertion-status"
          :data-testid="`tester-assertion-status-${assertion.id}`"
        >
          {{ assertionStatusLabel(resultOf(assertion.id).status) }}
        </span>
        <span class="web-tester__assertion-label">{{ assertion.label }}</span>
        <span v-if="assertion.expected" class="web-tester__assertion-expected">
{{ t('webAppTester.x136') }} {{ assertion.expected }}
        </span>
        <span
          v-if="resultOf(assertion.id).actual"
          class="web-tester__assertion-actual"
          :data-testid="`tester-assertion-actual-${assertion.id}`"
        >
{{ t('webAppTester.x137') }} {{ resultOf(assertion.id).actual }}
        </span>
        <span
          v-if="resultOf(assertion.id).message"
          class="web-tester__assertion-message"
        >
          {{ resultOf(assertion.id).message }}
        </span>
      </li>
    </ul>
    <p v-if="!assertions.length" class="web-tester__empty">{{ t('webAppTester.x138') }}</p>

    <div class="web-tester__actions">
      <button
        type="button"
        class="web-tester__run"
        data-testid="tester-run"
        :disabled="runState === 'running' || !assertions.length"
        @click="runTests"
      >
        {{ runState === 'running' ? t('webAppTester.x139') : t('chat.turnSuggestions.runTests') }}
      </button>
    </div>

    <div
      v-if="report"
      class="web-tester__report"
      data-testid="tester-report"
      role="status"
    >
      <h4 class="web-tester__report-title">{{ t('webAppTester.x140') }}</h4>
      <p class="web-tester__report-summary" data-testid="tester-report-summary">
        {{ report.passed }} {{ t('webAppTester.x141') }} {{ report.failed }} {{ t('webAppTester.x142') }} {{ report.skipped }} {{ t('webAppTester.x143') }}
        {{ report.notRun }} {{ t('webAppTester.x144') }}
      </p>
      <p class="web-tester__report-time" data-testid="tester-report-time">
{{ t('webAppTester.x145') }} {{ report.ranAt }}
      </p>
      <p v-if="report.failed > 0" class="web-tester__report-verdict">
{{ t('webAppTester.x146') }}
      </p>
      <p v-else-if="report.passed > 0" class="web-tester__report-verdict">
{{ t('webAppTester.x147') }}
      </p>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import type { CSSProperties } from 'vue'
import { modeCssVars } from './tokens'
import type { ModeId } from './tokens'
import {
  assertionStatusLabel,
  mapRunnerResults,
  summarizeResults,
} from './webAppTester'
import type {
  AssertionResult,
  WebAppAssertion,
  WebAppTestReport,
  WebAppTestRunState,
  WebAppTestRunner,
} from './webAppTester'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

export interface WebAppTesterProps {
  mode?: ModeId
  targetUrl?: string | null
  assertions?: WebAppAssertion[]
  runner?: WebAppTestRunner | null
}

const props = withDefaults(defineProps<WebAppTesterProps>(), {
  mode: 'coding',
  targetUrl: null,
  assertions: () => [],
  runner: null,
})

const emit = defineEmits<{
  (e: 'test-finished', report: WebAppTestReport | null): void
}>()

const cssVars = computed<CSSProperties>(() => modeCssVars(props.mode) as CSSProperties)

const runState = ref<WebAppTestRunState>('idle')
const results = ref<Map<string, AssertionResult>>(new Map())
const report = ref<WebAppTestReport | null>(null)
const lastError = ref<string | null>(null)

const NOT_RUN: AssertionResult = { id: '', status: 'not-run' }

function resultOf(id: string): AssertionResult {
  return results.value.get(id) ?? { ...NOT_RUN, id }
}

async function runTests(): Promise<void> {
  if (runState.value === 'running' || props.assertions.length === 0) return
  lastError.value = null
  if (!props.runner) {
    runState.value = 'not-wired'
    report.value = null
    results.value = new Map()
    emit('test-finished', null)
    return
  }
  runState.value = 'running'
  results.value = new Map(
    props.assertions.map((a) => [a.id, { id: a.id, status: 'pending' as const }]),
  )
  try {
    const raw = await props.runner(props.assertions, props.targetUrl)
    results.value = mapRunnerResults(props.assertions, raw)
    report.value = summarizeResults(props.assertions, results.value)
    runState.value = 'done'
    emit('test-finished', report.value)
  } catch (error) {
    lastError.value = error instanceof Error ? error.message : 'Test runner failed'
    results.value = new Map()
    report.value = null
    runState.value = 'error'
    emit('test-finished', null)
  }
}
</script>

<style scoped>
.web-tester {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-4);
  background: var(--mode-surface);
  color: var(--mode-ink);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-md);
  font-family: var(--font-body);
}
.web-tester__title {
  margin: 0;
  font-size: var(--fs-md);
}
.web-tester__target {
  margin: var(--sp-1) 0 0;
  font-size: 13px;
  color: var(--mode-muted);
  font-family: var(--font-mono);
  word-break: break-all;
}
.web-tester__not-wired,
.web-tester__error {
  margin: 0;
  padding: var(--sp-3) var(--sp-3);
  border-radius: var(--radius-sm);
  border: 1px dashed var(--mode-border);
  color: var(--mode-muted);
  font-size: 13px;
  line-height: 1.5;
}
.web-tester__error {
  border-color: var(--mode-error);
  color: var(--mode-error);
}
.web-tester__assertions {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.web-tester__assertion {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1) var(--sp-3);
  align-items: baseline;
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-sm);
  padding: var(--sp-3) var(--sp-3);
  background: var(--mode-bg);
  font-size: 13px;
}
.web-tester__assertion[data-assertion-status='passed'] .web-tester__assertion-status {
  color: var(--mode-success);
}
.web-tester__assertion[data-assertion-status='failed'] .web-tester__assertion-status {
  color: var(--mode-error);
}
.web-tester__assertion-status {
  font-weight: 600;
}
.web-tester__assertion-expected,
.web-tester__assertion-actual,
.web-tester__assertion-message {
  color: var(--mode-muted);
  width: 100%;
}
.web-tester__empty {
  color: var(--mode-muted);
  font-size: 13px;
  margin: 0;
}
.web-tester__run {
  cursor: pointer;
  border: none;
  border-radius: 999px;
  background: var(--mode-accent);
  color: var(--mode-bg);
  padding: 8px 18px;
  font: inherit;
  font-size: 13px;
}
.web-tester__run:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}
.web-tester__report {
  border-top: 1px solid var(--mode-border);
  padding-top: var(--sp-3);
}
.web-tester__report-title {
  margin: 0 0 var(--sp-1);
  font-size: 13px;
}
.web-tester__report-summary {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
}
.web-tester__report-time {
  margin: var(--sp-1) 0 0;
  font-size: 12px;
  color: var(--mode-muted);
}
.web-tester__report-verdict {
  margin: var(--sp-2) 0 0;
  font-size: 13px;
}
</style>
