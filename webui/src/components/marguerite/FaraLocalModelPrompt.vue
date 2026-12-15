<!--
FaraLocalModelPrompt.vue — 本地模型采用提示弹窗。
启用 Computer Use 且本机环境符合（vLLM 端点可达）且用户未选“不再提示”
时，由宿主（BrowserControlPanel 的「开始控制」入口）弹出一次，询问
是否采用本地 Fara-7B 增强与节省计费。

文案必须写清四件事（缺一不可）：
1. 本地推理不消耗积分（不走中转站、不产生上游账单）；
2. Fara-7B 是实验性模型，须沙箱运行；
3. 关键点（购买、付款、发邮件、登录、提交申请等）必须停下等用户确认；
4. WebVoyager 73.5% 是厂商自述，不在弹窗里引用任何基准分数。

三选一：。
弹窗只做选择，不真的注册模型：选“采用”后宿主再调
useComputerUseLocalModel 的 chooseLocalModel()（经 onAdoptLocalModel
回调把 computer-use 角色指向本地 fara-7b）；未接线时只记偏好，
不伪造“已注册”。
-->
<template>
<div
v-if="open"
class="fara-prompt__backdrop"
data-testid="fara-prompt"
@click.self="onClose"
>
<section
class="fara-prompt"
:data-mode="mode"
:style="cssVars"
role="dialog"
aria-modal="true"
aria-labelledby="fara-prompt-title"
aria-describedby="fara-prompt-body"
>
<header class="fara-prompt__header">
<h2 id="fara-prompt-title" class="fara-prompt__title">{{ t('faraPrompt.title') }}</h2>
<p class="fara-prompt__subtitle">{{ t('faraPrompt.subtitle') }}</p>
</header>

<div id="fara-prompt-body" class="fara-prompt__body">
<ul class="fara-prompt__points">
<li class="fara-prompt__point">
<strong>{{ t('faraPrompt.noCreditsLabel') }}</strong>{{ t('faraPrompt.noCredits') }}
</li>
<li class="fara-prompt__point">
<strong>{{ t('faraPrompt.experimentalLabel') }}</strong>{{ t('faraPrompt.experimental') }}
</li>
<li class="fara-prompt__point">
<strong>{{ t('faraPrompt.confirmLabel') }}</strong>{{ t('faraPrompt.confirm') }}
</li>
</ul>
<p class="fara-prompt__env" data-testid="fara-prompt-env">
{{ t('faraPrompt.env', { verdict: verdictLabel, vllm: vllmStateLabel }) }}
<span v-if="vllmLatencyMs!== null">{{ t('faraPrompt.envLatency', { ms: vllmLatencyMs }) }}</span>
<span v-if="notes.length"> · {{ notes.join(' ')}}</span>
</p>
<p v-if="missing.length" class="fara-prompt__missing" data-testid="fara-prompt-missing">
{{ t('faraPrompt.missing', { items: missing.join(' ')}) }}
</p>
</div>

<div class="fara-prompt__actions">
<button
type="button"
class="fara-prompt__btn fara-prompt__btn--primary"
data-testid="fara-prompt-use-local"
@click="onChooseLocal"
>
{{ t('faraPrompt.useLocal') }}
</button>
<button
type="button"
class="fara-prompt__btn"
data-testid="fara-prompt-use-cloud"
@click="onChooseCloud"
>
{{ t('faraPrompt.useCloud') }}
</button>
<button
type="button"
class="fara-prompt__btn fara-prompt__btn--quiet"
data-testid="fara-prompt-never-ask"
@click="onDismissForever"
>
{{ t('faraPrompt.neverAsk') }}
</button>
</div>
<p class="fara-prompt__hint">
{{ t('faraPrompt.hint') }}
</p>
</section>
</div>
</template>

