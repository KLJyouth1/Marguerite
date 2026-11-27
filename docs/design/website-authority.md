# Marguerite 对外官网 · 外观与移动开屏权威门禁

## 当前状态：原稿已恢复，新门禁暂时摘除（2026-11-03）

- `website/` 已按 `HEAD:526c0a7463fa42ea0f116a48577ef66a3aadf551` 的 Git 对象逐字节恢复。`_verify.cjs`、`index.en.html`、`index.html`、`main.js`、`styles.css` 的恢复后 SHA256 均与 HEAD 完全一致；本轮新增的 `evidence-chat.png` / `evidence-session.png` 已移除，`git status --porcelain -- website/` 为空。证据：[`original-restore-hashes.json`](assets/website/original-restore-hashes.json)。
- 原启动界面与视频不是重画：1440 与 390 的 splash / hero 均为 1600×900，`readyState=4`，`muted=true`、`playsInline=true`，播放时间持续推进。证据：[`original-restored-1440.png`](assets/website/original-restored-1440.png)、[`original-restored-390.png`](assets/website/original-restored-390.png)、[`original-video-probe.json`](assets/website/original-video-probe.json)。
- 对恢复后原稿运行 `python scripts/check-website-authority.py --json docs/design/assets/website/original-baseline.json`，真实结果为 **exit 1 / 407 项失败**。失败项原样保存在 [`original-baseline.json`](assets/website/original-baseline.json)，这是后续改进清单，不是“原稿已经通过”的证明。

### 摘除原因

新门禁是针对上一轮替代设计编写的，原稿在结构、字阶、动效、素材登记、视频预载与移动退出机制上均不满足它。用户已明确要求**先恢复原开屏与视频，再只在原稿上修移动技术问题**，因此不能为了变绿而改原稿，也不能让新门禁继续阻断默认发布链。

### 摘除范围与退出码

- 已从 `verify.sh --all` 移除 `check_website_authority` 调用，全量调度数恢复为 **34**；可选 `--website` 模式保留，供原稿基线与后续改进复跑。
- 已从 CI 移除 `Website authority evidence` 与 `Website authority negative fixtures` 两步。
- 摘除前 `verify.sh --website`：**exit 1**，见 [`original-verify-before-detach.log`](assets/website/original-verify-before-detach.log)。 <!-- gitignored-ok -->
- 摘除后 `verify.sh --website`：**仍为 exit 1**，因为它现在忠实记录原稿未达标，而不是把失败吞成跳过；见 [`original-verify-after-detach.log`](assets/website/original-verify-after-detach.log)。变化的是“默认步骤和 CI 不再强制执行”，不是原稿成绩。 <!-- gitignored-ok -->

### 重新接线条件

只有后续改进**在原开屏与视频视觉保留的前提下落地**，并且以下证据全部新鲜取得后，才允许把同一函数接回 `--all` 与 CI：

1. `python scripts/check-website-authority.py --require-evidence` exit 0，且 `--self-test` exit 0；
2. 390×844 触摸与 4x CPU 实测证明不锁滚动、可退出、视频正常播放，目标视口与离线探针全部落盘；
3. 拔掉 `playsinline`、加回 `overflow:hidden` 两个真实负例均通过 `verify.sh --website` 得到 exit 1，恢复后 exit 0；
4. 恢复 `website/` 与证据的变更经逐项复核，未用重设计替代原稿。

## 第二步：只改移动行为（2026-11-03 实测）

### 原稿症状先取证，未把不存在的 bug 当理由

- 原稿在 390×844 / 4x CPU 下，`touchmove` 的 `defaultPrevented` **全部为 false**，视频 `playsInline=true`、未进入全屏，`scrollTop` 已能从 0 变为 480。故没有修改 `overflow`，也没有虚构“原稿完全不能滚动”或“浏览器强制弹出播放器”。原证据：[`original-mobile-behavior.json`](assets/website/original-mobile-behavior.json)。
- 同一手势后原 splash 仍为 `pointer-events:auto` 且不退出，这是实际存在的交互问题。另一个实测问题是模拟 `visibilitychange(hidden)` 后 splash 仍继续播放：[`original-visibility-probe.json`](assets/website/original-visibility-probe.json)。

