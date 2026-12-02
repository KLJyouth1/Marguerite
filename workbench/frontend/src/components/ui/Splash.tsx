import { useEffect, useState } from 'react';
import { MallowApp } from './MallowApp';
import { Daisy } from './DaisyPattern';

/**
 * 启动页：雏菊绽放 + Mallow + 花瓣微光 + 品牌名。纯视觉 intro。
 *
 * 只按时间自动淡出：约 1.2 秒后开始淡出（450ms 过渡），随后卸载。
 * 绝不联网等待、绝不伪装成“正在连接”——不读任何引擎状态，
 * 不写任何连接文案。引擎状态仍由 App.tsx 里真实的 conn 圆点表达。
 */
export function Splash(): JSX.Element | null {
  const [fading, setFading] = useState(false);
  const [gone, setGone] = useState(false);

  useEffect(() => {
    const fadeTimer = window.setTimeout(() => setFading(true), 1200);
    const goneTimer = window.setTimeout(() => setGone(true), 1650);
    return () => {
      window.clearTimeout(fadeTimer);
      window.clearTimeout(goneTimer);
    };
  }, []);

  if (gone) return null;

  return (
    <div
      className="cs-splash"
      aria-hidden="true"
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 50,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 16,
        background:
          'linear-gradient(180deg, var(--cs-sky-top) 0%, var(--cs-sky-mid) 55%, var(--cs-horizon) 100%)',
        opacity: fading ? 0 : 1,
        transition: 'opacity 450ms ease',
        pointerEvents: fading ? 'none' : 'auto',
      }}
    >
      <div className="cs-petals" aria-hidden="true">
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
      </div>
      <div
        className="cs-fade-up"
        style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 12 }}
      >
        <Daisy size={64} className="cs-daisy-spin-slow" />
        <MallowApp state="idle" size={72} />
        <p
          style={{
            margin: 0,
            fontSize: 30,
            fontWeight: 700,
            letterSpacing: '0.04em',
            color: 'var(--cs-ink)',
          }}
        >
          Marguerite
        </p>
        <p style={{ margin: 0, fontSize: 14, color: 'var(--cs-ink)', opacity: 0.72 }}>
          Workbench · 云海之上，雏菊绽放
        </p>
      </div>
      <div
        className="cs-shimmer"
        aria-hidden="true"
        style={{
          width: 120,
          height: 4,
          borderRadius: 'var(--cs-radius-pill)',
          background: 'var(--cs-gold)',
        }}
      />
    </div>
  );
}
