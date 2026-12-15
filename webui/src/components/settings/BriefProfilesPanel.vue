<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  BRIEF_TEMPLATE_VARS,
  listBriefProfiles,
  removeBriefProfile,
  saveBriefProfile,
  type BriefProfileDraft,
  type BriefProfileItem,
  type BriefProfileSection,
} from '@/api/briefProfiles'

/**
 * 简报模板面板：`briefProfile.list / save / remove` 的真实操作面。
 *
 * 三条来自后端的硬事实（core/src/brief/mod.rs），这里只如实转发与展示：
 *   · 列表第一项恒为内置 `brief-default`，其余为用户目录里的 `.yaml`；
 *     `overridden` 表示内置同名档下已有用户覆盖文件。
 *   · 读不出来的用户档仍会出现在列表里（`error` 非空、`sections` 为空）——
 *     不能因为解析失败就把它藏起来，否则用户以为没保存成功。
 *   · `remove` 对内置档一律回 `brief_profile_builtin`。这里**不预判成功、
 *     也不把按钮藏起来**：删除是否可行由后端裁决，拒绝原样展示。
 *
 * 模板变量白名单仅作提示，真正的校验在 save 里（未知变量回 `brief_profile_invalid`）。
 */

const { t } = useI18n()

const profiles = ref<BriefProfileItem[]>([])
const loaded = ref(false)
const busyId = ref('')
const error = ref('')
const notice = ref('')

const draftId = ref('')
const draftName = ref('')
const draftSections = ref<BriefProfileSection[]>([{ id: 'role', content: '' }])

const isBusy = computed(() => busyId.value !== '')
const templateVars = computed(() => BRIEF_TEMPLATE_VARS.join(', '))

function rpcErrorMessage(cause: unknown): string {
  if (cause && typeof cause === 'object') {
    const shape = cause as { code?: unknown; message?: unknown }
    const message = typeof shape.message === 'string' ? shape.message : String(cause)
    const code = typeof shape.code === 'string' ? shape.code : ''
    return code && !message.includes(code) ? `${message} (${code})` : message
  }
  return String(cause)
}

async function runAction(
  id: string,
  actionLabel: string,
  action: () => Promise<void>,
): Promise<void> {
  if (isBusy.value) return
  busyId.value = id
  error.value = ''
  notice.value = ''
  try {
    await action()
  } catch (cause) {
    error.value = t('settings.briefProfiles.actionFailed', {
      action: actionLabel,
      error: rpcErrorMessage(cause),
    })
  } finally {
    busyId.value = ''
  }
}

async function loadProfiles(): Promise<void> {
  const result = await listBriefProfiles()
  profiles.value = Array.isArray(result?.profiles) ? result.profiles : []
  loaded.value = true
}

/**
 * 写成功后回读列表。回读失败不得冒充成"写失败"——写已经落盘了，
 * 所以单独报错且不覆盖已有的成功提示。
 */
async function reloadQuietly(): Promise<void> {
  try {
    await loadProfiles()
  } catch (cause) {
    error.value = t('settings.briefProfiles.actionFailed', {
      action: t('settings.briefProfiles.refreshAction'),
      error: rpcErrorMessage(cause),
    })
  }
}

async function refreshNow(): Promise<void> {
  await runAction('list', t('settings.briefProfiles.refreshAction'), async () => {
    await loadProfiles()
  })
}

function addSection(): void {
  draftSections.value = [...draftSections.value, { id: '', content: '' }]
}

function removeSection(index: number): void {
  if (draftSections.value.length <= 1) return
  draftSections.value = draftSections.value.filter((_, i) => i !== index)
}

async function saveNow(): Promise<void> {
  const draft: BriefProfileDraft = {
    id: draftId.value.trim(),
    name: draftName.value.trim(),
    sections: draftSections.value.map(section => ({
      id: section.id.trim(),
      content: section.content,
    })),
  }
  await runAction('save', t('settings.briefProfiles.saveAction'), async () => {
    const result = await saveBriefProfile(draft)
    notice.value = t('settings.briefProfiles.savedNotice', { id: result.id })
  })
  if (error.value === '') await reloadQuietly()
}

async function removeNow(profile: BriefProfileItem): Promise<void> {
  await runAction(
    `remove:${profile.id}`,
    t('settings.briefProfiles.removeAction'),
    async () => {
      await removeBriefProfile(profile.id)
      notice.value = t('settings.briefProfiles.removedNotice', { id: profile.id })
    },
  )
  if (error.value === '') await reloadQuietly()
}

onMounted(() => {
  void refreshNow()
})
</script>

