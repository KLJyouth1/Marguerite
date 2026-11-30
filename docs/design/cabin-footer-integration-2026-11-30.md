# 页脚小屋剪影集成方案 — cabin-footer-integration-2026-11-30

> 状态：**staged，未推送，未改仓库**。本目录 4 个文件均为 staged 交付物：
> `cabin-silhouette.svg`（小屋剪影）、`cabin-footer.patch`（集成补丁文本）、
> `verify-cabin-footer.py`（静态核查脚本）、本文档。
> 核查基准：`muse-bridge` 头 `e6b8157d`（GitHub 连接器只读核实）。
> 官网约束遵守情况：视频开屏与官网视频素材未动；视频文件 `clip-promo-bg.mp4` 未动；
> 雏菊动画 `brand-bloom.js` 一字不动；“我的开发故事”栏目未碰；页脚雏菊效果未改动、只在旁边加小屋。
> 诚实边界：**未在真实浏览器里看过效果**——本环境只能静态核查；视觉效果须在完整检出上用浏览器实看确认（见 §6）。

## §0 一句话

按品牌片“山顶加冕”段静帧描了一座黑石小屋剪影（原创 SVG），以 `<img>` 挂进每个页脚的 `.foot__daisy` /
`.eco-foot__daisy` **旁边**（左下角，雏菊在右下角），雏菊的 JS、CSS、动画关键帧一行未改。

## §1 描摹说明（cabin-silhouette.svg 的依据）

### 1.1 描摹依据——两张抽帧静帧（已亲眼看过）

| 静帧 | 取自 | 画面内容（与小屋有关的部分） | 本 SVG 用了什么 |
|---|---|---|---|
| `cabin-still-wide-13s.jpg`（13 秒全景） | `website/assets/video/clip-promo-bg.mp4` 约 13 秒 | 云海山顶的深色石砌小屋：石板坡顶（左檐低、右端山墙收）、左中部高烟囱（顶有压顶石板）、右端山墙下的门洞、门口站着戴王冠的浅蓝长裙女孩、门前台阶、脚下嶙峋山岩 | **主依据**：屋身轮廓、坡顶走向、烟囱位置与比例、门洞位置、台阶、山岩地基 |
| `cabin-still-closeup-22s.jpg`（22 秒特写） | 同片约 22 秒 | 石墙近景（层叠砌石）、深色门洞、女孩王冠与浅蓝长裙、门右一丛白雏菊（黄心白瓣） | **核对用**：门洞为拱形深色开口、门口确有一丛雏菊（黄心白瓣，花盘小、花多） |

出处链（见 `~/workspace/marguerite-website-staging/CABIN-FINDING-ROUND2.md`）：
`clip-promo-bg.mp4` 约 11–23 秒“山顶加冕”段，对应原片 78–90 秒，`website/main.js:805-807` 注释印证。
**页脚从来没有小屋**——这是新增设计，不是恢复既有元素；Noah 已决定做。

### 1.2 元素对照表（画面 → SVG）

| 画面元素 | SVG 落点 | 画法 |
|---|---|---|
| 石板坡顶（长坡面，左低右高，右端山墙） | `M6 102 L168 60 L296 94 …` 的坡顶多边形 | 单色剪影面 + 4 道淡缝线暗示石板层叠 |
| 高烟囱（左中部，高出屋脊，压顶石板） | x 80–104、y 10–66 的烟囱 + 顶盖 | 矩形 + 顶盖横条 |
| 石砌屋身 | `M22 114 L292 106 L292 158 …` | 单色面 + 2 道淡横缝暗示砌石层 |
| 拱形门洞（右端，女孩站立处） | x 236–262 的拱形 | `fill-rule="evenodd"` 镂空（透出页脚底色） |
| 左墙窄窗 | x 60–72 竖缝 | 同上，evenodd 镂空 |
| 门前两级台阶 | y 158–170 两横条 | 实面 |
| 门口白雏菊丛 | 门右三朵小花 | 花盘圆 + 五瓣小圆点，呼应页脚雏菊 |
| 脚下嶙峋山岩 | 底部锯齿多边形（y 156–172 起伏） | 与屋身连成一体的地基剪影 |

