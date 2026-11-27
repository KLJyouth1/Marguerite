# Marguerite — Brand / Logo / Icon Kit

> v1.1 · 2026-11 · 官网 / 桌面端（Tauri）/ App（Android · iOS）/ 动态量子标
> 智能体入口：[`../LOGO.md`](../LOGO.md)

## 1. 设计概念

**一朵花，六个智能体。**

Marguerite 是雏菊。标志由六片等距花瓣与一个六边形引擎核构成：

- **六瓣** —— 六通道状态语言，也是被网关调度的六个 agent 方向；花瓣之间保留负形间隙，不描边、不粘连。
- **六边形核** —— 双引擎 / 网关。圆角六边形与六瓣同构。
- **#F56600** —— 品牌里的 “the strike”，只用于动作、焦点、运行脉冲。它在标志里是花心，在字标里是 “i” 的点，面积永远很小。
- **字标** —— Space Grotesk 500，字距 +0.04em，已转曲；除橙色 i 点外不再加任何颜色。

静态标志不使用渐变、投影、发光或描边。深底用反白版，浅底用品牌蓝版；单色场景用 mono。

**动态量子标**把同一套几何拆成高斯分布的粒子云：大尺寸可看清六瓣与六边形核，极小尺寸退化为“六点呼吸 + 橙色脉冲”，专门用于桌面端对话页的思考态。粒子不会改变标志结构，只在“云 → 坍缩 → 云”的循环里呼吸。

## 2. 目录

```
brand/
├─ README.md                本文件（人读）
├─ logo/
│  ├─ svg/                  15 个矢量：横向 / 竖版、浅 / 深 / 反白 / 单色、独立标、字标
│  └─ png/                  透明 PNG（2400 / 1200 / 600 / 1024 …）
├─ web/                     favicon、apple-touch、PWA、manifest、head 片段、tokens
├─ desktop/                 Tauri icon.ico / icon.icns / PNG / Square logos
├─ app/
│  ├─ android/              adaptive foreground / background / monochrome + 传统图标
│  └─ ios/                  AppIcon 18 尺寸 + Contents.json
├─ source/                  1024 母版（圆角 / 方形 / 圆形 / 前景 / 单色 / 独立标）
├─ spec/                    1600×1200 品牌规范图 + 可编辑 HTML + palette.json + 字体
├─ quantum/                 高斯量子粒子动态标（Canvas / 自定义元素 / Vue 包装 / 四档预览）
└─ tools/                   可复现的矢量生成、栅格化与校验脚本
```

**选文件的最短路径：**

| 场景 | 用这个 |
|---|---|
| 浅色网页页头 | `logo/svg/marguerite-logo-horizontal-light.svg` |
| 深色网页 / 启动页 | `logo/svg/marguerite-logo-horizontal-dark.svg` |
| 方形 / 竖版版位 | `logo/svg/marguerite-logo-stacked-light.svg` 或 `-dark.svg` |
| 头像 / 只有图形 | `logo/svg/marguerite-mark.svg`（浅底）或 `-dark.svg`（深底） |
| 单色印刷 / 烫印 | `logo/svg/marguerite-logo-horizontal-mono.svg` |
| 浏览器标签 | `web/favicon.ico`（多尺寸，16px 为实心花瓣光学版） |
| 桌面安装包 | `desktop/icon.ico`、`desktop/icon.icns`、`desktop/icon.png` |
| 启动 / 官网英雄区 | `quantum/quantum-mark.js` 的 `large` 预设，或 `quantum/png/quantum-large-dark-1024.png` |
| 对话页思考态 | `quantum/quantum-mark.js` 的 `micro` 预设（16–18px） |

## 3. 接入项目

### 3.1 官网（Vue3 / webui）

把 Web 资产复制到 `webui/public/`：

```powershell
Copy-Item brand\web\favicon.ico, `
          brand\web\favicon.svg, `
          brand\web\favicon-16.png, `
          brand\web\favicon-24.png, `
          brand\web\favicon-32.png, `
          brand\web\favicon-48.png, `
          brand\web\apple-touch-icon-180.png, `
          brand\web\icon-192.png, `
          brand\web\icon-512.png, `
          brand\web\icon-maskable-512.png, `
          brand\web\site.webmanifest `
          -Destination webui\public\
