# TikTok 网页设计灵感拆解与 Marguerite 四线改进计划

日期：2026-12-14。素材来源：Noah 当日发来的 5 张截图 + 5 段视频（本地 `~/workspace/user/files/100010377*.jpg`、`~/workspace/user/media_library/video/`）+ 2 个 TikTok 链接 + 1 个求评分站点链接。
调研方式：站点实访抓取 + 官方文档/许可证原文核对 + 搜索交叉佐证。结论分级标注：本次直接读到；第三方记录；手段受限无法确认，不猜测。所有结论附来源链接；不编造 star 数、许可证、价格。

## 结论先行

1. **这批素材的主线只有一句：高级感来自机制设计，不来自堆 WebGL。** 三种轮播、挂绳工牌、面具揭示、洗牌网格，全部是「想清楚机制 + 每帧算对位置」的活，与 Marguerite v6 战术 HUD 的零件联动哲学同源。
2. **可直接落地的四件套**：弧形轨道三模式展示（官网）、洗牌网格 FLIP 重排（桌面/App 目录类界面）、Mallow 挂绳吊牌（官网下载区/宣传片）、灵动岛式任务状态岛（App/桌面，呼应过程留痕卖点）。
3. **Gemini 4 Carbon/Argon 是真模型**（Google 官方 2026 年 10–11 月发布的元素命名家族），但那条黑洞演示是 10 月旧素材二次搬运 + 夹带转售广告，且转售的 Pro 套餐用不了 Carbon。演示本身的做法（看图写程序化 Three.js）真实存在，但对小屋品牌锚点而言，**深度图视差是更优路线**：原画质感零损失、1–2 天上线、不动受保护的视频素材。
4. **许可证三条红线先记清**：React Bits 是 MIT + Commons Clause（可进产品、不可再分发组件本身）；typed.js 现已不是 MIT（GPL-3.0 + 商业双授权，闭源勿搬，打字机自研几十行）；GSAP 2025 年起全插件免费商用但仍是专有许可证（禁做与 Webflow 竞争的无代码动画工具，普通产品不受影响）。
5. **ituaku.vercel.app 评分 6.0/10（暂定）**：结构意识好于内容完成度，占位文案外露、项目大半未上线、缺联系区。细节见 §1.3。

---

## 1. 素材逐项拆解

### 1.1 「Websites in 2026」：三种不用 canvas 的产品轮播

帖子核心论点：产品页显贵不需要 WebGL，需要三种不同技巧且都绕开它。三种机制：

**(a) 拖拽环绕轮盘**——每个产品的角度转 sin/cos，烘焙进 CSS `matrix()`，拖拽每一帧重算。
- 机制拆解：每项角度 θᵢ = θ₀ + i·2π/N；位置 x = cx + Rx·cosθᵢ，y = cy + Ry·sinθᵢ（Rx≠Ry 即椭圆轨道）；深度感由 sinθᵢ 驱动 scale/opacity/zIndex，正前方最大最亮；卡片直立时 `transform: matrix(s, 0, 0, s, x, y)`，随切线旋转则把 cosφ/sinφ 一并烘焙。拖拽用指针相对圆心的 `atan2` 取最短弧增量累加 θ₀，松手惯性衰减 + 吸附最近步进。每帧只写 transform/opacity，不触发布局——这是它流畅的根本。
- 参考：GreenSock 官方 CodePen 环形轮播 https://codepen.io/GreenSock/pen/JjZdPWj ；Codrops 3D 无限轮播（DOM 卡片版，背景 canvas 可去掉）https://tympanus.net/codrops/2025/11/11/building-a-3d-infinite-carousel-with-reactive-background-gradients/
- 许可证：公式是通用数学可自由自研；Codrops demo / CodePen 公开 Pen 默认 MIT（保留声明，素材除外）https://tympanus.net/codrops/licensing/ 、https://blog.codepen.io/docs/pens/licensing/

**(b) 弧形 SVG 轨道**——悬停缩放聚焦一个商品，其余变暗。
- 机制拆解：定义弧线 path，`path.getPointAtLength(t·L)` 取坐标，或 CSS `offset-path: path(...)` + `offset-distance` 让浏览器定位；悬停时非悬停项 `opacity/brightness` 变暗、悬停项 scale(1.15) 抬升 z-index；轨道本身画虚线/渐变描边作视觉引导，卡片层 HTML 绝对定位叠加（便于放真实图与文字）。
- 参考：Codrops 沿 SVG 路径无限跑马灯（React + Motion）https://tympanus.net/codrops/2025/06/17/building-an-infinite-marquee-along-an-svg-path-with-react-motion/ ；Motion 官方路径动画示例 https://motion.dev/examples/react-motion-path
- 许可证：Codrops demo 默认 MIT；Motion 核心 MIT https://github.com/motiondivision/motion 。注意该 Codrops 组件也出现在付费组件库中，搬代码以 Codrops 页面 demo 为准，不要从付费库复制。

