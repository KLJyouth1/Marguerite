import { useEffect, useState } from 'react';
import type { CSSProperties } from 'react';

/**
 * Mallow —— App 端 15 态（2026-11-30 升级，Noah 00:20 下令）。
 *
 * 15 态标准清单（全项目统一，不许自创别名）：
 * idle | listening | thinking | working | done | error | celebrating
 * | looking | puzzled | dozing | petted | proud | shy | greeting | attentive
 *
 * 表情与桌面端 DollCompanion.vue（webui/src/components/marguerite/
 * DollCompanion.vue，muse-bridge 头 c73f6b2）同源长相：圆奶油色身子
 * #fbeed9、两侧耳廓、头顶发梢、粉色腮红 #f4a7b8、深色圆眼睛 #3d2c2e
 * 带高光、随状态变形的嘴。几何（viewBox 0 0 200 200、身子圆心 100,102
 * r66、眼睛 76/124,98）与源文件一致。纯 SVG，无图片、无联网。
 * 桥上 DollCompanion 只有前 7 态；新增 8 态沿用同一视觉语言
 * （同色板、同几何、同嘴型/腮红/眉毛画法），不另起一套。
 *
 * 信号诚实：组件只渲染传入的 state，不自己伪造状态；
 * thinking / working / done / error 只由父组件的真实信号驱动。
 * App.tsx 仍按 online 映射（thinking | error | idle），props 兼容。
 *
 * 动效（只用 cloudsea-motion.css 契约类 + 组件内局部 keyframes，
 * 不自造 token、不改 cloudsea 色板）：
 * 随机眨眼（2.5–6 秒一次，闭眼态/小尺寸/减弱动效时停）、呼吸、
 * 状态过渡 280ms、弹性形变（done / celebrating / petted 的
 * squash-and-stretch）、二层动作（配饰滞后 0.12s 跟着晃）、
 * 粒子（done 花瓣 burst、celebrating 星星 burst、dozing 的 Z、
 * petted 的爱心）、入场淡入。全部在 prefers-reduced-motion 下停掉；
 * 小尺寸（size < 44）只渲染静态帧。
 */

export type MallowAppState =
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
  | 'attentive';

/** 小配饰（与桌面端同名同值），只加不改 props。 */
export type MallowOutfit = 'daisy-crown' | 'star-pin' | 'golden-ribbon' | 'cloud-cape';

interface MallowAppProps {
  /** 娃娃状态 —— 只接真实信号（App.tsx 按 online 映射），绝不伪造。 */
  state?: MallowAppState;
  /** 渲染尺寸（px，宽 = 高）。默认 36（rail），Splash 用 72。 */
  size?: number;
  /** 可选小配饰。省略则不戴。 */
  outfit?: MallowOutfit;
}

const STATE_LABEL: Record<MallowAppState, string> = {
  idle: 'Mallow is resting',
  listening: 'Mallow is listening',
  thinking: 'Mallow is thinking',
  working: 'Mallow is working on it',
  done: 'Mallow finished — all done',
  error: 'Mallow is stuck, but ready to help',
  celebrating: 'Mallow is celebrating',
  looking: 'Mallow is looking around',
  puzzled: 'Mallow is puzzled',
  dozing: 'Mallow is dozing off',
  petted: 'Mallow is enjoying the attention',
  proud: 'Mallow is feeling proud',
  shy: 'Mallow is feeling shy',
  greeting: 'Mallow is saying hello',
  attentive: 'Mallow is paying close attention',
};

const OUTFIT_LABEL: Record<MallowOutfit, string> = {
  'daisy-crown': 'a daisy crown',
  'star-pin': 'a star pin',
  'golden-ribbon': 'a golden ribbon',
  'cloud-cape': 'a cloud cape',
};

/* ---------- 表情表：每态的眼睛 / 眉毛 / 嘴 / 腮红 ---------- */

/** 只有睁眼态才眨眼；闭眼态（done / dozing / petted）不眨。 */
const BLINKABLE_STATES: readonly MallowAppState[] = [
  'idle',
  'listening',
  'thinking',
  'working',
  'error',
  'celebrating',
  'looking',
  'puzzled',
  'proud',
  'shy',
  'greeting',
  'attentive',
];

