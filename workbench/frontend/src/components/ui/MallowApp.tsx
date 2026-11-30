import type { CSSProperties } from 'react';

export type MallowAppState = 'idle' | 'thinking' | 'working' | 'done' | 'error';

interface MallowAppProps {
  /** 娃娃状态 —— 只接真实信号（App.tsx 按 online 映射），绝不伪造。 */
  state?: MallowAppState;
  /** 渲染尺寸（px，宽 = 高）。默认 36（rail），Splash 用 72。 */
  size?: number;
}

const STATE_LABEL: Record<MallowAppState, string> = {
  idle: 'Mallow is resting',
  thinking: 'Mallow is thinking',
  working: 'Mallow is working on it',
  done: 'Mallow finished — all done',
  error: 'Mallow is stuck, but ready to help',
};

/**
 * Mallow —— React SVG 重新实现，与桌面端 DollCompanion.vue
 * （webui/src/components/marguerite/DollCompanion.vue，muse-bridge）
 * 同源长相，不照抄 Vue 文件：
 * 圆奶油色身子 #fbeed9、两侧耳廓、头顶发梢、粉色腮红 #f4a7b8、
 * 深色圆眼睛 #3d2c2e 带高光、随状态变形的嘴。
 * 几何（viewBox 0 0 200 200、身子圆心 100,102 r66、眼睛 76/124,98）
 * 与源文件一致。纯 SVG，无图片、无联网。
 *
 * 动效（只用简报 §5 契约类 + 组件内局部 keyframes，不自造 token）：
 * idle / working —— .cs-breathe（2.4s 呼吸，--cs-t-breathe）；
 * thinking —— 局部 mallow-sway 柔和摇摆 + 橙色（--cs-strike）脉冲点，
 *   橙色面积仅几个小圆点，≤4%；
 * done —— 闭眼微笑；error —— 嘴角下垂、腮红变淡。
 * prefers-reduced-motion 下局部动效同样停掉（契约类由
 * cloudsea-motion.css 负责停掉）。
 */
export function MallowApp({ state = 'idle', size = 36 }: MallowAppProps): JSX.Element {
  const breathe = state === 'idle' || state === 'working';
  const sway: CSSProperties | undefined =
    state === 'thinking'
      ? { animation: 'mallow-sway 2.4s ease-in-out infinite', transformOrigin: '100px 110px' }
      : undefined;

  return (
    <span
      className={`mallow-app mallow-app--${state}`}
      data-state={state}
      role="img"
      aria-label={`Marguerite companion. ${STATE_LABEL[state]}.`}
      style={{ display: 'inline-flex', width: size, height: size, flexShrink: 0 }}
    >
      <style>{`
        @keyframes mallow-sway {
          0%, 100% { transform: rotate(-2.5deg); }
          50% { transform: rotate(2.5deg); }
        }
        @keyframes mallow-pulse {
          0%, 100% { opacity: 1; }
          50% { opacity: 0.35; }
        }
        @media (prefers-reduced-motion: reduce) {
          .mallow-app [style*="mallow-sway"],
          .mallow-app [style*="mallow-pulse"] { animation: none !important; }
        }
      `}</style>
      <svg
        className={breathe ? 'cs-breathe' : undefined}
        width={size}
        height={size}
        viewBox="0 0 200 200"
        aria-hidden="true"
        focusable="false"
      >
        {/* soft shadow */}
        <ellipse cx="100" cy="176" rx="52" ry="9" fill="rgba(11, 14, 20, 0.10)" />

        {/* progress ring (working only)，橙色描边为 strike 点缀 */}
        {state === 'working' ? (
          <circle
            cx="100"
            cy="100"
            r="88"
            fill="none"
            stroke="var(--cs-strike)"
            strokeWidth="4"
            strokeLinecap="round"
            strokeDasharray="120 433"
          />
        ) : null}

        <g style={sway}>
          {/* ears / side puffs */}
          <ellipse cx="38" cy="96" rx="17" ry="24" fill="#fbeed9" stroke="rgba(0,0,0,0.05)" strokeWidth="1" />
          <ellipse cx="162" cy="96" rx="17" ry="24" fill="#fbeed9" stroke="rgba(0,0,0,0.05)" strokeWidth="1" />

          {/* body / head: one round form */}
          <circle cx="100" cy="102" r="66" fill="#fbeed9" stroke="rgba(0,0,0,0.06)" strokeWidth="1" />

          {/* hair tuft */}
          <path d="M100 36 C 92 22, 98 12, 100 8 C 102 12, 108 22, 100 36 Z" fill="#fde3ea" />

          {/* blush（error 时变淡） */}
          <ellipse cx="66" cy="118" rx="12" ry="7" fill="#f4a7b8" opacity={state === 'error' ? 0.4 : 0.65} />
          <ellipse cx="134" cy="118" rx="12" ry="7" fill="#f4a7b8" opacity={state === 'error' ? 0.4 : 0.65} />

          {/* eyes：done 闭眼微笑，其余睁眼（error 眼睛略窄） */}
          {state === 'done' ? (
            <g fill="none" stroke="#3d2c2e" strokeWidth="3" strokeLinecap="round">
              <path d="M68 98 Q 76 90, 84 98" />
              <path d="M116 98 Q 124 90, 132 98" />
            </g>
          ) : (
            <g fill="#3d2c2e">
              <ellipse cx="76" cy="98" rx="7" ry={state === 'error' ? 7 : 9} />
              <ellipse cx="124" cy="98" rx="7" ry={state === 'error' ? 7 : 9} />
              <circle cx="78.5" cy="94.5" r="2.4" fill="#ffffff" />
              <circle cx="126.5" cy="94.5" r="2.4" fill="#ffffff" />
            </g>
          )}

          {/* mouth：形状随状态变 */}
          {state === 'done' ? (
            <path d="M88 118 Q 100 130, 112 118" fill="none" stroke="#3d2c2e" strokeWidth="3" strokeLinecap="round" />
          ) : state === 'thinking' ? (
            <path d="M96 120 Q 100 124, 104 120" fill="none" stroke="#3d2c2e" strokeWidth="2.5" strokeLinecap="round" />
          ) : state === 'error' ? (
            <path d="M92 122 Q 100 118, 108 122" fill="none" stroke="#3d2c2e" strokeWidth="3" strokeLinecap="round" />
          ) : (
            <path d="M90 118 Q 100 126, 110 118" fill="none" stroke="#3d2c2e" strokeWidth="3" strokeLinecap="round" />
          )}

          {/* thinking dots（thinking only）：橙色 --cs-strike，中间一点脉冲 */}
          {state === 'thinking' ? (
            <g fill="var(--cs-strike)">
              <circle cx="158" cy="52" r="4" />
              <circle
                cx="172"
                cy="40"
                r="5"
                style={{ animation: 'mallow-pulse 1.2s ease-in-out infinite' }}
              />
              <circle cx="186" cy="28" r="6" />
            </g>
          ) : null}
        </g>
      </svg>
    </span>
  );
}