### 症状 → 修法 → 前后实测

| 症状 | 只改的行为 | 改后实测 |
|---|---|---|
| splash 接管命中、触摸后不退出 | 仅 ≤767px 设置 `pointer-events:none`，跳过按钮保留原样；`pointerdown/touchstart/wheel` 用被动监听走原关闭序列 | `firstFrame=3991.4ms`、`interactive=3994.4ms`、`firstTouchExit=4184.3ms`、`firstScroll=4324.1ms`；`scrollTop 0→480`，splash 退出；[`patched-early-touch-probe.json`](assets/website/patched-early-touch-probe.json) |
| splash 后台继续播放 | 为 splash 补 `visibilitychange` 与 IntersectionObserver，后台/离屏暂停；不碰 hero/band 原逻辑 | hidden 后 `paused=true`；没有改视频 audio 属性，因为原稿已静音内联播放且无全屏症状 |
| 移动端要等完整 13.416667s | metadata 后按真实 `duration / 3` 计算速率；逐帧在最后 300ms 触发淡出，Web Animations `onfinish` 移除；桌面分支不动 | `playbackRate=4.472222333333334`；正常 **3072.2ms**、reduced-motion **3007.0ms** 完成，均满足 3.0s±0.2s；退出后 `scrollTop 0→480`；[`mobile-3s-probe.json`](assets/website/mobile-3s-probe.json) |
| 桌面必须完全原样 | 桌面不进入移动速率/淡出分支，保留 HEAD 的 16s 兜底和 2.05s 原关闭序列 | `playbackRate=1`、`duration=13.416667`；`ended→splash done=2053.4ms`；[`desktop-full-playback-probe.json`](assets/website/desktop-full-playback-probe.json) |

### 像素零差异

比对使用原稿自带的同源 poster 作为静态首帧，避免解码调度把“媒体时间相同但呈现帧不同”误判为设计变化；动态播放与时长由上面的独立探针验证。全文档高度、`#pricing` 异步内容、可视图片与 reveal 入场都稳定后截图。

| 场景 | 视口 | `diffPixels` |
|---|---|---:|
| desktop splash / hero / band | 1440×1080 | **0 / 0 / 0** |
| mobile 正常首帧 | 390×844 | **0** |
| mobile reduced-motion 静态首帧 | 390×844 | **0** |

原始计算与图片：[`original-patched-pixel-diff.json`](assets/website/original-patched-pixel-diff.json)、[`desktop-comparison.png`](assets/website/desktop-comparison.png)、[`mobile-comparison.png`](assets/website/mobile-comparison.png)。桌面完整播放结束画面为 [`desktop-full-playback-ended.png`](assets/website/desktop-full-playback-ended.png)，移动 3 秒退出后画面为 [`mobile-3s-exited.png`](assets/website/mobile-3s-exited.png)。

### 门禁决定：继续保持摘除

现有 `check-website-authority.py` 含原创结构、字阶、渐变等外观条款，而原稿基线有 407 项不匹配。虽然本次已证明“桌面零差异 + 手机行为改善”，也不把这些外观条款重新接入 `--all` 或 CI，避免再次迫使视觉重做。

未来若单独接回，只应接**行为红线**：桌面 `playbackRate=1`、移动 3.0s±0.2s、禁止拦截 touch/wheel、原生 `scrollTop` 可变、可提前退出、后台暂停、上述像素零差异。原创结构签名、配色和字阶不作为本原稿的硬门禁。

以下文档其余部分是门禁设计与上一轮证据，**不代表当前恢复原稿已经满足这些条款**。

> 适用入口：`website/index.html`。这是仓库已有、由 `.github/workflows/pages.yml` 原样发布的独立静态官网，不是 `webui/src` 产品页面。
> 门禁：`scripts/check-website-authority.py`（纯标准库静态断言）+ `website/_verify.cjs`（真实 Chromium / Playwright 探针）。
> 原则：先证明可以失败，再允许页面通过；截图和原始输出落 `docs/design/assets/website/`。

## 0. 定位、叙事与三处原创结构签名

**定位一句话**：Marguerite 是在用户电脑上执行任务的桌面智能体；不只给答案，还留下可复跑、可回读、可被外部打假的证据，做不到的明确标“未做到”。