Copy-Item brand\web\marguerite-tokens.css webui\src\assets\
```

`webui/index.html` 里当前只有一行：

```html
<link rel="icon" type="image/svg+xml" href="./marguerite-mark.svg" />
```

替换为 `web/head-snippet.html` 的内容（相对路径，适配 `/control/` 基址）：

```html
<link rel="icon" href="./favicon.ico" sizes="any">
<link rel="icon" type="image/svg+xml" href="./favicon.svg">
<link rel="apple-touch-icon" href="./apple-touch-icon-180.png">
<link rel="manifest" href="./site.webmanifest">
<meta name="theme-color" content="#0B0E14">
```

其余防闪烁脚本、boot 容器保持原样，不要动注释里的挂载标记。

### 3.2 桌面端（Tauri）

Tauri 配置当前只声明这 5 个文件：

```json
"icons/32x32.png", "icons/128x128.png", "icons/128x128@2x.png",
"icons/icon.icns", "icons/icon.ico"
```

覆盖 `gui/src-tauri/icons/` 即可（建议先备份原 Tauri 默认图标）：

```powershell
Copy-Item brand\desktop\32x32.png, `
          brand\desktop\128x128.png, `
          brand\desktop\128x128@2x.png, `
          brand\desktop\icon.icns, `
          brand\desktop\icon.ico, `
          brand\desktop\icon.png `
          -Destination gui\src-tauri\icons\
```

Windows Store / MSIX 再补 `desktop/Square*Logo.png` 与 `desktop/StoreLogo.png`。`icon.ico` 内含 16 / 24 / 32 / 48 / 64 / 128 / 256 七个帧，16px 使用实心花瓣光学版，不会退化成白团。

### 3.3 App

**Android**（先 `tauri android init` 生成 `gen/android`）：

```powershell
Copy-Item brand\app\android\* `
          gui\src-tauri\gen\android\app\src\main\res\ -Recurse -Force
```

`mipmap-anydpi-v26/ic_launcher.xml` 已引用 `@color/ic_launcher_background`（#0B0E14）、`@mipmap/ic_launcher_foreground` 与 `@mipmap/ic_launcher_monochrome`；前景按 66% 安全区生成。

**iOS**（`gen/apple` 生成后）：

```powershell
Copy-Item brand\app\ios\* `
          gui\src-tauri\gen\apple\Assets.xcassets\AppIcon.appiconset\ -Force
```

iOS 图标全部为不透明方形（RGB，无 alpha），由系统自行裁圆角；`Contents.json` 已按 iPhone / iPad / App Store 18 个槽位配好。

### 3.4 动态量子标

把两个文件复制到 webui 的组件目录：

```powershell
Copy-Item brand\quantum\quantum-mark.js, brand\quantum\QuantumMarguerite.vue `
          webui\src\components\ -Force
```

Vue：

```vue
<script setup>
import QuantumMarguerite from '@/components/QuantumMarguerite.vue'
</script>

<template>
  <!-- 思考态：16–18px -->
  <QuantumMarguerite preset="micro" theme="dark" label="Marguerite 正在思考" />
</template>
```

原生 HTML：

```html
<script src="./brand/quantum/quantum-mark.js"></script>
<quantum-marguerite preset="large" theme="dark" label="Marguerite"></quantum-marguerite>
```

自定义元素默认尺寸：`large 480` / `medium 160` / `small 48` / `micro 18`；用 CSS `width/height` 覆盖。`theme` 支持 `dark` / `light`；`paused` 暂停；`prefers-reduced-motion` 下自动停在坍缩帧（静态标志）。不可见时自动停止 RAF。静态帧在 `quantum/png/`，深色循环预览在 `quantum/preview/quantum-large-loop.gif`（360×360，72 帧，12fps）。

## 4. 品牌规则