type MouthKind =
  | 'smile' // idle / listening / looking 的标准微笑
  | 'small' // thinking 的小抿嘴
  | 'frown' // error 的嘴角下垂
  | 'big' // done / petted 的大微笑
  | 'open' // celebrating / greeting 的张开笑
  | 'wavy' // puzzled 的波浪嘴
  | 'tiny' // dozing / shy 的小嘴
  | 'smirk' // proud 的自信歪笑
  | 'flat'; // attentive 的平直专注嘴

const MOUTH_PATH: Record<MouthKind, string> = {
  smile: 'M90 118 Q 100 126, 110 118',
  small: 'M96 120 Q 100 124, 104 120',
  frown: 'M92 122 Q 100 118, 108 122',
  big: 'M88 118 Q 100 130, 112 118',
  open: 'M88 118 Q 100 134, 112 118 Q 100 124, 88 118 Z',
  wavy: 'M94 121 Q 97 123.5, 100 121 Q 103 118.5, 106 121',
  tiny: 'M96 121 Q 100 124, 104 121',
  smirk: 'M90 118 Q 102 128, 112 116',
  flat: 'M94 121 L 106 121',
};

const MOUTH_KIND: Record<MallowAppState, MouthKind> = {
  idle: 'smile',
  listening: 'smile',
  thinking: 'small',
  working: 'smile',
  done: 'big',
  error: 'frown',
  celebrating: 'open',
  looking: 'smile',
  puzzled: 'wavy',
  dozing: 'tiny',
  petted: 'big',
  proud: 'smirk',
  shy: 'tiny',
  greeting: 'open',
  attentive: 'flat',
};

/** 腮红：error 变淡；shy / petted 加深加重。 */
const BLUSH: Record<MallowAppState, { opacity: number; rx: number }> = {
  idle: { opacity: 0.65, rx: 12 },
  listening: { opacity: 0.65, rx: 12 },
  thinking: { opacity: 0.65, rx: 12 },
  working: { opacity: 0.65, rx: 12 },
  done: { opacity: 0.7, rx: 12 },
  error: { opacity: 0.4, rx: 12 },
  celebrating: { opacity: 0.8, rx: 12 },
  looking: { opacity: 0.65, rx: 12 },
  puzzled: { opacity: 0.6, rx: 12 },
  dozing: { opacity: 0.5, rx: 12 },
  petted: { opacity: 0.9, rx: 13 },
  proud: { opacity: 0.75, rx: 12 },
  shy: { opacity: 1, rx: 14 },
  greeting: { opacity: 0.75, rx: 12 },
  attentive: { opacity: 0.65, rx: 12 },
};

/** 身子静态姿态（倾斜/前倾/下垂）：有组动画的态不在此列，
 *  倾斜由 keyframes  baked 进去，避免动画覆盖行内 transform。 */
const BODY_POSE: Partial<Record<MallowAppState, CSSProperties>> = {
  thinking: { transform: 'rotate(-7deg)', transformOrigin: '100px 110px' },
  error: { transform: 'translateY(4px) rotate(2deg)', transformOrigin: '100px 110px' },
  attentive: { transform: 'translateY(1px) scale(1.02)', transformOrigin: '100px 110px' },
  proud: { transform: 'translateY(-2px) rotate(-2deg)', transformOrigin: '100px 110px' },
};

/** 身子组动画类（局部 keyframes，见下方 <style>）。 */
const BODY_ANIM: Partial<Record<MallowAppState, string>> = {
  listening: 'mallow-pulse',
  looking: 'mallow-look-sway',
  puzzled: 'mallow-wobble',
  dozing: 'mallow-breathe-slow',
  petted: 'mallow-squish',
  shy: 'mallow-sway-soft',
  greeting: 'mallow-wave',
  done: 'mallow-bounce',
  celebrating: 'mallow-hop',
};

const INK = '#3d2c2e';
const BODY = '#fbeed9';
const BLUSH_COLOR = '#f4a7b8';

/* ---------- 眼睛 ---------- */

