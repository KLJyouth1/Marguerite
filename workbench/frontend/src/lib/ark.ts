/**
 * 协作方舟 App 端轻量实现（只读总览 + 提醒 + 灵感速记）。
 *
 * 与桌面端 `webui/src/components/marguerite/ark/arkMarkdown.ts` 同规则、
 * 各自实现：两端是两个独立应用（Vue / React），不共享代码。
 * 规则的唯一真源是 `docs/design/ark-skills/staleness-rules.md`
 * （阈值 7/14/30 天、断点续做摘要、周报、Mallow 映射）；改规则先改那份文档，
 * 再同步两端实现。
 *
 * App 端不做什么（设计稿 §7.4 与落地计划阶段 3）：
 * - 不编辑阶段文档、不推进阶段、不改任务状态（只读）；
 * - 不同步：两端读同一份本地 `ark/` 文件的同步机制尚未设计，App 端只读
 *   用户自选的本地文件，不声称“已同步”；
 * - 灵感速记只写 App 本地未同步队列（localStorage），由用户复制为
 *   inbox.md 格式粘贴到桌面端后手动标记已同步。
 */

export type ArkTier = 'ok' | 'remind' | 'warn' | 'risk';

export const TIER_LABEL: Record<ArkTier, string> = {
  ok: '正常',
  remind: '提醒',
  warn: '警告',
  risk: '烂尾风险',
};

export interface ArkTask {
  id: string;
  title: string;
  priority: 'P0' | 'P1' | 'P2' | '未知';
  status: '待办' | '进行中' | '待验证' | '已完成' | '已阻塞';
}

export interface ArkProject {
  slug: string;
  name: string;
  status: string;
  stage: string;
  lastActive: string;
  idleDays: number | null;
  tier: ArkTier;
  doneTasks: number;
  totalTasks: number;
  progress: number | null;
  nextStep: string;
  blockedCount: number;
  /** Mallow 态；无信号时为 'idle'（面板显示“未接信号”）。 */
  mallow: 'working' | 'done' | 'celebrate' | 'error' | 'thinking' | 'idle';
}

export const DEFAULT_THRESHOLDS = { remindDays: 7, warnDays: 14, riskDays: 30 };

function parseDate(value: string): Date | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(value.trim());
  if (!match) return null;
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]));
  return Number.isNaN(date.getTime()) ? null : date;
}

export function daysBetween(from: string, to: string): number | null {
  const a = parseDate(from);
  const b = parseDate(to);
  if (!a || !b) return null;
  const diff = Math.floor((b.getTime() - a.getTime()) / 86400000);
  return diff < 0 ? 0 : diff;
}

function todayString(now = new Date()): string {
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

/** 档位判定：取最严重者；单任务进行中超过 7 天即警告。 */
export function stalenessTier(idleDays: number | null, hasLongRunningTask: boolean): ArkTier {
  if (idleDays === null) return 'ok';
  if (idleDays >= DEFAULT_THRESHOLDS.riskDays) return 'risk';
  if (idleDays >= DEFAULT_THRESHOLDS.warnDays || hasLongRunningTask) return 'warn';
  if (idleDays >= DEFAULT_THRESHOLDS.remindDays) return 'remind';
  return 'ok';
}

function fieldMap(text: string): Record<string, string> {
  const map: Record<string, string> = {};
  for (const line of text.split(/\r?\n/)) {
    const match = /^-\s*([^：:\n]+)[：:]\s*(.*)$/.exec(line.trim());
    if (match) map[match[1].trim()] = match[2].trim();
  }
  return map;
}

function parseTasks(text: string): ArkTask[] {
  const rows: string[][] = [];
  for (const line of text.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed.startsWith('|')) continue;
    const cells = trimmed.replace(/^\||\|$/g, '').split('|').map((cell) => cell.trim());
    if (cells.every((cell) => /^:?-{3,}:?$/.test(cell))) continue;
    rows.push(cells);
  }
  if (rows.length < 2) return [];
  const header = rows[0];
  const iId = header.indexOf('编号');
  const iTitle = header.indexOf('任务');
  const iPriority = header.indexOf('优先级');
  const iStatus = header.indexOf('状态');
  if (iId < 0 || iTitle < 0 || iStatus < 0) return [];
  const tasks: ArkTask[] = [];
  for (const row of rows.slice(1)) {
    const id = (row[iId] || '').trim();
    if (!/^T-\d+/.test(id)) continue;
    const statusRaw = (row[iStatus] || '').trim();
    const priorityRaw = (row[iPriority] || '').trim();
    tasks.push({
      id,
      title: (row[iTitle] || '').trim(),
      priority: priorityRaw === 'P0' || priorityRaw === 'P1' || priorityRaw === 'P2' ? priorityRaw : '未知',
      status:
        statusRaw === '待办' || statusRaw === '进行中' || statusRaw === '待验证' || statusRaw === '已完成' || statusRaw === '已阻塞'
          ? statusRaw
          : '待办',
    });
  }
  return tasks;
}