### 1.3 为剪影化做的简化（诚实列出）

1. **去掉女孩人物**：只留她站立的门洞。人物剪影在 250px 宽下会糊成一团，且王冠/长裙细节无法剪影化；门洞本身就是她的位置标记。
2. **去掉云海与石块纹理**：云海不属于小屋本体；石块只留两道横缝暗示层理，不画单块石头。
3. **去掉烟囱烟雾**：静态剪影不做烟雾动画（也避免与“减少动效”偏好冲突）。
4. **颜色单色化**：整座小屋一个填色 `rgba(233,240,255,0.52)`，与雏菊花瓣描边同 palette；片中“黑色”在深色页脚底上不可读，故用浅色剪影（剪纸感）而非真黑——这是有意的反色处理，不是还原失误。

### 1.4 原创声明

本 SVG 为按静帧**手写描摹**（坐标逐点手算），未复制任何现成小屋素材、未描摹第三方图标、未从视频里截取像素（无 `<image>`、无位图嵌入）。
`viewBox="0 0 320 200"`，路径 14 条、圆 18 个，任意缩放不失真。

## §2 页脚结构核查结果（muse-bridge 头 e6b8157d，逐页直读）

### 2.1 23 个页面全表

| 页脚类型 | 页面（共 21 个有页脚） | 雏菊挂载方式 | 样式来源 |
|---|---|---|---|
| `.foot`（16 个） | 404.html、account.html、activate.html、assets.html、changelog.html、checkout.html、docs.html、download.html、field-notes.html、index.html、license.html、omnipilot.html、product.html、usage.html、pro.html、login.html | 除 login.html 外均为外链 `<script src="assets/brand-bloom.js" defer>`；login.html 为**内嵌副本**（见 2.2） | styles.css（pro.html 例外，见 2.3；login.html 为页内 `<style>`） |
| `.eco-foot`（5 个） | control.html、ecosystem.html、games.html、legal.html、works.html | 外链 `assets/brand-bloom.js` | `assets/ecosystem/ecosystem.css` L1386–1425（自带一份雏菊规则） |
| 无页脚（2 个） | market.html、index.en.html | — | — |

核查方法：GitHub 连接器 `get_file_contents` 逐页拉取原文后 grep `<footer` / `brand-bloom` / `stylesheet`；
`search_code` 在此仓库返回空结果不可信，故未采用（与 CABIN-FINDING-ROUND2 同一结论）。

### 2.2 关键发现（影响集成写法，逐条核实）

1. **雏菊是运行时挂载的**：`brand-bloom.js` 的 `mount()` 在 `DOMContentLoaded` 后向 `.foot` / `.eco-foot`
   `appendChild` 一个 `.foot__daisy` / `.eco-foot__daisy` 的 `<div>`，再由 `IntersectionObserver`
   （阈值 0.08）加 `.is-bloom` 触发逐瓣绽放；`prefers-reduced-motion` 时直接显示静态花。
   雏菊在 HTML 源码里**不存在**——所以小屋不能“插在雏菊标签旁”，只能插在页脚容器里、与运行时挂载的雏菊并列。
   雏菊文件 SHA（头 e6b8157d）：`a3191f54262dce998bd6789cdfc3fb4626564167`。
2. **`.foot` 已是定位包含块**：`styles.css:329` `.foot{position:relative;…}`，`:2072` `.foot{overflow:hidden}`；
   `.foot__daisy` 为 `absolute; right:-46px; bottom:-88px; 310px; opacity:.45; z-index:0`，
   `.foot .wrap{position:relative;z-index:1}`——内容永远压在雏菊/小屋之上。
   `.eco-foot` 同理（ecosystem.css:1386 `position:relative;overflow:hidden`）。