function renderEyes(state: MallowAppState, blink: boolean): JSX.Element {
  const blinkStyle: CSSProperties | undefined = blink
    ? {
        transform: 'scaleY(0.08)',
        transformBox: 'fill-box',
        transformOrigin: 'center',
        transition: 'transform 120ms ease-in-out',
      }
    : { transition: 'transform 120ms ease-in-out' };

  switch (state) {
    case 'done':
    case 'petted':
      /* 闭眼微笑（done 与桌面端一致；petted 同款更软的开心闭眼） */
      return (
        <g fill="none" stroke={INK} strokeWidth="3" strokeLinecap="round">
          <path d="M68 98 Q 76 90, 84 98" />
          <path d="M116 98 Q 124 90, 132 98" />
        </g>
      );
    case 'dozing':
      /* 睡眼：向下弯的 ∪ 形眼睑线 */
      return (
        <g fill="none" stroke={INK} strokeWidth="2.5" strokeLinecap="round">
          <path d="M68 96 Q 76 102, 84 96" />
          <path d="M116 96 Q 124 102, 132 96" />
        </g>
      );
    case 'celebrating':
    case 'greeting':
    case 'attentive':
      /* 睁大眼：rx 7.5 ry 10.5，高光更大 */
      return (
        <g style={blinkStyle}>
          <g fill={INK}>
            <ellipse cx="76" cy="98" rx="7.5" ry="10.5" />
            <ellipse cx="124" cy="98" rx="7.5" ry="10.5" />
            <circle cx="78.5" cy="94" r="3" fill="#ffffff" />
            <circle cx="126.5" cy="94" r="3" fill="#ffffff" />
          </g>
        </g>
      );
    case 'working':
      /* 专注窄眼（桌面端 scaleY 0.75 → ry 7） */
      return (
        <g style={blinkStyle}>
          <g fill={INK}>
            <ellipse cx="76" cy="98" rx="7" ry="7" />
            <ellipse cx="124" cy="98" rx="7" ry="7" />
            <circle cx="78.5" cy="95.5" r="2.4" fill="#ffffff" />
            <circle cx="126.5" cy="95.5" r="2.4" fill="#ffffff" />
          </g>
        </g>
      );
    case 'error':
      /* 略窄的眼（桌面端 scaleY 0.7），不 alarm */
      return (
        <g style={blinkStyle}>
          <g fill={INK}>
            <ellipse cx="76" cy="98" rx="7" ry="6.5" />
            <ellipse cx="124" cy="98" rx="7" ry="6.5" />
            <circle cx="78.5" cy="95.5" r="2.4" fill="#ffffff" />
            <circle cx="126.5" cy="95.5" r="2.4" fill="#ffffff" />
          </g>
        </g>
      );
    case 'looking':
      /* 好奇张望：瞳孔一起往右看 */
      return (
        <g style={blinkStyle}>
          <g fill={INK}>
            <ellipse cx="79" cy="98" rx="7" ry="9" />
            <ellipse cx="127" cy="98" rx="7" ry="9" />
            <circle cx="81.5" cy="94.5" r="2.4" fill="#ffffff" />
            <circle cx="129.5" cy="94.5" r="2.4" fill="#ffffff" />
          </g>
        </g>
      );
    case 'shy':
      /* 害羞垂眼：瞳孔下移 */
      return (
        <g style={blinkStyle}>
          <g fill={INK}>
            <ellipse cx="76" cy="101" rx="7" ry="8" />
            <ellipse cx="124" cy="101" rx="7" ry="8" />
            <circle cx="78.5" cy="98" r="2.4" fill="#ffffff" />
            <circle cx="126.5" cy="98" r="2.4" fill="#ffffff" />
          </g>
        </g>
      );
    case 'puzzled':
      /* 困惑：一大一小不对称眼 */
      return (
        <g style={blinkStyle}>
          <g fill={INK}>
            <ellipse cx="76" cy="98" rx="7" ry="9" />
            <ellipse cx="124" cy="98" rx="6" ry="7.5" />
            <circle cx="78.5" cy="94.5" r="2.4" fill="#ffffff" />
            <circle cx="126" cy="95" r="2" fill="#ffffff" />
          </g>
        </g>
      );
    default:
      /* idle / listening / thinking / proud：标准睁眼 */
      return (
        <g style={blinkStyle}>
          <g fill={INK}>
            <ellipse cx="76" cy="98" rx="7" ry="9" />
            <ellipse cx="124" cy="98" rx="7" ry="9" />
            <circle cx="78.5" cy="94.5" r="2.4" fill="#ffffff" />
            <circle cx="126.5" cy="94.5" r="2.4" fill="#ffffff" />
          </g>
        </g>
      );
  }
}

