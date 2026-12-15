<template>
  <section
    v-if="cards.length || showAdd"
    class="session-refs"
    :aria-label="t('chat.sessionRefs.label')"
    data-testid="session-ref-zone"
  >
    <div v-if="cards.length" class="session-refs__cards">
      <article
        v-for="item in cards"
        :key="item.id"
        class="session-ref-card"
        :data-state="statusFor(item)"
        :data-package-id="item.id"
        data-testid="session-ref-card"
      >
        <button
          type="button"
          class="session-ref-card__main"
          :aria-expanded="previewPackageId === item.id"
          :aria-label="t('chat.sessionRefs.previewCard', { title: item.label })"
          @click="openPreview(item.id)"
        >
          <span class="session-ref-card__source" aria-hidden="true">
            <Icon name="chat" :size="15" />
          </span>
          <span class="session-ref-card__body">
            <span class="session-ref-card__title-row">
              <strong class="session-ref-card__title">{{ item.label }}</strong>
              <span class="session-ref-card__product">{{ productLabel(item) }}</span>
            </span>
            <span class="session-ref-card__meta">
              <span>{{ timeRange(item.sessionRef!) || t('chat.sessionRefs.timeUnknown') }}</span>
              <span>{{ t('chat.sessionRefs.messages', { selected: item.sessionRef!.selectedMessageCount, total: item.sessionRef!.messageCount }) }}</span>
              <span>{{ t('chat.sessionRefs.artifacts', { count: item.sessionRef!.selectedArtifactCount }) }}</span>
            </span>
            <span class="session-ref-card__states">
              <span :data-tone="item.sessionRef!.redactionStatus === 'applied' ? 'ok' : 'muted'">
                {{ item.sessionRef!.redactionStatus === 'applied'
                  ? t('chat.sessionRefs.redactedState', { version: item.sessionRef!.redactionRules.length })
                  : t('chat.sessionRefs.rawState') }}
              </span>
              <span :data-tone="hasContextGrant(item) ? 'ok' : 'warn'">
                {{ hasContextGrant(item) ? t('chat.sessionRefs.authorizedState') : t('chat.sessionRefs.authorizationNeeded') }}
              </span>
              <span v-if="item.sessionRef!.secretFindingCount" data-tone="danger">
                {{ t('chat.sessionRefs.secretHits', { count: item.sessionRef!.secretFindingCount }) }}
              </span>
              <span v-if="item.sessionRef!.selection.truncated" data-tone="warn">
                {{ t('chat.sessionRefs.truncatedState', { count: item.sessionRef!.selection.omittedRanges?.length || 0 }) }}
              </span>
              <span v-if="item.sessionRef!.lastRender" data-tone="muted">
                {{ t('chat.sessionRefs.budgetChars', { count: item.sessionRef!.lastRender.chars }) }}
              </span>
              <span v-if="item.sessionRef!.errorCode" data-tone="danger" :title="item.sessionRef!.errorMessage">
                {{ t('chat.sessionRefs.blockRender', { label: item.label }) }}
                ({{ item.sessionRef!.errorCode }})
              </span>
            </span>
          </span>
        </button>
        <button
          type="button"
          class="session-ref-card__remove"
          :aria-label="t('chat.sessionRefs.remove', { title: item.label })"
          :title="t('chat.sessionRefs.remove')"
          @click="remove(item.id)"
        >
          <Icon name="x" :size="13" />
        </button>
      </article>

      <button
        v-if="showAdd && cards.length < 8"
        type="button"
        class="session-refs__add"
        data-testid="session-ref-add"
        @click="openAdd"
      >
        <Icon name="plus" :size="14" />
        <span>{{ t('chat.sessionRefs.add') }}</span>
      </button>
    </div>

    <button
      v-else-if="showAdd"
      type="button"
      class="session-refs__empty-add"
      data-testid="session-ref-add-empty"
      @click="openAdd"
    >
      <Icon name="chat" :size="14" />
      <span>{{ t('chat.sessionRefs.add') }}</span>
    </button>

    <input
      ref="fileInputEl"
      type="file"
      multiple
      accept=".md,.markdown,.txt,.json,.jsonl,.zip"
      class="hidden"
      data-testid="session-ref-file-input"
      @change="onFiles"
    />

    <div v-if="error" class="session-refs__error" role="alert">{{ error }}</div>
    <div v-if="formatsError" class="session-refs__hint" role="status">
      {{ t('chat.sessionRefs.formatsUnavailable', { error: formatsError }) }}
    </div>

    <ModalShell :open="pickerOpen" layout="grid" padded :transition="false" @overlay="pickerOpen = false">
      <div
        class="session-ref-picker"
        role="dialog"
        aria-modal="true"
        :aria-label="t('chat.sessionRefs.pickerTitle')"
        data-testid="session-ref-picker"
      >
        <header class="session-ref-picker__head">
          <div>
            <h2>{{ t('chat.sessionRefs.pickerTitle') }}</h2>
            <p>{{ t('chat.sessionRefs.pickerHint') }}</p>
          </div>
          <button type="button" class="btn btn--icon btn--ghost" :aria-label="t('common.close')" @click="pickerOpen = false">
            <Icon name="x" :size="17" />
          </button>
        </header>

        <div class="session-ref-picker__actions">
          <button type="button" class="btn btn--primary btn--sm" :disabled="busy" @click="fileInputEl?.click()">
            <Icon name="paperclip" :size="14" />
            {{ t('chat.sessionRefs.chooseFiles') }}
          </button>
          <button type="button" class="btn btn--ghost btn--sm" @click="pasteOpen = !pasteOpen">
            <Icon name="clipboard-read" :size="14" />
            {{ t('chat.sessionRefs.pasteAction') }}
          </button>
          <label class="session-ref-picker__source">
            <span>{{ t('chat.sessionRefs.source') }}</span>
            <select v-model="sourceProduct">
              <option value="">{{ t('chat.sessionRefs.sourceAuto') }}</option>
              <option v-for="product in importSources" :key="product.id" :value="product.id">
                {{ product.displayName }}
              </option>
            </select>
          </label>
        </div>

        <form v-if="pasteOpen" class="session-ref-paste" @submit.prevent="submitPaste">
          <input
            v-model="pasteFilename"
            class="session-ref-paste__filename"
            type="text"
            :placeholder="t('chat.sessionRefs.filenamePlaceholder')"
            :aria-label="t('chat.sessionRefs.filename')"
          >
          <textarea
            v-model="pasteText"
            rows="7"
            :placeholder="t('chat.sessionRefs.pastePlaceholder')"
            :aria-label="t('chat.sessionRefs.pasteLabel')"
          />
          <div class="session-ref-paste__footer">
            <span>{{ t('chat.sessionRefs.pasteSecurity') }}</span>
            <button type="submit" class="btn btn--primary btn--sm" :disabled="busy || !pasteText.trim()">
              {{ busy ? t('chat.sessionRefs.importing') : t('chat.sessionRefs.importPaste') }}
            </button>
          </div>
        </form>

        <div class="session-ref-products">
          <div class="session-ref-products__title">{{ t('chat.sessionRefs.sourcesTitle') }}</div>
          <div class="session-ref-products__grid">
            <div v-for="product in products" :key="product.id" class="session-ref-product">
              <div class="session-ref-product__head">
                <strong>{{ product.displayName }}</strong>
                <span :data-enabled="canImport(product, 'importFile') ? 'true' : 'false'">
                  {{ canImport(product, 'importFile')
                    ? t('chat.sessionRefs.importEnabled')
                    : t('chat.sessionRefs.importOnly') }}
                </span>
              </div>
              <p>{{ capabilityReason(product, 'importFile') }}</p>
              <div class="session-ref-product__capabilities">
                <span>{{ t('chat.sessionRefs.capabilityRead') }}: {{ capabilityLabel(product, 'sessionRead') }}</span>
                <span>{{ t('chat.sessionRefs.capabilityDelegate') }}: {{ capabilityLabel(product, 'delegate') }}</span>
              </div>
              <!-- Task23/24 尚未接通：只展示真实注册表，不提供假委派/恢复按钮。 -->
            </div>
          </div>
          <p v-if="products.length === 0" class="session-ref-picker__empty">
            {{ t('chat.sessionRefs.registryEmpty') }}
          </p>
        </div>
      </div>
    </ModalShell>

    <ModalShell :open="Boolean(activeItem)" layout="grid" padded :transition="false" @overlay="closePreview">
      <div
        v-if="activeItem && activeRef"
        class="session-ref-preview"
        role="dialog"
        aria-modal="true"
        :aria-label="t('chat.sessionRefs.previewTitle', { title: activeItem.label })"
        data-testid="session-ref-preview"
      >
        <header class="session-ref-preview__head">
          <div>
            <h2>{{ activeItem.label }}</h2>
            <p>
              {{ productLabel(activeItem) }} · {{ timeRange(activeRef) || t('chat.sessionRefs.timeUnknown') }}
              · {{ t('chat.sessionRefs.messages', { selected: activeRef.selectedMessageCount, total: activeRef.messageCount }) }}
            </p>
          </div>
          <button type="button" class="btn btn--icon btn--ghost" :aria-label="t('common.close')" @click="closePreview">
            <Icon name="x" :size="17" />
          </button>
        </header>

        <div class="session-ref-preview__safety">
          <div>
            <strong>{{ t('chat.sessionRefs.untrustedTitle') }}</strong>
            <p>{{ t('chat.sessionRefs.untrustedHint') }}</p>
          </div>
          <span v-if="activeRef.secretFindingCount" data-tone="danger">
            {{ t('chat.sessionRefs.secretHits', { count: activeRef.secretFindingCount }) }}
          </span>
          <span v-else data-tone="ok">{{ t('chat.sessionRefs.noSecretHits') }}</span>
        </div>

        <div class="session-ref-preview__toolbar">
          <label class="session-ref-preview__search">
            <Icon name="search" :size="14" />
            <input
              v-model="messageSearch"
              type="search"
              :placeholder="t('chat.sessionRefs.searchMessages')"
              :aria-label="t('chat.sessionRefs.searchMessages')"
            >
          </label>
          <button type="button" class="btn btn--ghost btn--sm" :disabled="Boolean(busyPackageId)" @click="setAllMessages(true)">
            {{ t('chat.sessionRefs.selectAll') }}
          </button>
          <button type="button" class="btn btn--ghost btn--sm" :disabled="Boolean(busyPackageId)" @click="setAllMessages(false)">
            {{ t('chat.sessionRefs.selectNone') }}
          </button>
          <label class="session-ref-preview__check">
            <input
              type="checkbox"
              :checked="activeRef.selection.includeToolEvents === true"
              :disabled="Boolean(busyPackageId)"
              @change="toggleToolEvents(($event.target as HTMLInputElement).checked)"
            >
            {{ t('chat.sessionRefs.includeTools') }}
          </label>
        </div>

        <div class="session-ref-preview__columns">
          <div class="session-ref-preview__messages">
            <label
              v-for="message in visibleMessages"
              :key="message.id"
              class="session-ref-message"
              :data-selected="isMessageSelected(message)"
            >
              <input
                type="checkbox"
                :checked="isMessageSelected(message)"
                :disabled="Boolean(busyPackageId)"
                @change="toggleMessage(message)"
              >
              <span class="session-ref-message__body">
                <span class="session-ref-message__meta">{{ message.role }} · {{ message.id }}</span>
                <span class="session-ref-message__text">{{ message.text }}</span>
                <span v-if="findingFor(message.id)" class="session-ref-message__finding" data-tone="warn">
                  {{ findingLabel(findingFor(message.id)!) }}
                </span>
              </span>
            </label>
            <p v-if="visibleMessages.length === 0" class="session-ref-picker__empty">
              {{ t('chat.sessionRefs.noMessages') }}
            </p>
          </div>

          <aside class="session-ref-preview__side">
            <section>
              <h3>{{ t('chat.sessionRefs.findingsTitle') }}</h3>
              <ul v-if="activeFindings.length" class="session-ref-findings">
                <li v-for="finding in activeFindings" :key="`${finding.id}:${finding.field}`">
                  <span>{{ findingLabel(finding) }}</span>
                  <code>{{ finding.messageId || 'session.title' }}</code>
                </li>
              </ul>
              <p v-else class="session-ref-picker__empty">{{ t('chat.sessionRefs.noFindings') }}</p>
            </section>

            <section>
              <h3>{{ t('chat.sessionRefs.artifactsTitle') }}</h3>
              <label v-for="artifact in activeArtifacts" :key="artifact.id" class="session-ref-preview__check">
                <input
                  type="checkbox"
                  :checked="isArtifactSelected(artifact.id)"
                  :disabled="Boolean(busyPackageId)"
                  @change="toggleArtifact(artifact.id)"
                >
                <span>{{ artifact.name }}</span>
              </label>
              <p v-if="activeArtifacts.length === 0" class="session-ref-picker__empty">
                {{ t('chat.sessionRefs.noArtifacts') }}
              </p>
            </section>

            <section>
              <h3>{{ t('chat.sessionRefs.redactionTitle') }}</h3>
              <label class="session-ref-picker__source">
                <span>{{ t('settings.sessionSpace.refs.variantLabel') }}</span>
                <select
                  :value="activeRef.variant"
                  :disabled="Boolean(busyPackageId)"
                  @change="switchVariant(($event.target as HTMLSelectElement).value as 'raw' | 'redacted')"
                >
                  <option value="raw">{{ t('settings.sessionSpace.refs.variantRaw') }}</option>
                  <option value="redacted">{{ t('settings.sessionSpace.refs.variantRedacted') }}</option>
                </select>
              </label>
              <label v-for="rule in redactionRules" :key="rule" class="session-ref-preview__check">
                <input v-model="activeRules" type="checkbox" :value="rule" :disabled="Boolean(busyPackageId)">
                <code>{{ rule }}</code>
              </label>
              <button
                type="button"
                class="btn btn--ghost btn--sm"
                :disabled="Boolean(busyPackageId) || activeRules.length === 0"
                @click="redactActive"
              >
                {{ t('chat.sessionRefs.redactAction') }}
              </button>
            </section>

            <section>
              <h3>{{ t('chat.sessionRefs.authorizationTitle') }}</h3>
              <p class="session-ref-preview__authorization">
                {{ t('chat.sessionRefs.authorizationHint', { session: activeRef.sessionKey, workspace: contextWorkspace || t('chat.sessionRefs.noWorkspace') }) }}
              </p>
              <dl class="session-ref-preview__dl">
                <div><dt>{{ t('chat.sessionRefs.revision') }}</dt><dd>{{ activeRef.revision }}</dd></div>
                <div><dt>{{ t('chat.sessionRefs.grant') }}</dt><dd><code>{{ activeRef.grantId || '—' }}</code></dd></div>
                <div><dt>{{ t('chat.sessionRefs.expires') }}</dt><dd>{{ formatExpiry(activeRef.contextExpiresAt) }}</dd></div>
                <div><dt>{{ t('chat.sessionRefs.hash') }}</dt><dd><code>{{ shortHash(activeRef.packageSha256) }}</code></dd></div>
              </dl>
              <button
                type="button"
                class="btn btn--primary btn--sm"
                :disabled="Boolean(busyPackageId) || !contextWorkspace"
                @click="authorizeActive"
              >
                {{ hasContextGrant(activeItem)
                  ? t('chat.sessionRefs.reauthorize')
                  : t('chat.sessionRefs.authorize') }}
              </button>
            </section>

            <section v-if="omittedRanges.length" class="session-ref-preview__omitted">
              <h3>{{ t('chat.sessionRefs.omittedTitle') }}</h3>
              <p v-for="(range, index) in omittedRanges" :key="index">
                {{ range.fromMessageId || '…' }} → {{ range.toMessageId || '…' }}: {{ range.reason }}
              </p>
            </section>

            <section v-if="activeRef.lastRender" class="session-ref-preview__budget">
              <h3>{{ t('chat.sessionRefs.budgetTitle') }}</h3>
              <p>{{ t('chat.sessionRefs.budgetChars', { count: activeRef.lastRender.chars }) }}</p>
              <p>{{ t('chat.sessionRefs.budgetPriority') }}</p>
            </section>
          </aside>
        </div>

        <footer class="session-ref-preview__footer">
          <span v-if="busyPackageId" role="status">{{ t('chat.sessionRefs.working') }}</span>
          <span v-else-if="previewError" role="alert">{{ previewError }}</span>
          <span class="session-ref-preview__spacer" />
          <button type="button" class="btn btn--ghost btn--sm" @click="beginReplace(activeRef.packageId)">
            {{ t('chat.sessionRefs.replace') }}
          </button>
          <button type="button" class="btn btn--ghost btn--sm" @click="remove(activeRef.packageId)">
            {{ t('chat.sessionRefs.remove') }}
          </button>
          <button type="button" class="btn btn--primary btn--sm" @click="closePreview">
            {{ t('chat.sessionRefs.done') }}
          </button>
        </footer>
      </div>
    </ModalShell>
  </section>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Icon from '@/components/Icon.vue'
