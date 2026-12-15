/**
 * Mallow 状态视频（v3）映射与性别开关。
 *
 * 素材来源：服务器 /var/www/marguerite/assets/mallow/states-v3/（44 段 = 22 态 × M/W，
 * 1080×1080 / 24fps / 无音频 / H.264 / 纯黑背景 / 无缝循环），已随仓库落在
 * `webui/public/assets/mallow/states-v3/`，桌面端离线可用。
 *
 * 纪律：
 *  · 状态只来自真实 agent / app 事件（DollCompanion 的 state 契约），这里只做「状态 → 片名」映射，
 *    不发明状态、不伪造状态；
 *  · `DollState` 的 15 个状态各自都有已发布的片（见 `STATE_TO_CLIP`）；映射不到时返回 null，
 *    由调用方回落到 SVG；
 *  · 另有 7 段已发布但**没有任何状态接线**的片（farewell / leisure / look-up-info / reading /
 *    research / waiting / warm-up）：不接线就不进映射表，绝不为了用上它们而发明状态；
 *  · 性别只有 w / m 两档，默认 w；设置键与四端统一为 `marguerite.mallow.gender`。
 */

/** 与 DollCompanion.vue 的 DollState 同名同义（此处独立声明以避免与组件循环依赖）。 */
export type MallowVideoState =
  | 'idle'
  | 'listening'
  | 'thinking'
  | 'working'
  | 'done'
  | 'error'
  | 'celebrating'
  | 'looking'
  | 'puzzled'
  | 'dozing'
  | 'petted'
  | 'proud'
  | 'shy'
  | 'greeting'
  | 'attentive'

export type MallowGender = 'w' | 'm'

/** 状态 → v3 片名（不含性别后缀与扩展名）。 */
const STATE_TO_CLIP: Record<MallowVideoState, string> = {
  idle: 'idle',
  listening: 'listening',
  thinking: 'thinking',
  working: 'working',
  done: 'done',
  error: 'error',
  celebrating: 'celebrate',
  looking: 'look-around',
  puzzled: 'head-tilt-confused',
  dozing: 'dozing',
  petted: 'petted-squint-smile',
  proud: 'proud-bounce',
  shy: 'shy',
  greeting: 'greeting',
  attentive: 'focused-listening',
}

/** v3 已发布的片名集合（22 个），用于判断映射目标是否真的存在。 */
const AVAILABLE_CLIPS = new Set<string>([
  'celebrate', 'done', 'dozing', 'error', 'farewell', 'focused-listening', 'greeting',
  'head-tilt-confused', 'idle', 'leisure', 'listening', 'look-around', 'look-up-info',
  'petted-squint-smile', 'proud-bounce', 'reading', 'research', 'shy', 'thinking',
  'waiting', 'warm-up', 'working',
])

/**
 * 片源基址**必须是相对路径**（不能写 `/assets/…`）。
 *
 * 实测（2026-12-15，真桌面壳 + CDP）：网关只在 `/control/` 下托管 `webui/dist`，并给
 * index.html 注入 `<base href="/control/">`；绝对路径 `/assets/mallow/states-v3/idle-w.mp4`
 * 返回 **308**（不是 video/mp4），`<video>` 报 `NotSupportedError: no supported source was
 * found` → 桌宠静默回落 SVG，状态视频在真机上**根本没播起来**（单测当时全绿）。
 * 相对路径经 base 解析成 `/control/assets/mallow/states-v3/…`，实测 200 + video/mp4。
 */
export const MALLOW_VIDEO_BASE = 'assets/mallow/states-v3/'
export const MALLOW_GENDER_STORAGE_KEY = 'marguerite.mallow.gender'
/**
 * 状态视频交叉淡化的**唯一真源**：DollCompanion 把它注入 CSS 变量
 * `--doll-video-crossfade`，`.doll-video` 的 opacity 过渡只读那个变量。
 * 改时长只改这里一处，CSS 侧不再写第二个数。
 */
export const MALLOW_VIDEO_CROSSFADE_MS = 400

/** 状态 + 性别 → 可用视频 URL；该状态没有对应片时返回 null（调用方回落 SVG）。 */
export function mallowVideoUrl(state: string, gender: MallowGender): string | null {
  const clip = STATE_TO_CLIP[state as MallowVideoState]
  if (!clip || !AVAILABLE_CLIPS.has(clip)) return null
  return `${MALLOW_VIDEO_BASE}${clip}-${gender}.mp4`
}

/** 读性别设置；未知值一律回落默认 w，绝不猜。 */
export function readMallowGender(): MallowGender {
  try {
    const raw = window.localStorage.getItem(MALLOW_GENDER_STORAGE_KEY)
    return raw === 'm' ? 'm' : 'w'
  } catch (error) {
    console.warn('[mallow] 读取性别设置失败，回落默认 w：', error)
    return 'w'
  }
}

/** 写性别设置并广播，供各展示位即时换装。 */
export function writeMallowGender(gender: MallowGender): void {
  try {
    window.localStorage.setItem(MALLOW_GENDER_STORAGE_KEY, gender)
    window.dispatchEvent(new CustomEvent('marguerite:mallow-gender', { detail: gender }))
  } catch (error) {
    console.warn('[mallow] 写入性别设置失败，本次换装不会跨会话保留：', error)
  }
}
