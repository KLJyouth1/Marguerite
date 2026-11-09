<!-- 本文件原为 AGENTS.md §6，2026-10-29 由 scripts/split-agents-md.mjs 逐字节搬运；
     内容未删改，请勿在此加"摘要"，细节就该留在分册里。 -->
## 6. 文档/代码 CLI 漂移校验（CI 门禁）

`scripts/check-doc-cli-drift.py` 自动校验文档里出现的 `marguerite <sub>` / `marguerite <sub> <verb>` 是否都有真实 CLI 实现，并核对「路由面」三处是否同一份，防止手册漂离代码（首轮修复了 `mcp connect` 虚构、「`gui/` 是成员」两处漂移；第二轮修复了门禁自身的覆盖盲区，见 Tier 0）。

- **Tier 0（FAIL）**：路由面必须自洽且每处声明都要说真话 ——①`argv.rs::SUBCOMMANDS` 与 `program.rs` 的 `route_table.register(...)` 必须是同一集合（只加一处 = 半落地改动，历史上有 `export-diagnostics` 只进了一边）；②文档里任何 `权威子命令表（N 个` / `当前 **N 个路由**` 的 N 必须等于真实注册数；③`### 权威子命令表` 的表格必须**逐行等于**注册名——不许少一行、也不许多一行。
- **Tier 1（FAIL）**：文档里的顶层子命令必须在 `argv.rs::SUBCOMMANDS` 或 `program.rs::route_table.register(...)` 中注册。
- **Tier 2（FAIL）**：对会派发嵌套动词的 handler（如 `mcp` 读 `sub_args`），文档里的嵌套动词必须在该 handler 体内作为字符串分支出现。

**扫描范围（第二轮扩口；`docs/README.md` 同步说明）**：`docs/*.md` 跑 Tier 0+1+2；`docs/agents/*.md` 跑 Tier 0+1（分册会复述路由契约——19 与 20 的矛盾就住在这一册，但分册的代码块混着 `marguerite <sub>` 这类占位语法，强行 Tier 2 会系统性误报，而「会喊狼来了」的门禁最后都是被放宽而不是被修好）；`internal/` `planning/` `reports/` `research/` `uiux/` `archive/` `decisions/` `legacy/` `prd/` 整体排除（`legacy/`、`prd/` 是 AGENTS.md §1 引用的退役材料库，与 `archive/` 同类：列出不存在的目录是无操作，漏列一个则首跑就误红）；`plans/` `product/` `qa/` `design/` `persona/` 同样排除 —— 它们是**带日期的时点工作文档**（整改路线图、PRD、测试计划、液态玻璃与溯源规格、用户宪章与 loader 草案），2026-11-01 实测前四册共 13 个 md、`marguerite <verb>` 出现 **0 次**，`persona/` 三文件同样 0 次，Tier 1 无处可校；排除它们是因为它们**不是 CLI 契约的所在地**，不是因为它们红。`architecture/` 与 `knowledge/` 于 2026-11-09 **逐文件核实后**同样排除：前者是带日期的架构审计与协作/目标设计，后者是知识库语料（`kb.ingest_file` 的来源，外部 Trae 文档提炼稿）；两棵树里 `marguerite <verb>` 出现 **0 次**、也没有 `--flag` 形式的 CLI 行（仅有「跨 CLI/TUI/Web 的统一上下文块 schema」「可从浏览器、VS Code、CLI 接入」这类散文），实测把它们算进扫描面时 SCANNED 由 27 涨到 33 仍是 0 漂移。**新增此类目录时须同样核实**：先 grep `marguerite <verb>`，再用探针真扫一遍；若某目录确实复述 CLI 契约，必须进 `SCANNED_SUBDIRS`，不得加进排除。**任何未分类的 `docs/<子目录>/` 直接判红**，必须显式写进 `SCANNED_SUBDIRS` 或 `EXCLUDED_SUBDIRS` —— 旧的 `glob("*.md")` 正是靠「根本走不到那个目录」让矛盾活了几个月。（`assets/`、`qa-shots/` 不含 md，天然不进目录枚举；一旦有人往里放 `.md`，门禁会红并要求分类，这是有意的。）

