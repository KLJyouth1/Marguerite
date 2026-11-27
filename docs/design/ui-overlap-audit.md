# 全站图层重叠与间距审计（2026-11-11）

审计对象：`webui` 工作台外壳与业务页（聊天页只测不改）。
方法：Playwright + Chromium，dev server `127.0.0.1:18795`；每页在 5 个视口各截 3 张（首屏 / 整页 / 滚动到底），并对所有可见交互控件做 5 点 `elementFromPoint` 命中测试、对文本叶子节点做裁剪检测、对同级块做间距分布统计。

视口：1440×900、1024×768、768×1024、1152×720（≈1440 桌面 @125%）、960×600（≈1440 桌面 @150%）。
页面：overview / usage / sessions / settings / logs / engine / skills / artifacts / task / mcp / tools / chat。
证据图：`docs/design/ui-audit-evidence/`。原始 JSON 与其余 60 张截图在 `.tmp/ui-audit/`（中间产物，未入库）。

## 页面 × 问题 × 证据 × 实测数字（按严重度）

| # | 级别 | 页面 / 视口 | 问题 | 证据 | 实测数字 |
|---|---|---|---|---|---|
| 1 | P0 | 所有非聊天页 · 1440 | 顶栏模式切换器点不到：`<button.mode-badge>` 的可点击区域被 `pointer-events:none` 继承链吃掉，点击穿透到内容区 | `1440x900-overview.png` | `.mode-badge` rect `x=328..414, y=17..47`，computed `pointer-events:none`；`elementFromPoint(371,32)` 返回 `main#content`；同时 `.topbar{pointer-events:none}` 只对 `.topbar-left/.topbar-right` 恢复，`#app-route-header`（ModeBadge 所在容器）未恢复 |
| 2 | P0 | MCP · 1024 | 桌宠气泡压住「Refresh」按钮，点击被气泡拦截 | `1024x768-mcp.png` | Refresh rect `726..823 × 87..123`；命中点 `(771,105)` 返回 `div.pet-bubble`；桌宠 168×186 |
| 3 | P0 | 所有页 · 1024（图标轨） | 侧栏折叠按钮越出 64px 图标轨 7px，被 `overflow:hidden` 裁掉，中心点命中内容区 | `1024x768-overview.png` | `.sidebar` `0..64`，右内边距 8；`.sidebar-dock-toggle` `x=43..71, w=28`；越界 `71-64=7px`；`elementFromPoint(57,32)` → 内容区 |
| 4 | P1 | sessions · 960×600 @150% | 滚动到底时内容从悬浮顶栏下方穿过：筛选行顶边贴到视口 0，顶栏胶囊压在筛选/搜索上 → **已修，见「顶栏策略」** | 修前：筛选行 `top=-11..21`（21px 露在 14..50 的胶囊带里）、内容视口 `top=0`、clearance `-50`；修后：内容视口 `top=54`、clearance `+4`、栏带内可见内容 0、被遮挡控件 0 |
| 5 | P1 | usage · 1440 | 一级块节奏断裂：最后一组前 84px，其余 44px | `1440x900-usage.png` | `.control-stage` 子块间距 `44px×7, 84px×1`；`.control-section + .control-section` 计算 `margin-top:40px` 与 flex `gap:44px` 叠加 |
| 6 | P1 | 全站 | 同一层级的一级块间距在 40–56 之间漂移 | 各页整页图 | overview `44×2 + 62×1`；usage `44×7 + 84×1`；sessions `40×3`；logs `40×2`；engine `56×6`；skills `44×2 + 56×1`；mcp `54×1 + 56×3`；artifacts `40×1` |
| 7 | P2 | overview · 1440 | 版本读数 `v— · —` 孤立在卡片下方右侧，无容器、无标签 → **已修：取不到版本时整条不渲染** | `.ov-readout__version` `x=1338,y=464,34×19`；修后断开网关时 `versionCount=0`（1440/1024/960 三档均 0） |
| 8 | P2 | 所有页 · 1440 | 音乐按钮右缘被下拉 caret 覆盖 6px，点按钮右缘会打开菜单 | `1440x900-overview.png` | `.bgm-toggle` `1234.5..1266.5`；`.bgm-caret` `1260.5..1288.5`；重叠 6px；命中点 `(1264,46)` → `.bgm-caret` | <!-- 边界：仅 1440 档截图覆盖的页面，其他断点未复核 -->
| 9 | P2 | overview · 1024/1440 | 桌宠压住「Loading health report / 健康报告」卡片 | `1024x768-overview.png` | 桌宠 `1052..1220 × 634..820`（1440）；卡片 `638..716` 高，横向贯穿 `325..1375` |
| 10 | 观察 | usage · 768 | 同类卡片 18px、跨组 58px；有层级含义，但两级之间无中间档 | `768x1024-usage.png` | 卡片间 `18px`；Daily activity → Model tiers `58px`（3.2×） |

