/**
 * 云海固定背景层（云海主题）。
 * 天空渐变（--cs-sky-top → --cs-sky-mid → --cs-horizon）+ 流动云海
 * （契约类 .cs-clouds）+ 飘落花瓣（契约类 .cs-petals，12 片 <i>，
 * 位置/延迟/大小由 cloudsea-motion.css 的 nth-child 规则定）。
 * 纯 CSS 绘制，无图片、无联网。
 *
 * 层叠：天空 + 云海在 z-index -1 的固定层里（.app 本身透明，
 * 正文在非定位层，天然画在背景之上）；花瓣按 A 方契约就是
 * fixed z-index 1 的浮层，轻飘在内容之上，pointer-events 均为 none，
 * 不挡点击。
 */
export function CloudseaBackdrop(): JSX.Element {
  return (
    <>
      <div
        className="cs-backdrop"
        aria-hidden="true"
        style={{
          position: 'fixed',
          inset: 0,
          zIndex: -1,
          pointerEvents: 'none',
          overflow: 'hidden',
        }}
      >
        <div
          aria-hidden="true"
          style={{
            position: 'absolute',
            inset: 0,
            background:
              'linear-gradient(180deg, var(--cs-sky-top) 0%, var(--cs-sky-mid) 55%, var(--cs-horizon) 100%)',
          }}
        />
        <div className="cs-clouds" aria-hidden="true" />
      </div>
      <div className="cs-petals" aria-hidden="true">
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
        <i />
      </div>
    </>
  );
}