```bash
python3 scripts/check-doc-cli-drift.py   # exit 0 = 无漂移；exit 1 = 漂移（打印明细）
```

CI 接入（`docs` job，checkout 之后的**七个**纯标准库检查 —— 都只需要 `python3`，不需要 setup-python）：

```yaml
- name: Doc/Code CLI drift check
  run: python3 scripts/check-doc-cli-drift.py
- name: Version consistency across the four front ends
  run: python3 scripts/check-version-sync.py
- name: Secret scan of the shipping file set
  run: python3 scripts/check-secrets.py
- name: Doc link check (first-party docs)
  run: python3 scripts/check-doc-links.py
- name: README claims vs verify.sh
  run: python3 scripts/check-readme-claims.py
- name: Website claims vs the shipping file set
  run: python3 scripts/check-website-claims.py
- name: Capability claims vs call sites
  run: python3 scripts/check-capability-claims.py
```

## 6.1 第二条漂移轴：能力文案 ↔ 真实调用点

`check-doc-cli-drift.py` 管的是「文档说的命令存在吗」；`scripts/check-capability-claims.py` 管的是
「能力注册表文案点名的函数，真的在链路上吗」。两者是同一种病的两个方向。

`core/src/domain/capabilities.rs` 是 TUI 与桌面 GUI 共同渲染的能力清单，自带 `maturity`
（`Real` / `Partial` / `Narrative`）。但 `maturity` 只回答「这条能力整体落没落地」，**文案里点名的
具体函数无人核对**。实测抓到两例：`mem.semantic` 标着 `Real` 并把 `hybrid_retrieve` 当卖点——函数存在、
是 `pub`、被 `memory/mod.rs` 再导出、还有三个单测，**生产调用点为 0**（真实链路走
`scoring::lexical_first` + `scoring::keeps`）；`model.dual` 点名 `copilot_config`——设定侧
`use_copilot` 是接了 CLI/TUI/网关的，但请求侧的副模型客户端 `LLMConfig::copilot_from_config`
读的是 `config.model.copilot_model`（YAML 段），**不读** `models.json` 里被标成 copilot 的那份档案，
于是顶栏「副 xxx」亮着、一次真实请求照旧，该条一度从 `Real` 降为 `Partial`。**这一条已经补齐并升回
`Real`**：`model/selector.rs` 新增 `effective_copilot_at()`，在会话边界把档案**读侧**叠成
`config.model.copilot_model`（不回写 YAML，否则注释与字段顺序会被折腾一遍），跨 provider 时不借用主模型
密钥；`copilot_config()` 那个零调用点的入口已删。两个真相源的形状留在这里当代价记录。

第二向的错是**我自己那句更正写过头**：初稿写「副模型档案没有任何客户端构造去读它，编排器仅在单测里
以副模型运行」——后半句是假的。`orchestration/mod.rs:2166`（`run_dual_model_tools`）与
`:2262-2274`（Bloom `with_copilot` + `with_model_names`）都在生产路径上真造副模型客户端，只是不认
档案选择器。**虚高是病，虚低同样是病**：注册表是 TUI/GUI 直接渲染的清单，写小了同样在对用户撒谎，
只是方向相反。所以判据必须是「引用计数」而不是「作者的印象」——两个方向的偏离都由同一套计数钉住。

规则因此是：**说一个能力缺失之前先数它的调用点；反过来，把函数名写进能力文案之前，也要先数它的调用点。**
`pub fn` 存在 ≠ 它在链路上。

口径（宁可窄，也不要门禁学会喊狼）：

- 只审计**本仓定义**的符号；`supersedes` 列里的 `session_restorer` / `model_router` 是别家项目的名字，不参与。
- **不审计 `mod` 名**：Rust 模块靠声明接线、靠 `use` + 路径消费，而这两样正是本门禁刻意剔除的，
  任何模块都会被误判成「没人用」。