**(c) 洗牌网格**——按钮点击立刻重排数组位置，不靠物理、不用动画库，就一个重新洗牌函数。
- 机制拆解：帖子说法只对一半——重排数组本身无动画，观感来自 FLIP：First 记录每项位置 → Last 重排后测新位置 → Invert 用 transform 把每项视觉上送回原位 → Play 移除 transform 加 transition，元素滑向新位置。React 用 Motion `layout` prop 自动 FLIP；原生用 GSAP Flip 三行（`Flip.getState` → 改 DOM → `Flip.from`）。
- 参考：GSAP Flip 官方文档 https://gsap.com/docs/v3/Plugins/Flip/ ；官方洗牌 demo https://codepen.io/GreenSock/embed/preview/BaRvbmE ；Motion layout 文档 https://motion.dev/docs/react-layout-animations
- 许可证：GSAP 含 Flip/Draggable/Inertia 全部插件自 2025-04-29 起 100% 免费含商用（Webflow 收购后），但为专有 Standard "No Charge" 许可证、非 MIT，禁用于与 Webflow 竞争的无代码可视化动画工具 https://gsap.com/blog/3-13/ ；Motion layout 为 MIT；FLIP 原理自研约几十行，零风险。

**对 Marguerite 的直接启示**：三种机制恰好对应三种信息结构——环绕轮盘=平等轮转（三模式/技能库）、弧形轨道=主次聚焦（三模式主推位）、洗牌网格=同级重排（模板/技能/MCP 目录「换一批」）。选机制先于选样式，这正是帖子提示词对比的实质（见 §4）。

### 1.2 alfari.my.id：印尼开发者作品集（TikTok 6.1 万赞）

站点能响应但文本抓取为空壳（JS 客户端渲染 SPA）；自述 "Creative Fullstack Developer & 3D WebGL Specialist"，托管 Vercel，表单 Formspree、留言区大概率 Supabase，字体 Inter 为主、深色近黑底 `#02050B` + 电光蓝 `#2C67ED`，有响应式缩放。来源：https://alfari.my.id ；https://sitepeel.dev/design-md/alfari.my.id/ ；https://aiwebsitedetector.com/site/alfari.my.id ；https://www.gitreverse.com/designs/alfari-my-id

截图效果逐项核对：

| 效果 | 核对结论 |
|---|---|
| 百分比加载计数开场 | 无文字记录，加载动画不进文本层 |
| 深色星空底 | 深色；星空纹理 |
| 可拖拽 3D 挂绳工牌 | 3D 定位；工牌物件与拖拽物理（无文字来源） |
| 打字机副标题 | |
| 肖像悬停蜘蛛侠面具揭示 | 有肖像图；面具揭示 |
| Education/Experience 卡片 | 结构 intro→about→education→experience→music→portfolio→contact→comments |
| Projects/Certificates/Awards 数字卡 | 数字统计（experience/project counts）；Certificates/Awards 数字卡 |
| Spotify 歌单嵌入 | 有 Spotify embed，文案 "A little music. A lot of ideas." |
| Portfolio 四标签页 | 有项目列表+Details；四标签构成 |
| 项目详情页 | Details 入口；独立页还是弹窗 |
| 联系表单+留言区 | |
| 胶囊导航 | 胶囊形控件（112 个元素 9999px 全圆角）；导航形态 |

技术栈：打包 SPA；React/Vite 还是 Next.js、3D 是否 Three.js/R3F 均——挂绳拖拽业界常用 R3F+物理引擎，但那是行业惯例不是本站证据。**要定版须真浏览器实访**（Noah 浏览器或后续浏览器任务），本文不把截图观感写成已核实事实；但截图与视频逐帧本身已足够支撑机制拆解（§2），核对状态不影响复刻路径判断。

这个站值得学的不是某个单点效果，而是**完整闭环**：加载仪式 → 身份物件（工牌）→ 能力证据（数字卡/标签页）→ 人格信号（Spotify/留言区）→ 联系转化。对照 Marguerite 官网：开发故事=身份、数字卡=可核实证据（注意：只能放真实数字）、BCA=实验与获奖、页脚登录=转化。结构可借，内容全换自己的。

### 1.3 ituaku.vercel.app 设计评分：6.0/10（暂定）

印尼语个人作品集 "ITU AKU"（这就是我），主人 Heron Samuel Rumawatine。结构：Hero（介绍+照片+滚动提示）→ 01 关于 → 02 技能（6 项）→ 03 项目（3 个）；有加载屏文案与背景音频文件。极像原生 HTML/CSS/JS 静态站部署 Vercel。来源：https://ituaku.vercel.app

