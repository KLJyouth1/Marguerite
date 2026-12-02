/**
* gardenArkLink.ts — 技能花圃 ↔ 协作方舟的双向对接点（花圃侧）。
*
* 依据：docs/design/ecosystem-closed-loop-2026-11-30.md §1.5 / §3.1
* “与协作方舟 Skill 系统的关系（双向，只写接口）”：
*
* 方舟 → 花圃：方舟的 5 个 ark-* Skill 不直接上架；只有通用化变体
* 可提交进花圃（见 gardenSeeds.ts 的 5 条 ark-* 模板，附验收摘要
* 作信任背书——当前尚无真实记录，摘要为 null，不伪造）。
* 花圃 → 方舟：花圃 Skill 可被方舟任务挂接；任务验收时 Skill 的实际
* 表现记入测试报告，成为该 Skill 的一条真实评价。
*
* 边界：方舟本身是 P1 线的活，本模块只做对接点，不重复做方舟。
* 方舟的任务日志是本地 `ark/` Markdown 文件（P1 未落地前不存在），
* 因此本模块做两件诚实的事：
* 1. 把挂接记录写进花圃本地台账（localStorage
* `marguerite.garden.arkLinks.v1`），这是可查的真实记录；
* 2. 生成一条可直接粘贴进方舟任务日志的日志行（logLine），由用户
* 在方舟任务日志里粘贴——方舟日志是私人项目内容，花圃不替用户
* 写进私人文件，也不把私人日志内容读回花圃。
* 方舟落地后，台账里的记录即是批量补写进任务日志的来源。
*/
import { GARDEN_ARK_LINKS_KEY, readJsonList, writeJsonList, type GardenStorage} from './gardenStore'

export interface GardenArkLink {
id: string
seedId: string
seedName: string
/** 方舟任务编号，例如 T-03；方舟任务卡的编号格式见方舟设计稿 §7。 */
arkTaskId: string
createdAt: string
/** 可粘贴进方舟任务日志的日志行。 */
logLine: string
}

/** 方舟任务编号：T- + 数字，或 2–40 字的自由任务名（任务卡未建时可用名代号）。 */
export function validateArkTaskId(taskId: string): { ok: boolean; reason?: string} {
const value = taskId.trim()
if (value.length < 2) return { ok: false, reason: '方舟任务编号不可为空（例如 T-03，或任务名）。'}
if (value.length > 40) return { ok: false, reason: '方舟任务编号过长（最多 40 字）。'}
return { ok: true}
}

export function buildArkLogLine(args: { seedId: string; seedName: string; arkTaskId: string; at: string}): string {
return `${args.arkTaskId} 挂接花圃 Skill「${args.seedName}」（${args.seedId}），${args.at}；验收时把它的实际表现（通过 / 失败 / 未验证）记入测试报告。`
}

export function loadArkLinks(storage: GardenStorage | null): GardenArkLink[] {
return readJsonList<GardenArkLink>(storage, GARDEN_ARK_LINKS_KEY)
}

export function attachGardenSkillToArk(
storage: GardenStorage | null,
args: { seedId: string; seedName: string; arkTaskId: string},
): { ok: boolean; reason?: string; link?: GardenArkLink} {
const checked = validateArkTaskId(args.arkTaskId)
if (!checked.ok) return { ok: false, reason: checked.reason}
const at = new Date().toISOString()
const link: GardenArkLink = {
id: `${args.seedId}@${args.arkTaskId.trim()}`,
seedId: args.seedId,
seedName: args.seedName,
arkTaskId: args.arkTaskId.trim(),
createdAt: at,
logLine: buildArkLogLine({ seedId: args.seedId, seedName: args.seedName, arkTaskId: args.arkTaskId.trim(), at}),
}
const list = loadArkLinks(storage).filter((item) => item.id!== link.id)
list.push(link)
writeJsonList(storage, GARDEN_ARK_LINKS_KEY, list)
return { ok: true, link}
}