import ModalShell from '@/components/ModalShell.vue'
import type { ContextRefItem, SessionRefCardState } from '@/composables/chat/contextRefs'
import type { SessionRefFinding } from '@/api/sessionRefs'
import {
  formatSessionRefTimeRange,
  sessionRefStatusTone,
  useSessionRefComposer,
} from '@/composables/chat/useSessionRefComposer'

const props = withDefaults(defineProps<{
  sessionKey: string
  workspaceId?: string | null
  showAdd?: boolean
}>(), {
  workspaceId: null,
  showAdd: true,
})

const emit = defineEmits<{
  notice: [message: string, tone: 'info' | 'danger']
}>()

const composer = useSessionRefComposer({
  sessionKey: () => props.sessionKey,
  workspaceId: () => props.workspaceId,
  onNotice: (message, tone) => emit('notice', message, tone),
})
const {
  t, locale,
  busy, busyPackageId, error, formatsError, products, redactionRules,
  pickerOpen, pasteOpen, pasteText, pasteFilename, sourceProduct,
  previewPackageId, activeItem, activeRef, activeArtifacts, activeFindings, activeRules,
  messageSearch, visibleMessages, cards, loadFormats, canImport,
  capabilityLabel, importText, importFiles, openPreview, closePreview,
  isMessageSelected, isArtifactSelected, toggleMessage, setAllMessages,
  toggleToolEvents, toggleArtifact, redactActive, authorizeActive,
  remove, blockedSendMessage,
} = composer