| 维度 | 分 | 理由 |
|---|---|---|
| 布局 | 7 | 编号分段单页纵贯，骨架清楚；技能区编号重复叠印未收拾 |
| 配色/字体 | 未评 | 文本抓取拿不到，不编 |
| 动效 | 5（低置信） | 有加载与滚动引导设计；流畅度 |
| 信息层级 | 7 | 眉题+大标题+正文，项目带技术标签，扫读友好 |
| 移动端 | 未评 | 无实测证据 |
| 完成度 | 4.5 | 3 个项目 2 个 "COMING SOON"；照片处残留 "FOTO HERON 1:1" 占位标注；无联系方式/页脚，转化闭环缺失 |

一句话：**结构意识好于内容完成度**，现阶段是搭好的架子而非成品。给 Noah 的对照教训正是我们一直在守的：占位文案外露、未上线内容占位、缺转化入口——Marguerite 官网任何一页都不能出现这三样。配色/字体/移动端需真浏览器打开再定分，真实视觉出色可上调、粗糙会下调。

### 1.4 nwind 帖：Gemini 4 Carbon 黑洞 3D 重建

**模型真伪：已证实为官方模型。** Gemini 4 家族元素命名：Argon（2026-10-01 宣布、10-13 开放）、Carbon（10-28 宣布、11-10 开放，官方称最强，基于 Argon、每轮更多思考 token）、Hydrogen（11-12）、Neon（11-18，最新）。API 模型 ID 即 `gemini-4-carbon` 等。Argon 已于 12-01 弃用、12-15 起 API 自动路由 Carbon。来源：https://blog.google/intl/en-in/products/introducing-gemini-4-argon/ ；https://deepmind.google/models/model-cards/gemini-4-carbon/ ；https://9to5google.com/2026/11/10/gemini-app-4-carbon/ ；https://aistudio.google.com/docs/changelog?hl=pl

**演示出处：旧素材二次搬运。** 最早出处是 X 用户 @thtbee_ 于 2026-10-22 发布的「Two Black Hole Horizons」（Aurum 金色农场小屋+皮卡 / Viola 紫色花田宇航员），自报 1 小时 40 分钟、称正交给 Argon——而 10-22 时 Carbon 尚未官宣（10-28 才宣布），模型身份属抢先/Arena 渠道自报，未经独立核实。nwind 版是转载+夹带广告。12 月再说「正交给 Argon」不合时宜：Argon 已退役且本就弱于 Carbon。来源：https://help.apiyi.com/en/gemini-4-carbon-release-analysis-en.html ；https://blog.google/innovation-and-ai/models-and-research/gemini-models/gemini-4-builders-projects/（Google 官方 builder 合集收录了同类 Three.js 作品，佐证能力叙事真实）

**转售广告：只记录不跟进。** Carbon 在 Gemini App 内仅限 Google AI Ultra，Pro 只能选 Neon+Hydrogen；帖内转售的 Pro 18 个月套餐用不了演示里的 Carbon，广告与演示存在误导性落差。转售/共享账号本就是红线，不跟进。

**做法本质：看图写程序化代码，不是图生 3D 模型。** 产物是 Three.js 代码（基本几何体+程序化着色器+粒子运行时拼装），多模态编程模型看懂构图配色后写代码近似重建、渲染截图自检、迭代修正。强项：可编辑可动画、体积 KB 级、风格化场景；弱项：写实细节差、背面全是猜的、转到侧面露馅。Aurum/Viola 正是甜区：吸积盘=着色器/粒子、房子宇航员=剪影几何、花田=粒子场，靠氛围「读起来像」。开源生态已证实：img2threejs https://github.com/img2threejs/img2threejs ；threejs-cinematic-skill-for-agents https://github.com/michaelheina/threejs-cinematic-skill-for-agents 。质量来自智能体多轮自检回路（需能截图跑浏览器的环境），耗时十分钟到数小时量级，1h40m 不离谱，但不是「一句话秒出」；「真实 3D 空间/完全重建」是营销夸张。

**对小屋锚点的路线判断**（约束：官网视频素材与雏菊小屋效果受保护，只能增强不能替换，视频本身绝不能动；小屋只在品牌视频约 11–23 秒段，页脚只有雏菊动效无小屋）：

| 路线 | 成本 | 风险 | 契合度 |
|---|---|---|---|
| 程序化 Three.js 复刻小屋 | 高（数天起+维护 3D 代码资产） | 高：风格化近似与原画面落差直接伤品牌；易做成廉价 low-poly | 低–中：只适合独立彩蛋/实验页，不做门面 |
| **深度图视差（首选）** | 低（静帧→深度图→shader，1–2 天） | 低：原画质感零损失，±8° 克制幅度避拉丝，不碰视频文件 | 高：画面就是品牌画面本身，只是「活了」 |
| 分层视差 | 中（拆 3–5 层+补绘，2–5 天） | 中：补绘风格一致性；前景雏菊可摇曳、窗灯可闪，叙事最强 | 最高（做精时）：可与页脚雏菊呼应，第二阶段升级 |

