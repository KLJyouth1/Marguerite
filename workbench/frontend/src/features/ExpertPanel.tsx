import { useEffect, useMemo, useRef, useState } from 'react';
import type { ExpertAnalysis, ExpertChatResult, ExpertMode, ExpertRole, ExpertTeam } from '../types/contract';
import { api } from '../api/client';
import { useAsync } from '../hooks/useAsync';
import { Button } from '../components/ui/Button';
import { Icon } from '../components/ui/icons';
import { Composer, type MentionOption } from '../components/ui/Composer';
import { EmptyState, ErrorState, LoadingState } from '../components/ui/States';
import { ExpertAnalysisView } from '../components/ExpertAnalysisView';

const DEFAULT_PAYLOAD = '{\n  "subject": "Add rate limiting to the auth endpoint",\n  "context": "Public API, token-based"\n}';

const TEAM_MENTION: Record<string, string> = {
  deck_craft: 'PPT',
  fullstack_craft: '全栈',
  strategy_council: '战略',
  data_insight: '数据智能',
  legal_guard: '法务',
  invest_lab: '投研',
  game_forge: '游戏',
  product_craft: '产品',
};

const INTENSITY_LABEL: Record<string, string> = { minimal: '极简', standard: '标准', extreme: '极致' };
const WORKING_LABEL: Record<string, string> = { ask: '咨询', plan: '方案', doit: '执行' };

const SUGGESTIONS = [
  '评估这个方案的风险与取舍，给出上线前的检查清单',
  '把需求拆成三阶段落地计划，标出每阶段的验收标准',
  '从安全、性能、可维护性三个角度审查当前实现',
];

interface Turn {
  id: string;
  text: string;
  mode: string;
  pending: boolean;
  result?: ExpertChatResult;
  error?: string;
}

function teamMentionToken(team: ExpertTeam): string {
  return TEAM_MENTION[team.team] ?? team.team;
}

function modeLabel(id: string): string {
  const [intensity, working] = id.split('_');
  return `${INTENSITY_LABEL[intensity] ?? intensity}·${WORKING_LABEL[working] ?? working}`;
}

