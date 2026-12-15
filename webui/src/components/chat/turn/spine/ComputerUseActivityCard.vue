<!--
  电脑操控（computer_use）监管卡。

  一回合里每次 computer_use 调用都渲染成一行：动作 / 目标 / 成败 / 审批状态。
  字段来自后端 payload；缺失的字段直接不渲染对应徽章，绝不补默认值。

  执行环境徽章（2026-12-02 叙事收口）：电脑操控的目标执行环境是**桌面端自带的
  本地虚拟机**（与用户系统隔离）。stores/vm.ts 显示 VM 正在运行时标「本地虚拟
  机中执行」；VM 未就绪 / 网关尚未提供 vm.* 时如实标「本机演示（VM 未就绪）」
  —— 当前引擎实际在本机执行操控，徽章不许提前把没发生的隔离说成既成事实。
-->
<template>
  <section v-if="events.length" class="cua" data-testid="computer-use-card">
    <header class="cua__head">
      <Icon name="monitor" :size="13" aria-hidden="true" />
      <span class="cua__title">{{ t('chat.computer.title') }}</span>
      <span
        class="cua__surface"
        :class="executionSurface === 'vm' ? 'is-vm' : 'is-local'"
        :data-surface="executionSurface"
        data-testid="computer-use-surface"
      >
        {{ executionSurface === 'vm' ? t('chat.computer.surfaceVm') : t('chat.computer.surfaceLocalDemo') }}
      </span>
      <span class="cua__count">{{ events.length }}</span>
    </header>

    <ul class="cua__list">
      <li
        v-for="(event, index) in events"
        :key="event.id || index"
        class="cua__row"
        data-testid="computer-use-row"
        :data-ok="event.ok === null ? 'unknown' : String(event.ok)"
        :data-approval="event.approval || undefined"
      >
        <span
          class="cua__dot"
          :class="event.ok === true ? 'is-ok' : event.ok === false ? 'is-fail' : 'is-unknown'"
          aria-hidden="true"
        />
        <span v-if="event.action" class="cua__action">{{ event.action }}</span>
        <code v-if="event.target" class="cua__target" :title="event.target">{{ event.target }}</code>
        <span
          v-if="event.ok !== null"
          class="cua__result"
          :class="event.ok ? 'is-ok' : 'is-fail'"
          role="img"
          :aria-label="event.ok ? t('chat.receipt.checkPassed') : t('chat.receipt.checkFailed')"
          :title="event.ok ? t('chat.receipt.checkPassed') : t('chat.receipt.checkFailed')"
        >
          <Icon :name="event.ok ? 'check' : 'x'" :size="12" aria-hidden="true" />
        </span>
        <span
          v-if="event.approval"
          class="cua__approval"
          :class="`cua__approval--${event.approval}`"
          data-testid="computer-use-approval"
        >
          {{ approvalLabel(event.approval) }}
        </span>
        <span v-if="event.note" class="cua__note">{{ event.note }}</span>
        <div v-if="event.screenshot" class="cua__shot" data-testid="computer-use-shot">
          <div class="cua__shot-frame">
            <img
              v-if="shotUrls.get(event.screenshot.path)"
              :src="shotUrls.get(event.screenshot.path)"
              alt=""
              class="cua__shot-img"
              @load="onShotLoad(event.screenshot.path, $event)"
            >
            <span v-else class="cua__shot-pending">{{ t('chat.computer.shotPending') }}</span>
            <span
              v-if="event.screenshot.bbox && shotUrls.get(event.screenshot.path)"
              class="cua__shot-bbox"
              :style="bboxStyle(event.screenshot)"
              aria-hidden="true"
            />
          </div>
          <span v-if="event.screenshot.changedRatio !== null" class="cua__shot-meta">
            Δ {{ (event.screenshot.changedRatio * 100).toFixed(2) }}%
          </span>
          <span v-if="event.screenshot.unchanged" class="cua__shot-meta">
            {{ t('chat.computer.shotUnchanged') }}
          </span>
        </div>
      </li>
    </ul>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'
import { useVmStore } from '@/stores/vm'
import {
  COMPUTER_USE_FRAME_THUMB_WIDTH,
  type ComputerUseApproval,
  type ComputerUseEvent,
  type ComputerUseScreenshot,
} from '@/utils/chat/toolPayload'

const props = defineProps<{
  /** 一回合内聚合后的 computer_use 事件；为空时整卡不渲染。 */
  events: ComputerUseEvent[]
  /** 产物登记与内容路由都需要会话键 + 网关 token；缺失时只不渲染缩略图。 */
  sessionKey?: string
  authToken?: string
}>()

const { t } = useI18n()
const rpc = useRpcStore()
const vm = useVmStore()

/**
 * 执行环境徽章的唯一依据是 stores/vm.ts 的状态机：网关没有 vm.* 时它是
 * 'absent'（诚实回退「本机演示」），running 才是「本地虚拟机中执行」。
 */
const executionSurface = computed<'vm' | 'local-demo'>(() =>
  vm.status === 'running' ? 'vm' : 'local-demo',
)

const shotUrls = reactive(new Map<string, string>())
const shotDims = reactive(new Map<string, { w: number; h: number }>())
const shotLoading = new Set<string>()

function approvalLabel(approval: ComputerUseApproval): string {
  return `${t('chat.computer.approval')} · ${t(`chat.computer.${approval}`)}`
}