深度模型许可证：Depth Anything V2 仅 Small 档 Apache 2.0 可商用，Base/Large 为 CC-BY-NC 禁商用；MiDaS 为 MIT 但已停更。实操：V2 Small 离线预计算深度图作静态资产发布，运行时零推理。来源：https://www.ultralytics.com/blog/best-depth-estimation-models ；深度视差 shader 实现与坑 https://dev.to/sss_ec8db2b6aa43a4e969595/3d-parallax-from-one-photo-and-a-depth-map-in-one-webgl-fragment-shader-n19

### 1.5 两个 TikTok 链接

两链接均可打开读元数据，画面本身，只记文案能证实的内容。

- **https://www.tiktok.com/t/ZT5mqNuEr/** @100dayvibecoding，9 秒，文案大意：「Vibe Coding 圈进化：从花哨紫色霓虹界面转向 2026 精致极简 SaaS 标准、逐像素讲究，去掉多余特效 UI 立刻显高级」。即**告别紫色霓虹 AI 味、推崇极简 SaaS 风**的对比短视频。对 Marguerite 的价值是配色纪律提醒：紫色渐变+霓虹辉光是当前最廉价的「AI 生成感」信号，官网/桌面/App 若有此类元素应优先清理；v6 战术 HUD 的 #0a0e1a+#00d4ff+#ff6b35 是精密仪器路线，不在此列。
- **https://www.tiktok.com/t/ZPFYAMuTb/** Citox | Design（@citoxart），12 秒，文案 "POV: Your Windows laptop feels like a MacBook"，标签 #notch #dynamicisland #windows，简介推广其 Nusa app。即**给 Windows 加 MacBook 式刘海/灵动岛**。对 Marguerite 的价值：灵动岛形态天然契合「Agent 任务状态」——常驻小岛显示当前任务/步骤计数，点击展开过程留痕时间线，正好把 v6 的弹药计数+守卫灯从宣传片搬进真实产品。Nusa 本体不抄，形态思路可借（灵动岛是苹果设计语言，借形态不借品牌与素材；桌面端实现注意与系统 UI 的关系定位为自有状态岛而非仿冒系统组件）。

---

## 2. 复刻手法与许可证总表

### 2.1 挂绳工牌 Lanyard

- **React Bits Lanyard**：可拖拽/抛掷/点击翻面的 3D 摆动工牌，JS/TS × CSS/Tailwind 四变体，shadcn CLI 复制源码进项目 https://reactbits.dev/components/lanyard 。经典栈 three + @react-three/fiber + drei + @react-three/rapier + meshline（固定点与动态关节绳索串联、工牌刚体、Catmull-Rom 曲线 meshline 绘制）；当前版据更新日志已重建、第三方称 2.0 去掉.glb/meshline/rapier 改程序化几何，**确切依赖未完全核实，接入前以 CLI 拉取源码 import 为准** https://www.reactbits.dev/get-started/changelog 。
- **许可证：MIT + Commons Clause**。可用于商业产品（含官网/App/桌面），保留版权与许可声明；**不得出售/再许可/再分发组件本身**（单独、打包、移植版均不行）https://github.com/DavidHDev/react-bits/blob/main/LICENSE.md 。公开开源仓库原样包含该源码是否构成再分发，原文未明说——稳妥做法：保留声明不单独宣传分发，或改写自有实现。
- **Aceternity UI**：未查到挂绳工牌类组件 https://ui.aceternity.com/categories/special ；其许可证允许商用进终端产品、禁止再分发源码/做模板出售，非 MIT https://ui.aceternity.com/licence 。
- **源头**：Vercel Ship 2024 3D 活动工牌（R3F+Drei+rapier+MeshLine）是知名源头，无可复用许可证，只借鉴思路 https://www.plushcap.com/content/vercel/blog/building-an-interactive-3d-event-badge-with-react-three-fiber 。
- **自研轻量路线（推荐评估）**：只需摆动观感可用单摆/弹簧阻尼积分（ω += (-k·sinθ - c·ω)·dt）+ SVG 贝塞尔挂绳，零 WebGL 零物理引擎，许可证零风险，体积与性能都适合官网/App；翻面用 CSS 3D transform。代价是没有真 3D 厚度和绳索多关节形变——对 Mallow 吊牌这种品牌物件，2.5D 反而更可控、更不抢戏。

### 2.2 其余效果轻量实现