<template>
  <section class="control-section brief-profiles">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('settings.briefProfiles.title') }}</h3>
      <p class="control-section__desc">{{ t('settings.briefProfiles.description') }}</p>
    </div>

    <div v-if="error" class="brief-profiles__banner brief-profiles__banner--error" role="alert">
      {{ error }}
    </div>
    <div v-else-if="notice" class="brief-profiles__banner brief-profiles__banner--ok" role="status">
      {{ notice }}
    </div>

    <div class="brief-profiles__block">
      <h4 class="brief-profiles__subtitle">{{ t('settings.briefProfiles.listTitle') }}</h4>
      <p v-if="!loaded" class="brief-profiles__empty">
        {{ isBusy ? t('settings.briefProfiles.loading') : t('settings.briefProfiles.notLoaded') }}
      </p>
      <p v-else-if="profiles.length === 0" class="brief-profiles__empty">
        {{ t('settings.briefProfiles.empty') }}
      </p>
      <ul v-else class="brief-profiles__list">
        <li v-for="profile in profiles" :key="profile.id" class="brief-profiles__item">
          <div class="brief-profiles__item-head">
            <strong>{{ profile.name }}</strong>
            <code>{{ profile.id }}</code>
            <span v-if="profile.builtin" class="brief-profiles__badge">
              {{ t('settings.briefProfiles.builtinBadge') }}
            </span>
            <span v-if="profile.overridden" class="brief-profiles__badge">
              {{ t('settings.briefProfiles.overriddenBadge') }}
            </span>
          </div>
          <p v-if="profile.error" class="brief-profiles__error">
            {{ t('settings.briefProfiles.brokenLabel') }}: {{ profile.error }}
          </p>
          <p v-else class="brief-profiles__hint">
            {{ t('settings.briefProfiles.sectionsCount', { count: profile.sections.length }) }}
          </p>
          <div class="brief-profiles__actions">
            <button
              type="button"
              class="btn btn--ghost"
              :disabled="isBusy"
              @click="removeNow(profile)"
            >
              {{
                busyId === `remove:${profile.id}`
                  ? t('settings.briefProfiles.working')
                  : t('settings.briefProfiles.removeAction')
              }}
            </button>
          </div>
        </li>
      </ul>
      <div class="brief-profiles__actions">
        <button type="button" class="btn btn--ghost" :disabled="isBusy" @click="refreshNow">
          {{ busyId === 'list' ? t('settings.briefProfiles.working') : t('settings.briefProfiles.refreshAction') }}
        </button>
      </div>
    </div>

    <div class="brief-profiles__block">
      <h4 class="brief-profiles__subtitle">{{ t('settings.briefProfiles.draftTitle') }}</h4>
      <p class="brief-profiles__hint">
        {{ t('settings.briefProfiles.draftHint') }}
      </p>
      <p class="brief-profiles__hint">
        {{ t('settings.briefProfiles.varsHint', { vars: templateVars }) }}
      </p>

      <label class="brief-profiles__field">
        <span>{{ t('settings.briefProfiles.idLabel') }}</span>
        <input
          v-model="draftId"
          class="control-input"
          type="text"
          :placeholder="t('settings.briefProfiles.idPlaceholder')"
          :aria-label="t('settings.briefProfiles.idLabel')"
        />
      </label>

      <label class="brief-profiles__field">
        <span>{{ t('settings.briefProfiles.nameLabel') }}</span>
        <input
          v-model="draftName"
          class="control-input"
          type="text"
          :placeholder="t('settings.briefProfiles.namePlaceholder')"
          :aria-label="t('settings.briefProfiles.nameLabel')"
        />
      </label>

      <h5 class="brief-profiles__subtitle">{{ t('settings.briefProfiles.sectionsLabel') }}</h5>
      <div
        v-for="(section, index) in draftSections"
        :key="index"
        class="brief-profiles__section"
      >
        <label class="brief-profiles__field">
          <span>{{ t('settings.briefProfiles.sectionIdLabel') }}</span>
          <input
            v-model="section.id"
            class="control-input"
            type="text"
            :placeholder="t('settings.briefProfiles.sectionIdPlaceholder')"
            :aria-label="t('settings.briefProfiles.sectionIdLabel')"
          />
        </label>
        <label class="brief-profiles__field">
          <span>{{ t('settings.briefProfiles.sectionContentLabel') }}</span>
          <textarea
            v-model="section.content"
            class="control-input brief-profiles__textarea"
            rows="3"
            :placeholder="t('settings.briefProfiles.sectionContentPlaceholder')"
            :aria-label="t('settings.briefProfiles.sectionContentLabel')"
          ></textarea>
        </label>
        <div class="brief-profiles__actions">
          <button
            type="button"
            class="btn btn--ghost"
            :disabled="isBusy || draftSections.length <= 1"
            @click="removeSection(index)"
          >
            {{ t('settings.briefProfiles.removeSectionAction') }}
          </button>
        </div>
      </div>

      <div class="brief-profiles__actions">
        <button type="button" class="btn btn--ghost" :disabled="isBusy" @click="addSection">
          {{ t('settings.briefProfiles.addSectionAction') }}
        </button>
        <button type="button" class="btn btn--primary" :disabled="isBusy" @click="saveNow">
          {{ busyId === 'save' ? t('settings.briefProfiles.working') : t('settings.briefProfiles.saveAction') }}
        </button>
      </div>
    </div>
  </section>
</template>

<style scoped>
.brief-profiles {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.brief-profiles__block {
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
}
.brief-profiles__subtitle {
  font-size: var(--fs-md);
  margin: 0;
}
.brief-profiles__field {
  display: flex;
  flex-direction: column;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
}
.brief-profiles__textarea {
  min-height: 90px;
  resize: vertical;
}
.brief-profiles__section {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2);
}
.brief-profiles__list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  list-style: none;
  margin: 0;
  padding: 0;
}
.brief-profiles__item {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2);
}
.brief-profiles__item-head {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  font-size: var(--fs-sm);
}
.brief-profiles__badge {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  padding: 0 var(--sp-1);
}
.brief-profiles__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.brief-profiles__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
  overflow-wrap: anywhere;
}
.brief-profiles__error {
  color: var(--danger);
  font-size: var(--fs-xs);
  margin: 0;
  overflow-wrap: anywhere;
}
.brief-profiles__empty {
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
  padding: var(--sp-2) 0;
}
.brief-profiles__banner {
  border-radius: var(--radius-sm);
  font-size: var(--fs-sm);
  padding: var(--sp-2) var(--sp-3);
}
.brief-profiles__banner--error {
  background: color-mix(in srgb, var(--danger) 15%, var(--bg-surface));
  color: var(--danger);
}
.brief-profiles__banner--ok {
  background: color-mix(in srgb, var(--ok) 15%, var(--bg-surface));
  color: var(--ok);
}
</style>