const importSources = computed(() => products.value.filter(product =>
  canImport(product, 'importFile') || canImport(product, 'importPaste'),
))
const fileInputEl = ref<HTMLInputElement | null>(null)
const contextWorkspace = computed(() => props.workspaceId || activeRef.value?.contextWorkspaceId || '')
const previewError = computed(() => activeRef.value?.errorMessage || '')
const omittedRanges = computed(() => {
  const actual = activeRef.value?.lastRender?.omittedRanges
  return actual?.length ? actual : (activeRef.value?.selection.omittedRanges || [])
})
const timeLocale = computed(() => locale.value === 'zh-Hans' ? 'zh-CN' : locale.value)

onMounted(() => { void loadFormats() })

function openAdd(): void {
  replacingPackageId.value = ''
  pickerOpen.value = true
  pasteOpen.value = false
  void loadFormats()
}

const replacingPackageId = ref('')
function beginReplace(packageId: string): void {
  replacingPackageId.value = packageId
  closePreview()
  pickerOpen.value = true
  pasteOpen.value = true
  pasteText.value = ''
  pasteFilename.value = ''
  void loadFormats()
}

async function finishReplacement(): Promise<void> {
  if (!replacingPackageId.value) return
  remove(replacingPackageId.value)
  replacingPackageId.value = ''
}