### 未能复现（不计入问题，避免误报）

- `1440×900 settings` 首轮截图空白：3.4s 时截到，6s 后模态框正常渲染（`120,68,1200×765`，遮罩 `0,0,1440×900 rgba(0,0,0,.4)`）。判定为时序，不是布局 bug。
- engine 1024「registry 按钮被裁 8px」、chat 1024「empty-state chip 被 textarea 压住」：复测未复现（骨架屏/空态切换时序），不作为结论。
- 768/960 下未发现文档级横向溢出（`scrollWidth == innerWidth`）。

## 间距实测（1440×900，一级块 = `.control-stage` 直接子块）

| 页面 | 一级块间距 | 组内卡片间距 | 备注 |
|---|---|---|---|
| overview | 44, 44, 62 | 18 | 62 出现在最后一组前 |
| usage | 44 ×7, 84 ×1 | 18 | 84 = 44 flex gap + 40 section margin |
| sessions | 40 ×3 | 18 | — |
| logs | 40 ×2 | 18 | — |
| engine | 56 ×6（计算 gap 40） | 18 | 子块另有 16px margin |
| skills | 44, 44, 56 | 18 | — |
| mcp | 54, 56, 56, 56 | 18 | 首块多 2px（header 边框） |
| artifacts | 40 | 18 | — |

结论：卡片内部 padding 24、圆角 14、边框 1px 全站一致；不一致的是一级块间距（40/44/54/56）与「section 自带 margin 叠加 flex gap」的双倍间距。

## 高 DPI / 窄屏

- 1024（≈1280 桌面 @125%）：图标轨固定越界 7px（#3），与高度无关。
- 960×600（≈1440 桌面 @150%）：顶栏与内容层的穿模在滚动后出现（#4），1280 高度下不明显。
- 768：卡片网格 `auto-fit minmax(200px,1fr)` 退化为 3+2 列，无横向溢出；settings 模态框改为全屏抽屉，背景正确被遮罩挡住。
- 1152×720 @125%：settings 模态框 1024×600 居中，余量 64px/60px，无裁切。

## 改动清单与复测（本线已改）

| 问题 | 改动 | 复测 |
|---|---|---|
| #1 模式切换器点不到 | `styles/shell-a11y.css`：`#app .topbar .mode-badge-wrap { pointer-events:auto }` | `elementFromPoint(371,32)` 返回 `BUTTON.mode-badge`；点击后 `.mode-menu` 打开（`MODE MENU OPEN true`） |
| #3 图标轨折叠按钮越界 | `styles/shell-a11y.css`：图标轨内 `.sidebar-brand` 改上下两行 | 按钮 rect `x=18..46`，`right(46) <= sidebar.right(64)`，命中返回按钮内 `<svg>` |
| #5 84px 双倍间距 | `styles/shell-a11y.css`：`.control-stage` 直接子块 `margin-block-start:0` | usage 一级块间距 `[44,44,44,44,44,44,44,44]`（原 `44×7 + 84`） |
| #6 一级块 40/54/56 漂移 | 同上（去掉子块自带的 12–18px margin） | engine `[40×6]`、mcp `[40×4]`、overview `[44,44,44]`、skills `[44,44]` |
| #8 BGM 热区重叠 6px | `styles/shell-a11y.css`：`.bgm-menu-wrap` 60px、`.bgm-caret` 去掉 -6px 负边距 | 重叠 `0px`；按钮右缘命中 `bgm-toggle`（原为 `bgm-caret`） |

未改、只上报：#2/#9 桌宠（`components/pet/**`，定位已交对话页线）、#10 组间 58px（层级合理）。