| 规则 | 要求 |
|---|---|
| 安全空间 | 标志四周至少留 **1/4 标高**；不要贴边、不要压字 |
| 最小尺寸 | 独立标 **16 px**（仅限实心花瓣光学版）；横向组合 **240 px 宽**（屏幕）/ 28 mm（印刷） |
| 浅底 | 品牌蓝花瓣 + 墨色字标；独立标用 `marguerite-mark.svg` |
| 深底 | 反白花瓣 + 反白字标；独立标用 `marguerite-mark-dark.svg` 或 `-reverse.svg` |
| 单色 | 只用 `-mono`（浅底）或 `-reverse`（深底），不临时改色 |
| 橙色 | #F56600 面积 ≤ 4%；不把花瓣整体染橙、不加橙色描边或发光 |
| 禁止 | 旋转、倾斜、拉伸字标、重排花瓣、加投影 / 渐变 / 3D / 描边、把标放进另一枚圆角底板 |

**小尺寸光学版：** 16px 使用花瓣相互融合的实心剪影（避免 16×16 网格上花瓣消失）；24–32px 使用加粗花瓣 + 放大花心；48px 起使用标准版。三档都从同一几何母版派生，不改变标志结构。

**动态标的边界：** 粒子只能作为同一几何的“概率云”呈现；不得改花瓣数量、把核改成圆形、让橙色扩散到花瓣、用彩虹色或 3D 体积光。大尺寸坍缩时仍要能认出六瓣 + 六边形核。

## 5. 色板与令牌

| 名称 | Hex | 用途 |
|---|---|---|
| Ink | `#0B0E14` | 主底色、深色字标 |
| Paper | `#F7F7F8` | 浅色底 |
| Petal | `#E9F0FF` | 反白花瓣、深底文字 |
| Brand Blue | `#1A56DB` | 浅底花瓣、品牌主蓝 |
| Blue / Dark UI | `#60A5FA` | 深色界面的蓝色强调 |
| The Strike | `#F56600` | 花心、i 点、动作 / 焦点，≤4% |

```css
:root{
  --mq-ink:#0B0E14;
  --mq-paper:#F7F7F8;
  --mq-petal:#E9F0FF;
  --mq-blue:#1A56DB;
  --mq-blue-bright:#60A5FA;
  --mq-strike:#F56600;
}
```

完整令牌见 `web/marguerite-tokens.css`，机器可读色板见 `spec/palette.json`。

## 6. 重新生成

依赖：Python 3（Pillow / fontTools / brotli / uharfbuzz）+ Node（Playwright）+ 仓库内 `webui/node_modules`。

```powershell
cd brand
python tools\build_kit.py        # SVG 母版 + 全部 PNG（Playwright 逐尺寸栅格化）
python tools\make_assets.py      # ICO / ICNS / Android / iOS / manifest
python tools\verify_kit.py       # 尺寸 / 透明通道 / 容器帧 / SVG 断言（208 项）
python tools\verify_quantum.py   # 四档 PNG / GIF / 预览 / API 断言（53 项）
$env:NODE_PATH = "D:\Downloads\Marguerite\webui\node_modules"
node tools\render_page.cjs spec\brand-sheet.html spec\brand-sheet.png 1600 1200
node quantum\render_quantum.cjs  # 四档 PNG + 72 帧 GIF + 演示截图
```

脚本按本机路径引用 Playwright（`E:\caches\ms-playwright\...`）与 `webui\node_modules`；换机时改 `tools\build_kit.py` 顶部常量即可。`verify_kit.py` 只读，不写文件。

字标来自仓库内 `webui/src/assets/fonts/space-grotesk-500.woff2`，经 HarfBuzz 排字并转曲，不依赖运行环境字体。

## 7. 说明

- 所有标志与图标均为矢量母版派生；PNG 只是指定尺寸的栅格导出，不替代 SVG。
- 字标已转曲，交付文件不含活字；`spec/brand-sheet.html` 为可编辑规范页，引用同目录 `fonts/`（Space Grotesk / IBM Plex，SIL Open Font License 1.1，上游 Google Fonts / IBM）。
- 几何与配色以本仓库既有品牌基因为准：Ink `#0B0E14`、品牌蓝 `#1A56DB`、strike `#F56600`、Space Grotesk 字标。
- 本套资产不构成商标注册检索或注册保证；正式商用前请按需做商标查询。