**视觉命题**：一张公开核验记录，而不是一张 SaaS 广告。暖白纸面、黑色铅字、单一检验红；无外部字体、无紫蓝渐变、无 AI 光斑、无图标功能墙。

1. **可反驳收据（`rebuttal-receipt`）**：首屏右侧不是产品卖点卡，而是一张同时印着实测值、失败档和来源的“收据”。常见官网首屏把数字当不可追问的装饰；这里把数字与反驳入口放在同一视觉单元，读者第一眼就能去核。
2. **审计台账证据墙（`evidence-ledger`）**：每个数字占一条横向审计行，依次是数值、准确口径、复跑命令/来源，失败结果与成功结果使用同一版式。它不是三卡片网格，也不是把功能图标换成数字图标。
3. **带缺口列的诚实矩阵（`honest-matrix`）**：对比区把“我们没做到”作为正式表格行，而不是藏进页脚 FAQ；第三方只比较产品形态，不做无同条件数据的跑分。常见竞品表只让自家一列全绿，这里的结构强制至少存在一行 `data-status="missing"`。

换配色不会满足上述规则：检查器同时核对 DOM 父子结构、证据行数量和“未做到”行。

## 1. 改版前开屏为什么会伤手机（基于改版前 HEAD 的真实代码）

可用 `git show HEAD:website/index.html` 等命令回读以下旧实现；这里不拿推测冒充根因。

| 机制 | 改版前位置 | 实际后果 |
|---|---|---|
| 正文从 HTML 初始态就带 `splash-lock`，CSS 对它设置 `overflow:hidden` | `website/index.html:31`；`website/styles.css:1491` | 首屏直接锁死原生纵向滚动，必须等 JS 解锁；JS 异常时会一直卡住 |
| 全屏 `role="dialog" aria-modal="true"` 固定层，`z-index:200` | `website/index.html:38`；`website/styles.css:1492-1494` | 视觉与输入都被模态层接管，触屏首先摸到的是开屏而不是正文 |
| 开屏使用 `preload="auto"` 视频并主动 `video.play()`；首屏另有自动播放背景视频 | 旧 `index.html:40,135`；旧 `main.js:950,1060` | 首屏同时承担媒体下载与解码；在不全遵从 `playsinline` 的旧 iOS/WebView 中存在进入原生播放器的兼容风险 |
| 开屏 `ended` 兜底为 16 秒，收尾还需 2.05 秒才 `remove()/unlock()` | 旧 `main.js:1028-1040,1055-1065` | 视频不触发 `ended` 时，最坏约 18.05 秒才解锁；跳过按钮也要 1 秒后才出现 |
| 备用视频预载策略自己记录了 16.7 MB + 6.7 MB 首屏下载风险 | 旧 `main.js:790-792,854-858` | 移动网络与 4x CPU 下，媒体下载、解码和主线程工作争抢首屏预算 |
| `visibilitychange` 只暂停 hero/band 视频，没有暂停 splash 视频 | 旧 `main.js:986-995` 与 `1008-1070` 是两个独立作用域 | 页面切后台时开屏媒体仍可能继续解码 |

**未发现、因此不误判的项**：旧滚动监听使用了 `passive:true`，未发现 `touchmove/wheel preventDefault`；`cine.js` 的 `preventDefault` 位于播放器按钮/键盘控制，不等同 scroll-jacking。旧实现的问题主要是**锁滚动 + 模态遮挡 + 自动媒体**，不是“所有动画都有罪”。

## 2. 静态门禁条文

默认命令：

```bash
python scripts/check-website-authority.py
```

最终证据命令：

```bash
python scripts/check-website-authority.py --require-evidence --json docs/design/assets/website/static-authority.json
bash scripts/verify.sh --website
```

