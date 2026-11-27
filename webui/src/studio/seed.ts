/**
 * 首个端到端验收用例：10 秒英文短片（渡轮甲板 · 三段镜）。
 *
 * 内容来源：用户给出的原提示词与导演/摄影备注。这里只做**结构拆分**：
 * - 每一镜的英文文本进 `action`（原样进提示词，不翻译不改写）；
 * - 机位/焦距/光位/景深拆成 `stage` 数值；
 * - 「4K / 手持晃动 / 胶片颗粒 / teal-orange 调色 / 声音」放 `postOnly`，
 *   **不写进生成指令**（模型做不到，不假装做到）；
 * - 台词与音频要求分别放 `dialogue` / `audioNote`。
 */
import { createScene, createShot, defaultStage, type Scene, type Shot } from './model'

const STYLE =
  'Cinematic photoreal footage, natural shallow depth of field, soft golden afternoon side light, ' +
  'backlit rim on hair and scarf, quiet melancholy mood, restrained performance'

const POST_ONLY = ['4K detail', 'handheld shake texture', 'film grain', 'teal-orange grade', 'engine/wave/wind audio']
const MODEL_CAN_DO = ['subject & wardrobe', 'framing', 'camera move', 'key light direction', 'depth of field', 'environment motion']

/** 各镜时长（秒）：createShot 与 stage.durationSec 同值共用。 */
const SHOT1_DURATION_SEC = 5
const SHOT2_DURATION_SEC = 3
const SHOT3_DURATION_SEC = 2
/** 镜头 1 机位高度（米）。 */
const SHOT1_CAMERA_HEIGHT_M = 1.45
/** 镜头 2/3（特写）共用的机位高度（米）。 */
const CLOSEUP_CAMERA_HEIGHT_M = 1.5
/** 各镜主体距离（米）：cameraDistanceM 与 blocking.distanceM 同值共用。 */
const SHOT1_CAMERA_DISTANCE_M = 1.9
const SHOT2_CAMERA_DISTANCE_M = 0.45
const SHOT3_CAMERA_DISTANCE_M = 0.9