3. **login.html 是特例**：不引外链 `brand-bloom.js`，而是把雏菊 JS 与 CSS **全文内嵌**在页内
   （`<style>` L73–83、`<script>` L245 起，注释写明“原样引自 website/assets/brand-bloom.js（全文未改）”）。
   因此 login 页的小屋 CSS 必须加进它的页内 `<style>`，小屋 `<img>` 加进它的 `<footer class="foot">`；
   内嵌的雏菊代码一行不碰。
4. **pro.html 有 pre-existing 缺口**：`pro.html` 只引 `pro.css`（+ nav/atlas），而 `pro.css` 里**没有任何**
   `.foot__daisy` / `.brand-bloom__svg` 规则，且 `.foot`（pro.css:322）没有 `position`。
   即 pro 页的雏菊目前是无定位样式的（JS 会挂载，但无 CSS 定位）。本次补丁给 pro 的 `.foot` 补
   `position:relative;overflow:hidden`（与 styles.css 对齐）——副作用是雏菊也因此获得定位包含块；
   这是顺带修复，不改雏菊代码。合并时请注意这是一处行为变化，已在此明示。
5. **styles.css:2170 的 `.eco-foot__daisy` 规则是死的**：生态页不加载 `styles.css`，生态页雏菊样式实际来自
   `ecosystem.css:1388`（310px→300px、right:-46→-40 等数值略有不同，两份规则并存已久）。
   本次小屋规则按同一分工写两份：`.foot__cabin` 进 styles.css，`.eco-foot__cabin` 进 ecosystem.css，
   不碰 styles.css 里那份死的 eco 规则（不属于本次任务）。
6. **docs.html 有两个 `<footer>`**：L351 `<footer class="op__prov">`（出处脚注）与后一个 `<footer class="foot">`。
   小屋只加进后一个（`.foot`），勿加进 `op__prov`。
7. **market.html 是跳转过渡页**：无 `<footer>`，2 秒后自动跳 `ecosystem.html`；跳转后由生态页页脚承接，不单独加。
   **index.en.html 无页脚、无 brand-bloom 引用**：加页脚超出本次任务范围，不加。

## §3 集成方案

### 3.1 放哪里

- **新文件**：`website/assets/brand/svg/cabin-silhouette.svg`（与品牌 mark 同目录；SVG 内容即本目录 `cabin-silhouette.svg`）。
- **HTML**：每个有页脚页面的页脚容器内、紧贴 `</footer>` 之前插入一行装饰性 `<img>`：
  ```html
  <!-- 页脚小屋剪影：品牌片“山顶加冕”段黑石小屋的原创描摹；装饰性，雏菊动画不受影响 -->
  <img class="foot__cabin" src="assets/brand/svg/cabin-silhouette.svg" alt="" aria-hidden="true" loading="lazy" decoding="async">
  ```
  `.eco-foot` 页把类名换成 `eco-foot__cabin`，`src` 不变（全部 23 个页面都在 `website/` 根目录，相对路径通用）。
  `alt=""` + `aria-hidden="true"`：纯装饰，不进无障碍树；`loading="lazy"`：页脚图片不抢首屏。
- **位置关系**：小屋左下角（`left:-24px; bottom:-34px`），雏菊右下角（`right:-46px; bottom:-88px`）——
  一左一右，构成“小屋 + 雏菊”的完整山顶场景；两者无重叠（小屋宽 250px，雏菊宽 310px，页脚宽 ≥360px 时中间仍有空隙）。

### 3.2 CSS（只加新规则，不改旧规则）

三处各加一份（数值相同，仅类名前缀/文件不同；login 页用 minified 形式贴合该页内联风格）：

