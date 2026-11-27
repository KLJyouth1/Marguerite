# LOGO.md — Marguerite 品牌标志与图标使用契约

> **强制入口。** 任何智能体在改动 UI、文档、演示、favicon、PWA、Tauri/App 图标、启动页、对话页思考态之前，先读本文件。
> 资产根：`brand/`。本文件是智能体使用的唯一权威；人读说明见 [`brand/README.md`](brand/README.md)。

## 1. 先选对文件

| 场景 | 用这个 | 备注 |
|---|---|---|
| 浅底页头 / 文档封面 | `brand/logo/svg/marguerite-logo-horizontal-light.svg` | 品牌蓝花瓣 + 墨色字标 |
| 深底页头 / 启动页 | `brand/logo/svg/marguerite-logo-horizontal-dark.svg` | 反白花瓣 + 反白字标 |
| 方形 / 竖版版位 | `brand/logo/svg/marguerite-logo-stacked-light.svg` 或 `-dark.svg` | 上下构图 |
| 头像 / 只有图形（浅底） | `brand/logo/svg/marguerite-mark.svg` | 透明底 |
| 头像 / 只有图形（深底） | `brand/logo/svg/marguerite-mark-dark.svg` | 透明底 |
| 浅底单色 / 烫印 | `brand/logo/svg/marguerite-logo-horizontal-mono.svg` | 只有墨色 |
| 深底单色 / 反白 | `brand/logo/svg/marguerite-logo-horizontal-reverse.svg` | 只有 Petal 色 |
| 只要字标 | `brand/logo/svg/marguerite-wordmark-light.svg` / `-dark.svg` | 已转曲 |
| 浏览器标签 | `brand/web/favicon.ico`、`brand/web/favicon.svg` | 16/24/32/48/64 |
| PWA / 主屏 | `brand/web/icon-192.png`、`icon-512.png`、`icon-maskable-512.png`、`site.webmanifest` | 不透明方形 |
| Tauri 桌面端 | `brand/desktop/icon.ico`、`icon.icns`、`icon.png`、`32x32.png`、`128x128.png`、`128x128@2x.png` | 5 个标准名 |
| Android | `brand/app/android/` | adaptive + legacy + round |
| iOS | `brand/app/ios/` | 18 张 + `Contents.json` |
| 动态大标 | `brand/quantum/` 的 `large` 预设 | 320–1024px |
| 动态预览 / 静态帧 | `brand/quantum/preview/quantum-large-loop.gif`、`brand/quantum/png/` | GIF 360×360 / PNG 四档 |
| 对话页思考态 | `brand/quantum/` 的 `micro` 预设 | 16–18px |

**禁止混用旧资产**：`webui/public/marguerite-mark.svg` 与 `webui/public/brand/logo-mark.png` 是旧标，新 UI 一律使用 `brand/` 下的文件；不要在同一屏混用两套标志。

## 2. 不可违反的规则

1. **不重绘、不改色、不拉伸。** 只能整体缩放 SVG；不要旋转、倾斜、挤压字标，不要重排花瓣，不要把核改成圆形。
2. **橙色只做 strike。** `#F56600` 面积 ≤ 4%；只允许出现在花心、字标 i 点、动作/焦点/运行脉冲。不要给花瓣整体染橙，不要加橙色描边或外发光。
3. **不添加效果。** 静态标志不要投影、渐变、3D、描边、玻璃拟态；不要放进另一枚圆角底板里（App 图标本身除外）。
4. **底色对应版本。** 浅底用 `light`，深底用 `dark`/`reverse`；不要把深色字标放在深底上。
5. **安全空间与最小尺寸。** 四周至少留 1/4 标高；独立标 ≥16px（仅限 16px 光学版），横向组合 ≥240px 宽。
6. **字标已转曲。** 不要用 Space Grotesk 现场排版替代字标 SVG；不要改 “i” 点的颜色或去掉它。
7. **平台图标走专用文件。** 不要拿 `logo.png` 去生成 favicon/ICO/ICNS；用 `web/` 与 `desktop/` 里已经过帧校验的文件。