export function buildAcceptanceCase(): { scenes: Scene[]; shots: Shot[]; brief: Record<string, unknown> } {
  const scene = createScene(1)
  scene.slug = 'ferry-deck-dusk'
  scene.location = 'outer deck of a moving coastal ferry'
  scene.timeOfDay = 'late afternoon'
  scene.synopsis = '她在渡轮外甲板凭栏远望；一个未讲完的故事，克制、含蓄。'

  const shot1 = createShot(scene.id, 1, SHOT1_DURATION_SEC)
  shot1.title = '中景·背影推近'
  shot1.action =
    'Medium wide shot: her back and side profile leaning on the ferry metal railing. ' +
    'A large passenger ferry sails opposite in the background across the sea, distant seagulls glide in a pale cloudy sky. ' +
    'Background passengers are softly blurred and out of focus to isolate the lead character. ' +
    'A beautiful young East Asian woman in a soft beige long trench coat and an oversized thick tartan plaid scarf loosely wrapped around her neck.'
  shot1.dialogue = 'No dialogue, no mouth movement.'
  shot1.audioNote = '后期：引擎低频 + 海浪 + 轻风；无音乐、无旁白。'
  shot1.intent = '情绪：安静的忧郁与未说出口的牵挂；表演克制，不急。'
  shot1.postOnly = POST_ONLY
  shot1.modelCanDo = MODEL_CAN_DO
  shot1.stage = {
    ...defaultStage(),
    durationSec: SHOT1_DURATION_SEC,
    cameraHeightM: SHOT1_CAMERA_HEIGHT_M,
    cameraDistanceM: SHOT1_CAMERA_DISTANCE_M,
    focalLengthMm: 35,
    apertureF: 2.8,
    dof: 'medium',
    focusTarget: 'object',
    cameraMove: 'push_in',
    moveIntensity: 0.25,
    keyAzimuthDeg: -125,
    keyElevationDeg: 32,
    keyHardness: 'soft',
    keyColorK: 4300,
    fillStops: 1.5,
    practicalLights: ['cabin window warm glow'],
    atmosphere: 'salt haze, gentle sea breeze',
    blocking: [
      { actor: 'lead woman', position: 'center', facing: 'away', distanceM: SHOT1_CAMERA_DISTANCE_M, action: 'leaning on the railing' },
    ],
  }

  const shot2 = createShot(scene.id, 2, SHOT2_DURATION_SEC)
  shot2.title = '极近特写·眼神'
  shot2.action =
    'Slow push into an extreme tight close-up on her face. Sea wind brushes her loose dark hair, ' +
    'strands drift gently across her cheek and forehead. Her eyes are deep, thoughtful, melancholic, ' +
    'gaze resting far out toward the ocean.'
  shot2.dialogue = 'No dialogue, no mouth movement.'
  shot2.audioNote = '后期：风噪近场增强，人声静音。'
  shot2.intent = '情绪全在眼睛里；面部表演最小化。'
  shot2.postOnly = POST_ONLY
  shot2.modelCanDo = MODEL_CAN_DO
  shot2.stage = {
    ...defaultStage(),
    durationSec: SHOT2_DURATION_SEC,
    cameraHeightM: CLOSEUP_CAMERA_HEIGHT_M,
    cameraDistanceM: SHOT2_CAMERA_DISTANCE_M,
    focalLengthMm: 135,
    apertureF: 1.8,
    dof: 'shallow',
    focusTarget: 'eyes',
    cameraMove: 'push_in',
    moveIntensity: 0.15,
    keyAzimuthDeg: -120,
    keyElevationDeg: 30,
    keyHardness: 'soft',
    keyColorK: 4500,
    fillStops: 2,
    practicalLights: ['cabin window warm glow'],
    atmosphere: 'thin salt spray, drifting hair strands',
    blocking: [{ actor: 'lead woman', position: 'center', facing: 'toward', distanceM: SHOT2_CAMERA_DISTANCE_M }],
  }

  const shot3 = createShot(scene.id, 3, SHOT3_DURATION_SEC)
  shot3.title = '回头·直视镜头'
  shot3.action =
    'She slowly turns her head over her shoulder, her gaze lands directly onto the camera lens, ' +
    'profound, quiet, lingering eye contact for the final frame before cut-off. ' +
    'Move her head slowly, do not snap. This look carries all the weight of the unfinished story.'
  shot3.dialogue = 'No dialogue, no mouth movement.'
  shot3.audioNote = '后期：引擎与海浪延续到最后一帧，尾音自然收。'
  shot3.intent = '这一次回头就是故事节拍；不能快，不能夸张。'
  shot3.postOnly = POST_ONLY
  shot3.modelCanDo = MODEL_CAN_DO
  shot3.stage = {
    ...defaultStage(),
    durationSec: SHOT3_DURATION_SEC,
    cameraHeightM: CLOSEUP_CAMERA_HEIGHT_M,
    cameraDistanceM: SHOT3_CAMERA_DISTANCE_M,
    focalLengthMm: 85,
    apertureF: 2,
    dof: 'shallow',
    focusTarget: 'eyes',
    cameraMove: 'static',
    moveIntensity: 0,
    keyAzimuthDeg: -110,
    keyElevationDeg: 28,
    keyHardness: 'soft',
    keyColorK: 4400,
    fillStops: 1.5,
    atmosphere: 'consistent backlight through the head turn',
    blocking: [{ actor: 'lead woman', position: 'center', facing: 'toward', distanceM: SHOT3_CAMERA_DISTANCE_M }],
  }

  scene.shotIds = [shot1.id, shot2.id, shot3.id]
  return {
    scenes: [scene],
    shots: [shot1, shot2, shot3],
    brief: {
      logline: 'A quiet unfinished story on a moving ferry: she watches the sea, then turns to the lens.',
      style: STYLE,
      genre: 'cinematic short',
      aspectRatio: '16:9',
      language: 'en',
    },
  }
}
