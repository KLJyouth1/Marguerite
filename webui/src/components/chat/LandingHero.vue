<template>
  <div class="landing-hero">
    <h1 class="landing-hero__title">{{ t('chat.landingHero.title') }}</h1>
    <p class="landing-hero__subtitle">{{ t('chat.landingHero.subtitle') }}</p>
  </div>
</template>

<script setup lang="ts">
// 落地页问候：只有「标题 + 副标题」两行。
//
// 上下文三项（项目 / 分支 / 模型）在落地态各有唯一真源：工作区与分支在
// ChatComposerContextBar，模型在输入框右簇的唯一可写入口。本组件因此不接收
// 项目/分支 props 与 model slot，也不渲染「未绑定项目」这类常驻负面状态，
// 输入区上方不再多出一条横向带。
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>

<style scoped>
.landing-hero {
  /* 落地页是**单列居中**（max 720px）：问候一行 + 副标题一行，composer 在其下。
     不再是悬在上方的一张大 hero 卡——这里没有边框/底色，只有排好版的文字。 */
  width: var(--landing-col, min(calc(100% - 48px), 45rem));
  max-width: 45rem;
  margin: 0 auto var(--sp-1);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--sp-1);
  text-align: center;
  pointer-events: auto;
}

.landing-hero__title {
  margin: 0;
  font-family: var(--font-display);
  /* 问候是「一行」，不是与全站 H1 抢位的大标题：收到 1.5rem 档，单行居中。 */
  font-size: var(--fs-xl);
  font-weight: 600;
  line-height: 1.2;
  letter-spacing: var(--track-display);
  color: var(--text);
  animation: landing-hero-reveal calc(var(--dur-base) * 2.5) var(--ease-out) both;
}

.landing-hero__subtitle {
  margin: 0;
  max-width: 46ch;
  font-size: var(--fs-sm);
  line-height: 1.5;
  color: var(--text-dim);
  animation: landing-hero-reveal calc(var(--dur-base) * 2.5) var(--ease-out) both;
  animation-delay: 30ms;
}

@keyframes landing-hero-reveal {
  from {
    filter: blur(5px);
    opacity: 0;
    transform: translateY(7px);
  }
  to {
    filter: blur(0);
    opacity: 1;
    transform: translateY(0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .landing-hero__title,
  .landing-hero__subtitle {
    animation: none;
  }
}

/* 竖向空间紧张（≤860px 高的窗口）：副标题是氛围文案，不是操作入口。
   保留它会让「标题 + 副标题 + 三列卡」超过输入区上方那 260–270px，
   落地页再次需要滚动；这里先让副标题退场，保证一屏成立。 */
@media (max-height: 860px) {
  .landing-hero__subtitle {
    display: none;
  }
}

/* 手机（<480px）：落地页竖向空间紧张，收紧标题与底部留白，
   保证 composer 与底部 tabbar 不重叠（375×812 实测曾差 2–6px）。 */
@media (max-width: 480px) {
  .landing-hero {
    margin-bottom: 0;
  }

  .landing-hero__title {
    margin-top: 0;
  }
}
</style>
