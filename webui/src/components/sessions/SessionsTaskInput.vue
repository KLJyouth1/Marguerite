<template>
  <form class="hub-task" @submit.prevent="submit">
    <textarea
      ref="inputEl"
      v-model="text"
      class="hub-task__input"
      rows="1"
      :placeholder="t('sessions.taskInput.placeholder')"
      :aria-label="t('sessions.taskInput.ariaLabel')"
      @keydown.enter.exact.prevent="submit"
    ></textarea>
    <div class="hub-task__bar">
      <!-- label 只包住文字，不包 select / button：此前 button 嵌在 label 里，
           点"选择目录…"会顺带激活 label 关联的控件，属于非法交互嵌套（I5）。 -->
      <div class="hub-task__target">
        <Icon name="folder" :size="14" />
        <label class="hub-task__target-label" for="hub-task-target">
          {{ t('sessions.taskInput.target') }}
        </label>
        <select
          id="hub-task-target"
          v-model="selectedPath"
          class="hub-task__select"
          :aria-label="t('sessions.taskInput.target')"
        >
          <option value="">{{ t('sessions.taskInput.targetDefault') }}</option>
          <option v-for="workspace in workspaces" :key="workspace.id" :value="workspace.path">
            {{ workspace.name }}
          </option>
          <option v-if="browsedPath && !workspaces.some(w => w.path === browsedPath)" :value="browsedPath">
            {{ browsedPath }}
          </option>
        </select>
        <button
          type="button"
          class="hub-task__browse"
          :disabled="busy"
          @click="pickerOpen = true"
        >
          {{ t('sessions.taskInput.browse') }}
        </button>
      </div>
      <span v-show="text.trim()" class="hub-task__hint">{{ t('sessions.taskInput.hint') }}</span>
      <button
        type="submit"
        class="btn btn--primary hub-task__send"
        :disabled="!text.trim() || busy"
      >
        <Icon name="arrowUp" :size="16" />
        <span>{{ busy ? t('sessions.taskInput.starting') : t('sessions.taskInput.start') }}</span>
      </button>
    </div>
    <ProjectWorkspacePickerDialog
      :open="pickerOpen"
      :start-in-browser="true"
      :allow-default="true"
      @choose="onChooseDirectory"
      @use-default="onUseDefault"
      @close="pickerOpen = false"
    />
  </form>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ProjectWorkspacePickerDialog from '@/components/ProjectWorkspacePickerDialog.vue'

withDefaults(defineProps<{
  /** 已注册项目（`workspaces.list` 的 id/name/path 三件套） */
  workspaces?: Array<{ id: string; name: string; path: string }>
  /** 发起中：禁用重复提交，但不清空用户输入 */
  busy?: boolean
}>(), {
  workspaces: () => [],
  busy: false,
})

const { t } = useI18n()

const emit = defineEmits<{
  /** path 为空串 = 不绑定目录（保持既有「跳转到新对话」行为） */
  submit: [text: string, path: string]
}>()

const text = ref('')
const inputEl = ref<HTMLTextAreaElement | null>(null)
const selectedPath = ref('')
const browsedPath = ref('')
const pickerOpen = ref(false)

/** 空态 CTA 用：把焦点送回本页唯一的输入口，而不是再造一个入口。 */
defineExpose({ focus: () => inputEl.value?.focus() })

function onChooseDirectory(path: string) {
  browsedPath.value = path
  selectedPath.value = path
  pickerOpen.value = false
}

function onUseDefault() {
  selectedPath.value = ''
  pickerOpen.value = false
}

function submit() {
  const value = text.value.trim()
  if (!value) return
  emit('submit', value, selectedPath.value)
  text.value = ''
}
</script>

<style scoped>
.hub-task {
  align-items: center;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: minmax(0, 1fr) auto;
  padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-4);
  transition: border-color var(--transition), box-shadow var(--transition);
}

.hub-task:focus-within {
  border-color: var(--border-focus);
  box-shadow: var(--focus-ring);
}

.hub-task__input {
  background: transparent;
  border: none;
  color: var(--text);
  font-family: var(--font-sans);
  font-size: var(--fs-md);
  line-height: 1.5;
  min-height: 40px;
  outline: none;
  overflow-y: auto;
  padding: var(--sp-2) 0;
  resize: none;
  width: 100%;
}

.hub-task__input::placeholder {
  color: var(--text-dim);
}

.hub-task__bar {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  justify-content: flex-end;
}

/* 目录选择紧贴发送按钮：这是「在哪个目录里跑」的唯一可见入口。
   三个控件同一基线：此前 select 38 / browse 26 / send 38，且 select 被
   flex 压到 23px 宽（"不指定目录"整句被裁）。现在统一 32px 高、select
   保留 96px 下限（B4/#13、B7 的"不许静默裁字"）。 */
.hub-task__target {
  align-items: center;
  color: var(--text-muted);
  display: inline-flex;
  gap: var(--sp-2);
  margin-right: auto;
  max-width: 46%;
  min-width: 0;
}

.hub-task__target-label {
  flex-shrink: 0;
  font-size: var(--fs-xs);
  line-height: 1.2;
}

.hub-task__select {
  background: transparent;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text);
  flex: 0 1 auto;
  font-size: var(--fs-sm);
  min-height: 32px;
  /* "不指定目录" 5 个汉字 + 下拉箭头在 96px 里仍然会裁字，给到 112px。 */
  min-width: 7rem;
  max-width: 200px;
  padding: 0 8px;
}

.hub-task__browse {
  background: transparent;
  border: 1px dashed var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  cursor: pointer;
  flex-shrink: 0;
  font-size: var(--fs-xs);
  min-height: 32px;
  padding: 0 10px;
}

.hub-task__browse:hover:not(:disabled) {
  border-color: var(--border-focus);
  color: var(--text);
}

.hub-task__browse:disabled {
  cursor: not-allowed;
  opacity: var(--state-disabled-opacity);
}

.hub-task__hint {
  display: none;
}

.hub-task__send {
  align-items: center;
  display: inline-flex;
  gap: var(--sp-2);
  /* 与目录 select / 浏览按钮同 32px 基线；36px 会在同一行里高出 4px。 */
  min-height: 32px;
  padding-block: 0;
}

.hub-task__send:disabled {
  cursor: not-allowed;
  opacity: var(--state-disabled-opacity);
}

@media (max-width: 767.98px) {
  .hub-task {
    grid-template-columns: minmax(0, 1fr);
  }

  /* 390 实测：目录组 + 发送按钮挤在同一行，右侧"开始任务"被裁到屏幕外。
     目标组独占一行、发送按钮下一行通栏，是这一宽度的唯一不溢出排法。 */
  .hub-task__bar {
    flex-wrap: wrap;
  }

  .hub-task__target {
    flex-wrap: wrap;
    max-width: none;
    width: 100%;
  }

  .hub-task__hint {
    display: none;
  }

  .hub-task__send {
    justify-content: center;
    width: 100%;
  }

  /* 390 宽：目录控件是本页唯一的"在哪跑"入口，触控目标补到 44（I3/#26）。 */
  .hub-task__select,
  .hub-task__browse,
  .hub-task__send {
    min-height: 44px;
  }

  .hub-task__select {
    flex: 1 1 auto;
    max-width: none;
  }
}
</style>
