<template>
  <!--
    玛格丽特 · 星夜的三维山脊背景。
    只在 `marguerite-night` 主题下挂载；WebGL 不可用时由 App.vue 退回 Canvas 星空。
  -->
  <div ref="host" class="marguerite-ridge" aria-hidden="true">
    <!--
      右下角背景安全区（2026-11-02）：底栏 / 右槽浮条 / 悬浮 composer 的落点
      区域会压住山脊场景里的暖色木质补给站，用户会把背景误读成可操作面板。
      这一层只作用于山脊画布（z-index 仍在 #app 内容之下），局部压暗 + 去饱和，
      不覆盖任何前景控件，也不覆盖中心山脊主体。
    -->
    <div class="marguerite-ridge__safety" aria-hidden="true" />
  </div>
</template>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { RidgeScene } from './ridgeScene'

const host = ref<HTMLElement | null>(null)
let scene: RidgeScene | null = null

onMounted(() => {
  if (!host.value) return
  scene = new RidgeScene(host.value)
  scene.start()
})

onBeforeUnmount(() => {
  scene?.dispose()
  scene = null
})
</script>

<style scoped>
/* 与 MargueriteSky 同一套层级约定：负 z-index 落在 #app 的内容之下、body 背景之上 */
.marguerite-ridge {
  position: fixed;
  inset: 0;
  z-index: -1;
  pointer-events: none;
  contain: strict;
}

.marguerite-ridge :deep(canvas) {
  display: block;
  width: 100%;
  height: 100%;
}

/* 背景安全区：只覆盖底栏 / 右槽浮条 / 悬浮 composer 的右下角落点范围。
   目标：局部 scrim 不透明度 78%→52%，背景亮度压到 ≤ 原值 0.50，暖色像素
   占比压到 ≤5%，使其不再具备「可操作面板」的暖色表面特征。
   层在 .marguerite-ridge（z-index:-1）内部，因此永远在前景内容之下；
   中心山脊主体不在该矩形内。 */
.marguerite-ridge__safety {
  position: absolute;
  right: 0;
  bottom: 0;
  width: min(440px, 45vw);
  height: min(320px, 42vh);
  z-index: 1;
  pointer-events: none;
  background:
    radial-gradient(
      ellipse at 100% 100%,
      color-mix(in srgb, black 78%, transparent) 0%,
      color-mix(in srgb, black 52%, transparent) 52%,
      transparent 86%
    );
  -webkit-mask-image: radial-gradient(ellipse at 100% 100%, black 0%, black 46%, transparent 84%);
  mask-image: radial-gradient(ellipse at 100% 100%, black 0%, black 46%, transparent 84%);
}
</style>
