import { useEffect, useState } from 'react';
import { useWorkbenchStore } from './store/workbenchStore';
import { GROUPS, PANELS, panelRegistry, type PanelId } from './registry';
import { Icon } from './components/ui/icons';
import { CommandPalette } from './components/ui/CommandPalette';
import { Splash } from './components/ui/Splash';
import { CloudseaBackdrop } from './components/ui/CloudseaBackdrop';
import { MallowApp, type MallowAppState } from './components/ui/MallowApp';
import { Daisy } from './components/ui/DaisyPattern';
import { api } from './api/client';
import packageJson from '../package.json';

function ToastStack(): JSX.Element {
  const toasts = useWorkbenchStore((s) => s.toasts);
  const dismiss = useWorkbenchStore((s) => s.dismissToast);
  return (
    <div className="toaststack" aria-live="polite" aria-label="Notifications">
      {toasts.map((t) => (
        <div key={t.id} className={`toast toast--${t.kind}`} role="status">
          <Icon name={t.kind === 'error' ? 'alert' : t.kind === 'success' ? 'check' : 'spark'} size={15} />
          <span className="toast__msg">{t.message}</span>
          <button type="button" className="toast__close" aria-label="Dismiss notification" onClick={() => dismiss(t.id)}>
            <Icon name="close" size={13} />
          </button>
        </div>
      ))}
    </div>
  );
}

