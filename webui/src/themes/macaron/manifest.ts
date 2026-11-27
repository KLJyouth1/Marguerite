import type { ThemeManifest } from '../types'

/**
 * 马卡龙 · 晨雾（value theme · 浅色治愈系）。
 *
 * 设计取向：浅天蓝 → 暖米杏的渐变网格世界层 + 低饱和马卡龙调色 + 大块磨砂白玻璃。
 * 复用 liquid-glass 的玻璃几何 / airy 密度 / soft 动效 / 走影边契约，但把近黑冷底
 * 反转为浅色暖底：层次靠**白玻璃叠层 + 柔和纸感投影 + 宽松留白**，彩色只出现在
 * 主按钮 / 焦点 / 状态点（低饱和），其余是暖米杏 → 白的明度阶。
 * 全部视觉由令牌驱动，`world.css` 只消费 `--glass-*`，参数面板可实时调参。
 */
const macaron: ThemeManifest = {
  id: 'macaron',
  name: '马卡龙 · 晨雾',
  kind: 'value',
  icon: 'sun',
  world: {
    // 无外部字体文件：展示字走系统圆体栈（SF Pro Rounded / ui-rounded），
    // 避免为主题额外打包字体，也避免首屏 FOUT。
    styles: () => import('./world.css'),
  },
  capabilities: { colorScheme: 'light', userSelectable: true, respectsReducedMotion: true },
}

export default macaron