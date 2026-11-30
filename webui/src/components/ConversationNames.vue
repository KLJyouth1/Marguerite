<script lang="ts">
import { shallowRef } from 'vue'

type Names = { user: string; assistant: string }
const storageKey = 'marguerite.conversationNames.v1'
const saved = shallowRef<Names | null>(null)
function valid(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0 && value.length <= 40
}
</script>

<script setup lang="ts">
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
const props = defineProps<{ welcome?: boolean }>()
const { t } = useI18n()
const error = ref(false)
try {
  const data = JSON.parse(localStorage.getItem(storageKey) ?? 'null')
  saved.value = valid(data?.user) && valid(data?.assistant) ? { user: data.user, assistant: data.assistant } : null
} catch { saved.value = null; error.value = true }
const editing = ref(props.welcome && !saved.value)
const user = ref('')
const assistant = ref('')
watch(saved, names => {
  user.value = names?.user ?? ''
  assistant.value = names?.assistant ?? 'Marguerite'
}, { immediate: true })
function save() {
  if (!valid(user.value) || !valid(assistant.value)) return
  const names = { user: user.value.trim(), assistant: assistant.value.trim() }
  try {
    localStorage.setItem(storageKey, JSON.stringify(names))
    saved.value = names
    error.value = false
    editing.value = false
  } catch { error.value = true }
}
</script>

<template>
  <section class="conversation-names">
    <p v-if="saved">{{ t('conversationNames.hello', saved) }}</p>
    <button v-if="!editing" type="button" @click="editing = true">{{ t('conversationNames.edit') }}</button>
    <form v-else @submit.prevent="save">
      <label>{{ t('conversationNames.user') }}<input v-model="user" maxlength="40" required autocomplete="off"></label>
      <label>{{ t('conversationNames.assistant') }}<input v-model="assistant" maxlength="40" required autocomplete="off"></label>
      <small>{{ t('conversationNames.note') }}</small>
      <button type="submit" :disabled="!valid(user) || !valid(assistant)">{{ t('conversationNames.save') }}</button>
    </form>
    <p v-if="error" role="alert">{{ t('conversationNames.error') }}</p>
  </section>
</template>

<style scoped>
.conversation-names { max-width: 100%; overflow-wrap: anywhere; }
form, label { display: grid; gap: var(--sp-1); }
form { gap: var(--sp-2); text-align: start; }
input { min-width: 0; }
</style>
