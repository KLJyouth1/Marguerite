import { useId } from 'react';

/**
 * 手绘 SVG 雏菊 / 花瓣纹样 + 云朵分隔线（云海主题）。
 * 纯 SVG 绘制，无图片、无联网。颜色只用简报 §4 的 --cs-* 变量
 * 与雏菊本身的白花瓣 / 金花心（--cs-daisy-heart）。
 */

interface DaisyProps {
  size?: number;
  className?: string;
}

/** 一朵雏菊：8 瓣白花 + 金色花心。 */
export function Daisy({ size = 24, className }: DaisyProps): JSX.Element {
  const petals = [0, 45, 90, 135, 180, 225, 270, 315];
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 100 100"
      aria-hidden="true"
      focusable="false"
    >
      <g fill="#fffdf8">
        {petals.map((deg) => (
          <ellipse
            key={deg}
            cx="50"
            cy="24"
            rx="11"
            ry="22"
            transform={`rotate(${deg} 50 50)`}
          />
        ))}
      </g>
      <circle cx="50" cy="50" r="13" fill="var(--cs-daisy-heart)" />
      <circle cx="50" cy="50" r="5" fill="var(--cs-gold-deep)" />
    </svg>
  );
}

/** 可平铺的雏菊纹样：一块 72×72 的 SVG pattern，内含一朵小雏菊与两片散落花瓣。 */
export function DaisyPattern({ className }: { className?: string }): JSX.Element {
  const patternId = useId();
  return (
    <svg
      className={className}
      width="100%"
      height="100%"
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <pattern id={patternId} width="72" height="72" patternUnits="userSpaceOnUse">
          <g transform="translate(18 18) scale(0.36)">
            <g fill="#fffdf8">
              {[0, 45, 90, 135, 180, 225, 270, 315].map((deg) => (
                <ellipse key={deg} cx="50" cy="24" rx="11" ry="22" transform={`rotate(${deg} 50 50)`} />
              ))}
            </g>
            <circle cx="50" cy="50" r="13" fill="var(--cs-daisy-heart)" />
          </g>
          <ellipse cx="58" cy="56" rx="6" ry="3.5" fill="var(--cs-petal-pink)" transform="rotate(30 58 56)" />
          <ellipse cx="12" cy="62" rx="5" ry="3" fill="var(--cs-lavender-soft)" transform="rotate(-24 12 62)" />
        </pattern>
      </defs>
      <rect width="100%" height="100%" fill={`url(#${patternId})`} />
    </svg>
  );
}

/** 云朵分隔线：云朵圆弧 + 中央一朵小雏菊。 */
export function CloudDivider({ className }: { className?: string }): JSX.Element {
  return (
    <svg
      className={className}
      width="100%"
      height="28"
      viewBox="0 0 400 28"
      preserveAspectRatio="none"
      aria-hidden="true"
      focusable="false"
    >
      <g fill="var(--cs-sky-mid)">
        <circle cx="18" cy="20" r="10" />
        <circle cx="46" cy="16" r="13" />
        <circle cx="76" cy="20" r="10" />
        <circle cx="104" cy="17" r="12" />
        <circle cx="132" cy="20" r="10" />
        <circle cx="268" cy="20" r="10" />
        <circle cx="296" cy="17" r="12" />
        <circle cx="324" cy="20" r="10" />
        <circle cx="354" cy="16" r="13" />
        <circle cx="382" cy="20" r="10" />
      </g>
      <rect x="0" y="22" width="400" height="4" fill="var(--cs-sky-mid)" opacity="0.6" />
      <g transform="translate(186 2)">
        <Daisy size={24} />
      </g>
    </svg>
  );
}
