import { onBeforeUnmount, onMounted, ref } from 'vue'
import { registerPreferenceAdapter, type PreferenceAdapter } from '@/workbench/commands/adapters'

const CURRENCY_KEY = 'marguerite-currency'
const RANGE_KEY = 'Marguerite-usage-range'

export function normalizeUsageRange(range: string | null): string {
  const value = String(range || '7')
  return ['all', '7', '14', '30'].includes(value) ? value : '7'
}

export function storedUsagePreferences(): PreferenceAdapter {
  return {
    getRange: () => normalizeUsageRange(localStorage.getItem(RANGE_KEY)),
    getCurrency: () => localStorage.getItem(CURRENCY_KEY) === 'CNY' ? 'CNY' : 'USD',
    setRange: value => localStorage.setItem(RANGE_KEY, normalizeUsageRange(value)),
    setCurrency: value => {
      if (value === 'USD' || value === 'CNY') localStorage.setItem(CURRENCY_KEY, value)
    },
  }
}

export function useUsagePreferences() {
  const stored = storedUsagePreferences()
  const currency = ref(stored.getCurrency())
  const range = ref(stored.getRange())

  function setCurrency(cur: string) {
    stored.setCurrency(cur)
    currency.value = stored.getCurrency()
  }

  function setRange(nextRange: string) {
    stored.setRange(nextRange)
    range.value = stored.getRange()
  }

  onMounted(() => {
    const unregister = registerPreferenceAdapter({
      getRange: () => range.value,
      getCurrency: () => currency.value,
      setRange,
      setCurrency,
    })
    onBeforeUnmount(unregister)
  })

  return {
    currency,
    range,
    setCurrency,
    setRange,
  }
}