async function onFiles(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files || [])
  input.value = ''
  if (!files.length) return
  const imported = await importFiles(files)
  if (imported > 0) await finishReplacement()
}

async function submitPaste(): Promise<void> {
  const imported = await importText(pasteText.value, pasteFilename.value, sourceProduct.value)
  if (imported) {
    await finishReplacement()
    pasteOpen.value = false
  }
}

async function switchVariant(variant: 'raw' | 'redacted'): Promise<void> {
  if (!activeRef.value || variant === activeRef.value.variant) return
  await openPreview(activeRef.value.packageId, variant)
}

function productLabel(item: ContextRefItem): string {
  const product = products.value.find(entry => entry.id === item.description)
  return product?.displayName || item.description || 'Generic'
}

function timeRange(ref: SessionRefCardState): string {
  return formatSessionRefTimeRange(ref, timeLocale.value)
}

function statusFor(item: ContextRefItem): string {
  return item.sessionRef ? sessionRefStatusTone(item.sessionRef) : 'muted'
}

function hasContextGrant(item: ContextRefItem): boolean {
  const ref = item.sessionRef
  if (!ref) return false
  const validExpiry = Date.parse(ref.contextExpiresAt || '') > Date.now()
  return ref.contextScopes.includes('context:use') && Boolean(ref.grantId) && validExpiry
}