| ID | 强制条款 | 失败定位 |
|---|---|---|
| `STRUCTURE_ORIGINAL` | 至少三处上述原创签名；证据台账 ≥3 行；诚实矩阵 ≥1 条“未做到” | HTML 元素起始行 |
| `HERO_NO_TEMPLATE` | hero 卡片 ≤1；唯一 h1；CSS 禁止线性/径向渐变与 AI 光斑式模板背景 | HTML/CSS 行 |
| `TYPE_SCALE` | 全站可归一字阶 ≤6；`body` 正文 ≥16px；不可解析字阶直接失败 | CSS 声明行 |
| `CONTRAST_AA` | 正文、次要文字、检验红、反色文字等实际 token 对全部 ≥4.5:1 | 颜色 token 行 |
| `MOTION_BUDGET` | `transition/animation` 每段 ≤400ms | CSS 时长行 |
| `LOCAL_ONLY` | script/img/stylesheet/video/poster/CSS url 不得引用第三方 CDN；普通文档外链不算依赖 | 资源元素行 |
| `JS_BUDGET` | 页面全部内联与外部 JS 合并 gzip ≤150 KiB | HTML 入口 |
| `RESPONSIVE_STATIC` | 正确 viewport；存在 760px 移动布局与低高度桌面壳布局；五档无横向滚动由运行时探针复核 | meta/CSS 行 |
| `KEYBOARD` | 有 `#main` skip link、`:focus-visible`、无正 tabindex；运行时再检查 Tab 与焦点 | HTML/CSS 行 |
| `REAL_ASSETS` | 产品图必须声明 `data-source="artifacts/…"` 与 `data-source-sha256`；本机比对原图，无 artifacts 的 CI 比对固定哈希；有 alt 与固定宽高 | img 行 |
| `IA_ORDER` | `hero → evidence → compare → participate → resources`；参与区留位且不得放假表单 | main/section 行 |
| `CLAIMS` | 禁“全网第一/业界领先”等无支撑话术；每条证据必须有口径/命令与来源 | HTML 行 |
| `VIDEO_INLINE` | 任何 video 必须 `muted + playsinline + poster + preload=none/metadata`；不得带音轨自动播放；当前实现优先 CSS，无 video | video 行 |
| `NO_SCROLL_LOCK` | body/html/intro 不得 `overflow[-y]:hidden` 或 `touch-action:none`；intro 必须 `pointer-events:none` 且非模态 | CSS/HTML 行 |
| `NATIVE_SCROLL` | 禁止 `preventDefault`、`scrollIntoView/scrollTo/scrollBy`；touchstart/wheel 监听必须 passive | JS 行 |
| `MOTION_FALLBACK` | reduced-motion、移动宽度、hardwareConcurrency/deviceMemory/save-data 均降级为静态首帧 | CSS/JS 行 |
| `VISIBILITY_PAUSE` | `visibilitychange` 配合 `.is-hidden` 暂停 CSS 动画；如以后引入媒体，同一路径必须 pause | CSS/JS 行 |
| `INTRO_EXIT` | 自动退出 ≤2000ms；pointer/touch/wheel/key/scroll 首次交互可退出；记录 firstFrame/interactive 时间点 | JS 行 |
| `MOBILE_PROBE` | 390/768/1024×550/1440/1920：无横向滚动、LCP ≤2.5s（4x CPU）、CLS ≤0.1、零控制台错误与遮挡；390×844 触摸滚动真实生效 | JSON 报告 |
| `OFFLINE_PROBE` | Playwright `context.setOffline(true)` 后请求全部为 `file:`；logo 与本地字体可用；开屏正常出现并退出；LCP/CLS/可交互仍达标 | 离线 JSON 与请求清单 |
| `EVIDENCE_FILES` | 五档截图、移动端开屏前后图、离线截图/请求清单与全部原始 JSON 存在且非空 | 缺失文件路径 |

## 3. 开屏保留什么、降级什么

- **桌面端**：保留品牌开屏，但改为 CSS“验证印章”序列：标志、核验线、退出三段，每段不超过 400ms；整层 `pointer-events:none`，不锁滚动、不抢焦点、不加载视频。
- **移动端 / 低端机 / Save-Data / reduced-motion**：保留同一品牌首帧与“证据先于承诺”文案，取消位移动画；不是直接删开屏。自动短驻留，第一次触摸、滚动或键盘输入立即退出。
- **页面隐藏与滚离**：`visibilitychange` 加 `.is-hidden` 暂停动画；滚动手势本身会退出开屏。后续任何 scroll-linked 动效只读取进度、写 transform，不写滚动位置。
- **无 JS**：开屏静态首帧不应成为永久遮挡；HTML 不添加锁定类，主体从初始态就可读、可滚动。

