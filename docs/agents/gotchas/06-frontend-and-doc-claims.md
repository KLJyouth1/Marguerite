<!-- 本分册由 docs/agents/04-gotchas.md 按主题拆出（拆分日 2026-11-01；原册 127636 B / 1044 行，超「分册 ≤ 32 KiB」约定 4 倍）。
     哨兵行以下的正文是从原文件**逐字节搬运**的条目，一字未改；每条上方 `<!-- source: ... -->` 记录其在原文件里的行区间。
     新增同主题的坑请写进本册，不要写回 04-gotchas.md —— 它现在只是索引。 -->

## 4.x 已知坑 · 分册：呈现层漂移：前端界面与 i18n / 文档·官网·截图的自我宣称

<!-- ==== BODY: 以下正文逐字节搬运自 docs/agents/04-gotchas.md（2026-11-01 快照）==== -->
<!-- source: 04-gotchas.md L430-438 -->
- **📄 两份 README 会各自漂移，而没有任何门禁比对它们**（R27 实测）。`README.zh-Hans.md` 落后于
  `README.md` 一整代：写着整道闸门 **15/15 全绿（2026-09-22）**，而真实是 **18/18**；基线写 **2533 / 3212（310 文件）**，
  真实是 **2538 / 3216（311 文件）**；表里**完全没有** `pyengine` 那一层（758 个测试）与密钥扫描行；
  i18n 写 **3834 键**，实测 **3862 键**（脚本逐叶子统计，6 个 locale 全部 3862）；
  还声称 `PHASE_*.md` / `Security_Audit_*.md` 躺在仓库里 —— 它们早已隔离到 `docs/internal/`（实测根目录只剩
  7 个 `.md`，全是入口与社区健康文件）。**一个中文读者看到的是更旧、更小的项目**，而两页互相矛盾。
  **判据（可复用）**：语言差异不是差异 —— 只比对**与语言无关的事实**（`NNN passed / N failed` 基线、
  `NNN ignored/skipped/files`、`N/N` 闸门总数、locale 键数、版本号），并把「表格里出现的脚本名」求交集；
  行标题（`webui unit tests` vs `webui 单测`）不参与比对，否则全是假阳性。
