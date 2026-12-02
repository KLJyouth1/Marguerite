import { useEffect, useState } from 'react';
import {
  INBOX_QUEUE_KEY,
  TIER_LABEL,
  addInboxNote,
  buildProjectSnapshot,
  groupArkFiles,
  inboxQueueToMarkdown,
  loadInboxQueue,
  saveInboxQueue,
  type ArkProject,
  type InboxNote,
} from '../lib/ark';

const MALLOW_LABEL: Record<ArkProject['mallow'], string> = {
  working: '工作中',
  done: '完成',
  celebrate: '庆祝',
  error: '出错',
  thinking: '思考',
  idle: '未接信号',
};

/**
 * 协作方舟 App 端辅面板：只读总览 + 提醒 + 灵感速记。
 *
 * 只做“看与记”，不做重型编辑（设计稿 §7.4 与落地计划阶段 3）：
 * - 只读总览：读用户自选的本地 ark/ Markdown 文件（FileReader，本机解析），
 *   显示项目卡片、进度、停滞徽标与断点续做下一步；
 * - 提醒：烂尾预警三档（7/14/30 天）只在面板内展示，发送通道未接通；
 * - 灵感速记：写 App 本地未同步队列（localStorage），由用户复制为 inbox.md
 *   格式粘贴到桌面端后手动标记已同步；两端同步机制未设计，不声称“已同步”。
 * 不调任何后端接口，不改任务状态，不编辑阶段文档。
 */
