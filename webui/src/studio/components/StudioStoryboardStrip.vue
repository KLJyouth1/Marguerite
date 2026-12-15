<script setup lang="ts">
/**
 * Storyboard strip（LibTV 借鉴）：画布下方的常驻横向分镜带。
 *
 * 它不是第二条时间线，而是「镜头清单」的可视索引：编号 / 缩略图 / 时长 / 状态色。
 * 点击 = 选中并让画布居中该节点（`select` 由父级 StudioCanvas 处理取景）。
 * 数据全部来自 store 现有 shots，不新增 RPC、不新增状态。
 */
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'

// 行数据由 StudioCanvas 用 store 现有 shots 组装（这里不碰 store）。
interface StoryboardRow {
  id: string
  index: number
  title: string
  thumb: string
  durationSec: number
  status: string
}

defineProps<{
  rows: StoryboardRow[]
  selectedId: string
}>()

defineEmits<{
  select: [shotId: string]
}>()

const { t } = useI18n()

/* 与画布卡同一套「裂图根治」：@error 判死的行不再渲染 img，
   落到胶片底板（frame__grain）。父级的 thumbSrc 只反映画布侧的失败集，
   分镜带自己也要有独立兜底——窄窗口下画布卡可能根本不在视口内，img 不会被加载，
   失败集永远为空，条上的图就裂给用户看（2026-12-03 截图实测 S1）。 */
const failedIds = ref<string[]>([])
function markFrameFailed(id: string) {
  if (!failedIds.value.includes(id)) failedIds.value = [...failedIds.value, id]
}
</script>

<template>
  <nav
    v-if="rows.length"
    class="storyboard"
    role="group"
    :aria-label="t('studio.view.breakdownHeading')"
    data-testid="studio-storyboard"
  >
    <span class="storyboard__eyebrow">{{ t('studio.workflow.nodeShot') }}</span>
    <div class="storyboard__track">
      <button
        v-for="row in rows"
        :key="row.id"
        type="button"
        class="frame"
        :class="[{ 'is-active': row.id === selectedId }, `is-${row.status}`]"
        :data-testid="`studio-storyboard-shot-${row.id}`"
        :title="row.title"
        :aria-current="row.id === selectedId ? 'true' : undefined"
        @click="$emit('select', row.id)"
      >
        <span class="frame__thumb">
          <img
            v-if="row.thumb && !failedIds.includes(row.id)"
            :src="row.thumb"
            :alt="row.title"
            loading="lazy"
            decoding="async"
            @error="markFrameFailed(row.id)"
          />
          <span v-else class="frame__grain" aria-hidden="true" />
          <span class="frame__id">S{{ row.index }}</span>
        </span>
        <span class="frame__foot">
          <span class="frame__time">{{ row.durationSec }}s</span>
          <span class="frame__dot" :class="`is-${row.status}`" />
        </span>
      </button>
    </div>
  </nav>
</template>

<style scoped>
/* 一条 105px 的带子：把「画布下半部大片空白」变成镜头清单，
   同时给底部 production bar 一个明确的上方边界。
   高度是定值（1px 上边框 + 8 内边距 + 88 frame + 8 内边距），
   StudioView 的底部浮层 clearance 以「45(pbar) + 105」为算式真源，改这里必须同步那边。 */
.storyboard {
  display: flex;
  align-items: stretch;
  gap: var(--sp-2);
  flex: 0 0 auto;
  height: 105px;
  padding: var(--sp-2) var(--sp-3);
  border-top: 1px solid var(--hairline);
  background: var(--bg-surface);
}
.storyboard__eyebrow {
  flex: 0 0 auto;
  align-self: center;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
}
.storyboard__track {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  overflow-y: hidden;
  padding-bottom: 2px;
  scrollbar-width: thin;
}
/* 116×88（border-box）：内容高 80 = 60.75(108 宽 16:9 缩略) + 3 间距 + ~16 脚行，
   与 .storyboard 的定高互为约束，两处同改。 */
.frame {
  display: flex;
  flex-direction: column;
  gap: 3px;
  flex: 0 0 auto;
  width: 116px;
  height: 88px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  color: var(--text);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: border-color var(--dur-fast) var(--ease-standard);
}
.frame:hover {
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}
.frame.is-active {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--accent) 60%, transparent);
}
.frame__thumb {
  position: relative;
  display: block;
  width: 100%;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--text) 8%, var(--bg-surface));
}
.frame__thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
/* 无资产时不再留裂图 / 空块：胶片齿孔占位 + 镜头号（与节点卡同一语言）。 */
.frame__grain {
  position: absolute;
  inset: 0;
  background:
    repeating-linear-gradient(
      90deg,
      color-mix(in srgb, var(--text) 18%, transparent) 0 5px,
      transparent 5px 13px
    );
}
.frame__id {
  position: absolute;
  left: 4px;
  bottom: 3px;
  padding: 0 4px;
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--bg) 68%, transparent);
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.frame__foot {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 0 2px;
}
.frame__time {
  flex: 1;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.frame__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-dim);
}
.frame__dot.is-prompted {
  background: var(--warn);
}
.frame__dot.is-generating {
  background: var(--accent);
}
.frame__dot.is-generated {
  background: var(--ok);
}
.frame__dot.is-failed {
  background: var(--danger);
}
</style>