<!-- source: 04-gotchas.md L439-491 -->
- **🌐 官网印了几十个「硬事实」，而 `check-readme-claims.py` 只看两份 README —— 网站从来没有任何核对**（2026-10-28 实测）。
  首次逐条对账当场查出**七类**漂移，全部是用户可见的宣传口径：
  1. **内置工具写 85，页脚又写 67，而注册表实测 74**（2026-10-28 快照；此数随注册表变化，
     唯一口径是 `agent.selfcheck` 的 `tools.count`，页面里那条 `data-count` 必须跟着它改）。`85` 是 `marguerite-core capabilities --json` 的
     `real` 计数（`total 97 / real 85 / partial 11`），**不是** `register_builtin_tools` 的条目数；而它当时引用的
     命令 `marguerite-core serve --health` **根本不返回工具数**。⇒ 口径必须挂在那条真会打印该数字的命令上，
     否则数字迟早变成别人的数字。
  2. **测试基线停在 4220 / 4816**，而同日 `verify.sh --clean --all` 全绿是 **4230 / 4898**。
  3. **代码行数台账落后整整一个冲刺**：`git archive HEAD` 单独跑一遍测量，23 项里 **11 项**与 HEAD 自家数字不一致
     （Rust 254,605→268,375、前端 308,344→334,418、Python 413,506→463,482、CJK 棘轮 380→408、工具模块 31→30…）——
     即**「过期」不是写错一个数，是近一半的数字各停在各自己的时间点**。（这是**修正前**的那一遍；把官网数字推到工作区实测值之后再回测 HEAD，是下面那条边界里的 **13 项**。）
  4. **`core/src/provider` 这个目录不存在**（14 个 provider id 是散在 `core/src` 里的字符串字面量，其中 8 个在 `core/src/model`）。
     它出现在官网 + 两份 README 共 **3 个已发布文件**里 —— 与 §4「死链指到仓库外」同族，只是这次指向的是**仓库内不存在的目录**。
  5. **「2,178 份技能文档」把被 gitignore 的 `skills/blender-skills/`（547 个 `.md`）也算进去了**，而提交集实测 **1,631**。
     ⇒ 任何「随仓库发布」口径的计数只能取 `git ls-files -c -o --exclude-standard`，且**只算磁盘上真实存在的文件**。
  6. **两份 README 的「架构守卫」写 10 项，`webui/package.json` 的 `check:architecture` 实际串了 13 项**
     （官网倒是对的）。`check-readme-claims.py` 只比对中英两份**互相**一致，所以两份一起过期时它照绿。
  7. **两份 README 介绍这条检查时写「约 20 个数字」，而它核对的是 23 项** —— 修完前六类后，这句**自我介绍**
     自己成了新的漂移。⇒ 检查器现在把 `len(claims)` 钉在两份 README 的那句话上：加一项宣称却忘了改文档，当场红。
  ✅ 已修：`scripts/check-website-claims.py`（纯标准库）按上条口径**先测量再比对**，覆盖 23 项数字 +
  「官网 `<code>` 里的纯路径必须存在」+「不得外链到 `remote.origin.url` 那个源码仓库（未开源期间）」，
  已接入 CI `docs` job（第六项）。**刻意不接进 `verify.sh`**：闸门总数 25 印在 README×2、AGENTS.md、官网四处，
  改总数得同步五处，而这条检查与 Rust/Node 栈无关。
  ⚠️ **与 `check-secrets.py` 当年同一条边界**：它测的是**工作区**。2026-10-28 用 `git archive HEAD` 单独跑了两遍，
  第二遍是「官网数字已提交、代码台账未提交」的那个状态：**23 项里 13 项对不上** ——
  7 项是代码行数类（Rust 276,649↔268,375、前端 339,170↔334,418、Python 463,508↔463,482、工具模块 31↔30、CJK 棘轮 380↔408…），
  2 项是两份 README 的「10 项架构守卫」（改成 13 的那次没落地），4 项是「本页印了几个数」这句新措辞**在 HEAD 里还不存在**。
  ⇒ **在「官网数字 + 文档措辞 + 代码」一起落地之前，这条 CI 步骤必然红** —— 那是守卫在正确报警，不是回归
  （AGENTS.md §4 密钥扫描那条写的是同一件事）。**只有 13 项归零才是这一节的终点，不是「脚本跑过一次」。**
  ⚠️ **接线时踩到的三个测量坑（都是检查器自己的 bug，不是官网）**：
  ① **子进程中文输出按 UTF-8 解码得到乱码** —— `check-version-sync.py --print` 在 cp936 控制台下写 GBK 字节，
     正则永远匹配不上（§4「别用终端显示下结论」那条坑的变体）；给子进程 `PYTHONUTF8=1` 即可。
  ② **`SUPPORTED_METHODS` 必须先剥行注释再取字面量** —— 注释里出现的方法名会被当成声明，不剥会多出十几条
     （2026-10-31 实测：剥后 475；不剥注释会多出十几条，且多出来的数量随注释增删漂移，故不写死）；口径要和 `webui/scripts/check-rpc-contract.mjs` 与
     `scripts/check-website-claims.py` 逐字一致，否则「N 条」这条宣传会被检查器判成漂移。
     这个数字随每次新增 RPC 变化 —— 改方法数就**同时**改官网三处（正文 / `data-count` / 页脚），
     本节不再写死当前值（只留带日期的实测快照），避免每加一条方法就漂移一次。
  ③ **`控制台视图` 对应的是 `ls webui/src/views/*.vue`**（顶层；2026-10-30 实测 50），递归数会多 1
     （多一个 `views/web/SettingsView.vue`，实测 51）—— 官网把命令印在数字旁边，测量就必须按那条命令来。
  **变异实测（五条都有牙）**：把 webui 基线改回 4816 → `webui_tests: 官网宣称 4,816 · 实测 4,898`；
  注入 `core/src/provider` → `死路径`；把安装包外链换成源码仓库外链 → `不应外链到源码仓库`；
  把「25 项发版门禁」改成「若干」 → `官网里找不到这条数字（结构变了，检查器需要跟着改）`；
  把 README 那句「23 个数字」改成「20」 → `README.md: 宣称核对 20 项 · 本脚本实际核对 23 项`
  （改动后按字节 sha256 复核，被改文件已原样还原）。
  ⚠️ **诚实边界**：它核对的是「官网 vs 当前文件树」，**不核对测试基线是否还成立** —— 4230/4898 只能靠人复跑闸门
  （同 §2 那句「过期基线只能靠人复测」）。它也**不会**发现官网少写了一条声明（只查它写了的那 23 项）。
  ⚠️ **官网新增的「本地模型」一节不在这 23 项里**（`e7d2f14` 在我这轮对账之后落地）：那一节的数字来自
  **GitHub Releases `v0.17-C` 的发布物**与模型仓库 README，本机只有被 gitignore 的 `.tmp/office-model-README.md`
  副本 —— `check-website-claims.py` 结构上量不到。2026-10-28 用 `api.github.com` 逐条对过：q4_K_M **940.4 MiB**、
  适配器 **16.7 MiB**、f16 两卷 **2000.0 + 950.4 MiB**（即官网写的 2.9 GiB）、发布日 **2026-10-19** 全部相符，
  四个宏平均（0.3936 / 0.3937 / 0.3766 / 0.3060）与「红条」明细在模型仓库 README 里逐条命中。
  ⇒ 官网那句「每个数字都对应一条命令」因此**限定为代码台账那 23 项**（`trust__how` 里明写了这一区分，
  并且这个条数也被检查器钉住：改官网文案里的 23 → 当场红）。
