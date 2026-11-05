# 真实浏览器测量

## 结论

**本轮完整独立验收通过：`failures=[]`，`INDEPENDENT_VERIFY_EXIT=0`。** 1440×900 与 390×844 的 0/25/50/75/100% 五档拆解均为真实几何 `bounds.inside=true`；移动 HUD 两个指定元素的交叠面积为 0。未通过新增/修改 overflow 或测量 API 掩盖出画；bounds 直接来自几何计算。

## 可复现条件

- 测量窗口：2026-11-04 06:40:18.157Z 至 06:40:36.598Z（UTC）。
- 工具：Playwright **1.60.0**，headless Chromium **148.0.7778.96**。
- 入口：`file:///D:/Downloads/Marguerite/docs/demo/engine-exploded/index.html`。
- 视口：1440×900、390×844；deviceScaleFactor=1。
- 次数：每个视口各新开一个 context；每档拆解在各视口各测 1 次；FPS 各测 1 次；Tab 各走查 60 次。
- FPS 是交互期间 **rAF 采样，非 GPU profiler**：33ms 间隔改变拆解滑块和工况键，连续约 2500ms 统计 rAF。

## 核心数字

| 指标 | 1440×900 | 390×844 |
|---|---:|---:|
| 首帧 | 571 ms | 78 ms |
| 首帧部件数 | 23 | 23 |
| 交互 FPS | 58.4 | 60.1 |
| 帧数 / 采样时长 | 146 / 2501 ms | 151 / 2511 ms |
| 外部 HTTP(S) 请求 | 0 | 0 |
| 页面错误 / 控制台错误 | 0 / 0 | 0 / 0 |
| 横向溢出 | 0 px | 0 px |
| Tab 键盘走查 | 60 步 | 60 步 |
| 方向键调滑块 | 0 → 1 | 0 → 1 |

## 五档真实几何原始结果

以下是 `window.__ENGINE_EXPLODED__.bounds()` 的原始读数，不是裁剪后可见框：

```json
[
  {"viewport":"desktop","explode":0,"bounds":{"x0":201,"y0":176,"x1":879,"y1":467,"w":888,"h":700,"inside":true}},
  {"viewport":"desktop","explode":25,"bounds":{"x0":260,"y0":213,"x1":831,"y1":434,"w":888,"h":700,"inside":true}},
  {"viewport":"desktop","explode":50,"bounds":{"x0":286,"y0":231,"x1":812,"y1":423,"w":888,"h":700,"inside":true}},
  {"viewport":"desktop","explode":75,"bounds":{"x0":302,"y0":241,"x1":810,"y1":417,"w":888,"h":700,"inside":true}},
  {"viewport":"desktop","explode":100,"bounds":{"x0":314,"y0":246,"x1":816,"y1":413,"w":888,"h":700,"inside":true}},
  {"viewport":"mobile","explode":0,"bounds":{"x0":83,"y0":247,"x1":376,"y1":373,"w":390,"h":642,"inside":true}},
  {"viewport":"mobile","explode":25,"bounds":{"x0":111,"y0":262,"x1":357,"y1":358,"w":390,"h":642,"inside":true}},
  {"viewport":"mobile","explode":50,"bounds":{"x0":124,"y0":270,"x1":352,"y1":353,"w":390,"h":642,"inside":true}},
  {"viewport":"mobile","explode":75,"bounds":{"x0":132,"y0":274,"x1":352,"y1":351,"w":390,"h":642,"inside":true}},
  {"viewport":"mobile","explode":100,"bounds":{"x0":137,"y0":276,"x1":356,"y1":349,"w":390,"h":642,"inside":true}}
]
```

100% 主级段 gap：`fan→comp=0.273`、`comb→turb=1.003`、`turb→exh=0.84`，均不重叠。

## HUD 修复前后实测

测量对象：`.stage__tag`（TURBO-9X / EXPLODED ASSEMBLY）与 `.stage__mode`（PROG. PRIMITIVES / ALL VALUES = DEMO）。矩形均来自 `getBoundingClientRect()`；交叠面积为 `max(0, 横向交集) × max(0, 纵向交集)`。