## 顶栏策略：内容区让出顶部安全区（选 B，不选「滚动加栏背景」）

**为什么选 B**：判据有两条——内容不许从栏下穿出来，栏本身不能变成挡住内容的实心板。
「滚动时给栏加背景」只能让穿出来的内容*看起来*被盖住：栏高 36px + 上下留白，要盖住就得铺一块 50–60px 的不透明/模糊板，正好违反第二条；而且要 JS 监听滚动或依赖 scroll-timeline。
「内容区让出安全区」把滚动视口整体下移到栏下沿（`margin-block-start:54px`，`padding-block-start:6px`），内容物理上到不了栏带里，栏保持透明胶囊。
原 `.content` 的 `padding-top`（1440 下 60.48）本来就是给顶栏让位，这里把它换成容器外边距，首屏内容位置不变（`firstChildTop` 修前 60.48 / 修后 60）。
聊天页用 `.content--chat` 排除，未受影响（`marginTop=0`，`top=56` 为其自身布局）。

| 读数 | 1440×900 修前 | 1440×900 修后 | 960×600 修前 | 960×600 修后 |
|---|---|---|---|---|
| 内容滚动视口 top | 0 | **54** | 0 | **54** |
| 顶栏下沿 | 50 | 50 | 50 | 50 |
| clearance（视口 top − 栏下沿） | −50 | **+4** | −50 | **+4** |
| 滚动到底时栏带内可见内容 | 0 | **0** | 筛选行 `-11..21`（21px 可见） | **0**（该行 rect `-11..21`，整段在 54 以上被裁） |
| 栏带内被遮挡的控件（命中测试） | 0 | **0** | 0 | **0** |
| 内容视口高度 | 876 | 822（−6.2%） | 600 | 546（−9.0%） |
| 首屏内容 top | 60.48 | 60 | 42 | 60（+18） |

代价如实写：1440 下可用滚动高度少 54px；960×600 下少 54px，且首屏内容比原来低 18px。换来的是任何滚动位置都不会有内容从栏下穿出。

## 桌宠遮挡记录（只报不改，定位已交给对话页线）

| 视口 | 页面 | 被压对象 | 读数 |
|---|---|---|---|
| 1024×768 | overview | 健康报告卡（非控件） | 桌宠 `636..804 × 502..688`，卡片 `110..978 × 621..696`，重叠 `168×66 = 11135px²` |
| 1024×768 | mcp（首轮审计时） | Refresh 按钮（控件） | 按钮 `721..821 × 104..140`，气泡命中 `(771,105)`，点击被气泡拦截；复测时桌宠已回到底部默认位，未再复现 |
| 1440×900 | overview | 无重叠 | 桌宠 `1052..1220 × 634..820`，卡片 `325..1375 × 492..566`，重叠 0 |

桌宠位置会随页面/状态变化，以上是实测实例，不是穷举。第三轮起不再依赖「宠物自己躲」：
任何可点击控件的 24px 净空由停放判定强制（见「桌宠 24px 控件净空硬规则」），
外观、停靠与拖拽行为未改。

## 主题层同步修复（第二轮，含读数）

| 主题 | 令牌 | 旧值 → 新值 | 读数（对 `--bg-surface`） |
|---|---|---|---|
| arctic | `--syntax-comment` | `#616E88` → `#97A8C2` | 2.20 → 4.67 |
| arctic | `--syntax-keyword` / `--syntax-literal` | `#81A1C1` / `#D08770` → `#8CAECE` / `#DF9880` | 4.19 / 3.96 → 4.86 / 4.80 |
| arctic | `--border` / `--hairline` | `#3B4252` / `#353D4B` → `#4F5B70` / `#414B5D` | border 对 surface-2 1.00 → 1.47；hairline 对 surface 1.03 → 1.28 |
| dark | `--border` | `#303034` → `#3A3A40` | 对 elevated 1.04 → 1.22 |
| vapor | `--border` / `--syntax-comment` | `#3a2560` / `#7c6aa8` → `#4A3175` / `#9987C4` | 对 elevated 1.00 → 1.23；注释 3.57 → 5.27 |
| ink | `--syntax-comment` | `#8a8a8a` → `#696969` | 2.98 → 4.73 |
| miami | `--syntax-comment` | `#9A7A88` → `#7D5A6A` | 3.70 → 5.76 |
| synthwave | `--syntax-comment` | `#7a5aa8` → `#A184D6` | 3.26 → 5.74 |
| terminal | `--syntax-comment` | `#7a6636` → `#AC9250` | 3.42 → 6.32 |
| ember | `--syntax-comment` | `#a8735a` → `#B07A60` | 4.42 → 4.87 |
| crt-green | `--syntax-comment` | `#4f8f66` → `#52946A` | 4.46 → 4.74 |
| light / dark / arctic / ink | `--focus-ring` | 40% → 78% | 对 `--bg`：1.88/2.16/2.25/2.01 → 3.81/4.72/4.45/4.21 |
| miami | `--focus-ring` | 60% → 76% | 2.71 → 3.48 |
| 设置表单 | 输入框描边 | `--hairline` → `--border` | arctic 1.03 → 1.47 |