<!-- source: 04-gotchas.md L492-501 -->
- **🔗 相对链接会悄悄指到仓库外面**（R27 实测）。`README.zh-Hans.md` 写的是 `[SECURITY.md](../SECURITY.md)`
  与 `[AGENTS.md](../AGENTS.md)` —— 该文件就在**仓库根**，`../` 于是指到仓库之外，在 GitHub 上是**两个死链**
  （英文版写的是 `SECURITY.md`，正确）。同类还有 `docs/archive/architecture.md` 的 `../config.yaml`（正确是 `../../config.yaml`）。
  **实测口径**：把 `git ls-files -co --exclude-standard` 里的 **2096 个 markdown** 全量扫一遍，
  共 **1446 条相对链接**，其中**只有 3 条**落在本仓自己的文档里 —— 另外 **195 条全在 vendored 技能包里**
  （`skills/codebuddy/**`、`skills/trae/**`、`pyengine/src/opensquilla/skills/bundled/**`），
  且混着 `url` / `{videoUrl}` / `result|data|output` 这类**正则把散文当链接**的噪声（表格竖线、占位符）。
  ⚠️ **所以不要做一个「全仓相对链接必须可解析」的门禁** —— 它会立刻要求你修 195 条上游内容，
  或者写一大堆豁免。要做就**把范围限定在本仓自己的文档**（排除 vendored 技能包），那样基数是 0、直接可用。