export default function App(): JSX.Element {
  const activePanel = useWorkbenchStore((s) => s.activePanel);
  const setActivePanel = useWorkbenchStore((s) => s.setActivePanel);
  const theme = useWorkbenchStore((s) => s.theme);
  const toggleTheme = useWorkbenchStore((s) => s.toggleTheme);

  const [paletteOpen, setPaletteOpen] = useState(false);
  const [online, setOnline] = useState<boolean | null>(null);
  // 窄屏（≤1180）右栏是抽屉，默认必须收起——否则 1024 下会直接盖掉 360px 的中区。
  const [inspectorOpen, setInspectorOpen] = useState(() =>
    typeof window === 'undefined' ? true : window.innerWidth > 1180
  );
  const [viewport, setViewport] = useState({ w: 0, h: 0 });

  // Mallow 状态只接真实引擎探测信号，绝不伪造其他状态：
  // online === null（正在探测）→ thinking；online === false → error；其余 idle。
  const mallowState: MallowAppState = online === null ? 'thinking' : online === false ? 'error' : 'idle';
  const mallowTitle =
    online === null ? '正在探测本地引擎' : online ? '本地引擎在线' : '本地引擎离线';

  // 视口尺寸是右栏里唯一能真实读到的"画布信息"，不猜、不写死。
  useEffect(() => {
    const sync = () => setViewport({ w: window.innerWidth, h: window.innerHeight });
    sync();
    window.addEventListener('resize', sync);
    return () => window.removeEventListener('resize', sync);
  }, []);

  const ActivePanel = panelRegistry[activePanel];
  const meta = PANELS.find((p) => p.id === activePanel) ?? PANELS[0];
  const groupLabel = GROUPS.find((g) => g.id === meta.group)?.label ?? '';

  useEffect(() => {
    let alive = true;
    const probe = () => {
      api
        .getHealth()
        .then((health) => {
          if (alive) setOnline(health.status === 'ok' || health.status === 'healthy');
        })
        .catch(() => {
          if (alive) setOnline(false);
        });
    };
    probe();
    const timer = window.setInterval(probe, 30000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        setPaletteOpen((open) => !open);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  return (
    <div className="app">
      <CloudseaBackdrop />
      <Splash />
      <header
        className="titlebar"
        style={{
          background:
            'linear-gradient(180deg, var(--cs-sky-top) 0%, var(--cs-sky-mid) 100%)',
        }}
      >
        <div className="titlebar__brand">
          <span className="titlebar__logo" aria-hidden="true">
            <Icon name="logo" size={17} />
          </span>
          <span className="titlebar__name">Marguerite</span>
          <span className="titlebar__product">Workbench</span>
        </div>

        <button type="button" className="titlebar__search" onClick={() => setPaletteOpen(true)}>
          <Icon name="search" size={14} />
          <span>搜索或跳转</span>
          <kbd>Ctrl K</kbd>
        </button>

        <div className="titlebar__right">
          <span
            className={`conn ${online === null ? 'conn--waiting' : online ? 'conn--on' : 'conn--off'}`}
            title={online === null ? '正在探测本地引擎' : online ? '本地引擎在线' : '本地引擎离线'}
          >
            <i aria-hidden="true" />
            {online === null ? '连接中' : online ? '引擎在线' : '引擎离线'}
          </span>
          <button
            type="button"
            className="titlebar__icon"
            onClick={() => setInspectorOpen((open) => !open)}
            aria-pressed={inspectorOpen}
            aria-label={inspectorOpen ? '隐藏参数栏' : '显示参数栏'}
            title={inspectorOpen ? '隐藏参数栏' : '显示参数栏'}
          >
            <Icon name="layers" size={16} />
          </button>
          <button
            type="button"
            className="titlebar__icon"
            onClick={toggleTheme}
            aria-label={theme === 'light' ? '切换到深色主题' : '切换到浅色主题'}
            title={theme === 'light' ? '深色主题' : '浅色主题'}
          >
            <Icon name={theme === 'light' ? 'moon' : 'sun'} size={16} />
          </button>
        </div>
      </header>

      <div className={`app__body ${inspectorOpen ? '' : 'app__body--no-inspector'}`}>
        <aside className="rail" aria-label="Quick actions">
          <span className="rail__mallow" title={mallowTitle} aria-hidden="true">
            <MallowApp state={mallowState} size={36} />
          </span>
          <button
            type="button"
            className="rail__btn"
            onClick={() => setPaletteOpen(true)}
            aria-label="打开命令面板"
            title="命令面板 · Ctrl K"
          >
            <Icon name="command" size={18} />
          </button>
          <div className="rail__spacer" />
          <span className="rail__ver" title="Workbench 1.1">1.1</span>
        </aside>

        <nav className="nav" aria-label="Workbench sections">
          <div className="nav__brand">
            <p className="nav__eyebrow">Workspace</p>
            <h1 className="nav__title">工作台</h1>
            <p className="nav__subtitle">{PANELS.length} 个工作区 · 本地运行</p>
          </div>
          <div className="nav__list">
            {GROUPS.map((group) => {
              const members = PANELS.filter((panel) => panel.group === group.id);
              if (members.length === 0) return null;
              return (
                <section className="nav__group" key={group.id} aria-label={group.label}>
                  <p className="nav__grouplabel">
                    {group.label}
                    <span
                      className="nav__daisy"
                      aria-hidden="true"
                      style={{ display: 'inline-block', verticalAlign: '-2px', marginLeft: 6 }}
                    >
                      <Daisy size={12} />
                    </span>
                  </p>
                  <ul className="nav__items">
                    {members.map((panel) => (
                      <li key={panel.id}>
                        <button
                          type="button"
                          className={`nav__item ${activePanel === panel.id ? 'nav__item--active' : ''}`}
                          aria-current={activePanel === panel.id ? 'page' : undefined}
                          onClick={() => setActivePanel(panel.id)}
                        >
                          <span className="nav__icon" aria-hidden="true">
                            <Icon name={panel.icon} size={17} />
                          </span>
                          <span className="nav__text">
                            <span className="nav__label">{panel.label}</span>
                            <span className="nav__desc">{panel.description}</span>
                          </span>
                        </button>
                      </li>
                    ))}
                  </ul>
                </section>
              );
            })}
          </div>
          <div className="nav__foot">
            <kbd>Ctrl K</kbd>
            <span>快速跳转</span>
          </div>
        </nav>

        <main className={`main ${activePanel === 'experts' ? 'main--room' : ''}`}>
          <header className="main__head">
            <span className="main__icon" aria-hidden="true">
              <Icon name={meta.icon} size={19} />
            </span>
            <div>
              <h2 className="main__title">{meta.label}</h2>
              <p className="main__desc">{meta.description}</p>
            </div>
          </header>
          <div className="main__body">
            <ActivePanel />
          </div>
        </main>

        <aside className="inspector" aria-label="参数与视图信息">
          <header className="inspector__head">
            <span className="inspector__icon" aria-hidden="true">
              <Icon name={meta.icon} size={16} />
            </span>
            <div className="inspector__idblock">
              <h3 className="inspector__title">{meta.label}</h3>
              <p className="inspector__id">{meta.id}</p>
            </div>
          </header>

          <section className="inspector__section">
            <p className="inspector__label">视图</p>
            <dl className="kv">
              <div><dt>描述</dt><dd>{meta.description}</dd></div>
              <div><dt>分组</dt><dd>{groupLabel}</dd></div>
            </dl>
          </section>

          <section className="inspector__section">
            <p className="inspector__label">环境</p>
            <dl className="kv">
              <div>
                <dt>引擎</dt>
                <dd>{online === null ? '探测中' : online ? '在线' : '离线'}</dd>
              </div>
              <div><dt>视口</dt><dd>{viewport.w && viewport.h ? `${viewport.w} × ${viewport.h}` : '—'}</dd></div>
              <div><dt>主题</dt><dd>{theme === 'light' ? '浅色' : '深色'}</dd></div>
            </dl>
          </section>

          {meta.params && meta.params.length > 0 ? (
            <section className="inspector__section">
              <p className="inspector__label">参数</p>
              <dl className="kv">
                {meta.params.map((param) => (
                  <div key={param.label}>
                    <dt>{param.label}</dt>
                    <dd>{param.value}</dd>
                  </div>
                ))}
              </dl>
            </section>
          ) : null}
        </aside>
      </div>

      <footer className="statusbar">
        <span className={`statusbar__dot ${online ? 'is-on' : ''}`} aria-hidden="true" />
        <span>{online ? '本地引擎' : online === null ? '探测中' : '离线模式'}</span>
        <span className="statusbar__divider" aria-hidden="true" />
        <span>{meta.label}</span>
        <span className="statusbar__spacer" />
        <span><kbd>Ctrl K</kbd> 命令</span>
        <span><kbd>Enter</kbd> 发送</span>
        <span className="statusbar__ver">v{packageJson.version}</span>
      </footer>

      <CommandPalette
        open={paletteOpen}
        items={PANELS.map((panel) => ({
          id: panel.id,
          label: panel.label,
          description: panel.description,
          icon: panel.icon,
        }))}
        onClose={() => setPaletteOpen(false)}
        onSelect={(id) => setActivePanel(id as PanelId)}
      />
      <ToastStack />
    </div>
  );
}