- `use` / `pub use` 再导出、注释、`#[cfg(test)]` 体内的调用、字符串字面量内容**都不算**调用点。
- 源码是**掩码**而不是猜测：行注释、块注释（可嵌套）、字符串、原始字符串（`r#"…"#`）、字节串与字符
  字面量都逐字符抹成空格，且长度与换行数不变——所以报出来的行号仍然是读者会去打开的那一行。

`--self-test` 是这层的存在条件，不是装饰。第一版掩码有两个静默越界缺陷：`orchestration/mod.rs` 里
第一个 `#[cfg(test)]` 其实是**贴在 `use` 语句上的属性**，扫描器把「下一个 `{`」当成测试模块开头，
于是吞掉了半个文件（6457 行只剩 3025 行），把三个真接了链路函数报成死代码；另一例是字符字面量
`'"'` 让引号奇偶翻转，同样从反方向吞掉真代码。两种错都只表现为「答案不对」，所以七个 fixture
直接钉住这两类形状：

```bash
python3 scripts/check-capability-claims.py               # 掩码层是这两条轴的地基
python3 scripts/check-capability-claims.py --self-test   # 只跑 fixture（排障用）
```

正式运行**默认先跑一遍 self-test**，红了就不给审计结论：掩码越界只表现为「答案不对」，
不会表现为报错，所以不能指望有人记得加 flag。这也让 verify.sh 只需调度一项。

同一层还长出**第二条轴**：`capabilities.rs` 里那段 DSH 融合台账（一张 markdown 表声明每份
manifest 贡献了几条 `cap!("dsh.*")`、一个合计、外加每节 `// ··· 名称（N）` 自称条数）。那是
**自计数**，加一行就过期——实测就是这样抓到的：`dsh.market.upgrade` 登记时两个数字都没动，
文件自称 35 条而里面是 36 条。台账是「这 36 条从哪来」的唯一解释，它过期会连带把注册表总数、
两份 README 的自检行一起变成谎话，所以 `ledger_check()` 核四组**与命名无关的算术**：表内行和
= 合计、合计 = 注册表实际 dsh 行数、表条目数 = `···` 节数、每节自称 = 节内实际行数（外加
「有 dsh 行落在台账区之外」）。刻意**不**把表里的插件名和节标题对齐（`dsh-pet-whale` 与
「鲸鱼娘桌宠」没有共同词元），改名不会让门禁瞎掉。台账块读不出来时退 `2`。fixture 从 7 个
涨到 13 个（掩码 7 + 台账 6），其中「登记了却没改数字」那条就是把上面这个真 bug 的形状钉成用例。

```bash
python3 scripts/check-capability-claims.py               # 每次运行先跑 19 个 fixture
python3 scripts/check-capability-claims.py --self-test   # 只跑 fixture（排障用）
```

**第三条轴：机制宣称必须点名一个数得出来的符号。** 前两条轴都只看文案**已经写出**的符号，于是
剩下那一类谎恰好从旁边走过去——它讲机制，却不给名字。这一批实测抓到 5 条（全在 DSH 台账里）：
`dsh.vision.img2txt` 的「PreToolUse 钩子自动注入」与 `dsh.usage.accumulate` 的「PostToolUse 自动累计」
都挂在 `install_dsh_bridges` 上，而它除 `harness/mod.rs` 的再导出与自身单测外**没有任何生产调用点**；
`dsh.sidebar.open_path` 的「状态供渲染消费」点名的是个**结构体字段**（字段不算定义，所以前两条轴
一路沉默），写入者只有 `dispatch`、读取者只有 `#[test]`；`dsh.market.install` 的「含 SKILL_SCAN 二次
签名校验」把技能扫描器写进了安装臂，而 `market_install` 只做「读清单→解析→落位」；`dsh.runtime.version`
印的 `upstream 0.1.0-rc.7` 不在任何常量里，且它描述的 vendored 目录被 `.gitignore:49` 排除——clone 的人
永远核对不了。规则因此收口成：**子句里出现「钩子 / 自动注入 / 自动累计 / 供…消费 / 供…渲染 / 二次…校验 /
upstream / 随仓库发布」这类宣称，且该子句没有被否定（未、无、从未、不成立…），就必须在本树
`definitions` 里点到一个名字**——点不到就 FAIL。被否定的写法（「那条路未接进生产链路」）是诚实形状，
放行。这一轴先跑过一次真实回归：它把两条**为真**的文案也报了（`auto.record` 的 Win32 全局低级钩子、
`vis.web_video` 的帧时钟钩子），两者都不需要改事实、只需把链路上的名字（`AutoRecordTool` /
`build_record_script` / `compose_html`）写进同一子句——这正是本轴想要的产出：把「说不清出处」逼成
「写出出处」。6 个 fixture 逐条钉住上面这 5 个真形状；变异实测做过：把 `dsh.vision.img2txt` 还原成
修前的文案再跑，门禁只报这一行并退 `1`，恢复后 `touch` 再跑退 `0`。fixture 从 13 涨到 19（掩码 7 +
台账 6 + 机制 6）。