<script setup lang="ts">
import { computed} from 'vue'
import type { CSSProperties} from 'vue'
import { useI18n } from 'vue-i18n'
import { modeCssVars} from './tokens'
import type { ModeId} from './tokens'
import { faraVerdictLabel} from '../../composables/useComputerUseLocalModel'
import type { FaraEnvironmentVerdict} from '../../composables/useComputerUseLocalModel'

const { t } = useI18n()

export interface FaraLocalModelPromptProps {
/** 弹窗是否打开（宿主按 shouldShowFaraPrompt 的结果控制）。 */
open?: boolean
mode?: ModeId
verdict?: FaraEnvironmentVerdict
/** vLLM 端点状态文案（reachable / unreachable / unverified）。 */
vllmStateLabel?: string
vllmLatencyMs?: number | null
/** 环境检测的 notes / missing（原文展示，不改写）。 */
notes?: string[]
missing?: string[]
}

const props = withDefaults(defineProps<FaraLocalModelPromptProps>(), {
open: false,
mode: 'coding',
verdict: 'ready',
vllmStateLabel: '可达',
vllmLatencyMs: null,
notes: () => [],
missing: () => [],
})

const emit = defineEmits<{
(e: 'choose-local'): void
(e: 'choose-cloud'): void
(e: 'dismiss-forever'): void
/** 点遮罩 / 关闭：只关本次弹窗，不记偏好，下次还会再问。 */
(e: 'close'): void
}>()

const cssVars = computed<CSSProperties>(() => modeCssVars(props.mode) as CSSProperties)
const verdictLabel = computed(() => faraVerdictLabel(props.verdict))

function onChooseLocal(): void {
emit('choose-local')
}

function onChooseCloud(): void {
emit('choose-cloud')
}

function onDismissForever(): void {
emit('dismiss-forever')
}

function onClose(): void {
emit('close')
}
</script>

<style scoped>
.fara-prompt__backdrop {
position: fixed;
inset: 0;
display: flex;
align-items: center;
justify-content: center;
padding: var(--sp-4);
background: var(--shade-45);
z-index: 100;
}
.fara-prompt {
width: min(480px, 100%);
display: flex;
flex-direction: column;
gap: var(--sp-4);
padding: 20px;
background: var(--mode-surface);
color: var(--mode-ink);
border: 1px solid var(--mode-border);
border-radius: var(--radius-xl);
font-family: var(--font-body);
box-shadow: 0 12px 40px var(--shade-25);
}
.fara-prompt__title {
margin: 0;
font-size: var(--fs-md);
}
.fara-prompt__subtitle {
margin: var(--sp-2) 0 0;
font-size: 13px;
color: var(--mode-muted);
line-height: 1.5;
}
.fara-prompt__points {
list-style: none;
margin: 0;
padding: 0;
display: flex;
flex-direction: column;
gap: var(--sp-2);
}
.fara-prompt__point {
font-size: 13px;
line-height: 1.6;
padding: var(--sp-3) var(--sp-3);
border: 1px solid var(--mode-border);
border-radius: var(--radius-md);
background: var(--mode-bg);
}
.fara-prompt__env,
.fara-prompt__missing {
margin: var(--sp-3) 0 0;
font-size: 12px;
color: var(--mode-muted);
line-height: 1.5;
}
.fara-prompt__actions {
display: flex;
flex-wrap: wrap;
gap: var(--sp-2);
}
.fara-prompt__btn {
cursor: pointer;
border: 1px solid var(--mode-border);
border-radius: 999px;
background: var(--mode-surface-raised);
color: var(--mode-ink);
padding: 8px 18px;
font: inherit;
font-size: 13px;
}
.fara-prompt__btn--primary {
background: var(--mode-accent);
color: var(--mode-bg);
border-color: transparent;
}
.fara-prompt__btn--quiet {
border-color: transparent;
background: transparent;
color: var(--mode-muted);
}
.fara-prompt__hint {
margin: 0;
font-size: 12px;
color: var(--mode-muted);
line-height: 1.5;
}
</style>