<!-- source: 04-gotchas.md L556-582 -->
- **📸 `docs/assets/*.png` 会随代码过期，而没有任何门禁会告诉你**（R23 实测）。README 的两张主图是
  **2026-09-22 14:16** 生成的，而 `classifier.rs` 是 **09-23 12:30**、locale 是 **09-23 18:27** 改的 ——
  于是**主图里展示的正是 R16 已经修掉的那个缺陷**：计划卡写着「决策理由：单一意图（**Unknown**）」，
  而 README 正文在同一页吹这个缺陷已修（现在是 `Build`）。更早那版还在英文界面里显示中文提示
  （`modeHintBar` 当时尚未本地化）—— 两张图都在**低报产品**，且与自家文档自相矛盾。
  **判据**：① 改完 core/webui 的**用户可见**行为后，比对 `docs/assets/*.png` 与 `core/src`、`webui/src` 的 mtime；
  ② 重新生成是**一条命令、不需要真 API Key**：
  ```bash
  python scripts/demo/mock_llm.py 18999 &                    # 本地 mock 模型
  MARGUERITE_API_KEY=mock MARGUERITE_BASE_URL=http://127.0.0.1:18999/v1 \
    MARGUERITE_MODEL=mock-model target/debug/marguerite-core.exe gateway &
  python scripts/demo/capture_console.py --locale zh-Hans \
    --prompt "帮我做一个完善的 FPS 第一人称射击游戏"
  ```
  ③ ⚠️ **改完 core 必须先重编 `marguerite-core` 再截图**：截图经网关渲染，跑的是**二进制**，
  与「桌面冒烟必查 stale core」是同一类问题（旧二进制 = 旧截图）。
  ④ `--locale en --suffix -en` 可出英文界面版本；但引擎生成的计划步骤/标题**目前仍是中文**，
  英文壳套中文内容会显得半翻译 —— 所以 README 主图刻意用中文界面（见 README「Known limitations」）。
  ⑤ **TUI 截图不需要 pty**（R26 打通）：`core/examples/tui_frame.rs` 用 ratatui 的 `TestBackend`
  渲染**真实一帧**（与 `core/src/tui/**` 测试同一路径），把每个单元格连同 fg/bg/modifier 重新发成
  ANSI；`python scripts/demo/render_tui.py` 再把 ANSI 转成 `docs/assets/tui-workbench.png`。整条链路
  **无 pty、无真终端、无交互会话**，所以 Windows 与 CI 都能复现 —— 这解决了「终端优先的产品却拿不出
  终端截图」这个长期缺口（此前因为 Windows 没有 `pty`/`termios` 一直没做）。
  ⚠️ **两个坑**：① ratatui 渲染宽字符时把后续单元格**清成空格**（不是标记 `skip`），所以按单元格逐个
  输出会在每个 CJK 串后多插一列，必须按**字形显示宽度**前进（为此给 `core` 加了 dev-dependency
  `unicode-width`，它本来就在 lockfile 里）；② `render_tui.py` 会校验**每行宽度恰好等于终端宽度**，
  这同时交叉验证了 Rust 与 Python 两套宽度表 —— 不一致会直接 exit 1，不会静默出一张错图。
<!-- source: 04-gotchas.md L603-604 -->
- **⚠️ 用 `getBoundingClientRect()` 两两求交做「元素重叠」检测会产生假阳性**：rect 相交**不考虑祖先裁剪**。`.sidebar-core` 是 `overflow-y: auto` 的滚动容器，被 flex 压到 14px 后，其子行的 layout rect 仍在 y=105/150/195，于是「两个 `.sidebar-fn-label` 在 y=115 重叠 38×20」这种结论**在 DOM 里成立、在屏幕上不成立**（截图里侧栏完全干净）。
  **判据**：① 用**截图**确认（`scripts/demo/capture_console.py` 是可复现管线，或直接 Playwright 截 `.sidebar`）；② 判定可见性要与**祖先滚动盒**求交（`el` 的 rect ∩ `scroller` 的 rect），不要元素两两求交。上一次「侧栏文字重叠」的诊断就是这类假阳性，真实缺陷是另一件事（见下条）。
<!-- source: 04-gotchas.md L605-609 -->
- **侧栏纵向布局契约（勿回退）**：默认展开时侧栏内容约需 1110px，而 `.sidebar` 是 `position: fixed` 撑满视口。900px 视口下的**真实**缺陷（R16 实测）：`.sidebar-core` 被 flex 压成 `clientHeight 14px`（`scrollHeight 191px`）→ 行文字被裁掉，只剩一条**无文字的橙色条**，三个目的地（技能·渠道 / 定时任务 / 查看用量）不可达；`.sidebar-foot` 落在 **y=1062** → **设置根本点不到**。
  **根因**是 flexbox 的自动最小尺寸规则：flex item 只要 `overflow` 非 `visible`，其 `min-height: auto` 就解析为 **0** —— 于是它成了唯一能吸收缺口的项并吸收了全部；而 `.sidebar-history-list` 是 `flex: 1`（`flex-basis: 0%`），在收缩分配里贡献恒为 0。
  **修法三条缺一不可**：`.sidebar-core { min-height: 96px }`（两整行）、`.sidebar-history-list { min-height: 160px }`、`.sidebar { overflow-y: auto }`（原先 `hidden` 让溢出**不可达**）。
  已由 `webui/src/assets/sidebar-layout.contract.test.ts` 钉住（4 条断言，做过反向验证：`min-height` 改回 0 → 测试变红）。修后实测：rail clientHeight **14 → 96**、recents 仍保 2 行可见、`footReachable: true`、`.sidebar` scrollHeight 1126 / clientHeight 900。
  ⚠️ 该测试从磁盘读 `base.css` 而**不是** `import 'base.css?raw'` —— 后者在本仓库解析出来是断言看不见的内容（4 条断言全拿到空规则体）。测试还必须**先剥掉 CSS 注释**：这些规则的长注释里引用了被守卫的声明原文（如散文里的 `overflow: hidden`），否则会因为一句注释而误红（实测踩过）。