**已接进** CI `docs` job（上面第七项）**和** `scripts/verify.sh` 的 `--core` + `--all`
（`check_capability_claims`）。这一接把 `--all` 的调度数从 27 变成 28；2026-11-02 接入接线审计后为 **29**，而
`check-readme-claims.py` 要求两份 README 印出的 `N/N` 等于该调度数——所以那一次落地必须与
README×2、AGENTS.md §8、`docs/agents/02` 基线行、官网的「N 项门禁」**同一批**改，
顺序不能颠倒：先改文档数字会在整批跑绿之前印出一个不存在的基线，先改脚本则门禁立刻红。

同一批还补了 `check-readme-claims.py` 的**第三条比对**：两份 README 印出的自检行
（英文 `N total | N implemented (N real + N partial) | N narrative-only`、中文 `全量 N 项 | 已实装 N（真货 N / 部分 N）| 纯叙事 N`）
必须等于 `capabilities.rs` 里 `cap!` 行的真实统计。数字原先只靠人记——把 `model.dual` 从 `Real` 降成 `Partial`
这一次改动，同时让两份文档的计数过期，而中文版在那一行上本来就落后一整代（写着「88 项 / 已实装 86」，
英文版已经写 97）。**这里刻意不把当下的五个数字写进文档**：写了这句就会在下一次成熟度调整时过期，
而那正是本门禁要杀的病。真值随时由 `python3 scripts/check-readme-claims.py` 打印。
「两份 README 互相比对」抓不到这种漂移：两边**一起**错就检不出来。所以比对的对象是注册表本身，
且计数由 `check-capability-claims.py` 的同一个解析器算出（`importlib` 复用，不写第二套正则——
两套解析器自己就会漂移，而那正是被测的病症）。测不到注册表时脚本退 `2`，与「`[SKIP]` 永不算通过」一致。

这条比对的非空泛性是实测过的：把两份 README **同步**改成另一组「自洽但错」的数字后跑门禁，
README↔README 那一路保持沉默，注册表那一路照样报红并把真值元组 `(total, implemented, real, partial, narrative)`
打在输出里 —— 证明它管的是前两条比对管不到的那一维。

实现要点：脚本只扫描 fenced code block 与 inline `code`（忽略散文）；flag（`--health` 等）与非派发参数（session id / 路径）不检查，避免误报。子命令名统一用 `[a-z][a-z0-9_-]*` 匹配（**必须含连字符**——旧版写成 `[a-z][a-z0-9_]*`，`export-diagnostics` 会被截成 `export`，这正是 19/20 能长期共存而无人发现的技术原因）。路由集合只认 `route_table.register(\s*"<name>"` ——裸 `\bregister\(` 会把 `ToolRegistry`、插件容器等无关注册也扫进来，静默放大期望集合。Tier 0c 只在同一文件也声明了计数时才校验表格：是那句计数把表格从「分类列表」变成「完备性声明」，拿它去判普通分类列表会系统性地误报。根因是 CLAUDE/AGENTS 类文档与代码易漂移，本脚本把“对账”固化成可重复的门禁。