```css
/* 页脚小屋剪影：品牌片“山顶加冕”段黑石小屋的原创描摹。只加元素与样式；brand-bloom.js、雏菊动画、视频文件一字不动。小屋为静态 SVG，无动画。 */
.foot__cabin { position: absolute; left: -24px; bottom: -34px; width: 250px; height: auto; opacity: .55; pointer-events: none; z-index: 0; }
@media (max-width: 640px) {
  .foot__cabin { width: 170px; left: -30px; bottom: -24px; opacity: .45; }
}
@media (max-width: 400px) {
  .foot__cabin { display: none; }
}
```

| 规则 | 写进 | 锚点（头 e6b8157d 行号） |
|---|---|---|
| `.foot__cabin` | `website/styles.css` | 雏菊 `@media (prefers-reduced-motion)` 块后（约 L2102） |
| `.eco-foot__cabin` | `website/assets/ecosystem/ecosystem.css` | 生态雏菊 reduced-motion 块后（约 L1425） |
| `.foot__cabin`（minified） | `website/login.html` 页内 `<style>` | 雏菊 `@media (max-width:640px)` 行后 |
| `.foot__cabin` + `.foot` 补 `position:relative;overflow:hidden` | `website/pro.css` | `.foot` 规则（L322）处 |

### 3.3 响应式与深色底适配

- **响应式**：与雏菊同一断点（640px）。≤640px 小屋缩至 170px、透明度 .45；≤400px 直接隐藏（单列页脚已拥挤，小屋会与品牌栏重叠；雏菊在 400px 以下仍显示，小屋让路）。
- **深色底**：全部 21 个页脚底色均为深色——styles.css `--bg:#0B0E14; --bg-2:#12161F`、
  ecosystem.css `--eco-bg:#0B0E14`、pro.css `--ink:#0B0E14`、login 页内 `--bg:#0B0E14`。
  因此 SVG 用固定浅色填 `rgba(233,240,255,0.52)`（与雏菊花瓣描边同 palette），无需滤镜、无需主题切换。
  **重要技术点**：`<img>` 引入的 SVG 继承不到页面 `currentColor`，所以填色必须写死在 SVG 文件内；
  若将来改为行内 SVG，可把 fill 改回 `currentColor` 再由 CSS 控制（SVG 文件内注释已写明）。
- **不遮挡内容**：小屋 `z-index:0`，`.foot .wrap` / `.eco-foot .eco-wrap` 为 `z-index:1`，
  页脚文字与链接永远在小屋之上；`pointer-events:none`，不拦截点击。

### 3.4 与 brand-bloom.js 的关系（只加元素、不改雏菊代码）

1. **零修改**：补丁不含 `brand-bloom.js` 的任何 diff 头；不改雏菊 CSS、不改 `footDaisyBloom` /
   `ecoDaisyBloom` 关键帧、不改挂载逻辑、不改视频文件（见 §5 grep 断言）。
2. **DOM 顺序无冲突**：静态小屋 `<img>` 写在源码里，雏菊 `<div>` 由 JS 在运行时 `appendChild` 到页脚末尾——
   雏菊在 DOM 中排在小屋之后，但两者均为绝对定位、各有明确坐标与 `z-index:0`，互不遮挡、无层叠竞争。
3. **时序独立**：雏菊绽放由 `IntersectionObserver` + `.is-bloom` 驱动；小屋是静态 `<img>`，
   随页面加载即显示，不依赖 JS、不参与动画、不监听任何事件。JS 失败/禁用时雏菊不绽放，小屋仍正常显示。
4. **选择器无交叉**：雏菊 JS 只认 `.foot, .eco-foot` 与 `[data-brand-bloom]`；小屋用独立类名
   `.foot__cabin` / `.eco-foot__cabin`，无 `data-brand-bloom` 属性，不会被雏菊代码选中或重复挂载。

## §4 补丁说明（cabin-footer.patch）