function capabilityReason(product: { id: string } | undefined, key: 'importFile' | 'importPaste'): string {
  const found = products.value.find(entry => entry.id === product?.id)
  return found?.capabilities?.[key]?.reason || capabilityLabel(found, key)
}

function findingFor(messageId: string): SessionRefFinding | undefined {
  return activeFindings.value.find(finding => finding.messageId === messageId)
}

function findingLabel(finding: SessionRefFinding): string {
  return composer.t(`chat.sessionRefs.finding_${finding.category}`, {
    field: finding.field,
    rule: finding.rule || '',
  })
}

function shortHash(hash: string): string {
  return hash ? `${hash.slice(0, 12)}…` : '—'
}

function formatExpiry(value?: string | null): string {
  if (!value) return composer.t('chat.sessionRefs.noExpiry')
  const date = new Date(value)
  return Number.isFinite(date.getTime()) ? new Intl.DateTimeFormat(timeLocale.value, {
    month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit',
  }).format(date) : value
}

defineExpose({
  validateForSend: composer.validateForSend,
  blockedSendMessage,
  cards,
})
</script>

<style scoped>
.session-refs {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2) var(--sp-3) 0;
}
.session-refs__cards { display: flex; flex-wrap: wrap; gap: var(--sp-2); }
.session-ref-card {
  position: relative;
  display: flex;
  width: min(100%, 330px);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  background: color-mix(in srgb, var(--bg-elevated) 92%, transparent);
  overflow: hidden;
}
.session-ref-card[data-state='danger'] { border-color: color-mix(in srgb, var(--danger) 48%, var(--border)); }
.session-ref-card[data-state='warn'] { border-color: color-mix(in srgb, var(--warn, var(--accent)) 42%, var(--border)); }
.session-ref-card__main {
  display: flex;
  flex: 1;
  gap: var(--sp-2);
  min-width: 0;
  padding: var(--sp-2);
  border: 0;
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.session-ref-card__main:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
.session-ref-card__source { color: var(--accent); padding-top: 2px; }
.session-ref-card__body { display: flex; flex: 1; flex-direction: column; gap: 3px; min-width: 0; }
.session-ref-card__title-row { display: flex; align-items: baseline; gap: var(--sp-1); min-width: 0; }
.session-ref-card__title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--fs-xs); }
.session-ref-card__product { flex: 0 0 auto; color: var(--text-dim); font-size: var(--fs-2xs); }
.session-ref-card__meta, .session-ref-card__states { display: flex; flex-wrap: wrap; gap: 2px 8px; color: var(--text-dim); font-size: var(--fs-2xs); }
.session-ref-card__states [data-tone='danger'], [data-tone='danger'] { color: var(--danger); }
.session-ref-card__states [data-tone='warn'], [data-tone='warn'] { color: var(--warn, var(--text-muted)); }
.session-ref-card__states [data-tone='ok'], [data-tone='ok'] { color: var(--ok, var(--text-muted)); }
.session-ref-card__remove {
  align-self: flex-start;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  margin: 3px 3px 0 0;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}