async function loadShot(path: string): Promise<void> {
  if (shotUrls.has(path) || shotLoading.has(path)) return
  const sessionKey = String(props.sessionKey || '')
  const token = String(props.authToken || '')
  if (!sessionKey || !token) return
  shotLoading.add(path)
  try {
    const reg = (await rpc.call('artifacts.register', {
      session_key: sessionKey,
      path,
      kind: 'screenshot',
    })) as { ok?: boolean; data?: { id?: string }; id?: string } | null
    const id = reg?.data?.id || reg?.id || ''
    if (!id) return
    const res = await fetch(`/api/v1/artifacts/${encodeURIComponent(id)}`, {
      headers: {
        'x-marguerite-token': token,
        // 内容路由按 x-marguerite-session-key 做会话归属校验；缺它一律 404。
        'x-marguerite-session-key': sessionKey,
      },
    })
    if (!res.ok) return
    const blob = await res.blob()
    shotUrls.set(path, URL.createObjectURL(blob))
  } catch (error) {
    // 缩略图是增强信息：登记/读取失败就不渲染，绝不伪造占位图；失败原因留痕便于排查。
    console.warn('[computer-use] 截图缩略图不可用', error)
  } finally {
    shotLoading.delete(path)
  }
}

function onShotLoad(path: string, ev: Event): void {
  const img = ev.target as HTMLImageElement | null
  if (!img || !img.naturalWidth || !img.naturalHeight) return
  shotDims.set(path, { w: img.naturalWidth, h: img.naturalHeight })
}

/** 帧差 bbox 在 320px 宽缩略图坐标系里；按已加载图片的自然尺寸换算成百分比。 */
function bboxStyle(shot: ComputerUseScreenshot): Record<string, string> {
  const bbox = shot.bbox
  if (!bbox) return {}
  const dims = shotDims.get(shot.path)
  if (!dims) return { display: 'none' }
  const thumbH = Math.max(1, Math.round((dims.h * COMPUTER_USE_FRAME_THUMB_WIDTH) / dims.w))
  const [x0, y0, x1, y1] = bbox
  const left = clampPct((x0 / COMPUTER_USE_FRAME_THUMB_WIDTH) * 100)
  const top = clampPct((y0 / thumbH) * 100)
  const width = clampPct(((x1 - x0) / COMPUTER_USE_FRAME_THUMB_WIDTH) * 100)
  const height = clampPct(((y1 - y0) / thumbH) * 100)
  return { left: `${left}%`, top: `${top}%`, width: `${width}%`, height: `${height}%` }
}

function clampPct(v: number): number {
  return Math.max(0, Math.min(100, v))
}

watch(
  () => props.events,
  (evts) => {
    for (const e of evts || []) {
      const p = e.screenshot?.path
      if (p) void loadShot(p)
    }
  },
  { immediate: true, deep: true },
)

onBeforeUnmount(() => {
  for (const url of shotUrls.values()) URL.revokeObjectURL(url)
  shotUrls.clear()
})
</script>

<style scoped>
.cua {
  margin-top: 0.5rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  overflow: hidden;
  font-size: var(--fs-xs);
}

.cua__head {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.375rem 0.5rem;
  border-bottom: 1px solid var(--hairline);
  color: var(--text-muted);
  font-weight: 600;
}

.cua__title {
  color: var(--text);
}

.cua__surface {
  flex: 0 0 auto;
  padding: 0 0.3125rem;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-weight: 600;
}

.cua__surface.is-vm {
  background: color-mix(in srgb, var(--ok) 14%, transparent);
  color: var(--ok);
}

.cua__surface.is-local {
  background: color-mix(in srgb, var(--warn) 14%, transparent);
  color: var(--warn);
}

.cua__count {
  min-width: 1.25rem;
  padding: 0 0.25rem;
  border-radius: var(--radius-full);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  text-align: center;
}

.cua__list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.cua__row {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  min-width: 0;
  padding: 0.3125rem 0.5rem;
}

.cua__row + .cua__row {
  border-top: 1px solid var(--hairline);
}

.cua__dot {
  flex: 0 0 auto;
  width: 0.375rem;
  height: 0.375rem;
  border-radius: var(--radius-full);
  background: var(--text-dim);
}

.cua__dot.is-ok { background: var(--ok); }
.cua__dot.is-fail { background: var(--danger); }
.cua__dot.is-unknown { background: var(--warn); }

.cua__action {
  flex: 0 0 auto;
  color: var(--text);
  font-weight: 500;
}

.cua__target {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}

.cua__result {
  display: inline-flex;
  align-items: center;
  flex: 0 0 auto;
}

.cua__result.is-ok { color: var(--ok); }
.cua__result.is-fail { color: var(--danger); }

.cua__approval {
  flex: 0 0 auto;
  padding: 0 0.3125rem;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-weight: 600;
}

.cua__approval--approved {
  background: color-mix(in srgb, var(--ok) 16%, transparent);
  color: var(--ok);
}

.cua__approval--pending {
  background: color-mix(in srgb, var(--warn) 16%, transparent);
  color: var(--warn);
}

.cua__approval--denied {
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  color: var(--danger);
}

.cua__note {
  flex: 1 1 100%;
  min-width: 0;
  color: var(--text-muted);
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.cua__shot {
  flex: 1 1 100%;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  margin-top: var(--sp-1);
}

.cua__shot-frame {
  position: relative;
  flex: 0 0 auto;
  width: 160px;
  aspect-ratio: 16 / 10;
  overflow: hidden;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
}

.cua__shot-img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.cua__shot-pending {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}

.cua__shot-bbox {
  position: absolute;
  border: 1.5px solid var(--warn);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--warn) 12%, transparent);
  pointer-events: none;
}

.cua__shot-meta {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
</style>