<!-- source: 04-gotchas.md L689-720 -->
- **🎨 `MeshToonMaterial` 的渐变贴图有一半是死区（R59 定位并修；「桌宠发灰/发脏」的真根因）**：
  three r185 的 `getGradientIrradiance` 取样坐标是 `coord = vec2(dotNL * 0.5 + 0.5, 0)`，而 `dotNL`
  在光照循环里**已被 `saturate`** —— 于是**受光面（dotNL ∈ [0,1]）只可能落在 coord.x ∈ [0.5, 1]**，
  贴图前半段永远采不到。旧贴图是 **3 texel**，受光面只能取到 texel#1/#2（`0xee` 与 `0xff`）：
  **LOW 档（`0xc6`）对受光面是死代码，可见明暗差只有 6.7%** → 白色部件平坦、无体积感。
  这也解释了历次排查里那个费解结果：**「改 LOW 档位 → 采样像素 Δ=0」**（受光面根本采不到那一格）。
  另一条同样关键的着色器事实：`RE_Direct_Toon` 里**没有独立的 N·L 因子** —— 渐变取样值**替代**了 N·L，
  所以曝光估算必须写成「档位(dotNL) × 强度 / π」，按 `dotNL × 强度 / π` 算会算不准（旧守卫就是这么错的）。
  ✅ 修法：贴图宽度取 **6**（偶数）、可达三档放**后半段**（`PET_TOON_RAMP_WIDTH` / `toonRampBytes`），
  可达区间由 0.067 变成 `0xc6→0xff` = 0.224（LOW 仍保持仓库既有的 0xc6「不显脏」结论）；
  兽形 key 由 3.30 降到 1.90（旧值在卡通口径下让主光正对面 = **1.371**，几乎整个可见半球裁平）。
  **实测（隔离网关 + Playwright；用「隐藏画布前后差集」隔离宠物像素，两次独立试验 IoU ≥ 0.93 才采信，
  并带 `lights=none → 全黑` 的有效性校验）**：
  | 皮肤 | 修前 中位 sRGB / ≥235 占比 / 线性中位 | 修后 |
  |---|---|---|
  | 橘猫小工（beast） | 255 / **75.4%** / 1.000 | **221 / 30.9% / 0.72** |
  | 雏菊精灵 | 229 / 42.4% / 0.788 | 220 / 37.3% / 0.72 |
  | 樱花精灵 | 221 / 35.9% / 0.727 | 213 / 27.6% / 0.669 |
  | 薰衣草精灵 | 202 / 34.3% / 0.596 | 195 / 24.9% / 0.55 |
  | 四叶草精灵 | 228 / 34.6% / 0.781 | 217 / 28.6% / 0.702 |
  即**橘猫从「整只裁平的白团」回到与 4 款精灵同一档**，中间带（100–200）占比全面上升（猫 20.7% → 28%）。
  逐灯分解（同一隔离法，只让一盏灯进场景）：`hemi 0.079 / key 0.914 / fill 0.162 / rim 0.009 /
  bottom 0.045 / none 0.000`（线性中位）——「none 全黑」即遮罩有效性的自证。
  守卫（都在 `webui/src/components/pet/petSpec.test.ts`，均实测过有牙）：
  ①「受光面可达档位覆盖 LOW→MID→HIGH」（旧 3 texel 布局必红）②「单盏主光 ≤ 0.95」（3.30 必红）
  ③「兽形可见半球裁切 ≤ 15%」（旧 28.2% 必红）④「受光面明暗差 ≥ 0.20」。
  ⚠️ **旧守卫漏掉它的原因（可复用的教训）**：它们只在 `[0,0,1]` **一个法线**上取值，且用**错误的曝光公式**
  （按 dotNL 而非按档位）——于是「主光正面被裁平」这种大面积缺陷完全落在盲区之外；
  而且两条旧阈值（`LOW ≥ 0.6` 与「不得过曝」）在兽形上**互相矛盾、无解**（扫描实测：要 LOW≥0.6 需 key≈3.10，
  那时裁切已 24.1%）。**单点采样 + 形式错误的模型 = 恒绿的守卫。**
  ⚠️ 已知差距（未做）：曝光模型是**白反照率 + 白灯的上界**，对以彩发/彩翼为主的人形 4 款皮肤偏松
  （模型裁切 49%，实测「恰为 255」仅 3.7~15%）——故紧界只设在兽形，人形只设硬天花板（<1.25）。