function parseWorklogDates(text: string): string[] {
  const dates: string[] = [];
  for (const section of text.split(/^##\s+/m).slice(1)) {
    const date = (section.split(/\r?\n/)[0] || '').trim().slice(0, 10);
    if (/^\d{4}-\d{2}-\d{2}$/.test(date)) dates.push(date);
  }
  return dates.sort();
}

/** 从一个项目的已读文件组装快照（files 以相对路径为 key，如 `03-tasks.md`）。 */
export function buildProjectSnapshot(
  slug: string,
  files: Record<string, string>,
  now = new Date(),
): ArkProject {
  const worklogText = files['worklog.md'] || '';
  const fields = fieldMap(worklogText);
  const tasks = parseTasks(files['03-tasks.md'] || '');
  const dates = parseWorklogDates(worklogText);
  const lastUpdatedDate = (fields['最后更新'] || '').slice(0, 10);
  const lastActive = lastUpdatedDate || (dates.length ? dates[dates.length - 1] : '');
  const today = todayString(now);
  const idleDays = lastActive ? daysBetween(lastActive, today) : null;
  const firstSeen = new Map<string, string>();
  for (const section of worklogText.split(/^##\s+/m).slice(1)) {
    const date = (section.split(/\r?\n/)[0] || '').trim().slice(0, 10);
    const taskMatch = /^###\s+任务\s+(T-\d+)/m.exec(section);
    if (/^\d{4}-\d{2}-\d{2}$/.test(date) && taskMatch && !firstSeen.has(taskMatch[1])) {
      firstSeen.set(taskMatch[1], date);
    }
  }
  const hasLongRunningTask = tasks.some((task) => {
    if (task.status !== '进行中') return false;
    const since = firstSeen.get(task.id);
    if (!since) return false;
    const days = daysBetween(since, today);
    return days !== null && days > DEFAULT_THRESHOLDS.remindDays;
  });
  const tier = stalenessTier(idleDays, hasLongRunningTask);
  const doneTasks = tasks.filter((task) => task.status === '已完成').length;
  const blockedCount = tasks.filter((task) => task.status === '已阻塞').length;
  const nextMatch = /下一步[：:]\s*(.+)/.exec(worklogText);
  const status = fields['状态'] || '未知';
  const acceptance = fieldMap(files['05-acceptance.md'] || '')['结论'] || '';
  let mallow: ArkProject['mallow'] = 'idle';
  if (blockedCount > 0) mallow = 'error';
  else if (status === '已完成') mallow = acceptance.includes('有条件') ? 'done' : acceptance.includes('不通过') ? 'error' : 'celebrate';
  else if (status === '进行中' && idleDays !== null && idleDays < 7) mallow = 'working';
  else if (tier !== 'ok') mallow = 'thinking';
  else if (status === '进行中' || status === '已立项' || status === '已暂停') mallow = 'thinking';
  return {
    slug,
    name: fields['项目'] || slug,
    status,
    stage: fields['当前阶段'] || '未知',
    lastActive,
    idleDays,
    tier,
    doneTasks,
    totalTasks: tasks.length,
    progress: tasks.length ? doneTasks / tasks.length : null,
    nextStep: nextMatch ? nextMatch[1].trim() : '',
    blockedCount,
    mallow,
  };
}

/** 把用户自选的一批文件按项目分组；认不出的文件计入 ignored，不静默丢弃。 */
export function groupArkFiles(inputs: Array<{ path: string; content: string }>): {
  projects: Record<string, Record<string, string>>;
  ignored: string[];
} {
  const known = ['01-direction.md', '02-requirements.md', '03-tasks.md', '04-test-report.md', '05-acceptance.md', 'worklog.md'];
  const projects: Record<string, Record<string, string>> = {};
  const ignored: string[] = [];
  for (const input of inputs) {
    const parts = input.path.split('/').filter(Boolean);
    let slug = '';
    let file = '';
    const projectsIdx = parts.indexOf('projects');
    if (projectsIdx >= 0 && parts.length > projectsIdx + 2) {
      slug = parts[projectsIdx + 1];
      file = parts[parts.length - 1];
    } else if (parts.length >= 2) {
      slug = parts[parts.length - 2];
      file = parts[parts.length - 1];
    }
    if (!slug || !known.includes(file)) {
      ignored.push(input.path);
      continue;
    }
    if (!projects[slug]) projects[slug] = {};
    projects[slug][file] = input.content;
  }
  return { projects, ignored };
}

// ── 灵感速记：App 本地未同步队列 ──────────────────────────────────────

export const INBOX_QUEUE_KEY = 'marguerite.ark.inbox.queue.v1';

export interface InboxNote {
  id: string;
  text: string;
  /** ISO 日期（YYYY-MM-DD）。 */
  date: string;
  /** 来源：用户在 App 里手记。 */
  source: string;
}

export function loadInboxQueue(): InboxNote[] {
  try {
    const raw = localStorage.getItem(INBOX_QUEUE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    return Array.isArray(parsed) ? (parsed as InboxNote[]) : [];
  } catch {
    return [];
  }
}

export function saveInboxQueue(notes: InboxNote[]): void {
  try {
    localStorage.setItem(INBOX_QUEUE_KEY, JSON.stringify(notes));
  } catch {
    // 存储满或被禁时不抛错：调用方仍可复制文本，队列只丢在本地。
  }
}

function makeNoteId(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID();
  return `n_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

export function addInboxNote(notes: InboxNote[], text: string, now = new Date()): InboxNote[] {
  const trimmed = text.trim();
  if (!trimmed) return notes;
  const note: InboxNote = {
    id: makeNoteId(),
    text: trimmed.replace(/\s+/g, ' '),
    date: todayString(now),
    source: 'App 灵感速记',
  };
  return [...notes, note];
}

/** 把未同步队列转成 inbox.md 可粘贴的文本（模板格式，见 ark-skills/templates/inbox.md）。 */
export function inboxQueueToMarkdown(notes: InboxNote[]): string {
  if (!notes.length) return '';
  return notes.map((note) => `- [ ] ${note.date} ${note.text}（来源：${note.source}）`).join('\n');
}
