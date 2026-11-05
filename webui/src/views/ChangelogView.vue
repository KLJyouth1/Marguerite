<template>
  <!-- A read-not-operated surface: the first route to opt into the Out-of-Register
       expressive skin (meta.skin). Structure/type/colour come from the scoped
       skin.css via the .oor-* classes; this view only owns layout. -->
  <div class="oor-page">
    <p class="oor-kicker">{{ t('changelogPage.kicker') }}</p>
    <h1 class="oor-mast" :data-word="t('changelogPage.title')">{{ t('changelogPage.title') }}</h1>
    <p class="oor-lead">{{ t('changelogPage.lead') }}</p>
    <div class="oor-meter">
      <span class="oor-tag">{{ t('changelogPage.tag') }}</span>
      <CoverageBar :value="3" :max="4" :label="t('changelogPage.coverage')" />
    </div>
    <hr class="oor-rule" />
    <article v-for="entry in entries" :key="entry.version" class="oor-entry">
      <span class="oor-tag">{{ entry.version }} &middot; {{ entry.date }}</span>
      <h3>{{ t(entry.titleKey) }}</h3>
      <p>{{ t(entry.bodyKey) }}</p>
    </article>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import CoverageBar from '@/components/CoverageBar.vue'

const { t } = useI18n()

interface Entry {
  version: string
  date: string
  titleKey: string
  bodyKey: string
}

const entries: Entry[] = [
  {
    version: 'v0.3',
    date: '2026-07-06',
    titleKey: 'changelogPage.entry.v03.title',
    bodyKey: 'changelogPage.entry.v03.body',
  },
  {
    version: 'v0.2',
    date: '2026-06',
    titleKey: 'changelogPage.entry.v02.title',
    bodyKey: 'changelogPage.entry.v02.body',
  },
]
</script>

<style scoped>
.oor-page {
  max-width: 940px;
  margin: 0 auto;
  padding: clamp(28px, 5vw, 64px) clamp(16px, 4vw, 48px) 80px;
}
.oor-page > * + * {
  margin-top: 1rem;
}
.oor-mast {
  margin-top: 0.5rem;
}
.oor-meter {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  max-width: 420px;
}
</style>