## 4. 六条移动规则的反例注入（证明不是摆设）

```bash
python scripts/check-website-authority.py --self-test
```

自测退出 0 表示“六个反例全部被抓住”；每个反例也可单独执行，正常门禁应退出 1：

| 移动规则 | 反例命令 | 必须命中的规则 |
|---|---|---|
| video 内联与预载 | `python scripts/check-website-authority.py --inject video-without-inline` | `VIDEO_INLINE` |
| 开屏不锁滚动 | `python scripts/check-website-authority.py --inject body-scroll-lock` | `NO_SCROLL_LOCK` |
| 原生滚动不被拦截 | `python scripts/check-website-authority.py --inject touchmove-prevent-default` | `NATIVE_SCROLL` |
| 低端机静态首帧 | `python scripts/check-website-authority.py --inject missing-low-end-fallback` | `MOTION_FALLBACK` |
| 390×844 真机时序与手势 | `python scripts/check-website-authority.py --inject mobile-probe-over-budget` | `MOBILE_PROBE` |
| 后台暂停 | `python scripts/check-website-authority.py --inject missing-visibility-pause` | `VISIBILITY_PAUSE` |

## 5. 真实浏览器验证与证据

```bash
node website/_verify.cjs
python scripts/check-website-authority.py --require-evidence
```

运行时使用本仓已有 `webui/node_modules/playwright`，不新增依赖：

- 390×844（`isMobile + hasTouch`）、768×1024、**1024×550**、1440×1000、**1920×1080**；全部 4x CPU throttle；记录 LCP、CLS、横向溢出、遮挡与控制台错误。
- 移动端通过 CDP `Input.dispatchTouchEvent` 发真实 touchstart → touchmove → touchend，读取 `document.scrollingElement.scrollTop` 前后差，不用 `window.scrollTo` 伪造。
- 保存 `mobile-hero-before.png` / `mobile-hero-after.png` 与 `mobile-hero-probe.json`。探针包含首帧、可交互、首次交互、首个真实滚动的时间点，以及 scrollTop 变化量。
- 保存五档 `website-*.png`、`runtime-authority.json`；离线另存 `offline-390.png`、`offline-authority.json`、`offline-requests.json`，再跑静态最终门禁。

### 新增两档实测（2026-11-03）

| 视口 | LCP | CLS | 横向滚动 | 遮挡 | 截图 |
|---|---:|---:|---|---|---|
| 1024×550 | 624ms | 0 | 无（scrollWidth=1024） | 0 处；低高度布局已压缩垂直间距，按钮与完整收据均在首屏内 | [`website-1024x550.png`](assets/website/website-1024x550.png) |
| 1920×1080 | 600ms | 0 | 无（scrollWidth=1920） | 0 处 | [`website-1920.png`](assets/website/website-1920.png) |

### 本次移动端开屏时序（2026-11-03 最新一次探针）

环境：Chromium、390×844、`isMobile + hasTouch`、4x CPU 节流；时间均从 navigation start 起算。

| 时点 | 实测 | 判定 |
|---|---:|---|
| 首帧（静态开屏已绘制） | 502.6ms | 有真实首帧，无视频解码 |
| 可交互（事件监听与页面功能就绪） | 37.0ms | ≤2.5s |
| 首次交互（真实触摸触发退出） | 581.9ms | 开屏已退出 |
| 可滑动（首个真实 scroll 事件） | 605.7ms | `scrollTop 0 → 480`，变化 480px |

原始值以本次 [`mobile-hero-probe.json`](assets/website/mobile-hero-probe.json) 为准；本表是这次运行的交付快照，复跑后应随探针一起更新，不能拿旧数字冒充新结果。

### 离线自检（浏览器真实 offline 模式）

`offlineAudit()` 调用 `context.setOffline(true)`，不是只改 hosts 或假设断网；`navigator.onLine=false`。离线打开 `website/index.html` 后：

| 指标 | 实测 |
|---|---:|
| 首帧 / 可交互 | 531.4ms / 35.3ms |
| LCP / CLS | 544ms / 0 |
| 请求总数 / 外部请求 | 5 / 0 |
| 字体请求 | 0（系统字体栈与 Microsoft YaHei 本地兜底可用） |
| logo / 开屏 | 本地 SVG 加载成功；开屏出现并自动退出 |
| 横向滚动 / 控制台错误 | 无 / 0 |