/* ---------- 眉毛（只有需要表情的态才画） ---------- */

function renderBrows(state: MallowAppState): JSX.Element | null {
  const common = {
    fill: 'none',
    stroke: INK,
    strokeWidth: 2.5,
    strokeLinecap: 'round' as const,
  };
  switch (state) {
    case 'puzzled':
      /* 一边平、一边挑起 */
      return (
        <g {...common}>
          <path d="M66 84 Q 76 82, 86 84" />
          <path d="M114 80 Q 124 76, 134 80" />
        </g>
      );
    case 'proud':
      /* 两边都扬起 */
      return (
        <g {...common}>
          <path d="M66 82 Q 76 78, 86 82" />
          <path d="M114 82 Q 124 78, 134 82" />
        </g>
      );
    case 'attentive':
      /* 平直专注 */
      return (
        <g {...common}>
          <path d="M67 83 L 85 83" />
          <path d="M115 83 L 133 83" />
        </g>
      );
    case 'shy':
      /* 内端微扬的羞怯眉 */
      return (
        <g {...common}>
          <path d="M66 80 Q 76 83, 86 82" />
          <path d="M114 82 Q 124 83, 134 80" />
        </g>
      );
    default:
      return null;
  }
}

/* ---------- 嘴 ---------- */

function renderMouth(state: MallowAppState): JSX.Element {
  const kind = MOUTH_KIND[state];
  if (kind === 'open') {
    /* 张开笑：深玫瑰色填充 + 深色描边 */
    return (
      <path
        d={MOUTH_PATH.open}
        fill="#a34a5e"
        stroke={INK}
        strokeWidth="2.5"
        strokeLinejoin="round"
      />
    );
  }
  return (
    <path
      d={MOUTH_PATH[kind]}
      fill="none"
      stroke={INK}
      strokeWidth={kind === 'small' || kind === 'tiny' || kind === 'flat' ? 2.5 : 3}
      strokeLinecap="round"
    />
  );
}

/* ---------- 粒子 ---------- */

/** done 花瓣 / celebrating 星星：入场 burst，只在可动时渲染。 */
function renderBurst(state: MallowAppState): JSX.Element | null {
  const spots: Array<{ x: number; y: number; delay: string }> = [
    { x: -52, y: -34, delay: '0s' },
    { x: 52, y: -34, delay: '0.05s' },
    { x: -58, y: 6, delay: '0.1s' },
    { x: 58, y: 6, delay: '0.15s' },
    { x: 0, y: -56, delay: '0.08s' },
  ];
  if (state === 'done') {
    return (
      <g aria-hidden="true">
        {spots.map((s, i) => (
          <ellipse
            key={i}
            className="mallow-burst"
            cx="100"
            cy="62"
            rx="4"
            ry="6"
            fill="var(--cs-petal-pink)"
            style={
              {
                '--mallow-bx': `${s.x}px`,
                '--mallow-by': `${s.y}px`,
                animationDelay: s.delay,
              } as CSSProperties
            }
          />
        ))}
      </g>
    );
  }
  if (state === 'celebrating') {
    return (
      <g aria-hidden="true">
        {spots.map((s, i) => (
          <path
            key={i}
            className="mallow-burst"
            d="M100 56 l 2.5 6 6 2.5 -6 2.5 -2.5 6 -2.5 -6 -6 -2.5 6 -2.5 Z"
            fill="var(--cs-gold)"
            style={
              {
                '--mallow-bx': `${s.x}px`,
                '--mallow-by': `${s.y}px`,
                animationDelay: s.delay,
              } as CSSProperties
            }
          />
        ))}
      </g>
    );
  }
  return null;
}