| 效果 | 实现要点 | 许可证结论 |
|---|---|---|
| 面具揭示 | 两层同图叠放，上层 `clip-path: circle(var(--r) at var(--mx) var(--my))`，pointermove 写 CSS 变量，rAF lerp 平滑跟随；柔边用 radial-gradient mask；触屏点击切换；尊重 prefers-reduced-motion。参考 https://empire-ui.com/blog/css-clip-path-animations | 自研 CSS 零风险；Codrops demo MIT（素材自有） |
| 百分比加载 | 百分比须对应可数工作量（已加载资源数/字体就绪等）；纯定时器假进度慢网卡 99%、快网拖住内容，损害信任。折中：动画只做视觉缓冲、真实就绪即结束、硬超时 1–2 秒放行、同会话 sessionStorage 跳过。参考 https://highfivestudio.co/posts/when-the-progress-bar-lies-users-stop-trusting-every-counter/ | 自研逻辑；关键是诚实——数字要么真进度，要么别写百分比 |
| 打字机副标题 | 纯 CSS `steps(n)` + `ch` 单位 + 光标闪烁；多句轮换自研几十行 JS | **typed.js 现为 GPL-3.0+商业双授权，非 MIT**，闭源商用勿直接搬 https://github.com/mattboldt/typed.js/ ；自研零风险 |
| 星空底 | CSS box-shadow 星野：1–2px 元素+长串阴影偏移、2–3 层伪元素、只动 opacity/transform，零 JS；canvas 粒子灵活但持续耗 CPU，须限 DPR/面积缩放/离屏暂停 | 公开 Pen 默认 MIT；自研无风险。静态氛围优先 CSS |
| 标签页切换 | 指示条测量 offsetLeft/Width 后 transform 过渡；React 用 Motion layoutId 自动 FLIP；原生 View Transition API 降级直切；role=tablist 语义+键盘导航。参考 https://motion.dev/docs/react-layout-group | Motion MIT；View Transition 原生 API 无许可证问题 |
| Spotify 嵌入 | 官方 iframe `open.spotify.com/embed/...`，无需 API Key；allow 须保留 encrypted-media；未登录访客通常仅 30 秒预览，完整播放不保证；条款要求原样展示、不得改外观/遮挡/音画同步/提供下载。来源 https://developer.spotify.com/documentation/embeds/terms | 平台服务非开源；普通网站嵌入有条款依据；作付费产品功能商用风险高，先查条款原文 |

### 2.3 可搬代码 vs 只借鉴思路（汇总）

| 对象 | 结论 |
|---|---|
| React Bits Lanyard | ✅ 复制进自有产品商用（保留声明）；❌ 转售/再分发/移植组件本身；公开仓原样含源码边界未核实 |
| Aceternity UI | 无挂绳工牌；组件可商用进终端产品，❌ 再分发源码/做模板出售（非 MIT） |
| Vercel Ship 工牌、个人复刻拆解 | 只借鉴思路 |
| GSAP + Flip/Draggable/Inertia | ✅ 2025 起全免费含原 Club 插件、商用可；⚠️ 专有许可证非 MIT，禁做与 Webflow 竞争的无代码动画工具 |
| Motion layout | ✅ MIT |
| Codrops demo / CodePen 公开 Pen | ✅ 默认 MIT 保留声明；图片字体素材除外 |
| typed.js | ⚠️ GPL-3.0+商业双授权；闭源勿搬，自研替代 |
| Spotify embed | 原样 iframe；完整播放不保证；付费产品内商用未核实 |
| Depth Anything V2 Small | ✅ Apache 2.0；Base/Large ❌ CC-BY-NC 禁商用 |
| MiDaS | ✅ MIT 但已停更 |

---

## 3. 不能抄的清单

- **蜘蛛侠面具/IP**：漫威角色形象，官网/产品/宣传片一律不用。面具揭示机制可借，揭示内容换 Mallow 模式换装（贝雷帽/耳机/领结）或灰度→彩色。
- **Alfari 的照片、文案、项目、歌单**：他人肖像与作品集内容，结构可借内容全换。Spotify 歌单内容本身不抄；若嵌歌单须是 Noah 自己的且先过 §2.2 商用边界。
- **Air Jordan 产品图**：Nike 商标与产品摄影，轮播演示换 Marguerite 三模式卡/技能卡。
- **ituaku 的内容与占位**：只取评分教训。
- **Nusa app 本体与灵动岛的苹果品牌表达**：借「常驻状态岛」形态思路，做自有命名与视觉，不仿冒 macOS 系统组件、不使用苹果商标素材。
- **黑洞原画（Aurum/Viola 参考图）**：他人艺术作品，不复刻不商用；学的是程序化氛围打法。
- **「Websites in 2026」帖子的文案与截图**：机制可自研实现，文案不搬。
- 通则：源码可见 ≠ 可商用搬代码（React Bits Commons Clause、Aceternity 自有许可证、GSAP 专有许可证、typed.js 双授权，见 §2.3）。