- 6 个 diff 头：新文件 `website/assets/brand/svg/cabin-silhouette.svg`（76 行全文）、
  `website/styles.css`、`website/assets/ecosystem/ecosystem.css`、`website/pro.css`、
  `website/login.html`（CSS + `<img>` 两处）、`website/index.html`（`<img>` 示例）。
- 其余 18 个页面的 `<img>` 逐行插入未展开成 diff（均为“页脚 `</footer>` 之前插一行”，见补丁末尾的逐页表）；
  应用时按 §2.1 的表逐页插入，类名按 `.foot` / `.eco-foot` 区分，`docs.html` 只加进后一个 footer。
- 应用方法（在完整检出上，`muse-bridge` 分支）：先放 SVG 文件，再 `git apply cabin-footer.patch`，
  然后按补丁末尾逐页表补 18 行 `<img>`；回滚：`git checkout -- website/` 并删除新增 SVG。
- **行号风险**：补丁锚点的行号按头 `e6b8157d` 标注；若合入时头已变，行号可能漂移，以锚点文字（雏菊规则块、
  `</footer>`、`.foot` 规则）为准重新定位，不要只按行号硬贴。

## §5 验证

验证脚本：`verify-cabin-footer.py`（只读：解析 SVG、读补丁与本文档做 grep 断言；不碰仓库、不发请求）。
运行：`python3 verify-cabin-footer.py`。

<!-- VERIFICATION-OUTPUT-START -->
```
$ python3 verify-cabin-footer.py
[PASS] SVG 可解析 — root=svg
[PASS] SVG viewBox 为 0 0 320 200 — viewBox=0 0 320 200
[PASS] SVG 无 script/image/外部引用 — 仅允许 xmlns 命名空间 http://www.w3.org/2000/svg
[PASS] SVG 路径数量合理 — paths=14 circles=18
[PASS] SVG 填色与雏菊同 palette — fill=rgba(233,240,255,0.52)
[PASS] SVG 无 currentColor 属性（<img> 继承不到，须写死填色） — 仅注释文字提及 currentColor
[PASS] 补丁只涉及 6 个文件 — 6 个 diff 头: b/website/assets/brand/svg/cabin-silhouette.svg, b/website/styles.css, b/website/assets/ecosystem/ecosystem.css, b/website/pro.css, b/website/login.html, b/website/index.html
[PASS] 补丁无 brand-bloom.js 的 diff 头 — 命中 0 行
[PASS] 补丁无 .mp4 的 diff 头 — 命中 0 行
[PASS] 补丁无 main.js 的 diff 头 — 命中 0 行
[PASS] 补丁无 splash 的 diff 头 — 命中 0 行
[PASS] 补丁无 hero.mp4 的 diff 头 — 命中 0 行
[PASS] 补丁无 band.mp4 的 diff 头 — 命中 0 行
[PASS] 补丁无删除雏菊规则的行
[PASS] brand-bloom.js 只出现在 + 注释行 — 2 处提及，全部为 + 行
[PASS] 补丁内嵌 SVG 与 staged 文件逐字节一致 — 内嵌 76 行，staged 76 行，sha256=737ae6ec5e28…
[PASS] 补丁包含 .foot__cabin {
[PASS] 补丁包含 .eco-foot__cabin {
[PASS] 补丁包含 <img class="foot__cabin"
[PASS] 补丁包含 <img class="eco-foot__cabin"
[PASS] 补丁包含 assets/brand/svg/cabin-silhouette.svg
[PASS] 补丁包含 @media (max-width: 400px)
[PASS] 集成文档列出全部 21 个有页脚页面 — 缺失: []
[PASS] 集成文档说明 2 个无页脚页面

RESULT: ALL PASS（24/24，退出码 0；2026-11-30）
```
补充核查（脚本外，执行记录）：
- `python3 -c "import xml.etree.ElementTree as ET; ET.parse('cabin-silhouette.svg')"` → `SVG parse OK`。
- `sha256sum cabin-silhouette.svg` → `737ae6ec5e285ed81feb5c09734f6262a6c901ca19f52f7df6e40b175665566c`。
- 雏菊文件基线（头 e6b8157d，GitHub 只读）：`website/assets/brand-bloom.js` SHA `a3191f54262dce998bd6789cdfc3fb4626564167`；
  补丁不含该文件的任何改动，合入后应复核 SHA 不变。
