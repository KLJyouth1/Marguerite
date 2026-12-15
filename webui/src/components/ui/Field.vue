<script setup lang="ts">
import { computed, useAttrs, useId } from 'vue'

defineOptions({ inheritAttrs: false })

const props = withDefaults(defineProps<{
  label?: string
  description?: string
  error?: string
  id?: string
  as?: 'input' | 'textarea' | 'select'
  type?: string
  rows?: number
  disabled?: boolean
  loading?: boolean
  invalid?: boolean
  required?: boolean
}>(), {
  label: undefined,
  description: undefined,
  error: undefined,
  id: undefined,
  as: 'input',
  type: 'text',
  rows: 3,
  disabled: false,
  loading: false,
  invalid: false,
  required: false,
})

const model = defineModel<string | number | null>()
const attrs = useAttrs()
const generatedId = useId()
const controlId = computed(() => props.id ?? `ui-field-${generatedId}`)
const descriptionId = computed(() => `${controlId.value}-description`)
const errorId = computed(() => `${controlId.value}-error`)
const isInvalid = computed(() => props.invalid || Boolean(props.error))
const describedBy = computed(() => {
  const existing = attrs['aria-describedby']
  const ids = [
    typeof existing === 'string' ? existing : undefined,
    props.description ? descriptionId.value : undefined,
    props.error ? errorId.value : undefined,
  ].filter(Boolean)
  return ids.length ? ids.join(' ') : undefined
})

function updateModel(event: Event): void {
  model.value = (event.target as HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement).value
}
</script>

<template>
  <div
    class="ui-field"
    :data-invalid="isInvalid ? 'true' : undefined"
    :data-loading="loading ? 'true' : undefined"
  >
    <label v-if="label" class="ui-field__label" :for="controlId">
      {{ label }}
      <span v-if="required" class="ui-field__required" aria-hidden="true">*</span>
    </label>
    <component
      :is="as"
      :id="controlId"
      :value="model ?? ''"
      v-bind="$attrs"
      class="ui-field__control"
      @input="updateModel"
      :type="as === 'input' ? type : undefined"
      :rows="as === 'textarea' ? rows : undefined"
      :name="attrs.name as string | undefined"
      :disabled="disabled"
      :required="required"
      :aria-invalid="isInvalid ? 'true' : undefined"
      :aria-describedby="describedBy"
      :aria-busy="loading ? 'true' : undefined"
    >
      <slot v-if="as === 'select'" />
    </component>
    <p v-if="description" :id="descriptionId" class="ui-field__description">
      {{ description }}
    </p>
    <p v-if="error" :id="errorId" class="ui-field__error" role="alert">
      {{ error }}
    </p>
  </div>
</template>

<style scoped>
.ui-field {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 0;
  width: 100%;
}

.ui-field__label {
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 600;
}

.ui-field__required {
  color: var(--danger);
}

.ui-field__control {
  width: 100%;
  max-width: none;
  border-color: var(--field-border);
}

.ui-field__control[aria-invalid='true'] {
  border-color: var(--danger);
}

.ui-field__control:disabled {
  cursor: not-allowed;
}

.ui-field__description,
.ui-field__error {
  font-size: var(--fs-xs);
  line-height: 1.45;
}

.ui-field__description {
  color: var(--text-muted);
}

.ui-field__error {
  color: var(--danger);
}
</style>