---

## 4. 提示词工程：机制级描述 vs 模糊需求

帖子对比（原文大意）：

- 糟糕：「给我的店铺做一个高级感的产品轮播」
- 好：「做三种彼此独立的产品轮播机制：(1) 拖拽环绕轮盘：每个产品的角度转成 sin/cos，烘焙进一个 CSS 的 matrix() 变换里，并在拖拽的每一帧都重新计算；(2) 弧形 SVG 轨道（不用 canvas）：悬停状态会缩放并聚焦一个商品，其余商品变暗；(3) 洗牌网格：按钮一点击就立刻重排数组位置——不靠物理、不用动画库，就一个重新洗牌函数」

拆解好提示词的四个要素，恰好是 Marguerite 协作方舟/Skill 可直接吸收的模板字段：

1. **机制命名**：先给每个效果起机制名（环绕轮盘/弧形轨道/洗牌网格），而不是形容词（高级感）。机制名决定信息结构，形容词只决定验收时的争吵。
2. **核心公式/数据流**：角度→sin/cos→matrix()、每帧重算——把「怎么做」写到可执行粒度，智能体不需要猜实现路径，产出方差骤降。
3. **明确排除项**：不用 canvas、不用 WebGL、不靠物理、不用动画库。排除项是约束也是品味：它逼出轻量实现，并让性能与许可证风险在需求阶段就被关掉。
4. **交互状态定义**：悬停缩放聚焦、其余变暗；点击立刻重排。每个机制写清触发与状态变化，验收标准随之自明。

对协作方舟的启示（可落地为 Skill 模板）：
- **需求模板加「机制」字段**：任何动效/UI 需求先填机制名+核心公式+排除项+状态定义四格，填不出机制名的需求先调研再开工（正是本文件在做的事）。
- **机制词典沉淀**：把已验证机制（环绕轮盘、弧形轨道、FLIP 洗牌、clip-path 揭示、单摆吊牌、深度视差、指示条滑动）做成可复用条目，每条含公式、适用信息结构、许可证结论、成本档位——下次需求直接引用条目名，等于把提示词工程产品化。
- **反例库**：收集「高级感/丝滑/有质感」这类无机制形容词需求及其返工后果，培训用户（和智能体）把形容词翻译成机制。
- 与 v6 炫技细节清单同构：八阶段映射+微观动画清单就是机制级描述的范例，可作为模板的示范条目。

---

## 5. 四线映射计划

约束总则：官网开屏视频、首页四支宣传视频、「我的开发故事」、页脚雏菊效果不得移除或改动，只能增强；登录入口只在页脚。桌面端三模式（视频/编程/办公）各有布局。Mallow 为奶油色圆娃娃（琥珀贝雷帽/围巾），不是 Muse 头像。宣传片 v6 战术 HUD 版已交付（88 秒 60fps），本批灵感作 v7 或抖音竖版素材。成本档：S=半天内，M=1–3 天，L=一周级（含验收）。

### 5.1 官网

| 灵感 | 落点 | 成本 | 优先级 | 备注 |
|---|---|---|---|---|
| 弧形轨道聚焦 | 首页四视频下方三模式展示区：三张模式卡沿弧排布，悬停聚焦放大、其余变暗 | M | **P0** | 纯 CSS/SVG 零依赖；不触碰受保护视频与开屏 |
| 洗牌网格 FLIP | skillsHub/模板展示或 BCA 实验卡「换一批」 | S–M | **P0** | 自研 FLIP 或 GSAP Flip（免费商用）；重排即演示生态活力 |
| Mallow 挂绳吊牌 | 下载区或开发故事区：Mallow 工牌可拖拽摆动，点击翻面露二维码（下载 App）/口号 | M | P1 | 优先自研单摆 2.5D 版避开 Commons Clause 公开仓边界；真 3D 版待拍板 |
| 小屋深度图视差 | 首页视频下方或开发故事区可交互静帧：鼠标移动云海/小屋/雏菊分层呼吸 | M | P1 | 增强层，不动视频文件；DA V2 Small 预计算深度图 |
| 打字机副标题 | Hero 副标轮换三模式一句话（视频后期/智能体编程/办公文档） | S | P1 | 自研几十行，勿用 typed.js；reduced-motion 显示全文 |
| 面具揭示→换装揭示 | Mallow 形象区：指针扫过揭示三模式装扮 | S–M | P1 | clip-path 圆形跟随；内容为自有 Mallow，无 IP 问题 |
| 标签指示条滑动 | BCA 页/文档页标签切换 | S | P1 | Motion layoutId 或原生测量 transform |
| 数字卡 | 开发故事/BCA：只放可核实真实数字（守卫数、模式数、状态数等） | S | P1 | 借 Alfari 结构；严禁编造用户数/评分 |
| 星空底 CSS 版 | BCA/实验页氛围底 | S | P2 | 不动首页既有视觉；CSS 版零 JS |
| 百分比加载 | 不建议做假进度开场（已有视频开屏受保护）；若做只用真实资源计数+硬超时 | S | P2 | 诚实原则优先 |
| Spotify 嵌入 | 开发故事区歌单（人格信号） | S | P2 | 须 Noah 自有歌单+先确认商用边界；默认不做，待拍板 |
| 极简 SaaS 纪律 | 全站配色审计：清理紫色霓虹 AI 味元素（如有） | S | P1 | TikTok 链接 1 的启示；与高级国际化标准一致 |