## 3. 动态量子标（Gaussian Quantum Mark）

资产：`brand/quantum/quantum-mark.js`（框架无关）、`QuantumMarguerite.vue`（Vue3 包装）、`index.html`（演示）、`png/`（静态帧）。

| 预设 | 默认尺寸 | 用途 | 粒子密度 |
|---|---|---|---|
| `large` | 480px | 启动页、官网英雄区、空状态 | 高，可读六瓣 + 六边形核 |
| `medium` | 160px | 面板头图、Onboarding | 中 |
| `small` | 48px | 侧栏、头像、卡片角标 | 低，保留轮廓 |
| `micro` | 18px | **桌面端对话页思考态** | 极低，六点呼吸 + 橙色脉冲 |

**接入（Vue3）**

```powershell
Copy-Item brand\quantum\quantum-mark.js, brand\quantum\QuantumMarguerite.vue `
          webui\src\components\ -Force
```

```vue
<script setup>
import QuantumMarguerite from '@/components/QuantumMarguerite.vue'
</script>

<template>
  <QuantumMarguerite preset="micro" theme="dark" label="Marguerite 正在思考" />
</template>
```

**接入（原生 HTML）**

```html
<script src="./brand/quantum/quantum-mark.js"></script>
<quantum-marguerite preset="micro" theme="dark" label="Marguerite 正在思考"></quantum-marguerite>
```

**使用约束**

- `micro` 只放在消息行/思考行内，尺寸 16–18px；不要把它放大当主标，也不要在同一列表里放十几个动画实例。
- 一个视图最多一个 `large`；`medium`/`small` 可多个，但每个实例独立 RAF，列表滚动时靠 `IntersectionObserver` 自动暂停。
- 主题必须与底色匹配：深底 `theme="dark"`，浅底 `theme="light"`；不要用 CSS filter 反色。
- 必须传 `label`（如 “Marguerite 正在思考”）。若旁边已有可见的 “正在思考” 文案，给标志加 `aria-hidden="true"` 避免重复播报。
- 必须尊重 `prefers-reduced-motion`：组件会自动停在坍缩帧；不要用 JS 强制恢复动画。
- 静态场景（PPT/截图/邮件）用 `brand/quantum/png/` 的 PNG，不要截动画中间帧。
- 不要改粒子颜色、花瓣数量、核形状；不要加彩虹、体积光、景深、粒子拖尾到画面外。

## 4. 目录与再生成

- 矢量母版：`brand/logo/svg/`（15 个）；位图只是导出，不替代 SVG。
- 规范图：`brand/spec/brand-sheet.png`（1600×1200）；色板 `brand/spec/palette.json`；令牌 `brand/web/marguerite-tokens.css`。
- 改标志先改 `brand/tools/` 的参数化母版，再跑：
  ```powershell
  cd brand
  python tools\build_kit.py
  python tools\make_assets.py
  python tools\verify_kit.py
  python tools\verify_quantum.py
  node quantum\render_quantum.cjs
  ```
  禁止手改 PNG/ICO/ICNS 作为最终交付。

## 5. 交付前自检

- [ ] 选的版本与底色匹配（light/dark/mono/reverse）
- [ ] 没有改色、旋转、拉伸、加效果
- [ ] 独立标 ≥16px，横向组合 ≥240px，四周留 1/4 标高
- [ ] favicon / ICO / ICNS / Android / iOS 来自 `brand/web`、`brand/desktop`、`brand/app`
- [ ] 动态标 preset 与场景匹配；`micro` 只用于思考态
- [ ] `label` / `aria-hidden` 正确；reduced-motion 有静态回退
- [ ] 在真实尺寸（尤其 16/18px）截图目检，而不是只看 1024 大图