.session-ref-card__remove:hover, .session-ref-card__remove:focus-visible { background: var(--bg-hover); color: var(--text); }
.session-refs__add, .session-refs__empty-add {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  align-self: center;
  min-height: 28px;
  padding: 3px 9px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.session-refs__empty-add { margin-bottom: var(--sp-1); }
.session-refs__add:hover, .session-refs__empty-add:hover { color: var(--text); border-color: var(--accent); }
.session-refs__error, .session-refs__hint { color: var(--danger); font-size: var(--fs-2xs); line-height: 1.45; }
.session-refs__hint { color: var(--text-dim); }
.session-ref-picker, .session-ref-preview {
  display: flex;
  flex-direction: column;
  width: min(900px, calc(100vw - 32px));
  max-height: min(82vh, 760px);
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-lg);
  overflow: hidden;
}
.session-ref-picker__head, .session-ref-preview__head {
  display: flex;
  justify-content: space-between;
  gap: var(--sp-3);
  padding: var(--sp-4);
  border-bottom: 1px solid var(--border);
}
.session-ref-picker__head h2, .session-ref-preview__head h2 { margin: 0; font-size: var(--fs-lg); }
.session-ref-picker__head p, .session-ref-preview__head p { margin: 4px 0 0; color: var(--text-dim); font-size: var(--fs-xs); }
.session-ref-picker__actions { display: flex; flex-wrap: wrap; align-items: end; gap: var(--sp-2); padding: var(--sp-3) var(--sp-4); }
.session-ref-picker__source { display: flex; flex-direction: column; gap: 3px; margin-left: auto; color: var(--text-dim); font-size: var(--fs-2xs); }
.session-ref-picker__source select { min-height: 30px; border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); }
.session-ref-paste { display: grid; gap: var(--sp-2); margin: 0 var(--sp-4) var(--sp-3); padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-md); }
.session-ref-paste textarea, .session-ref-paste__filename { width: 100%; border: 1px solid var(--border-strong); border-radius: var(--radius-sm); background: var(--bg); color: var(--text); padding: var(--sp-2); font: inherit; font-size: var(--fs-xs); resize: vertical; }
.session-ref-paste__footer { display: flex; align-items: center; justify-content: space-between; gap: var(--sp-3); color: var(--text-dim); font-size: var(--fs-2xs); }
.session-ref-products { overflow-y: auto; padding: 0 var(--sp-4) var(--sp-4); }
.session-ref-products__title { padding: var(--sp-2) 0; color: var(--text-dim); font-size: var(--fs-2xs); }
.session-ref-products__grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: var(--sp-2); }
.session-ref-product { padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-md); }
.session-ref-product__head { display: flex; justify-content: space-between; gap: var(--sp-2); font-size: var(--fs-xs); }
.session-ref-product__head span { color: var(--text-dim); font-size: var(--fs-2xs); }
.session-ref-product__head span[data-enabled='true'] { color: var(--ok, var(--text-muted)); }
.session-ref-product p { color: var(--text-dim); font-size: var(--fs-2xs); line-height: 1.5; }
.session-ref-product__capabilities { display: flex; flex-direction: column; gap: 3px; color: var(--text-muted); font-size: var(--fs-2xs); }
.session-ref-picker__empty { color: var(--text-dim); font-size: var(--fs-xs); }
.session-ref-preview__safety { display: flex; align-items: center; gap: var(--sp-3); margin: var(--sp-3) var(--sp-4) 0; padding: var(--sp-2) var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-md); font-size: var(--fs-xs); }
.session-ref-preview__safety > div { flex: 1; }
.session-ref-preview__safety p { margin: 2px 0 0; color: var(--text-dim); font-size: var(--fs-2xs); line-height: 1.45; }
.session-ref-preview__toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: var(--sp-2); padding: var(--sp-3) var(--sp-4); }
.session-ref-preview__search { display: flex; flex: 1; min-width: 180px; align-items: center; gap: 6px; padding: 4px 8px; border: 1px solid var(--border); border-radius: var(--radius-sm); color: var(--text-dim); }
.session-ref-preview__search input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; color: var(--text); font: inherit; font-size: var(--fs-xs); }
.session-ref-preview__check { display: flex; align-items: flex-start; gap: 6px; color: var(--text-muted); font-size: var(--fs-2xs); line-height: 1.5; cursor: pointer; }
.session-ref-preview__columns { display: grid; grid-template-columns: minmax(0, 1.45fr) minmax(250px, 0.85fr); gap: var(--sp-3); min-height: 0; padding: 0 var(--sp-4); overflow: hidden; }
.session-ref-preview__messages { max-height: 46vh; overflow-y: auto; border: 1px solid var(--border); border-radius: var(--radius-md); }
.session-ref-message { display: flex; gap: var(--sp-2); padding: var(--sp-2) var(--sp-3); border-bottom: 1px solid var(--border); cursor: pointer; }
.session-ref-message:last-child { border-bottom: 0; }
.session-ref-message[data-selected='false'] { opacity: 0.58; }
.session-ref-message input { margin-top: 3px; }
.session-ref-message__body { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
.session-ref-message__meta { color: var(--text-dim); font-size: var(--fs-2xs); }
.session-ref-message__text { display: -webkit-box; -webkit-line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; color: var(--text-muted); font-size: var(--fs-xs); line-height: 1.55; white-space: pre-wrap; overflow-wrap: anywhere; }
.session-ref-message__finding { font-size: var(--fs-2xs); }
.session-ref-preview__side { display: flex; flex-direction: column; gap: var(--sp-3); max-height: 46vh; overflow-y: auto; padding-right: 2px; }
.session-ref-preview__side section { display: flex; flex-direction: column; gap: var(--sp-1); padding-bottom: var(--sp-2); border-bottom: 1px solid var(--border); }
.session-ref-preview__side h3 { margin: 0 0 3px; font-size: var(--fs-xs); }
.session-ref-findings { display: grid; gap: 4px; margin: 0; padding: 0; list-style: none; font-size: var(--fs-2xs); }
.session-ref-findings li { display: flex; justify-content: space-between; gap: var(--sp-2); }
.session-ref-findings code { overflow: hidden; text-overflow: ellipsis; color: var(--text-dim); }
.session-ref-preview__authorization, .session-ref-preview__omitted p, .session-ref-preview__budget p { margin: 0; color: var(--text-dim); font-size: var(--fs-2xs); line-height: 1.5; }
.session-ref-preview__dl { display: grid; gap: 3px; margin: 0; font-size: var(--fs-2xs); }
.session-ref-preview__dl > div { display: flex; justify-content: space-between; gap: var(--sp-2); }
.session-ref-preview__dl dt { color: var(--text-dim); }
.session-ref-preview__dl dd { margin: 0; }
.session-ref-preview__footer { display: flex; align-items: center; gap: var(--sp-2); padding: var(--sp-3) var(--sp-4); border-top: 1px solid var(--border); color: var(--danger); font-size: var(--fs-2xs); }
.session-ref-preview__spacer { flex: 1; }
@media (max-width: 768px) {
  .session-ref-preview__columns { grid-template-columns: 1fr; overflow-y: auto; }
  .session-ref-preview__messages, .session-ref-preview__side { max-height: none; overflow: visible; }
  .session-ref-preview__safety { align-items: flex-start; flex-direction: column; }
}
</style>