### 5.2 桌面端

| 灵感 | 落点 | 成本 | 优先级 | 备注 |
|---|---|---|---|---|
| 洗牌网格 FLIP | 技能/MCP/模板目录重排、任务卡片排序动画 | M | **P0** | 目录类界面通用件，一次投入多处复用 |
| 弧形/扇形聚焦 | 工具选择器扇形展开（与 v6 瞄具 HUD 同构，宣传与产品互相印证） | M | **P0** | 激活居中放大、其余微缩待命 |
| 灵动岛式状态岛 | 桌面常驻小岛：当前任务+剩余步骤计数，点击展开留痕时间线 | L | P1 | 过程留痕卖点的产品化；自有命名视觉，不仿冒系统组件 |
| 拖拽环绕轮盘 | 模式切换器（三模式+扩展）或素材库环绕浏览 | M | P1 | matrix 烘焙每帧重算；注意与三模式既有布局不冲突 |
| 标签指示条滑动 | 模式/工作区标签切换 | S | P1 | 机械咬合位移语言与 v6 一致 |
| Mallow 吊牌挂件 | 桌面悬浮 Mallow 可拖拽摆动（单摆物理），与桌宠状态联动 | M | P1 | 思考/工作/完成只接真实事件，守既有规则 |
| 百分比真实进度 | 模型加载/项目打开/导出渲染的真实计数 | S | P2 | 只报真进度；呼应 v6 弹药计数 |
| 星空底 | 编程模式深色主题可选氛围 | S | P2 | CSS 版；默认关，不干扰工作 |

### 5.3 App

| 灵感 | 落点 | 成本 | 优先级 | 备注 |
|---|---|---|---|---|
| 洗牌网格「换一批」 | 模板/技能推荐卡重排 | S–M | **P0** | 触屏点击触发 FLIP，天然适配 |
| 灵动岛式状态岛 | App 内任务执行悬浮岛：步骤计数+状态色，点击展开留痕 | M–L | **P0** | 与桌面端共用设计语言；四色状态语言沿用 v6 |
| 弧形轨道横滑聚焦 | 模板/技能横滑列表，居中聚焦放大、两侧变暗 | M | P1 | 移动端以滑动位置代替悬停 |
| 打字机空状态 | 空状态/搜索框占位文案轮换三模式示例指令 | S | P1 | 自研；降低首次使用门槛 |
| Mallow 吊牌个人页 | 个人页 Mallow 工牌摆动，翻面二维码分享 | M | P2 | 与官网吊牌共用组件思路 |
| 极简 SaaS 纪律 | App 配色审计去紫色霓虹 | S | P1 | 同官网 |

### 5.4 宣传片 v7 / 抖音竖版

| 灵感 | 落点 | 成本 | 优先级 | 备注 |
|---|---|---|---|---|
| 百分比加载开场 | 抖音竖版 0–2 秒钩子：0→100 机械翻牌计数砸入（呼应 v6 弹药计数） | S | **P0** | 竖版重排重钩子，非裁切；数字为叙事示意须可接受 |
| 三种轮播展三模式 | 环绕轮盘转三模式卡→弧形轨道聚焦→洗牌网格重排，一段讲清三模式+生态 | M | **P0** | 机制本身就是画面，天然炫技 |
| Mallow 挂绳吊牌 | Mallow 吊牌摆动入场，翻面露口号/二维码收尾 | M | P1 | 娃娃形象以封面奶油色圆娃娃为准 |
| 换装揭示 | 指针/光圈扫过 Mallow 依次揭示三模式装扮 | S–M | P1 | clip-path 揭示的视频化 |
| 小屋深度视差段 | 品牌段：小屋静帧深度呼吸+雏菊前景 | M | P2 | 不动原视频素材；静帧另备 |
| 星空底转场 | 段落转场氛围 | S | P2 | 克制使用，守高级感 |

---

## 6. 每条线 Top 3 可落地项