/** dozing 的 Z、petted 的爱心：静态帧也可见，动时上飘淡出。 */
function renderFloaters(state: MallowAppState): JSX.Element | null {
  if (state === 'dozing') {
    return (
      <g aria-hidden="true" fill="#b9a7a0" fontFamily="inherit">
        <text className="mallow-float-up" x="152" y="52" fontSize="15">
          z
        </text>
        <text className="mallow-float-up mallow-float-up--late" x="164" y="36" fontSize="19">
          Z
        </text>
      </g>
    );
  }
  if (state === 'petted') {
    return (
      <g aria-hidden="true" fill={BLUSH_COLOR}>
        <path
          className="mallow-float-up"
          d="M152 44 c -4 -6, -12 -2, -8 5 l 8 7 8 -7 c 4 -7, -4 -11, -8 -5 Z"
        />
        <path
          className="mallow-float-up mallow-float-up--late"
          d="M40 36 c -3.5 -5, -10 -1.5, -7 4.5 l 7 6 7 -6 c 3.5 -6, -3.5 -9.5, -7 -4.5 Z"
        />
      </g>
    );
  }
  return null;
}

/* ---------- 配饰（4 件，与桌面端同名同值） ---------- */

function renderOutfit(outfit: MallowOutfit | undefined): JSX.Element | null {
  if (!outfit) return null;
  switch (outfit) {
    case 'daisy-crown': {
      /* 雏菊花环：三朵小雏菊横在额前（白瓣 + 金心 --cs-daisy-heart） */
      const daisy = (cx: number, cy: number, r: number): JSX.Element => (
        <g>
          {[0, 72, 144, 216, 288].map((deg) => {
            const rad = (deg * Math.PI) / 180;
            return (
              <circle
                key={deg}
                cx={cx + Math.cos(rad) * r}
                cy={cy + Math.sin(rad) * r}
                r={r * 0.55}
                fill="#ffffff"
              />
            );
          })}
          <circle cx={cx} cy={cy} r={r * 0.5} fill="var(--cs-daisy-heart)" />
        </g>
      );
      return (
        <g className="mallow-outfit" aria-hidden="true">
          {daisy(70, 46, 7)}
          {daisy(100, 36, 8)}
          {daisy(130, 46, 7)}
        </g>
      );
    }
    case 'star-pin': {
      /* 金色星星别针，戴在右额 */
      return (
        <g className="mallow-outfit" aria-hidden="true">
          <path
            d="M142 42 l 3 7.5 7.5 3 -7.5 3 -3 7.5 -3 -7.5 -7.5 -3 7.5 -3 Z"
            fill="var(--cs-gold)"
            stroke="var(--cs-gold-deep)"
            strokeWidth="1"
          />
          <circle cx="142" cy="52.5" r="2" fill="var(--cs-daisy-heart)" />
        </g>
      );
    }
    case 'golden-ribbon': {
      /* 金色蝴蝶结，系在颈间（y ~152，与桌面端领结同位） */
      return (
        <g className="mallow-outfit" aria-hidden="true">
          <path d="M100 152 L 78 142 L 78 162 Z" fill="var(--cs-gold)" />
          <path d="M100 152 L 122 142 L 122 162 Z" fill="var(--cs-gold)" />
          <circle cx="100" cy="152" r="6" fill="var(--cs-gold-deep)" />
        </g>
      );
    }
    case 'cloud-cape': {
      /* 云朵披风：三团浅蓝云，藏在身子后，只露边 */
      return (
        <g className="mallow-outfit" aria-hidden="true">
          <g fill="var(--cs-sky-mid)" opacity="0.9">
            <circle cx="52" cy="148" r="20" />
            <circle cx="100" cy="160" r="24" />
            <circle cx="148" cy="148" r="20" />
          </g>
        </g>
      );
    }
  }
}

/* ---------- 组件 ---------- */

