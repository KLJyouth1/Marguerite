import { createApp, h, ref } from 'vue'
import { createI18n } from 'vue-i18n'
import '../assets/base.css'
import '../themes/tokens'
import '../styles/control-visual-system.css'
import '../styles/apple-modern.css'
import Button from '../components/ui/Button.vue'
import Field from '../components/ui/Field.vue'
import StatusBadge from '../components/ui/StatusBadge.vue'
import StatePanel from '../components/ui/StatePanel.vue'

type StatePanelKind = NonNullable<InstanceType<typeof StatePanel>['$props']['kind']>

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    en: {
      shared: {
        loading: 'Loading',
        errorState: { retry: 'Retry' },
      },
    },
  },
})

const copy: Record<StatePanelKind, { title: string; description: string }> = {
  loading: { title: 'Loading tasks', description: 'Waiting for the current workspace.' },
  empty: { title: 'No tasks', description: 'Create a task to start the first run.' },
  success: { title: 'Brief saved', description: 'The latest changes are available.' },
  error: { title: 'Could not save brief', description: 'The request failed; retry the save.' },
  disabled: { title: 'Editing unavailable', description: 'A run is active for this task.' },
  permission: { title: 'Permission required', description: 'The caller received 403. Access is unchanged.' },
  offline: { title: 'Gateway unreachable', description: 'Connection state was supplied by the host.' },
}

const App = {
  setup() {
    const clicks = ref(0)
    const fieldValue = ref('Readable field value')
    return () => h('main', { class: 'ui-fixture', 'data-testid': 'ui-fixture' }, [
      h('section', { class: 'ui-fixture__section' }, [
        h('h1', 'S1 controls'),
        h('div', { class: 'ui-fixture__row', 'data-testid': 'button-row' }, [
          h(Button, { onClick: () => { clicks.value += 1 } }, () => 'Normal'),
          h(Button, { variant: 'primary', onClick: () => { clicks.value += 1 } }, () => 'Primary'),
          h(Button, { disabled: true }, () => 'Disabled'),
          h(Button, { loading: true }, () => 'Loading'),
          h(Button, { shape: 'capsule', onClick: () => { clicks.value += 1 } }, () => 'Capsule'),
          h('output', { 'data-testid': 'click-count' }, String(clicks.value)),
        ]),
        h('div', { class: 'ui-fixture__row' }, [
          h(StatusBadge, { tone: 'ok', state: 'success', dot: true }, () => 'Success'),
          h(StatusBadge, { tone: 'queued', state: 'queued', dot: true }, () => 'Queued'),
          h(StatusBadge, { tone: 'danger', state: 'error' }, () => 'Error'),
        ]),
        h(Field, {
          id: 'fixture-field',
          label: 'Brief field',
          description: 'Static description for accessible naming.',
          modelValue: fieldValue.value,
          'onUpdate:modelValue': (value: string | number | null | undefined) => {
            fieldValue.value = value == null ? '' : String(value)
          },
        }),
        h(Field, {
          id: 'fixture-field-error',
          label: 'Invalid field',
          error: 'A concrete validation error.',
          modelValue: 'Invalid value',
        }),
      ]),
      h('section', { class: 'ui-fixture__states', 'aria-label': 'Seven explicit states' },
        (Object.keys(copy) as StatePanelKind[]).map((kind) => h('div', {
          class: 'ui-fixture__state-card',
          'data-fixture-state': kind,
        }, [
          h(StatePanel, {
            kind,
            title: copy[kind].title,
            description: copy[kind].description,
            actionLabel: kind === 'success' || kind === 'empty' ? 'Continue' : undefined,
          }),
        ])),
      ),
    ])
  },
}

createApp(App).use(i18n).mount('#app')
