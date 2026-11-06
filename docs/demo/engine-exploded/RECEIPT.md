# 交付回执

## 结论

本轮仍按 **2 成员顺序工作**，不是 4 成员团队：

1. Marguerite 本地 `qwen3:4b` coder / agent loop 修改页面源码并运行既有构建脚本。
2. 独立浏览器/测量成员（执行会话，非模型子代理）执行真实 Chromium 测量、截图与文档整理。

**两个指定视觉缺陷均已通过独立复验：** 五档拆解在 1440×900 与 390×844 全部 `bounds.inside=true`，移动 HUD 交叠面积从 1451.0390625px² 降为 0。`INDEPENDENT_VERIFY_EXIT=0`，`CAPTURE_FINAL_EXIT=0`。

执行会话没有手写或修改 `index.html`、`src/`、`tools/` 的页面实现；这些改动只归 Marguerite 本体工具产出。

## 本轮 run 与通道

| 项 | 实际值 |
|---|---|
| runId | `turn-b37b4681-e43b-40dd-bfc3-cd3ca48231ee` |
| sessionKey | `engine-exploded-20261104-visual-fix` |
| 回合终态 | 补丁落盘且独立验收 exit 0 后主动中止，`reason=aborted`；不采用模型自述作为完成证据 |
| 模型 | 本机 Ollama `qwen3:4b` |
| 推理地址 | `http://127.0.0.1:11434/v1/chat/completions` |
| provider 读超时 | 900 秒，仅隔离配置 |
| 页面修改证据 | 两个 `artifact.updated` 事件分别对应 `src/engine-render.js`、`src/styles.css` |
| 构建 | 既有 `python build.py` 重建入口；最终文件与两个源文件的内存重建结果一致 |
| 审批 | 本轮驱动没有记录审批 ID，不编造审批回执 |
| 禁止项 | 未运行 `verify.sh --clean --all`，未改 `core/src`、`webui/src` |

## 本体修改的页面文件

- `src/engine-render.js`：`cam.zoom = 1 / ...` 改为 `cam.zoom = 0.96 / (1 + 1.85 * st.explode)`，为 0% 的真实几何保留安全边距；没有利用 CSS 裁剪或修改 bounds 断言。
- `src/styles.css`：移动媒体块内新增 `.stage__mode{top:34px;left:44px;right:auto;text-align:left;font-size:9px}`，将第二个 HUD 文本移到第一行下方，两个文本均保留。
- `index.html`：由既有构建脚本重新生成，包含上述两处补丁。

## 修复前后几何证据

### 桌面 0% 与五档

修复前完整独立验收 exit 1，桌面 0% 曾测得 `x1=892 / w=888 / inside=false`。修复后五档原始 bounds 全部 true；两个视口的完整 JSON 见 `MEASURE.md` 和 `E:\agent-work\engine-exploded\independent-measure.json`。

### 移动 HUD

- 元素：`.stage__tag` 与 `.stage__mode`。
- 修复前：横向交集 107.484375px、纵向交集 13.5px，面积 **1451.0390625px²**。
- 修复后：横向交集 187.984375px、纵向交集 0px，面积 **0px²**。
- 修复后 tag 底边 148.5、mode 顶边 153，垂直净间距 4.5px。

## 独立验收摘要

工具：Playwright 1.60.0，headless Chromium 148.0.7778.96；直接打开 file URL。

- 首帧：571ms（1440）、78ms（390）。
- 交互 FPS：58.4（146/2501ms）、60.1（151/2511ms）；rAF 采样，非 GPU profiler。
- 外部请求 0、页面错误 0、控制台错误 0、390 横向溢出 0。
- 每个视口各走查 60 次 Tab。
- 双向点选、参数/折线图、三个工况段、播放头、Enter、方向键、reduced-motion、WebGL 静态降级均通过。
- 截图：桌面 1440×900，移动 390×844；`CAPTURE_FINAL_EXIT=0`。

## 文件来源

| 文件 | 来源 |
|---|---|
| `index.html`、`src/engine-render.js`、`src/styles.css` | **Marguerite 本体产出** |
| `shots/desktop-1440.png`、`shots/mobile-390.png` | **执行会话用真实浏览器测量得出** |
| `MEASURE.md` | **执行会话依据真实测量 JSON 整理** |
| `RECEIPT.md` | **执行会话依据 run 与验收证据整理** |
| `EMBED.md` | **执行会话编写的嵌入说明，非页面源码** |

`EMBED.md` 已明确：**当前是 Canvas2D 伪 3D，不是 WebGL 真 3D**；无 WebGL 时自动显示内置静态拼接图，低性能设备可用 `?degrade=1` 或顶栏按钮强制降级。

## 边界

- 本轮只覆盖本机 Chromium；未覆盖 Firefox、Safari、移动真机及官网嵌入集成页。
- 未修改 `website/`、未新增导航、未上线、未提交 commit。
- 既有 `output.html` 骨架和 `document.docx` 不属于本交付。