以下三项**按 WCAG 豁免保留，不为了数值好看改**：

- `--border-strong` 在浅底 1.46–2.22：它是装饰性描边（悬停/选中强调），不是控件唯一边界；控件边界由 `--border`/焦点环承担（≥3:1）。
- 禁用态 `--text-dim` 再乘 0.5 后 2.03–2.68：WCAG 1.4.3 明确豁免禁用控件；若强行抬亮会让「禁用」失去语义。
- light 的 `--bg-elevated` 与 `--bg-surface` 同色（1.00）：弹层靠阴影与边框分层，这是浅色主题的既有设计，不改描边。

`--bg-elevated` 在 miami 为 1.03 同理保留。

## 12 主题实数矩阵（修后，对 `--bg-surface` / `--bg` 的对比度）

| 主题 | text-dim/surface | syntax-comment | border/elevated | 焦点环/bg | 输入框描边/surface | 正文最差项 |
|---|---|---|---|---|---|---|
| arctic | 5.96 | 4.67 | 1.26 | 4.45 | 1.64 | 4.56 |
| crt-green | 6.00 | 4.74 | 1.52 | 12.94 | 1.88 | 4.86 |
| dark | 5.40 | 5.28 | 1.22 | 4.72 | 1.44 | 4.56 |
| ember | 5.96 | 4.87 | 1.28 | 6.80 | 1.55 | 4.90 |
| ink | 5.10 | 4.73 | 1.46 | 5.76 | 1.32 | 4.63 |
| light | 5.23 | 5.42 | 1.25 | 3.99 | 1.25 | 4.60 |
| liquid-glass | 6.17 | 5.66 | 1.24 | 10.68 | 1.42 | 5.37 |
| marguerite-night | 6.41 | 5.38 | 1.32 | 11.85 | 1.60 | 5.28 |
| miami | 5.27 | 5.76 | 1.45 | 4.25 | 1.41 | 4.80 |
| synthwave | 6.00 | 5.74 | 1.30 | 5.38 | 1.62 | 4.83 |
| terminal | 5.19 | 6.32 | 1.28 | 10.38 | 1.45 | 4.58 |
| vapor | 5.94 | 5.27 | 1.23 | 6.43 | 1.58 | 4.61 |

判读：12 主题的正文/次要/tertiary 文本全部 ≥4.5；代码注释全部 ≥4.5（修前 8 个主题 2.20–4.46）；一级分隔线对 elevated ≥1.22（修前 arctic/vapor 1.00、dark 1.04、synthwave 1.10）；焦点环对 bg ≥3.99（修前 light 1.88）。`liquid-glass` 的 82%/92% 暗纱未因提对比度改成实心：正文层仍是 `color-mix(--bg 82%, transparent)`，只把参数滑块下限从 30% 抬到 82%。

## 主题差异化契约（第三轮，2026-11-12）

用户原话：「各种主题的样式我没看见什么变化」。根因不是令牌缺失，而是**几何只有一套**：
12 个主题里 9 个引用同一条 foundation 圆角梯，`apple-modern.css` 又把卡片
`padding` 写死 24px、`border-color` 写死 transparent、`box-shadow` 写死 `--elev-1`，
密度与边影两条轴在浏览器里被整条覆盖。本轮把「差异」写成可测契约。