- **补丁未做 `git apply` 实测**（本环境无仓库检出）；合入时以锚点文字定位，行号漂移时不要硬贴（见 §4）。
<!-- VERIFICATION-OUTPUT-END -->

## §6 闭环检查

| # | 链路环节 | 验证方式 | 结果 |
|---|---|---|---|
| 1 | 页面加载 → 小屋 SVG 文件可达 | 静态：补丁新文件路径 `assets/brand/svg/cabin-silhouette.svg` 与 21 页的 `src` 一致；全部页面均在 `website/` 根目录，相对路径通用 | ✅ 静态通过 |
| 2 | 页脚进入视口 → 雏菊逐瓣绽放 | 静态：`brand-bloom.js` 未改动（SHA `a3191f54…`，补丁无其 diff 头）；`footDaisyBloom` / `ecoDaisyBloom` 关键帧未动 | ✅ 静态通过；浏览器实看待确认 |
| 3 | 小屋剪影显示（左下角，与雏菊并列） | 静态：CSS 坐标与雏菊无重叠；`z-index:0` 不盖内容；SVG 解析通过 | ✅ 静态通过；**视觉效果（大小/位置/透明度是否顺眼）未在真实浏览器看过，须实看** |
| 4 | 各页脚一致（21 页） | 静态：逐页核对页脚类型与样式来源（§2.1 全表）；补丁覆盖 styles.css / ecosystem.css / pro.css / login 内联四处样式源 | ✅ 静态通过；逐页浏览器实看待确认 |
| 5 | 窄屏（≤640px / ≤400px） | 静态：断点规则已写，与雏菊同一断点；≤400px 隐藏 | ⚠️ 未实测——须在 360px / 390px 真机或模拟器上看页脚是否拥挤 |
| 6 | 减少动效偏好 | 静态：小屋无动画，不受 `prefers-reduced-motion` 影响；雏菊 reduced-motion 分支未动 | ✅ 静态通过 |
| 7 | 无 JS / brand-bloom 加载失败时 | 静态：小屋为纯 `<img>`，不依赖 JS；雏菊失败不影响小屋显示 | ✅ 静态通过（逻辑推导，未实测断网） |
| 8 | 视频与开屏不受影响 | 静态：补丁无任何视频文件、`main.js`、开屏相关改动 | ✅ 静态通过 |

**未修通、诚实标注的断点**：无静态断点；全部“待确认”项都是**须浏览器实看**（本环境做不到），
不是链路断了。合并后请在完整检出上用浏览器打开 index.html 与 ecosystem.html、pro.html、login.html，
确认：① 小屋在左下角、雏菊在右下角、互不遮挡；② 窄屏 360px 下小屋已隐藏、页脚不溢出；
③ pro.html 的雏菊获得定位后是否与小屋/内容重叠（§2.2 第 4 条的副作用）。

## §7 未做 / 待定的事

1. 未推送、未改仓库：本次只产 staged 文件，合入与推送由主 agent / Noah 定。
2. market.html、index.en.html 无页脚，未加小屋（见 §2.2 第 7 条）；如需统一，需另立任务给这两页加页脚。
3. `styles.css:2170` 那份死的 `.eco-foot__daisy` 规则未清理（与本次无关，留给官网样式去重任务）。
4. 小屋在 ≤400px 隐藏是拍板值；如 Noah 想要窄屏也保留，可把 400px 断点改成只缩不藏（一行 CSS）。
5. 第 4 支视频（山顶小屋，10 秒）与本任务无关，未动；页脚小屋剪影与视频小屋是同一意象的不同载体。