export function ExpertPanel(): JSX.Element {
  const modesState = useAsync<ExpertMode[]>();
  const teamsState = useAsync<ExpertTeam[]>();
  const expertsState = useAsync<ExpertRole[]>();

  const [mode, setMode] = useState('standard_ask');
  const [selected, setSelected] = useState<ExpertRole | null>(null);
  const [payload, setPayload] = useState(DEFAULT_PAYLOAD);
  const [payloadError, setPayloadError] = useState<string | null>(null);
  const [expandedTeam, setExpandedTeam] = useState<string | null>(null);
  const [teamQuery, setTeamQuery] = useState('');

  const [chatText, setChatText] = useState('');
  const [turns, setTurns] = useState<Turn[]>([]);
  const [showConfig, setShowConfig] = useState(true);
  const threadRef = useRef<HTMLDivElement | null>(null);
  const analysisState = useAsync<ExpertAnalysis>();

  useEffect(() => {
    void modesState.run(() => api.getExpertModes());
    void teamsState.run(() => api.getExpertTeams());
    void expertsState.run(() => api.getExperts());
  }, [modesState.run, teamsState.run, expertsState.run]);

  useEffect(() => {
    const thread = threadRef.current;
    if (thread && turns.length > 0) thread.scrollTop = thread.scrollHeight;
  }, [turns]);

  // On narrow screens the chat should own the viewport once a turn exists;
  // the config rail can be reopened from the room header.
  useEffect(() => {
    if (turns.length > 0) setShowConfig(false);
  }, [turns.length]);

  const teams = teamsState.data ?? [];
  const modesByKey = useMemo(
    () => new Map((modesState.data ?? []).map((item) => [`${item.intensity}_${item.working}`, item])),
    [modesState.data],
  );
  const filteredTeams = teams.filter((team) => {
    const needle = teamQuery.trim().toLowerCase();
    if (!needle) return true;
    return `${team.name} ${team.category} ${teamMentionToken(team)}`.toLowerCase().includes(needle);
  });

  const mentionOptions: MentionOption[] = teams.map((team) => ({
    token: teamMentionToken(team),
    label: team.name,
    hint: `${team.members.length} 位专家 · ${team.category}`,
  }));

  const roleTitle = (role: string) =>
    (expertsState.data ?? []).find((item) => item.role === role)?.title ?? role;

  const pending = turns.some((turn) => turn.pending);

  const insertMention = (token: string) => {
    setChatText((prev) => {
      const sep = prev.length === 0 || /[\s\n]$/.test(prev) ? '' : ' ';
      return `${prev}${sep}@${token} `;
    });
  };

  const runTurn = async (id: string, text: string, modeAtSend: string) => {
    try {
      const result = await api.chatExperts(text, modeAtSend, selected?.role ?? null);
      setTurns((prev) => prev.map((turn) => (turn.id === id ? { ...turn, pending: false, result } : turn)));
    } catch (err) {
      const message = err instanceof Error ? err.message : '对话分析失败';
      setTurns((prev) => prev.map((turn) => (turn.id === id ? { ...turn, pending: false, error: message } : turn)));
    }
  };

  const handleSendChat = () => {
    const text = chatText.trim();
    if (!text || pending) return;
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const modeAtSend = mode;
    setTurns((prev) => [...prev, { id, text, mode: modeAtSend, pending: true }]);
    setChatText('');
    void runTurn(id, text, modeAtSend);
  };

  const handleAnalyze = async () => {
    if (!selected) return;
    let parsed: Record<string, unknown>;
    try {
      parsed = JSON.parse(payload) as Record<string, unknown>;
    } catch {
      setPayloadError('Payload 不是合法 JSON');
      return;
    }
    setPayloadError(null);
    try {
      await analysisState.run(() => api.analyzeExpert(selected.role, parsed, mode));
    } catch {
      /* useAsync captures the error for the inline state */
    }
  };

  return (
    <div className={`agent-room ${showConfig ? '' : 'agent-room--config-hidden'}`}>
      <aside className="agent-room__side" aria-label="协作配置">
        <section className="room-panel">
          <header className="room-panel__head">
            <span>协作模式</span>
            <span className="room-panel__meta">{modeLabel(mode)}</span>
          </header>
          {modesState.loading && !modesState.data ? <LoadingState label="加载模式…" /> : null}
          {modesState.error && !modesState.data ? (
            <ErrorState title="模式加载失败" message={modesState.error} onRetry={() => void modesState.run(() => api.getExpertModes())} />
          ) : null}
          {modesState.data ? (
            <div className="mode-compact" role="grid" aria-label="专家模式（3×3）">
              <span className="mode-compact__corner" aria-hidden="true" />
              {(['ask', 'plan', 'doit'] as const).map((working) => (
                <span key={working} className="mode-compact__col">{WORKING_LABEL[working]}</span>
              ))}
              {(['minimal', 'standard', 'extreme'] as const).map((intensity) => (
                <div key={intensity} className="mode-compact__row" role="row">
                  <span className="mode-compact__rowlabel">{INTENSITY_LABEL[intensity]}</span>
                  {(['ask', 'plan', 'doit'] as const).map((working) => {
                    const id = `${intensity}_${working}`;
                    const item = modesByKey.get(id);
                    const active = mode === id;
                    return (
                      <button
                        key={working}
                        type="button"
                        role="gridcell"
                        className={`mode-compact__cell ${active ? 'is-active' : ''}`}
                        aria-pressed={active}
                        aria-label={item?.label_zh ?? modeLabel(id)}
                        title={item?.description ?? modeLabel(id)}
                        onClick={() => setMode(id)}
                      >
                        <span className="mode-compact__dot" aria-hidden="true" />
                        {item?.label_zh ?? WORKING_LABEL[working]}
                      </button>
                    );
                  })}
                </div>
              ))}
            </div>
          ) : null}
          <p className="room-hint">强度 × 工作模式共 9 种组合，决定专家团分析展开的深度与产物。</p>
        </section>

        <section className="room-panel room-panel--teams">
          <header className="room-panel__head">
            <span>专家团</span>
            <span className="room-panel__meta">{teams.length}</span>
          </header>
          <label className="room-search">
            <Icon name="search" size={14} />
            <input
              value={teamQuery}
              onChange={(event) => setTeamQuery(event.target.value)}
              placeholder="筛选专家团"
              aria-label="筛选专家团"
              spellCheck={false}
            />
          </label>
          {teamsState.loading && !teamsState.data ? <LoadingState label="加载专家团…" /> : null}
          {teamsState.error && !teamsState.data ? (
            <ErrorState title="专家团加载失败" message={teamsState.error} onRetry={() => void teamsState.run(() => api.getExpertTeams())} />
          ) : null}
          {teamsState.data && filteredTeams.length === 0 ? (
            <EmptyState icon="brain" title="没有匹配的专家团" hint="换个关键词，或清空筛选。" />
          ) : null}

          <div className="team-list">
            {filteredTeams.map((team) => {
              const token = teamMentionToken(team);
              const open = expandedTeam === team.team;
              return (
                <div key={team.team} className={`team-row ${open ? 'is-open' : ''}`}>
                  <div className="team-row__line">
                    <button
                      type="button"
                      className="team-row__main"
                      onClick={() => insertMention(token)}
                      title={`引用 @${token}`}
                    >
                      <span className="team-row__mark" aria-hidden="true">{team.name.slice(0, 1)}</span>
                      <span className="team-row__text">
                        <strong>{team.name}</strong>
                        <small>{team.members.length} 位专家 · {team.category}</small>
                      </span>
                      <span className="team-row__at">@{token}</span>
                    </button>
                    <button
                      type="button"
                      className="team-row__expand"
                      aria-expanded={open}
                      aria-label={`${open ? '收起' : '展开'} ${team.name} 成员`}
                      onClick={() => setExpandedTeam(open ? null : team.team)}
                    >
                      <Icon name={open ? 'chevronDown' : 'chevronRight'} size={14} />
                    </button>
                  </div>
                  {open ? (
                    <div className="team-row__members">
                      {team.members.map((member) => {
                        const roleObj = (expertsState.data ?? []).find((item) => item.role === member.role) ?? null;
                        const active = selected?.role === member.role;
                        return (
                          <button
                            key={member.role}
                            type="button"
                            className={`member-chip ${active ? 'member-chip--active' : ''} ${member.kind === 'lead' ? 'member-chip--lead' : ''}`}
                            onClick={() => setSelected(roleObj)}
                            aria-pressed={active}
                          >
                            {member.kind === 'lead' ? <Icon name="check" size={11} /> : null}
                            {member.title}
                          </button>
                        );
                      })}
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        </section>

        {selected ? (
          <section className="room-panel room-panel--role" aria-label="单角色分析">
            <header className="room-panel__head">
              <span>单角色分析</span>
              <button type="button" className="room-panel__close" onClick={() => { setSelected(null); setPayloadError(null); }} aria-label="关闭单角色分析">
                <Icon name="close" size={13} />
              </button>
            </header>
            <p className="room-role__name">{selected.title}</p>
            <p className="room-role__meta">{selected.team ?? selected.role}</p>
            <textarea
              className="room-payload"
              value={payload}
              onChange={(event) => setPayload(event.target.value)}
              rows={5}
              aria-label="分析载荷（JSON）"
              spellCheck={false}
            />
            <Button variant="secondary" size="sm" icon="spark" onClick={() => void handleAnalyze()} disabled={analysisState.loading}>
              {analysisState.loading ? '分析中…' : '运行分析'}
            </Button>
            {payloadError ? <p className="room-error">{payloadError}</p> : null}
            {analysisState.error ? <p className="room-error">{analysisState.error}</p> : null}
            {analysisState.data && analysisState.data.role === selected.role ? (
              <div className="room-role__result">
                <ExpertAnalysisView analysis={analysisState.data} />
              </div>
            ) : null}
          </section>
        ) : (
          <p className="room-panel room-panel--hint">展开专家团并点选成员，可单独运行结构化分析。</p>
        )}
      </aside>

      <section className="agent-room__main" aria-label="专家协作对话">
        <header className="room-head">
          <div className="room-head__id">
            <span className="room-head__avatar" aria-hidden="true"><Icon name="brain" size={18} /></span>
            <div>
              <h3>专家协作</h3>
              <p>{teams.length} 个专家团 · {modeLabel(mode)}</p>
            </div>
          </div>
          <div className="room-head__actions">
            <button
              type="button"
              className="room-head__iconbtn"
              onClick={() => {
                setTurns([]);
                setChatText('');
                setPayloadError(null);
                setShowConfig(true);
              }}
              disabled={turns.length === 0}
              aria-label="新对话"
              title="新对话"
            >
              <Icon name="plus" size={15} />
            </button>
            <button
              type="button"
              className="room-head__config"
              onClick={() => setShowConfig((open) => !open)}
              aria-expanded={showConfig}
              aria-label="协作配置"
            >
              <Icon name="users" size={14} />
              <span>{showConfig ? '收起' : '配置'}</span>
            </button>
            <span className={`room-head__state ${pending ? 'is-busy' : ''}`}>
              <i aria-hidden="true" />
              {pending ? '协作中' : '就绪'}
            </span>
          </div>
        </header>

        <div className="thread" ref={threadRef} aria-live="polite">
          {turns.length === 0 ? (
            <div className="room-empty">
              <span className="room-empty__icon" aria-hidden="true"><Icon name="users" size={26} /></span>
              <h4>把问题交给一支专家团</h4>
              <p>用 @ 引用专家团，或直接描述任务交给默认角色。分析会按当前模式展开，并保留完整对话。</p>
              <div className="room-empty__suggestions">
                {SUGGESTIONS.map((text) => (
                  <button key={text} type="button" onClick={() => setChatText(text)}>
                    <Icon name="spark" size={13} />
                    <span>{text}</span>
                  </button>
                ))}
              </div>
              <p className="room-empty__hint">提示：在输入框键入 <kbd>@</kbd> 可列出全部专家团。</p>
            </div>
          ) : null}

          {turns.map((turn) => (
            <div key={turn.id} className="turn">
              <div className="msg msg--user">
                <div className="msg__bubble">{turn.text}</div>
                <div className="msg__meta">你 · {modeLabel(turn.mode)}</div>
              </div>

              {turn.pending ? (
                <div className="agent-run agent-run--pending" aria-label="正在分析">
                  <div className="agent-run__head">
                    <span className="agent-run__icon"><Icon name="brain" size={15} /></span>
                    <div className="agent-run__title">
                      <strong>正在召集专家团</strong>
                      <small>{modeLabel(turn.mode)} · 正在生成结构化分析</small>
                    </div>
                  </div>
                  <div className="agent-skeleton" aria-hidden="true">
                    <span /><span /><span />
                  </div>
                </div>
              ) : null}

              {turn.error ? (
                <div className="msg msg--error">
                  <Icon name="alert" size={15} />
                  <span>{turn.error}</span>
                  <button type="button" onClick={() => setChatText(turn.text)}>重新编辑</button>
                </div>
              ) : null}

              {turn.result ? (
                <div className="agent-run">
                  <div className="agent-run__head">
                    <span className="agent-run__icon"><Icon name="brain" size={15} /></span>
                    <div className="agent-run__title">
                      <strong>
                        {turn.result.mentioned.length > 0
                          ? turn.result.mentioned.map((item) => `@${item}`).join(' ')
                          : '默认专家角色'}
                      </strong>
                      <small>{turn.result.analyses.length} 位专家参与 · {modeLabel(turn.mode)}</small>
                    </div>
                    <span className="agent-run__state"><Icon name="check" size={12} />完成</span>
                  </div>
                  {turn.result.note ? <p className="agent-run__note">{turn.result.note}</p> : null}
                  <div className="agent-run__list">
                    {turn.result.analyses.map((analysis, index) => {
                      const title = roleTitle(analysis.role);
                      return (
                        <article className="agent-card" key={`${analysis.role}-${index}`}>
                          <header className="agent-card__head">
                            <span className="agent-card__avatar" aria-hidden="true">{title.slice(0, 1)}</span>
                            <div className="agent-card__id">
                              <strong>{title}</strong>
                              <small>{analysis.role}</small>
                            </div>
                          </header>
                          <ExpertAnalysisView analysis={analysis} />
                        </article>
                      );
                    })}
                  </div>
                </div>
              ) : null}
            </div>
          ))}
        </div>

        <div className="agent-room__composer">
          <Composer
            value={chatText}
            onChange={setChatText}
            onSubmit={handleSendChat}
            mentions={mentionOptions}
            loading={pending}
            placeholder="描述任务，输入 @ 引用专家团…"
            toolbar={
              <>
                <span className="composer-chip">
                  <Icon name="spark" size={13} />
                  {modeLabel(mode)}
                </span>
                {selected ? (
                  <span className="composer-chip composer-chip--role">
                    {selected.title}
                    <button type="button" onClick={() => setSelected(null)} aria-label="取消选中的角色">
                      <Icon name="close" size={11} />
                    </button>
                  </span>
                ) : null}
              </>
            }
          />
        </div>
      </section>
    </div>
  );
}