<!-- source: 04-gotchas.md L757-774 -->
- **⚠️ i18n 有两个盲区，其中一个已在本轮封堵**（`webui/scripts/check-i18n.mjs`）：
  1. **已封堵：源码引用了「所有字典都没有」的键**。原来该脚本**只做 locale 互比**，所以「6 个语言都没有这个键」
     是它结构上看不见的 —— 而 vue-i18n 解析不到键时会**渲染原始键字符串**。实测因此有 **24 个键**在界面上直接显示成
     `settings.ext.collabSsh.step1` 这类文本（其中 15 个是整块「企业协同 · SSH」指南，另有
     `chat.expand` / `chat.collapse`、`chrome.modeBadge` / `chrome.modeMenu`、`shared.cmdp.actionModeSwitch`、
     `chat.promptCacheKeepalive.cacheHits(.Hint)`、`chat.planRun.parallelSimulated`）。
     已加**源码扫描**：抓 `t('字面量')` / `$t(...)` / `te(...)` 与 en 字典求差集，**有未定义键即 FAIL**（并打印键名与文件）。
     实测 **2651 个字面量键、0 个未定义**；反向验证：注入 `t('definitely.not.a.key')` → 立刻 FAIL/exit 1。
     ⚠️ 只抓**整体字面量参数**（`t('k')` / `t('k', {...})`）；拼接、模板字符串、动态键一律跳过，否则全是假阳性。
     ⚠️ 反方向（en 里有、源码没用）**只统计不失败** —— 实测 1211 个键是动态拼出来的（`channelStatus.${x}`、nav 标签），
     把它们当缺陷会立刻变成噪音。
  2. **未封堵：模板里硬编码的中文**。实测 `<template>` 中**未走 `t()` 的 CJK 文案共 538 行、分布在 37 个 `.vue`**，
     例如 `SidebarConversations.vue`（`运行中`）、`ArtifactInlineEditor.vue`（13 行）、`RightSidebar.vue`（24 行）、
     `BudgetPanel.vue`（15 行）、`DesktopPet.vue`（9 行）。**切到 ja/fr/de/es 时这些位置仍然是中文**，
     而门禁只会报「full parity, no English leakage」。
     本轮只顺手把紧邻的 `ModeBadge.vue` 菜单三处（`运行时模式` / `当前：` / `打开智能中枢（完整模式管理）`）改成 `t()`，
     **其余 535 行未动** —— 那是一次独立的、需要逐条翻译的工程。
     建议下一步用**棘轮（ratchet）**方式防新增：把当前的（文件 → 行数）基线写进守卫，只允许下降不允许上升。
<!-- source: 04-gotchas.md L981-990 -->
- **🎯 校验器要求的字段若没有编辑器，功能就永久不可武装**（2026-10-31 产线第一轮真机 + 已修）。
  后端 `line/mod.rs::validate` 第一条就是 `goal 不可为空：产线没有目标就退化成文字流`（:400，守卫在 :875），
  而 `spec.goal` 只有在**派单成功后**才被写回；对话输入框里那句话此前**根本不进校验**——
  于是 `canRun` 恒为 false，「挂线」后无论怎么摆阶段都发不出去，且界面不告诉你为什么。
  ✅ 已修：`useLineWorkflow.ts` 引入 `draftGoal`（:163，永不落盘）+ `specWithDraft`（:164），
  让 `validateLocal`/`blockingErrors`/`refreshPreflight` 全部改读"形状 + 本轮草稿"这个合成视图，
  派出后再把目标写回 `spec`（:412，输入框清空时回落到已存形状，预演数字不会突然归零）。
  ⚠️ 通用判据：**每加一条校验，问"这个字段在 UI 里有几处能写"**。零处 ⇒ 那条错误文案是死路，
  用户只会看到"永远灰的按钮"；这类缺陷门禁测不出（单测里夹具总是手填了 goal），只有真机走一遍能撞出来。