export function MallowApp({ state = 'idle', size = 36, outfit }: MallowAppProps): JSX.Element {
  const isSmall = size < 44;
  const [blink, setBlink] = useState(false);
  const [reducedMotion, setReducedMotion] = useState(false);

  /* prefers-reduced-motion：JS 侧同样感知（与 DollCompanion 一致的做法）。 */
  useEffect(() => {
    if (typeof window === 'undefined' || !window.matchMedia) return;
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    setReducedMotion(mq.matches);
    const onChange = (e: MediaQueryListEvent): void => {
      setReducedMotion(e.matches);
    };
    mq.addEventListener('change', onChange);
    return () => {
      mq.removeEventListener('change', onChange);
    };
  }, []);

  /* 随机眨眼：2.5–6 秒一次，闭眼约 140ms。只在睁眼态、
   * 非小尺寸、非减弱动效时跑；状态一切换就重排。 */
  useEffect(() => {
    if (isSmall || reducedMotion || !BLINKABLE_STATES.includes(state)) return;
    let alive = true;
    let t1: number | undefined;
    let t2: number | undefined;
    const schedule = (): void => {
      t1 = window.setTimeout(() => {
        if (!alive) return;
        setBlink(true);
        t2 = window.setTimeout(() => {
          if (!alive) return;
          setBlink(false);
          schedule();
        }, 140);
      }, 2500 + Math.random() * 3500);
    };
    schedule();
    return () => {
      alive = false;
      window.clearTimeout(t1);
      window.clearTimeout(t2);
    };
  }, [state, isSmall, reducedMotion]);

  const breathe = state === 'idle' || state === 'working';
  const canAnimate = !isSmall && !reducedMotion;
  const blush = BLUSH[state];

  /* 耳朵：listening 竖起（桌面端同款），error 耷拉；其余不动。 */
  const earStyle = (side: 'left' | 'right'): CSSProperties | undefined => {
    const base: CSSProperties = {
      transformBox: 'fill-box',
      transformOrigin: 'center',
      transition: 'transform 260ms cubic-bezier(0.34, 1.56, 0.64, 1)',
    };
    if (state === 'listening') {
      return {
        ...base,
        transform: side === 'left' ? 'translateY(-5px) rotate(-8deg)' : 'translateY(-5px) rotate(8deg)',
      };
    }
    if (state === 'error') {
      return { ...base, transform: 'translateY(3px)' };
    }
    return base;
  };

  /* 身子组：静态姿态 + 过渡 280ms；动画类只在可动时挂。 */
  const bodyStyle: CSSProperties = {
    transition: 'transform 280ms cubic-bezier(0.34, 1.56, 0.64, 1)',
    ...(BODY_POSE[state] ?? {}),
  };
  const bodyAnimClass = canAnimate ? BODY_ANIM[state] : undefined;

  const ariaLabel =
    `Marguerite companion. ${STATE_LABEL[state]}.` +
    (outfit ? ` Wearing ${OUTFIT_LABEL[outfit]}.` : '');

  return (
    <span
      className={[
        'mallow-app',
        `mallow-app--${state}`,
        isSmall ? 'mallow-app--static' : '',
        reducedMotion ? 'mallow-app--reduced' : '',
        outfit ? `mallow-app--outfit-${outfit}` : '',
      ]
        .filter(Boolean)
        .join(' ')}
      data-state={state}
      data-outfit={outfit}
      role="img"
      aria-label={ariaLabel}
      style={{ display: 'inline-flex', width: size, height: size, flexShrink: 0 }}
    >
      <style>{`
        @keyframes mallow-enter {
          from { opacity: 0; transform: translateY(6px) scale(0.96); }
          to { opacity: 1; transform: translateY(0) scale(1); }
        }
        @keyframes mallow-face-in {
          from { opacity: 0; }
          to { opacity: 1; }
        }
        @keyframes mallow-pulse-dot {
          0%, 100% { opacity: 1; }
          50% { opacity: 0.35; }
        }
        @keyframes mallow-pulse {
          0%, 100% { transform: scale(1); }
          50% { transform: scale(1.03); }
        }
        @keyframes mallow-drift {
          0%, 100% { transform: translateY(0); opacity: 0.55; }
          50% { transform: translateY(-5px); opacity: 1; }
        }
        @keyframes mallow-spin {
          to { transform: rotate(360deg); }
        }
        @keyframes mallow-bounce {
          0%, 100% { transform: translateY(0) scale(1, 1); }
          40% { transform: translateY(-8px) scale(0.98, 1.03); }
          70% { transform: translateY(0) scale(1.04, 0.96); }
        }
        @keyframes mallow-hop {
          0%, 100% { transform: translateY(0); }
          50% { transform: translateY(-10px); }
        }
        @keyframes mallow-twinkle {
          0%, 100% { opacity: 0.4; transform: scale(0.85); }
          50% { opacity: 1; transform: scale(1.1); }
        }
        @keyframes mallow-breathe-slow {
          0%, 100% { transform: scale(1) translateY(0); }
          50% { transform: scale(1.02) translateY(-1px); }
        }
        @keyframes mallow-squish {
          0%, 100% { transform: scale(1, 1); }
          50% { transform: scale(1.04, 0.96); }
        }
        @keyframes mallow-sway-soft {
          0%, 100% { transform: rotate(2.5deg); }
          50% { transform: rotate(5.5deg); }
        }
        @keyframes mallow-look-sway {
          0%, 100% { transform: rotate(1deg); }
          50% { transform: rotate(4deg); }
        }
        @keyframes mallow-wobble {
          0%, 100% { transform: rotate(4deg); }
          50% { transform: rotate(8deg); }
        }
        @keyframes mallow-wave {
          0%, 100% { transform: rotate(-4deg); }
          50% { transform: rotate(4deg); }
        }
        @keyframes mallow-burst {
          0% { opacity: 0; transform: translate(0, 0) scale(0.4) rotate(0deg); }
          35% { opacity: 1; }
          100% { opacity: 0; transform: translate(var(--mallow-bx, 0px), var(--mallow-by, 0px)) scale(1) rotate(120deg); }
        }
        @keyframes mallow-float-up {
          0% { opacity: 0; transform: translateY(4px); }
          25% { opacity: 1; }
          100% { opacity: 0; transform: translateY(-14px); }
        }
        @keyframes mallow-outfit-sway {
          0%, 100% { transform: rotate(-2deg); }
          50% { transform: rotate(2deg); }
        }
        .mallow-app { animation: mallow-enter 320ms cubic-bezier(0.22, 1, 0.36, 1) both; }
        .mallow-app .mallow-face { animation: mallow-face-in 280ms ease-out both; }
        .mallow-app .mallow-body-group { transform-box: view-box; transform-origin: 100px 110px; }
        .mallow-app .mallow-pulse { animation: mallow-pulse 1.8s ease-in-out infinite; }
        .mallow-app .mallow-look-sway { animation: mallow-look-sway 3.6s ease-in-out infinite; }
        .mallow-app .mallow-wobble { animation: mallow-wobble 2.8s ease-in-out infinite; }
        .mallow-app .mallow-breathe-slow { animation: mallow-breathe-slow 4.8s ease-in-out infinite; }
        .mallow-app .mallow-squish { animation: mallow-squish 1.2s ease-in-out infinite; }
        .mallow-app .mallow-sway-soft { animation: mallow-sway-soft 3s ease-in-out infinite; }
        .mallow-app .mallow-wave { animation: mallow-wave 1.2s ease-in-out infinite; }
        .mallow-app .mallow-bounce { animation: mallow-bounce 0.9s cubic-bezier(0.34, 1.56, 0.64, 1) infinite; }
        .mallow-app .mallow-hop { animation: mallow-hop 0.7s cubic-bezier(0.34, 1.56, 0.64, 1) infinite; }
        .mallow-app .mallow-think-dot { animation: mallow-drift 1.6s ease-in-out infinite; }
        .mallow-app .mallow-ring { animation: mallow-spin 1.6s linear infinite; transform-box: view-box; transform-origin: 100px 100px; }
        .mallow-app .mallow-spark { animation: mallow-twinkle 0.9s ease-in-out infinite; }
        .mallow-app .mallow-burst { animation: mallow-burst 0.9s ease-out both; transform-box: fill-box; transform-origin: center; }
        .mallow-app .mallow-float-up { animation: mallow-float-up 2.4s ease-out infinite; }
        .mallow-app .mallow-float-up--late { animation-delay: 0.8s; }
        .mallow-app .mallow-outfit { animation: mallow-outfit-sway 2.4s ease-in-out 0.12s infinite; transform-box: fill-box; transform-origin: center; }
        /* 小尺寸（<44px）：只渲染静态帧 */
        .mallow-app--static *,
        .mallow-app--static *::before,
        .mallow-app--static *::after,
        .mallow-app--reduced *,
        .mallow-app--reduced *::before,
        .mallow-app--reduced *::after {
          animation: none !important;
          transition: none !important;
        }
        .mallow-app--static .mallow-body-group,
        .mallow-app--reduced .mallow-body-group,
        .mallow-app--static .mallow-ear,
        .mallow-app--reduced .mallow-ear {
          transform: none !important;
        }
        @media (prefers-reduced-motion: reduce) {
          .mallow-app *,
          .mallow-app *::before,
          .mallow-app *::after {
            animation: none !important;
            transition: none !important;
          }
          .mallow-app .mallow-body-group,
          .mallow-app .mallow-ear {
            transform: none !important;
          }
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
            className="mallow-ring"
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

        <g className={`mallow-body-group${bodyAnimClass ? ` ${bodyAnimClass}` : ''}`} style={bodyStyle}>
          {/* cloud-cape 藏在身子后 */}
          {outfit === 'cloud-cape' ? renderOutfit(outfit) : null}

          {/* ears / side puffs */}
          <ellipse className="mallow-ear" cx="38" cy="96" rx="17" ry="24" fill={BODY} stroke="rgba(0,0,0,0.05)" strokeWidth="1" style={earStyle('left')} />
          <ellipse className="mallow-ear" cx="162" cy="96" rx="17" ry="24" fill={BODY} stroke="rgba(0,0,0,0.05)" strokeWidth="1" style={earStyle('right')} />

          {/* body / head: one round form */}
          <circle cx="100" cy="102" r="66" fill={BODY} stroke="rgba(0,0,0,0.06)" strokeWidth="1" />

          {/* hair tuft */}
          <path d="M100 36 C 92 22, 98 12, 100 8 C 102 12, 108 22, 100 36 Z" fill="#fde3ea" />

          {/* face：状态一切换就 280ms 淡入新表情 */}
          <g key={state} className="mallow-face">
            {/* blush */}
            <ellipse cx="66" cy="118" rx={blush.rx} ry="7" fill={BLUSH_COLOR} opacity={blush.opacity} />
            <ellipse cx="134" cy="118" rx={blush.rx} ry="7" fill={BLUSH_COLOR} opacity={blush.opacity} />

            {renderBrows(state)}
            {renderEyes(state, blink)}
            {renderMouth(state)}
          </g>

          {/* thinking dots（thinking only）：橙色 --cs-strike，中间一点脉冲 */}
          {state === 'thinking' ? (
            <g fill="var(--cs-strike)">
              <circle className="mallow-think-dot" cx="158" cy="52" r="4" />
              <circle
                className="mallow-think-dot"
                cx="172"
                cy="40"
                r="5"
                style={{ animation: 'mallow-pulse-dot 1.2s ease-in-out infinite' }}
              />
              <circle className="mallow-think-dot" cx="186" cy="28" r="6" style={{ animationDelay: '0.4s' }} />
            </g>
          ) : null}

          {/* celebrating sparkles */}
          {state === 'celebrating' ? (
            <g fill="var(--cs-gold)" aria-hidden="true">
              <path className="mallow-spark" d="M32 52 l 3 7 7 3 -7 3 -3 7 -3 -7 -7 -3 7 -3 Z" />
              <path className="mallow-spark" d="M168 52 l 2.5 6 6 2.5 -6 2.5 -2.5 6 -2.5 -6 -6 -2.5 6 -2.5 Z" style={{ animationDelay: '0.3s' }} />
            </g>
          ) : null}

          {/* greeting sparkle */}
          {state === 'greeting' ? (
            <path
              className="mallow-spark"
              d="M168 44 l 2.5 6 6 2.5 -6 2.5 -2.5 6 -2.5 -6 -6 -2.5 6 -2.5 Z"
              fill="var(--cs-gold)"
              aria-hidden="true"
            />
          ) : null}

          {/* 入场粒子：done 花瓣 burst / celebrating 星星 burst（仅可动时） */}
          {canAnimate ? renderBurst(state) : null}

          {/* dozing 的 Z / petted 的爱心 */}
          {renderFloaters(state)}

          {/* 其余配饰戴在身前（cloud-cape 已在身后画过） */}
          {outfit && outfit !== 'cloud-cape' ? renderOutfit(outfit) : null}
        </g>
      </svg>
    </span>
  );
}
