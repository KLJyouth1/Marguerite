<template>
  <!-- 交付回执：一回合结束后把「改了什么 / 产出了什么 / 验证了什么 / 花了多少」
       合成一条可核验的证据，并显式区分「已验证 / 未验证」。 -->
  <DeliveryReceiptCard
    v-if="model.showReceipt"
    :session-key="model.sessionKey"
    :since="model.since"
    :until="model.until"
    :stamp-path="model.stampPath"
  />
</template>

<script setup lang="ts">
import DeliveryReceiptCard from './receipt/DeliveryReceiptCard.vue'
import type { TurnReceiptModel } from './types'

defineProps<{ model: TurnReceiptModel }>()
</script>
