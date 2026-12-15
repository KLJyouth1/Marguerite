<script setup lang="ts">
// Provider-console shortcuts for the Feishu channel: the permission-manifest
// copy button and deep links rendered beside the credential fields they
// unblock. Content (URLs, JSON) is machine material from the catalog; labels
// are localized here by aid id. Links substitute the draft's App id and swap
// to the Lark console domain when the entry targets lark.
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { ChannelSetupAid } from '@/composables/channels/useChannelEditor'
import Icon from '@/components/Icon.vue'

const props = defineProps<{
  aids: ChannelSetupAid[]
  appId: string
  lark: boolean
}>()

const { t } = useI18n()

function aidHref(aid: ChannelSetupAid): string {
  let url = (aid.content || '').replace('{app_id}', props.appId)
  if (props.lark) url = url.replace('open.feishu.cn', 'open.larksuite.com')
  return url
}

const copiedAidId = ref('')
const failedAidId = ref('')
async function copyAid(aid: ChannelSetupAid) {
  try {
    await navigator.clipboard.writeText(aid.content || '')
    copiedAidId.value = aid.id
    failedAidId.value = ''
    window.setTimeout(() => {
      if (copiedAidId.value === aid.id) copiedAidId.value = ''
    }, 2000)
  } catch {
    // 剪贴板不可用时必须让用户看见（按钮就在字段旁边），不能静默当成功。
    copiedAidId.value = ''
    failedAidId.value = aid.id
    window.setTimeout(() => {
      if (failedAidId.value === aid.id) failedAidId.value = ''
    }, 2000)
  }
}
</script>

<template>
  <section class="fsa">
    <h4 class="fsa__title">{{ t('setup.channels.aids.title') }}</h4>
    <template v-for="aid in aids" :key="aid.id">
      <div v-if="aid.kind === 'copy'" class="fsa__aid">
        <span>{{ t(`setup.channels.aids.${aid.id}`) }}</span>
        <button
          type="button"
          class="btn btn--ghost fsa__btn"
          :class="{ 'fsa__btn--err': failedAidId === aid.id }"
          @click="copyAid(aid)"
        >
          {{ copiedAidId === aid.id
            ? t('setup.channels.aids.copied')
            : failedAidId === aid.id
              ? t('setup.channels.aids.copyFailed')
              : t('setup.channels.aids.copy') }}
        </button>
      </div>
      <div v-else-if="aid.kind === 'link'" class="fsa__aid">
        <a
          v-if="appId"
          class="fsa__link"
          :href="aidHref(aid)"
          target="_blank"
          rel="noreferrer noopener"
        >{{ t(`setup.channels.aids.${aid.id}`) }}<Icon
          class="fsa__link-icon"
          name="externalLink"
          :size="12"
        /></a>
        <span v-else class="fsa__muted">
          {{ t(`setup.channels.aids.${aid.id}`) }} — {{ t('setup.channels.aids.needAppId') }}
        </span>
      </div>
    </template>
  </section>
</template>

<style scoped>
.fsa { display: grid; gap: var(--sp-2); }
.fsa__title {
  border-bottom: 1px solid var(--border);
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
  margin: 0 0 var(--sp-1);
  padding-bottom: var(--sp-2);
}
.fsa__aid {
  align-items: center;
  color: var(--text-muted);
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-3);
  justify-content: space-between;
}
.fsa__btn { flex: none; }
.fsa__btn--err { color: var(--danger); border-color: var(--danger); }
.fsa__link { color: var(--accent); text-decoration: none; display: inline-flex; align-items: center; gap: var(--sp-1); }
.fsa__link:hover { text-decoration: underline; }
.fsa__link-icon { opacity: 0.75; }
.fsa__muted { color: var(--text-dim); font-size: var(--fs-sm); }
</style>