export function ArkPanel(): JSX.Element {
  const [projects, setProjects] = useState<ArkProject[]>([]);
  const [ignored, setIgnored] = useState<string[]>([]);
  const [loadError, setLoadError] = useState('');
  const [notes, setNotes] = useState<InboxNote[]>(() => loadInboxQueue());
  const [draft, setDraft] = useState('');
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    saveInboxQueue(notes);
  }, [notes]);

  const stalled = projects.filter((project) => project.tier !== 'ok');
  const queueText = inboxQueueToMarkdown(notes);

  /** FileReader 读文本（不用 Blob.text()：jsdom 等环境未实现它，FileReader 各处都有）。 */
  function readFileText(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result ?? ''));
      reader.onerror = () => reject(reader.error ?? new Error('读取文件失败'));
      reader.readAsText(file);
    });
  }

  async function onFilesPicked(event: React.ChangeEvent<HTMLInputElement>): Promise<void> {
    setLoadError('');
    const files = Array.from(event.target.files ?? []);
    if (!files.length) return;
    try {
      const inputs = await Promise.all(
        files.map(async (file) => ({
          path:
            (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name,
          content: await readFileText(file),
        })),
      );
      const grouped = groupArkFiles(inputs);
      setIgnored(grouped.ignored);
      let snapshots = Object.entries(grouped.projects).map(([slug, projectFiles]) =>
        buildProjectSnapshot(slug, projectFiles),
      );
      if (!snapshots.length) {
        // 兜底：普通多选没有相对路径时，把整批文件当作一个项目。
        const known = ['01-direction.md', '02-requirements.md', '03-tasks.md', '04-test-report.md', '05-acceptance.md', 'worklog.md'];
        const projectFiles: Record<string, string> = {};
        for (const item of inputs) {
          if (known.includes(item.path)) projectFiles[item.path] = item.content;
        }
        if (Object.keys(projectFiles).length) {
          const probe = buildProjectSnapshot('local', projectFiles);
          snapshots = [buildProjectSnapshot(probe.name === 'local' ? 'local' : probe.name, projectFiles)];
          setIgnored(inputs.filter((item) => !known.includes(item.path)).map((item) => item.path));
        }
      }
      if (!snapshots.length) {
        setLoadError('选中的文件里没有可识别的方舟文件（需要 01-direction.md / 03-tasks.md / worklog.md 其中之一，且放在项目文件夹下）。');
        return;
      }
      setProjects(snapshots);
    } catch (error) {
      setLoadError(`读取文件失败：${error instanceof Error ? error.message : String(error)}`);
    } finally {
      event.target.value = '';
    }
  }

  function saveNote(): void {
    const next = addInboxNote(notes, draft);
    if (next === notes) return;
    setNotes(next);
    setDraft('');
    setCopied(false);
  }

  async function copyQueue(): Promise<void> {
    if (!queueText) return;
    try {
      await navigator.clipboard.writeText(`${queueText}\n`);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  }

  return (
    <div className="feature" aria-label="协作方舟">
      <section className="panel" aria-label="方舟总览">
        <header className="panel__head">
          <div className="panel__heading">
            <span className="panel__title">协作方舟</span>
          </div>
          <span className="chip chip--mono">只读 · 本地文件</span>
        </header>
        <div className="panel__body">
          <p className="panel__subtitle">
            方向 → 需求 → 开发 → 测试 → 验收。只看进度、收提醒、记灵感；编辑与阶段推进请回桌面端。
          </p>
          <label htmlFor="ark-file-input">读取本地 ark/ 文件</label>{' '}
          <input
            id="ark-file-input"
            type="file"
            accept=".md,.markdown,text/markdown"
            multiple
            onChange={onFilesPicked}
          />
          {loadError ? (
            <p role="alert">{loadError}</p>
          ) : ignored.length ? (
            <p>已忽略 {ignored.length} 个非方舟文件（{ignored.join('、')}）。</p>
          ) : null}
          {projects.length === 0 ? (
            <div className="state" role="status">
              <p className="state__title">还没有读到任何方舟项目</p>
              <p className="state__hint">
                把模板（docs/design/ark-skills/templates/）复制到本地 ark/projects/&lt;项目-slug&gt;/，填好
                01-direction.md、03-tasks.md 与 worklog.md，再用上面入口选中这些 .md 文件。
                自动发现你机器上的 ark/ 目录尚未接线，也不会替你猜项目在哪；选中文件前这里一直是空的。
              </p>
            </div>
          ) : (
            <>
              <p>
                数据来源：你刚选中的 {projects.length} 个项目的本地 Markdown 文件（本机解析，未上传）。
                上次读取：刚刚（每次打开面板都要重新选文件；没有自动同步）。
              </p>
              {projects.map((project) => (
                <article key={project.slug} className="panel" aria-label={project.name}>
                  <header className="panel__head">
                    <div className="panel__heading">
                      <span className="panel__title">{project.name}</span>
                    </div>
                    <span className="chip">{TIER_LABEL[project.tier]}</span>
                  </header>
                  <div className="panel__body">
                    <p>
                      阶段：{project.stage} · 状态：{project.status} · 进度：
                      {project.progress === null ? '未知（无任务）' : `${project.doneTasks}/${project.totalTasks}`}
                    </p>
                    <p>
                      最后活跃：{project.lastActive || '未知'}
                      {project.idleDays !== null ? `（停滞 ${project.idleDays} 天）` : ''}
                    </p>
                    <p>Mallow：{project.mallow === 'idle' ? '未接信号' : MALLOW_LABEL[project.mallow]}</p>
                    <p>下一步：{project.nextStep || '（日志中未记录）'}</p>
                    {project.blockedCount > 0 ? <p>阻塞任务：{project.blockedCount} 个</p> : null}
                  </div>
                </article>
              ))}
              <section aria-label="提醒">
                <h3>提醒</h3>
                {stalled.length === 0 ? (
                  <p>没有停滞项目：全部项目 7 天内都有更新。</p>
                ) : (
                  <ul>
                    {stalled.map((project) => (
                      <li key={project.slug}>
                        {project.name} · {TIER_LABEL[project.tier]} · 停滞 {project.idleDays} 天 ·
                        下一步：{project.nextStep || '（日志中未记录）'}
                      </li>
                    ))}
                  </ul>
                )}
                <p>提醒只在面板内展示；通知/日历/消息发送通道未接通，待 MCP 联调。</p>
              </section>
            </>
          )}
        </div>
      </section>

      <section className="panel" aria-label="灵感速记">
        <header className="panel__head">
          <div className="panel__heading">
            <span className="panel__title">灵感速记</span>
          </div>
          <span className="chip chip--mono">未同步 {notes.length} 条</span>
        </header>
        <div className="panel__body">
          <p className="panel__subtitle">
            一句话就能记一条灵感，先存在 App 本地（{INBOX_QUEUE_KEY}）。桌面端不会自动看到它：
            点“复制为 inbox.md”后粘贴到桌面端 ark/inbox.md，再点“标记已同步”清空队列。
          </p>
          <label htmlFor="ark-inbox-draft">一句话灵感</label>{' '}
          <input
            id="ark-inbox-draft"
            type="text"
            value={draft}
            placeholder="例如：给方舟加一个每周复盘提醒"
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') saveNote();
            }}
          />{' '}
          <button type="button" onClick={saveNote} disabled={!draft.trim()}>
            记下来
          </button>
          {notes.length > 0 ? (
            <>
              <ul>
                {notes.map((note) => (
                  <li key={note.id}>
                    {note.date} {note.text}
                  </li>
                ))}
              </ul>
              <button type="button" onClick={copyQueue}>
                复制为 inbox.md
              </button>{' '}
              <button
                type="button"
                onClick={() => {
                  setNotes([]);
                  setCopied(false);
                }}
              >
                标记已同步（已粘贴到桌面端后点）
              </button>
              {copied ? <p role="status">已复制，去桌面端 ark/inbox.md 粘贴。</p> : null}
            </>
          ) : (
            <p>队列是空的。</p>
          )}
        </div>
      </section>
    </div>
  );
}