取值表：`webui/src/themes/differentiation.json`（唯一真源）。
静态守卫：`webui/scripts/check-theme-differentiation.mjs`（已挂进 `check:architecture`）。
运行时读数：`webui/scripts/audit-theme-differentiation.mjs`（Playwright，1440×900 / 1024×768）。

### 五轴取值表

| 主题 | 圆角 控件/卡片/面板/弹层 | 密度档 | 边影 | 动效档 | 主色占屏上限 |
|---|---|---|---|---|---|
| light | 8/12/16/20 | -1 tight | line | crisp | 4% |
| dark | 10/14/18/24 | 0 standard | line | steady | 4% |
| arctic | 6/10/14/18 | -1 tight | line | steady | 4% |
| ink | 2/4/6/8 | +1 roomy | line | glide | 3% |
| terminal | 0/0/0/0 | -2 compact | line | snap | 5% |
| crt-green | 3/6/9/12 | -2 compact | line | snap | 5% |
| ember | 0/0/0/0 | +1 roomy | shadow | spring | 6% |
| liquid-glass | 14/22/24/30 | +2 airy | shadow | soft | 4% |
| marguerite-night | 12/16/22/28 | +1 roomy | shadow | glide | 5% |
| miami | 2/6/10/14 | 0 standard | line | crisp | 8% |
| synthwave | 0/0/0/0 | 0 standard | shadow | spring | 9% |
| vapor | 16/20/26/32 | +2 airy | shadow | soft | 8% |

密度五档（`--density-pad/gap/row/lh`）：compact 12/4/28/1.38、tight 14/6/32/1.44、
standard 18/8/36/1.5、roomy 22/10/40/1.56、airy 26/12/46/1.62。
动效六档（`--dur-fast/base/enter` + `--ease-standard`）：snap 60/100/140、
crisp 90/150/220、steady 120/200/280、glide 150/240/340、soft 190/320/460、spring 110/180/260（过冲）。

### 怎么量（每条都有判据，不是观感）

| 轴 | 量法 | 通过判据 |
|---|---|---|
| 圆角 | `getComputedStyle(card).borderTopLeftRadius` | 等于表中对应档 |
| 密度 | 卡片 `padding-top`、网格 `gap`、设置行 `min-height`、`line-height/font-size` | 落在一档，且主题间至少用满 4 档 |
| 边影 | 卡片 `border-top-color` 的 alpha + `box-shadow` 是否 none | line=1+none，shadow=0+有影 |
| 动效 | 卡片 `animation-duration` + `--ease-standard` 计算值 | 等于所声明档 |
| 主色占屏 | 6px 网格 `elementFromPoint`，取首个不透明祖先背景，色相距 accent/secondary ≤22°、饱和度 ≥0.4、并排除 bg/surface 家族 | ≤ `--accent-area-max` |

### 运行时实测（1440×900，`/usage`）

```
theme            radius      pad  lh    borderA shadow  anim    accent%  cap
light            12px        14   23.04 1       none    0.22s   0.74     4
dark             14px        18   24    1       none    0.28s   0.74     4
arctic           10px        14   23.04 1       none    0.28s   0.74     4
ink              4px         22   24.96 1       none    0.34s   0.74     3
terminal         0px         12   22.08 1       none    0.14s   0.74     5
crt-green        6px         12   22.08 1       none    0.14s   0.74     5
ember            0px         22   24.96 0       yes     0.26s   0.74     6
liquid-glass     22px        26   25.92 color-mix yes    0.46s   0.71     4
marguerite-night 16px        22   24.96 0       yes     0.34s   0.72     5
miami            6px         18   24    1       none    0.22s   0.74     8
synthwave        0px         18   24    0       yes     0.26s   0.74     9
vapor            20px        26   25.92 0       yes     0.46s   0.74     8
```

可测差异幅度：卡片圆角 0→22px（另 config 上限 32）；内边距 12→26px（2.17×）；
正文行高 22.08→25.92px（1.38→1.62）；描边 alpha 1↔0；阴影有/无；入场 140→460ms（3.3×）。
脚本同时校验「谱系足够散」：12 个主题 12 个不同签名，圆角 ≥6 档、密度 ≥4 档、边影 ≥2 种、动效 ≥4 档，任一不满足即失败。