| 状态 | 元素 | x / y | width / height | right / bottom |
|---|---|---:|---:|---:|
| 修复前 | `.stage__tag` | 44 / 135 | 187.984375 / 13.5 | 231.984375 / 148.5 |
| 修复前 | `.stage__mode` | 124.5 / 135 | 219.5 / 30 | 344 / 165 |
| 修复后 | `.stage__tag` | 44 / 135 | 187.984375 / 13.5 | 231.984375 / 148.5 |
| 修复后 | `.stage__mode` | 44 / 153 | 197.5625 / 27 | 241.5625 / 180 |

- 修复前：横向交集 107.484375px，纵向交集 13.5px，**面积 1451.0390625px²**。
- 修复后：横向交集 187.984375px，纵向交集 0px，**面积 0px²**。
- 修复后 `.stage__tag` 底边 148.5，`.stage__mode` 顶边 153，垂直净间距 4.5px；两段文字均保留。
- 修复后字号/行高：tag 为 9px/13.5px，mode 为 9px/13.5px。

## 交互与降级

- 左栏与中央画布双向点选、右侧参数与折线图切换通过。
- 三个工况段均真实拖动并改变 N1；播放头可拖。
- Enter 切换部件，方向键调整滑块；桌面 Tab 走查覆盖拆解滑块与播放头。
- WebGL 禁用且 `?degrade=1`：静态拼接图和“当前设备不支持 3D，已降级为静态视图”均可见，外部图片请求 0。
- `prefers-reduced-motion: reduce`：自动播放禁用，手动拆解仍可用。

## 截图

独立截图使用 `offline:true` context、62% 拆解、150ms 等待、非 fullPage 截图，并读取 PNG 头验证尺寸：

| 文件 | PNG 实际尺寸 | 字节 | 外部请求 / 页面错误 | 横向溢出 |
|---|---:|---:|---:|---:|
| `shots/desktop-1440.png` | 1440×900 | 632849 | 0 / 0 | 0 |
| `shots/mobile-390.png` | 390×844 | 196919 | 0 / 0 | 0 |

## 命令、退出码与原始输出

```bash
node E:\agent-work\engine-exploded\verify.cjs > E:\agent-work\engine-exploded\independent-verify-final.log 2>&1
# INDEPENDENT_VERIFY_EXIT=0

node E:\agent-work\engine-exploded\hud-geometry.cjs > E:\agent-work\engine-exploded\hud-after.log 2>&1
# HUD_GEOMETRY_EXIT=0

node E:\agent-work\engine-exploded\capture-final.cjs > E:\agent-work\engine-exploded\capture-final.log 2>&1
# CAPTURE_FINAL_EXIT=0
```

`independent-verify-final.log` 原文（UTF-8 BOM 除外）：

```json
{"outPath":"E:\\agent-work\\engine-exploded\\independent-measure.json","failures":[],"desktopFps":{"frames":146,"ms":2501,"fps":58.4},"mobileFps":{"frames":151,"ms":2511,"fps":60.1},"desktopFirstFrameMs":571,"mobileFirstFrameMs":78,"mobileOverflow":{"docScrollW":390,"docClientW":390,"bodyScrollW":390,"innerW":390,"overflow":0},"mobileHudOverlap":{"width":187.984375,"height":0,"area":0},"desktopExternalRequests":0,"mobileExternalRequests":0,"pageErrors":0}
```

完整逐动作记录：`E:\agent-work\engine-exploded\independent-measure.json`。  
修复前 HUD 证据：`E:\agent-work\engine-exploded\hud-before.json`。  
修复后 HUD 证据：`E:\agent-work\engine-exploded\hud-after.json`。  
截图证据：`E:\agent-work\engine-exploded\final-captures.json`。

## 渲染与覆盖边界

**当前是 Canvas2D 伪 3D，不是 WebGL 真 3D。** 无 WebGL 或强制 `?degrade=1` 时使用内置静态拼接图；本轮只覆盖本机 Chromium，未覆盖 Firefox、Safari、移动真机和官网嵌入集成页。