请求清单只有 `index.html`、`styles.css`、`main.js`、`assets/brand/logo-mark.svg`、`assets/ui/evidence-chat.png`，全部 `file:` URL。原始证据：[`offline-authority.json`](assets/website/offline-authority.json)、[`offline-requests.json`](assets/website/offline-requests.json)、[`offline-390.png`](assets/website/offline-390.png)。

## 6. `verify.sh` / CI 接线与破坏性回证

- `verify.sh --website` 依次运行 `--require-evidence` 与 `--self-test`；同一 `check_website_authority` 也接入 `--all` 静态守卫组。全量门禁调度数因此由 34 变为 35，README、AGENTS 与构建分册已同步。
- CI 的 docs job 新增 `Website authority evidence` 与 `Website authority negative fixtures` 两步；不要求本机 `artifacts/`，截图副本用 `data-source-sha256` 对账。
- 当前官网没有 video。为执行“去掉 playsinline”的指定负例，测试时临时插入 video 并删除该属性，结束后移除整个夹具、恢复原 HTML；没有把测试 video 留在页面里。

| 实际执行的破坏性测试 | `verify.sh --website` | 恢复后 | 原始日志 |
|---|---:|---:|---|
| 临时 video 缺少 `playsinline` | **exit 1**，`website/index.html:243: video 缺少 playsinline` | **exit 0** | [`verify-negative-playsinline.log`](assets/website/verify-negative-playsinline.log) / [`verify-restored-playsinline.log`](assets/website/verify-restored-playsinline.log) | <!-- gitignored-ok -->
| `MAX_LCP_MS` 从 2500 改成 0 | **exit 1**，五档 LCP、移动可交互与离线探针共 8 处失败 | **exit 0** | [`verify-negative-lcp.log`](assets/website/verify-negative-lcp.log) / [`verify-positive.log`](assets/website/verify-positive.log) | <!-- gitignored-ok -->

这两次不是调用 `--inject` 得到的模拟结果，而是修改真实工作树后走统一闸门；恢复态也由同一入口重新取证。

## 7. “672 条既有失配不含官网文件”的判定方法

本次重新执行的是 `python scripts/check-doc-links.py`，用 Python `subprocess` 同时捕获原始输出和真实退出码，**没有经过管道尾命令取状态**。结果为 `scanExitCode=1`、`totalFailures=672`，全文保存为 [`doc-links-scan.log`](assets/website/doc-links-scan.log)。 <!-- gitignored-ok -->

随后逐行过滤四种官网归属标记：`website/`、`check-website`、`docs/design/website`、`website-authority`。过滤结果为 **0 行**，机器可读摘要保存在 [`doc-links-website-filter.json`](assets/website/doc-links-website-filter.json)。

还要区分检查面：`check-doc-links.py` 检查的是第一方 **Markdown 相对链接**，并不解析 `website/index.html`。因此那 672 条不能被转记成官网红项；官网是否通过只由 `check-website-authority.py` 与 `check-website-claims.py` 的结果判定。以后复跑必须先更新原始日志与过滤摘要，不能沿用这次的 0 行结论。

## 8. 证据口径与禁止项

- `17,050 token`：2026-11-03 provider 返回的完整 gateway 静态栈口径（5 个 System 段 + 76 个 tool schema），来源 `docs/plans/2026-11-02-capability-release.md:268-284`。它不是“所有请求都固定消耗”的承诺，复测需要可用 provider。
- `83%`：英文改述记忆 `en·paraphrase n=12` 的 hit@5，来源与复跑命令见 `docs/prd/2026-10-29-memory-substrate-retrieval-fix.md:348-368`。
- `0/8`：同一探针的 `hard·paraphrase` 未命中档；作为“未做到”公开，不包装成成功。
- 未找到 `156.64 GB` 的可核出处，禁止上站。
- 禁止 AI 生成假 UI、无来源能力标、图标功能墙、伪在线表单、自动音频、全屏媒体强制播放、scroll-jacking，以及“跳过检查也算通过”。