### 明说做不出来的两项

1. **主色占屏上限目前不是差异来源**。12 主题实测 0.71–0.74%（`/usage`）、0.08–1.41%（`/mcp`、`/`），
   而声明的上限是 3–9%。它是一条**护栏**（防止某个主题把自己刷成色块），不是让主题「看起来不同」的轴。
   要让上限变成真差异，需要按页给预算（图表页天然高、设置页应接近 0），本轮不做——按页预算表没有实测依据，
   硬定只会变成拍脑袋。
2. **`flat`（纯色分层）策略未采用**。浅底主题 `bg` 与 `bg-surface` 的对比只有 1.03–1.07，
   去掉描边和阴影后卡片边界不可辨；深底同样只有 1.02–1.10。所以边影轴只保留 line / shadow 两档，
   没有为了凑第三种策略去加纹理或渐变。

另外，`liquid-glass` 的 `--glass-radius` 是玻璃实验室的用户可调项（8–40），契约取默认 22px 与
`--radius-card` 对齐，避免静态表与真实渲染脱节；用户拖动滑块不属于主题违约。

## 三项「仍未达标」收口（2026-11-12）

### 1) `--border-strong` 在浅底 1.46–2.22

按 WCAG 1.4.11（可交互边界 3:1）把全部 12 个主题的 `--border-strong` 抬到 ≥3:1
（判据同时看 surface / elevated / surface-2 三个底面，取最差项）。普通描边仍是
`--border`，日常卡片不会变重：

| 主题 | 修前/surface | 修后/surface | 修后/elevated | 新值 |
|---|---|---|---|---|
| light | 1.46 | 3.27 | 3.27 | #8E8E90 |
| ink | 1.70 | 3.18 | 3.50 | #87857F |
| miami | 1.89 | 3.23 | 3.32 | #948A94 |
| dark | 1.68 | 3.59 | 3.03 | #767678 |
| arctic | 2.07 | 3.93 | 3.01 | #9399A2 |
| terminal | 2.22 | 3.43 | 3.03 | #7A663B |
| crt-green | 3.26 | 3.26（原已达标） | — | #2C7A48 |
| ember | 1.96 | 3.70 | 3.04 | #816F68 |
| liquid-glass | 1.94 | 3.45 | 3.00 | #646972 |
| marguerite-night | 1.98 | 3.69 | 3.04 | #6A7086 |
| synthwave | 1.85 | 3.78 | 3.04 | #7C6E8D |
| vapor | 1.83 | 3.88 | 3.01 | #817496 |

连带影响（必须说清代价）：`--border-strong` 同时是 `--composer-border` 与
`--elev-2/3` 的 1px 环，所以聊天输入框描边与所有浮层外环也一起变实。这是边界可见性的正确方向，
但深色主题的浮层会比上一轮更「有框」。

连带修一处层级倒挂：light 的 `--border-focus` 原为 #B9BAC1（白底 1.9），
比新的 `--border-strong` 更淡，会出现「悬停比静止淡」；压到 #77787D（白底 4.42）。

### 2) 禁用态文字 2.03–2.68

根因是 `--state-disabled-opacity: 0.5` 叠在已经是 `--text-muted` 的文字上，双重淡化。

- 全局令牌 0.5 → **0.75**（其余用该令牌的控件一起抬高）。
- `.btn:disabled` 改成中性瓷砖：`background: --bg-surface-2; color: --text-dim; border: --border; opacity: 1`。
  实测 `text-dim / bg-surface-2`：light 4.60、ink 4.63、miami 4.80、dark 4.88，12 主题最小 4.60（原 2.03–2.68）。
- 代价：主按钮禁用时不再是「淡掉的品牌色」，而是灰底瓷砖；聊天里的发送按钮禁用态同样变灰（样式改动在 base.css，未碰聊天组件）。

### 3) light 的 `--bg-elevated` 与 `--bg-surface` 同色

**不能靠色阶修**：surface 已是 #FFFFFF，白色是上限，任何「更亮的 elevated」都不存在；
把 surface 调成 #FDFDFD 只能得到 1.01 的色差，属于「为了看起来改了」的假修复。