- **官网**：① 弧形轨道三模式展示（P0，零依赖不动锚点）② 洗牌网格「换一批」（P0，生态活力可视化）③ Mallow 挂绳吊牌翻面二维码（P1，身份物件+转化闭环）。
- **桌面端**：① 洗牌 FLIP 目录重排（P0，通用件）② 扇形工具选择器（P0，与 v6 互相印证）③ 灵动岛式状态岛（P1，留痕卖点产品化）。
- **App**：① 洗牌「换一批」（P0）② 任务状态悬浮岛（P0）③ 弧形横滑聚焦（P1）。
- **宣传片**：① 百分比机械计数钩子（P0，抖音竖版）② 三种轮播展三模式（P0）③ Mallow 吊牌摆动翻面收尾（P1）。

跨线共用件提示：洗牌 FLIP、弧形聚焦、状态岛、Mallow 吊牌四件在多条线复用，建议先做机制词典条目（§4）再逐线实现，避免四遍返工。

---

## 7. 待 Noah 拍板

1. **Mallow 吊牌走哪条**：自研单摆 2.5D（零许可证风险、M 成本）还是 React Bits 真 3D 版（效果更炸，但 Commons Clause 公开仓边界未核实、依赖更重）？
2. **小屋深度视差做不做、放哪**：首页视频下方 vs 开发故事区；静帧从品牌视频截取还是另备同风格插画？
3. **Spotify 歌单嵌不嵌官网**：人格信号加分，但商用边界未核实且与品牌关联弱；嵌的话用哪个歌单？
4. **宣传片下一步顺序**：先抖音竖版（百分比钩子+三轮播）还是 v7 横版？v6 verdict 也还等你。
5. **灵动岛状态岛先落哪条线**：App 先行还是桌面先行？命名叫什么（避开苹果商标表达）？
6. **官网/App 配色审计**：是否按极简 SaaS 纪律清理紫色霓虹元素（如有），还是保留现有品牌色体系？
7. **alfari 站真浏览器实访**：百分比加载/挂绳拖拽/面具揭示等效果文本抓取核对不了，要不要排一次浏览器实访定版？

---

## 附：未核实清单

- alfari.my.id：百分比加载、星空纹理、3D 挂绳拖拽物理、打字机、蜘蛛侠面具揭示、Portfolio 四标签构成、项目详情形态、React/Three.js 具体选型——均需真浏览器实访。
- ituaku.vercel.app：配色、字体、动效流畅度、移动端表现；6.0 分为暂定。
- 两个 TikTok 链接画面内容（仅元数据与文案已核实）。
- Aurum/Viola 演示的模型身份与耗时（原作者自报，Carbon 官宣前发布）；「Pro 可在 Antigravity 用 Carbon」二手来源冲突。
- React Bits Lanyard 当前版确切依赖；公开仓库原样包含其源码的再分发边界。
- Spotify 完整播放全部条件与付费产品内嵌入许可边界。
- Aceternity 是否有未公开索引的挂绳组件（仅确认公开目录未查到）。

## 附：主要来源

- 三轮播机制：https://codepen.io/GreenSock/pen/JjZdPWj ；https://tympanus.net/codrops/2025/11/11/building-a-3d-infinite-carousel-with-reactive-background-gradients/ ；https://tympanus.net/codrops/2025/06/17/building-an-infinite-marquee-along-an-svg-path-with-react-motion/ ；https://gsap.com/docs/v3/Plugins/Flip/ ；https://gsap.com/blog/3-13/ ；https://motion.dev/docs/react-layout-animations
- alfari：https://alfari.my.id ；https://sitepeel.dev/design-md/alfari.my.id/ ；https://aiwebsitedetector.com/site/alfari.my.id ；https://www.gitreverse.com/designs/alfari-my-id
- ituaku：https://ituaku.vercel.app
- TikTok：https://www.tiktok.com/t/ZT5mqNuEr/ ；https://www.tiktok.com/t/ZPFYAMuTb/
- Lanyard 与许可证：https://reactbits.dev/components/lanyard ；https://github.com/DavidHDev/react-bits/blob/main/LICENSE.md ；https://ui.aceternity.com/licence ；https://github.com/mattboldt/typed.js/ ；https://developer.spotify.com/documentation/embeds/terms
- Gemini 4：https://blog.google/intl/en-in/products/introducing-gemini-4-argon/ ；https://deepmind.google/models/model-cards/gemini-4-carbon/ ；https://9to5google.com/2026/11/10/gemini-app-4-carbon/ ；https://help.apiyi.com/en/gemini-4-carbon-release-analysis-en.html ；https://github.com/img2threejs/img2threejs
- 深度视差：https://www.ultralytics.com/blog/best-depth-estimation-models ；https://dev.to/sss_ec8db2b6aa43a4e969595/3d-parallax-from-one-photo-and-a-depth-map-in-one-webgl-fragment-shader-n19