替代方案（已实施）：把「抬起」交给结构而不是颜色——light 的 `--elev-2` / `--elev-3` 增加
1px 内环（`0 0 0 1px rgba(16,20,26,.06/.08)`）+ 原阴影，浮层在纯白卡片上有可测边界。
代价：内环自身只有 1.12:1，达不到 3:1，极亮屏上仍然主要靠阴影辨认；若要求色阶可辨，
就必须整体降低 surface 白度（会让全站发灰），本轮不做。

## 桌宠 24px 控件净空硬规则（2026-11-12）

规则：**任何可点击控件周围 24px 内不得出现桌宠或其气泡**。不依赖宠物「自己躲」——
判定放在停放逻辑里，一旦进入 24px 直接 `is-parked`（整只隐藏），不是半透明让位。

实现：
- `components/pet/petOcclusion.ts`：新增 `PET_CLICKABLE_SELECTORS`（15 类，含 `role=tab/switch/checkbox/radio/option`）、
  `PET_CONTROL_CLEARANCE = 24`、`petViolatesControlClearance()`（外扩矩形判定，排除宠物自身子树）。
- `components/pet/DesktopPet.vue`：`evaluateParking()` 先跑 24px 检查再跑原 keep-out；`petClientRect()`
  把 `.pet-bubble` 的实际外框并入占位矩形（气泡压在 MCP Refresh 上就是气泡而不是身体）。
  未改外观、未改停靠/拖拽行为。

自动检查（两层）：
- 单测 `petOcclusion.test.ts`：23px→违规、24px→合规（边界含等号）；四个方向；5 个 role；
  `display:none` 不算；宠物自身按钮不算；并锁住「DesktopPet 真的调用了它」「占位矩形真的并了气泡」。
- 运行时 `audit-theme-differentiation.mjs`：对每个主题/页面扫描全部可点击控件，算宠物∪气泡的
  Chebyshev 净空，<24px 打印违规并以退出码 2 结束。

实测：
- `/mcp` 1024×768 默认落点：宠物可见，最近控件净空 43px（无违规）。
- 强制把宠物放到贴住控件 5px 处：`hidden parked` —— 端到端证明「判定 → 隐藏」这条链路真的接通
  （9–23px 的灰区边界由单测 23/24 两档证明；运行时的桌宠会自己散步，落点不可控，所以不在浏览器里赌落点）。
- `/usage`：宠物本来就因 keep-out 隐藏（`hidden parked`），符合预期。
- 已知窗口：位置变化后停放判定有 150ms 防抖，宠物被拖动/散步的最后 150ms 内可能短暂压住控件。

## 门禁（真跑，2026-11-12，第三轮改动后）

| 命令 | 退出码 | 结果 |
|---|---|---|
| `npm run typecheck` | 0 | 15 个守卫全过，含新增 `Theme differentiation check passed (12 themes, 12 distinct signatures)`；`12 theme(s) contrast-checked` 仍全 PASS |
| `npm run build` | 0 | 墙钟 127s（最终态，含 typecheck）；`295 files in webui/dist`；主题 bundle 懒加载守卫通过（1 skin + 7 world，入口 0 bytes） |
| `npx vitest run --maxWorkers=1` | 0 | 最终态串行单 worker：1886 文件 / 6050 通过 / 2 skipped / 0 失败；墙钟 306s。中途有一次与构建/浏览器审计并发的串行跑出现 2 个 `STACK_TRACE_ERROR` 超时（SettingsDialog.dataMaintenance 两条），单跑该文件 2/2 通过、4.0s，判定为环境争用抖动，不计入通过记录 |
| `npx vitest run src/components/pet` | 0 | 15 文件 / 229 通过，7.0s（含新增 24px 边界用例） |

## 归属说明

- #2、#9 属桌宠组件（`components/pet/**`）：第三轮只改「避让判定」（`petOcclusion.ts` 的 24px 规则 +
  `DesktopPet.vue` 的停放调用与占位矩形），外观、停靠、拖拽行为未动。
- 聊天页（`ChatView.vue`、`components/chat/**`、`chat-view.css`、`chat-surface-v2.css`）未改；本轮自动化对聊天页的疑似遮挡均未复现，未写入问题表。
- 本线可直接修：#1、#3、#5、#6、#7、#8。
