# 开源生态补充完善报告：本地 Agent 案例、插件管理差异与 Marguerite 改进方案

## 摘要

这是对《开源桌面Agent生态深调研与Marguerite启示报告》（716 行）的增量补充，不重写原报告。三条反馈各给一句答案。

第一，Marguerite 的改进重点不在模型，而在控制面与扩展面：原报告 R1/R3 指出的「回环 HTTP 无鉴权即可驱动 code_run」是本轮唯一应列为 P0 上线阻断项的问题（《Marguerite逐文件证据诊断与跨学科竞品研究报告》R1，`webchat.py:205-274`、`tools/code.py:35-104`）。对标实现已经存在：OpenCode 默认只监听 localhost 并用一次性配对链接授权（`opencode.ai/docs/web?reader=1`），DSH 的 webserver 在加载期就拒绝通配绑定地址（`packages/host/webserver/README.md:39`）。

第二，本地 Agent 的共同形状是「常驻 Host 进程 + 可替换 Client + 每会话隔离的执行组合」，差别只在隔离落在哪一层：DSH 落在 Cordis scope 与 preset（每会话约 3ms / 600KB），OpenClaw 落在单 Gateway 信任边界加 per-agent access profile，Codex CLI 与 OpenHands 落在 OS 沙箱或容器，Tauri 落在按窗口的 IPC capability。详见第二章 11 个案例。

第三，OpenClaw 与 DSH 的插件管理是两种范式：OpenClaw 是「受控注册表 + 进程内模块 + 热重载」，来源单一（ClawHub，无 npm 回退）、核心不可被插件篡改；DSH 是「声明式组合 + 服务缝 + profile 叠加」，插件即宿主代码、组合可整体替换但无进程隔离。Marguerite 应取 OpenClaw 的来源与信任门禁，取 DSH 的组合与所有权标记，两者都不照搬进程模型。逐项对照见第三章 12 项。

第四，`D:\Downloads\` 下的 md 文件未随对话提供，本轮无法并入其中任何实现细节、踩坑记录或自测数据；本报告的全部事实来自可核的一手仓库文件、官方文档原句与既有三份报告，补救方式见第 0 章。

## 0. 外部 md 材料缺失声明与补救动作

本轮委托要求「结合 D:\Downloads\ 的所有 md 文件的所有内容再次补充完善报告」，但这些文件没有随对话进入本环境，因此本报告没有引用其中任何内容。这是事实陈述，不等于认定用户本地不存在这些材料。

### 已完成的核对范围

工作区/输入侧的实际状态是：`/data/inputs` 只有 4 个原始文件（结课论文封面 .doc、题目说明 .docx、两张作业截图 .png）与本轮反馈截图 .png；`/data/workspace` 下只有此前生成的三份报告、两个构建脚本、三份 docx、两份数据 CSV、本轮调研导出的一手证据目录（`survey/export/` 下 DSH 73 个关键文件、plugins 1,043 个文件、bl 19 个文件、zz 31 个文件）与 `survey/` 下的索引文件。对本环境全部 .md 文件做过盘点，与本任务相关的只有前述三份既有报告、`survey/export/` 内的仓库导出副本，以及 `/mnt/official_skills`、`/opt` 下的系统技能文档（与本项目无关）。环境中不存在名为 Downloads 或「下载」的目录，也没有任何来自用户 Windows 盘的 md 副本。【已证实：文件系统盘点结果】

### 对结论的影响

影响是局部但真实的，必须说清边界：

一是用户本地笔记里若记录了 Marguerite 真实的目录结构、插件实现细节、某次插件安装踩坑、某轮自测数据，本报告无法逐条对应，因此第四章的改进项一律写成「现状证据锚点 → 改动目标」，其中锚点只来自既有三份报告里已记录的代码位置（如 `webchat.py:205-274`、`tools/code.py:35-104`），不假设用户笔记里还有别的证据。

二是第四章验收口径中的「现状基线」需要用户补传后校准，否则只能给出目标值而非「从多少改到多少」。

三是本报告的开源侧结论不受影响：DSH、两个 dsh-tier-router 是逐文件读取的一手源码，OpenClaw、OpenCode、Codex、Claude Code、OpenHands、Jan、Open WebUI、Tauri、ACP 是官方页面原句，均可独立复核。【已证实】

### 补传后的增量并入方式

按四步做，不做全文重写：第一步，按文件逐个抽取可证伪的事实句（配置项名、命令、路径、报错原文、测量值），每条标注「来源路径:行号」；第二步，与本报告第七章「新增/修正结论清单」逐条差分，标出「一致 / 补充细节 / 冲突」三种关系；第三步，只更新受影响的判断，冲突处以用户实机记录优先（本地实测证据等级高于官方默认文档），并在正文中写明覆盖的是哪一条；第四步，同步更新第四章对应改造项的验收基线与链接清单 CSV 备注。若补传材料含截图中的报错，优先用于校准第三章 B7、B10 两项（热重载失败与所有权冲突）。

## 1. 一页式结论与原报告差分

三条反馈的答案压缩成三句，并逐条说明相对原报告第几章是新增、是细化、还是修正。

### 三条反馈各一句答案

反馈 1「基于调研为 Marguerite 写改进报告」：答案在第四章，按 P0 上线前 / 30 天 / 90 天 / 可延后四层给出 14 项改造，每项都有证据锚点、做法、验收口径和责任面；核心判断是「先补控制面鉴权与有效策略可视化，再谈插件市场」，因为原报告 R1 的利用链不需要任何插件就能打通（回环 HTTP → `/api/chat` → `code_run`）。

反馈 2「补充具体开源项目案例，说明它们如何实现本地 Agent」：答案在第二章，11 个案例按「进程/控制面位置 → 执行与沙箱 → 持久化 → 协议边界 → 扩展点 → 打包 → 代价」统一口径展开，每个案例后附五段固定小结（反馈的问题 / 我发现的问题 / 灵感 / 启示 / 对 Marguerite 桌面端可借鉴点）。

反馈 3「OpenClaw 与 DSH 插件管理的具体体现差异」：答案在第三章，12 项逐项对照，每一项都指名「哪个文件、命令或字段造成差异」，最后给出收敛判断：OpenClaw 范式适合 10 人以上平台团队与面向非技术用户的常驻产品，DSH 范式适合 1–5 人团队把 Agent 当可编程基础设施嵌入自有产品。

### 与原报告的差分

表1：本轮相对 716 行原报告的增量与修正位置

| 原报告位置 | 本轮关系 | 变化内容 |
|---|---|---|
| 第一章「最该抄的五件事」 | 细化 | 五件事各自补到具体文件/命令级，见第二章各案例小结 |
| 第三章 OpenClaw 段 | 细化+修正 | 原文只到 security 页；本轮补 plugins/skills 页原句，并修正「热重载」表述：默认 hybrid reload 免重启，但插件可声明 restart policy 强制重启 |
| 第四章 DSH 深读 | 细化 | 补 host-runner 的 node:vm 边界与 vmTimeoutMs=5000、plugin-manager 的 danger-full-access 要求、market-generator 的收录条件与供应链校验 |
| 第五章两个 router | 细化 | Bl 的 marker/备份逻辑逐行核实到 `lib/preset-sync.js:65-111` 与测试断言 |
| 第八章/第十二章 协议与底座 | 修正 | 原建议「优先评估 Tauri」升级为条件更明确的三选一：自带运行时走 Electron+严 IPC；只驱动外部 Agent 走 ACP over stdio；壳层只做窗口与权限走 Tauri capability |
| 第十二章分级建议 | 重写为可执行版 | 原为「立刻可抄/需改造/别抄」三类清单，本轮改为四层排期+验收口径+责任面 |
| 全文未覆盖 | 新增 | 第 0 章材料缺失声明、第三章 12 项插件管理逐项对照、第五章跨学科补充、第六章新增/修正清单 |

修正项需要单独说明两条。其一，原报告写「OpenClaw 插件管理命令作用于运行中的 Gateway 而无需重启」，这在默认配置下成立，但官方文档同时写明「a plugin's explicit restart policy can still require a Gateway restart」（`docs.openclaw.ai/plugins`），所以本报告改为「默认免重启，插件可声明强制重启」【已证实】。其二，原报告把「DSH preset 隔离」与「安全隔离」并列叙述，本轮读到注册器 README 原文「Presets are not security sandboxes: YAML and plugins can execute Host code」（`packages/preset/agent-preset-registry/README.md:101`），因此在第三章明确判定 preset 是组合边界不是信任边界，这条是对原报告措辞的实质性收紧【已证实】。

## 2. A 具体开源项目案例：它们如何实现本地 Agent

本章统一按七个维度拆解每个项目，目的是让 Marguerite 能照着「画进程图」而不是照着「抄功能列表」。证据层级在每案例开头标注；凡未取得源码的一律写「官方文档级」，不作代码级推断。选择性说明：DSH、OpenClaw 在原报告中已有专章，本轮只补原报告未覆盖的机制细节，不重复叙述。

### 案例 1 DSH（deepseek-ai/deepseek-harness）

证据层级：【已证实，一手源码+设计笔记】，HEAD bb6cdc3（0.3.0-rc.1），文件来自本轮导出的 1,043 个 plugins 文件与 git show。

进程与控制面：唯一启动器是 `dsh`，profile 只是插件 bundle 的叠加栈；`dsh web` 起 Host，`dsh --profile acp` 走 stdio，`--profile sdk` 走 JSON-RPC stdio，`desktop` 是 Electron 保留名、CLI 拒绝启动（《apps/cli/README.md:11-21》）。Host 平面一份（注册表、持久化、settings、credentials、web host、agent-loop），Agent 平面每会话一份（工具、persona、prompt 段、压缩策略）；这个划分出自设计笔记的表格原文「Host | one … Agent | one per session」（`.agents/notes/archived/architecture/2026-08-03-per-session-agent-presets.md:20-23`）。

监听地址在代码层强制：`dsh-host-webserver` 的 `host` 只接受具体本地 IPv4/IPv6 字面量，「An unspecified address … is rejected at load instead of opening the port on every interface at once」，默认 `127.0.0.1:3000`；Electron 不走 HTTP，「Electron loads dist over `file://` and carries fetch over an IPC bridge」（`packages/host/webserver/README.md:35-39`、:12）。这一点比 Marguerite 现在的「代码里写 127.0.0.1」强一个量级：配错直接启动失败，而不是悄悄监听 0.0.0.0。

工具执行与沙箱：三档 `read-only` / `workspace-write` / `danger-full-access`，Linux 先 bwrap 后 Landlock、macOS Seatbelt、Windows restricted token + ACL（`packages/sandbox/README.md:12,30-32`）。`sandbox-policy` 在每次 agent 请求前把「当前生效策略」渲染成一段文本写进模型历史（`sandbox-policy/src/index.ts:8-16`、`renderPolicyContext`），所以回放能重建当时的 mode 与 root。Windows 差异被显式写进这段文本：「On Windows, these additional grants apply to file tools only, not sandboxed processes.」

持久化：会话事件追加到 session log，会话头记录创建时的 preset id，后续切换记 `agent-preset/selected`；恢复时按「头 + 选择事件」解析出当时的组合重建，而不是用部署当前默认值（注册器 README:60-62；设计笔记:35）。query 索引与日志是两层，索引可重建。

协议边界：对外 ACP（自动化客户端）、MCP（工具与资源，只做 Client 不做 Server）、SDK JSON-RPC；对内是自家的 Typert 生成式 RPC，`docs/api-gateway.md` 规定只有标了 `@Remote` 的方法能经 `ctx.remote` 调用。

扩展点：Cordis Service Definition / Provider / Consumer + scope/isolate；preset 是含 `agent.cordis.yml` 的目录，挂进 agent scope；bundle 是 `package.json` 里 `dsh.bundle.patch` 指向的 `cordis.patch.yml`。

打包：`apps/desktop` 是 Electron 壳 + electron-updater，打包脚本覆盖 mac arm64/x64（含 unsigned）、linux x64、win x64（NSIS，注释明确不用 Squirrel 变异），并有 update channel、本地 updater、Windows installer 三套测试（`package.json` scripts、`apps/desktop/package.json`）。

代价：一是 preset 不是安全边界，插件与 YAML 都能执行宿主代码（注册器 README:101）；二是组合正确性依赖运行时 service/slot 就绪，静态检查覆盖不到，卸掉一个「无关」插件可能让另一个页面静默变空（`2026-08-11-plugin-settings-tabs.md`）；三是每会话隔离有实测成本——12 行组合约 3ms / 600KB，standard 挂载约 135ms、单 agent 常驻约 1.31MB，进程首个 agent 多约 7MB 模块导入（设计笔记:29 与:71 起的性能段）；四是 Node 版本口径比社区教程严（`^24.22.3 || >=26.13.1`）。

- 反馈的问题：官方 release notes 提到切会话草稿附件丢失、弱网重连卡住、CLI 预检超时；`blank_issues_enabled: false` 会挡住新手的模糊抱怨。
- 我发现的问题：preset 文件 `write()` 必须覆写成空操作，否则 agent 销毁时 Loader 会把出厂 preset 截断成 `[]`（设计笔记:49）；preset 内向 root realm 发布服务会让第二个会话碰撞，留下「看起来健康」的半组合 agent（:41）。
- 灵感：把「生效策略」当会话事实写进历史，而不是当配置项存在设置里。
- 启示：可替换内核的代价是失效模式更隐蔽，必须用设计笔记把每个静默损坏写成可回归的测试。
- 对 Marguerite 桌面端可借鉴点：绑定地址在加载期校验（通配即失败）、Host/Agent 双平面、每会话能力组合、生效策略入历史、preset 文件只读。

### 案例 2 OpenClaw

证据层级：【官方文档级，源码未获取】（本环境三次 clone 未成功，以下全部为官方页面原句，不作代码级推断）。

进程与控制面：一个常驻 Gateway 管渠道连接、会话、工具与事件；常规安装「the Gateway binds to loopback」；信任模型是「One trust boundary per gateway」；未知 DM 回 pairing code，群聊 allowlist + mention gate（`docs.openclaw.ai/security`）。多 Agent 在同一 Gateway 内，靠 per-agent access profile 与独立工作区隔离。

执行与沙箱：权限面是一张显式清单——control-plane tools、Node execution（`system.run`）、dynamic skills、Plugins、Sandboxing、Sub-agent delegation guardrail、Read-only mode、Per-agent access profiles、Full access (no sandbox)；运维命令是 `openclaw security`（审计+自动修复）与 `openclaw policy`（检查与测试工具策略）（同页）。插件 runtime module 在进程内加载（`openclaw.plugin.json plus a runtime module loaded in process`），所以「插件」本身属于信任面而非隔离面。

持久化与协议：会话历史落本地 SQLite，记忆是工作区 Markdown 文件（SOUL.md / AGENTS.md / USER.md / MEMORY.md 体系，见官方 skills 页对工作区文件的描述渠道）；对外是渠道协议，对内是 Gateway 事件与 hook。此点为官方文档与二手资料一致描述，未读源码，标【官方文档级】。

扩展点：插件（Native + Compatible bundle）、Skills（文件型 Markdown）、ClawHub 注册表。技能优先级从高到低是 workspace/skills → `<workspace>/.agents/skills` → `~/.agents/skills` → `<state-dir>/skills` → workshop-skills → bundled/Custodian → `skills.load.extraDirs` + 插件随包 skills（最低）；插件随包技能「merge at the same low-precedence level as `skills.load.extraDirs`, so a same-named bundled, managed, agent, or workspace skill overrides them」（`docs.openclaw.ai/tools/skills`）。密钥只注入宿主：`skills.entries.*.env` / `.apiKey`「inject secrets into the host process for that agent turn only — not into the sandbox」。

打包与分发：npm 安装 + Gateway 守护进程；插件全部经 ClawHub，`openclaw skills install/update/verify`、`clawhub` CLI、`openclaw skills verify @owner/<slug>` 向 ClawHub 取 `clawhub.skill.verify.v1` 信任信封；安装前可跑 `security.installPolicy` 指定的本地策略命令；skill 根路径用 realpath 校验 containment。

代价：单 Gateway 是单点，信任边界只有一个，一旦某个被信任插件或 `system.run` 被攻破就是整机；热重载降低重启成本但也意味着「正在运行的进程会被替换」，插件需自己处理状态；prompt injection 官方博客明确说是行业未解问题（「introducing-openclaw」博客，34 个安全提交）。 star 数在二手来源间从 100k 到 385k 冲突，本报告不取确定值。

- 反馈的问题：社区高频反馈集中在「装了插件要不要重启」「来源是不是 npm」「同名技能被谁覆盖」三类困惑，对应官方文档专门写明的 hybrid reload、无 npm 回退、最低优先级三条规则【官方文档级，具体 issue 编号未获取】。
- 我发现的问题：provenance 未验证只告警不阻塞（`plugins inspect` 与告警「do not block plugin-scoped storage or queues」），意味着「来源可疑」与「可正常运行」可以并存，UI 若不把告警做成显眼状态，用户会误以为已校验。
- 灵感：把「安装来源」做成一等字段并单一化（只走一个注册表），比做多来源回退更省安全预算。
- 启示：面向非技术用户的常驻产品，核心必须不可被插件篡改，扩展只走公开 API。
- 对 Marguerite 桌面端可借鉴点：配对码式授权替代无鉴权回环 HTTP；单进程内分 per-agent profile；技能覆盖顺序写进设置页；密钥只进宿主进程；安装来源单一化 + 策略命令门禁。

### 案例 3 OpenCode

证据层级：【官方文档级，源码未获取】。

进程与控制面：C/S 拆法最干净的一个——同一个 server 同时服务 TUI 与 Web，「OpenCode ships with a web UI that is served from the same server that powers the TUI. It's available by default and password-protected」；默认只监听 localhost，端口随平台不同（macOS/Linux/WSL 49374，Windows 28894，因 Windows 保留 49152 以上段）；`opencode pair` 生成一次性链接、5 分钟过期，扫码或粘贴即建立会话 cookie；改密码会登出所有会话。`opencode serve` 是同款 server 的前台形态，可配 `--hostname`、`--port`、CORS；其他 HTTP 客户端走 Basic auth，用户名恒为 `opencode`（`opencode.ai/docs/web?reader=1`）。

执行与权限：工具面是 read/edit/bash/grep/glob 最小集（grep/glob 基于 ripgrep），权限是每工具 `allow`/`ask`/`deny` + 通配符，加载顺序低优先级→全局→agent，last-match-wins；`external_directory` 默认是 allow（原报告已核实，`opencode.ai/docs/permissions/`）。每个内置 Agent 带自己的权限集与系统提示词。

持久化与协议：会话与 agent 状态在 server 侧，客户端只是投影；对 IDE/外部客户端走 HTTP SDK，能力扩展走 MCP，模型走 provider 抽象 + models.dev 元数据。

扩展点：自定义工具、MCP server、agent 定义（含 permission 段）、插件与 skills（按需加载，不塞满 system prompt）。

打包：单二进制 CLI + 桌面壳连同一个后台 service；“改配置会先停后台 server，需 `opencode service start` 重启生效”。

代价：last-match-wins + 默认放行的外部目录，对普通用户是隐性语义；远程暴露走 `opencode pair --remote` 经 opentunnel.xyz 中继，等于把信任边界扩展到公网中继（需二次确认且非交互环境必须显式 `--yes`）。

- 反馈的问题：用户常问「为什么我加的 deny 没生效」，答案是被后面的规则覆盖了。
- 我发现的问题：默认 `external_directory = allow` 与「本地优先」的安全预期相反；桌面端若照抄默认值，等于把 Marguerite R1 换了个配置名重犯。
- 灵感：配对链接比「显示一个端口让你自己连」安全得多，且体验更好。
- 启示：C/S 拆分本身不产生安全，鉴权与默认值才产生安全。
- 对 Marguerite 桌面端可借鉴点：控制面默认 localhost + 一次性配对码 + 改密钥即吊销全部会话；权限规则改成「显式命中即展示」，不做 last-match 隐式覆盖。

### 案例 4 Codex CLI

证据层级：【官方文档级，源码未获取】。

进程与执行：CLI/IDE/桌面共用一套执行框架；模型产出的 shell 工具调用进入沙箱进程，子进程继承父沙箱约束，「these restrictions apply to the whole process tree」；跨平台统一 API 接收「一条命令 + 一个权限配置集」，需要限网时调用方必须提供网络代理来实施域名规则（官方「深入了解 Codex 沙箱」）。平台实现：macOS Seatbelt、Linux bubblewrap + seccomp（按 PATH 找第一个 bwrap）、Windows 三档 MXC / elevated / unelevated；elevated 用专用低权限沙盒账户 + 文件系统权限边界 + 防火墙规则，unelevated 网络隔离更弱且不能禁止读取指定路径（`developers.openai.ac.cn/codex/windows`）。

配置与策略：`config.toml` 里 `approval_policy = "on-request"` 与 `sandbox_mode = "workspace-write"` 是两条独立轴——沙箱定技术边界，审批定何时必须停；命名权限档 `:read-only` / `:workspace` / `:danger-full-access`，自定义写 `[permissions.<name>]`，可 `extends = ":workspace"` 并对路径给 `read`/`write`/`deny`（如 `**/*.env = "deny"`）；组织可用 `requirements.toml` 禁止 `approval_policy = "never"` 或 `sandbox_mode = "danger-full-access"`（`developers.openai.ac.cn/codex/local-config`）。

持久化与协议：会话 JSONL 主记录 + SQLite 索引 + 可选 Markdown 记忆摘要；IDE/桌面通过 app-server 协议通信，子代理可走官方 Agent SDK（DSH 的 `subagent-codex` 即对接它）。

扩展点：skills、MCP、`execpolicy` 规则文件可随仓库分发，把「允许哪些二进制/域名」固化成团队策略。

代价：Windows 原生沙箱需要一次性提权设置，家庭版与受限企业环境会退化到 unelevated；沙箱是「同机 OS 级」而非容器级，内核漏洞即边界失效；权限档与沙箱_mode 混用有兼容规则（出现 `sandbox_mode` 时命名档被忽略，据二手整理，未逐条核官方）。

- 反馈的问题：常见抱怨是「沙箱里跑 docker 失败」「网络代理没起所以域名规则不生效」。
- 我发现的问题：三档 Windows 实现的隔离强度不等价，却共用同一个 `sandbox_mode` 概念，UI 若不显示「当前实际用的是哪档」，用户会高估保护。
- 灵感：把「生效档位 + 平台实现名」一起显示，和 DSH 把生效策略写进历史是同一思路的两种落点。
- 启示：沙箱与审批必须是两条正交轴，合并成一个「安全级别」开关必然出错。
- 对 Marguerite 桌面端可借鉴点：Windows 上优先 CTM/受限令牌 + 防火墙，禁用「一键全放开」；策略可随工作区分发；每次工具执行记录「生效档位/平台后端/是否升级审批」。

### 案例 5 Claude Code

证据层级：【官方文档级（闭源），源码未获取】。

进程与执行：CLI 进程内跑 agent loop，工具执行经权限系统（allow/ask/deny 规则，来自 `settings.json` 分层：managed-settings.json / MDM → 项目 `.claude/settings.json` → 用户 `~/.claude/settings.json` 与 `.claude/settings.local.json`）；多仓库托管会话只从各仓库读 `enabledPlugins` 与 `extraKnownMarketplaces` 两个键，不读权限规则与 hooks，这是一个很值得抄的「降权读取」设计。

扩展点三件套：`CLAUDE.md` 是常开规则，`Skills`（`SKILL.md`）是按需加载的参考材料与流程，「CLAUDE.md 保存始终开启的规则；skills 保存按需加载的参考材料」；hooks 是外部命令，事件 JSON 走 stdin、上下文走环境变量（`CLAUDE_PROJECT_DIR`、`CLAUDE_PLUGIN_ROOT`），退出码 2 阻断；`PermissionRequest` hook 返回 `{"behavior":"allow"}` 可代答权限请求，但对交互型工具（如 ExitPlanMode）还必须带 `updatedInput` 否则忽略；`FileChanged` 的 matcher 按字面文件名以 `|` 拆分而非正则（`docs.claude.com/zh-TW/docs/claude-code/hooks-guide`、`code.claude.com/docs/zh-CN/features-overview`）。插件经 marketplace 分发，`enabledPlugins` 按设置层生效。

持久化与协议：会话在本地，MCP 接外部能力，子代理在隔离上下文运行（Skill + 子代理组合）；DSH 的设计笔记明确其 hooks 子系统「runs external hook commands the way Claude Code and Codex do」。

代价：闭源导致审计只能靠契约；hooks 是本机任意命令，等于把信任交给 settings 文件来源（仓库里的 `.claude/settings.json` 会随 clone 进来，本身就是供应链面）；上下文成本随扩展线性增长，官方专门写「您添加的每个功能都会消耗 Claude 的一些上下文」。

- 反馈的问题：hook 不生效多半是 matcher 写成正则、或返回 allow 却没带 updatedInput。
- 我发现的问题：仓库内 `.claude/settings.json` 可携带 hooks 与权限规则，clone 即生效，这是「仓库即供应链」的真实入口；Marguerite 若支持工作区级配置，必须把工作区来的 hooks 降权为「需确认」。
- 灵感：把「常开规则」与「按需技能」在 UI 上分成两个区域，用户立刻理解上下文成本。
- 启示：扩展契约（stdin JSON + 退出码 + matcher）比扩展实现更值得标准化，DSH 已兼容它。
- 对 Marguerite 桌面端可借鉴点：hooks 契约对齐；工作区级配置只许声明能力不许声明权限提升；权限代答必须在 UI 留下「由哪个 hook 代答」的记录。

### 案例 6 OpenHands Agent Canvas

证据层级：【官方文档级，源码未获取】。

进程与控制面：从「每个对话一个容器」改为「本机一个 agent-server」；Docker 发行镜像把 Canvas client、Agent Server、Automation Server 与 ingress 打进一个容器，统一 8000 端口，`-p 127.0.0.1:8000:8000`，挂命名卷存 settings/secrets/会话历史、挂项目目录作 workspace；官方明确「The agent server can execute arbitrary shell commands inside the container」，要去掉 127.0.0.1 前缀暴露到局域网就必须设 `LOCAL_BACKEND_API_KEY`，`OH_SECRET_KEY` 保护落盘密钥（`docs.openhands.dev/.../backend-setup/docker`）。

每会话隔离是另一档：`OH_CONVERSATION_RUNTIME=docker` 让每个对话跑在独立加固的 Agent Server 容器，Canvas 与外层 Agent Server 留在宿主；开启后 launcher 会监听 `0.0.0.0`（容器要回连宿主），且不再把 session API key 内嵌进页面，可用 `OH_BIND_HOST` 改（`.../docker-execution`）。并行 agent 各在自己的 git worktree。

协议与扩展：Agent Server 以子进程方式拉起 ACP Agent 的 CLI，走 stdio 上的 JSON-RPC 逐轮转发；支持 Claude Code、Codex、Gemini CLI 与 OpenHands 自带 harness；扩展是 MCP 连接 + Agent Skills（官方产品页「Agent Canvas ships with a library of MCP connections, Agent Skills」）。后端可在 UI 里从 Local 切到远端 VM 或 Cloud，界面不变。

代价：Docker 档位最重——容器内默认起不了 docker daemon，要 `--privileged` 才能嵌套容器，官方直言「There is no safer middle ground」；切到 Docker 运行时会放宽绑定地址，这是安全模型随档位变化的典型例子。

- 反馈的问题：Windows 上没装 Docker Desktop 就用不了每会话容器；`--privileged` 被安全团队打回。
- 我发现的问题：「换后端即换信任模型」（Local 绑回环、Docker 档绑 0.0.0.0）如果不在 UI 上明示，用户会在不知情下扩大监听面。
- 灵感：把「执行后端」做成用户可见的三选一卡片，每张卡写清隔离强度与网络暴露。
- 启示：ACP 让桌面壳与 Agent 实现解耦，Marguerite 不必自研 Agent 协议，但要自己管后端切换时的安全档位。
- 对 Marguerite 桌面端可借鉴点：ACP stdio 拉起外部 agent；执行后端即安全档位，切换需二次确认并写进会话头；并行会话用 worktree 而非共享目录。

### 案例 7 Jan（与 Open WebUI 对照）

证据层级：【官方文档级，源码未获取】。按委托边界，只讨论其本地服务形态与鉴权，不展开模型运行时细节。

Jan：桌面内置一个 OpenAI 兼容 API 服务器，「completely on your machine, powered by llama.cpp」；默认 `127.0.0.1:1337`，强制设置 API Key，所有请求必须带 `Authorization: Bearer`；可切 `0.0.0.0` 供局域网设备访问，文档明确标注「请谨慎使用」（`jan.net.cn/docs/desktop/api-server`）。也就是说，桌面应用里的「本地 Agent 可调用面」就是一个带强制密钥的回环 HTTP 服务，进程内与窗口同生共死。

Open WebUI：服务端工具调用走 `tool_ids`（可含 `server:mcp:<name>`）与 `terminal_id`，「Open WebUI asks the task model which tools to call, executes them server-side with your permissions, injects the results as context, then runs the real completion」；legacy 函数调用模式一轮内返回，代价是「只有一轮工具调用、无内置工具、无聊天级终端」（`docs.openwebui.cn/reference/server-side-tool-calling`）。

两者对照的意义：Jan 证明「桌面内嵌 HTTP 面 + 强制密钥」是可行的最低配置；Open WebUI 证明「工具以服务端用户权限执行」必须把权限来源显示出来，否则用户不知道刚才是谁的权限跑了命令。

- 反馈的问题：Jan 用户常把 host 改成 0.0.0.0 后用弱密钥；Open WebUI 用户误以为 legacy 模式能多轮自治。
- 我发现的问题：「强制密钥」比「可选密钥」是更重要的设计决定，Marguerite 现在回环 HTTP 连密钥都没有，比 Jan 还低一档。
- 灵感：设置页把「监听地址」与「访问密钥」放在同一张卡上，改 0.0.0.0 时强制重设强密钥。
- 启示：本地服务不是「没有网络风险」，而是「风险来自同机与同网段」。
- 对 Marguerite 桌面端可借鉴点：控制面强制 token + Host/Origin 校验；工具执行结果里带「以何种身份、在哪一层执行」。

### 案例 8 LangGraph 与 n8n（两种编排持久化）

证据层级：【官方文档级概述，本轮未逐页抓取原文者标为待核】。

LangGraph：把 Agent 建成有状态图，节点是函数、边是条件；持久化靠 checkpointer 把每步状态写成 thread 的 checkpoint，支持中断/恢复（interrupt-before / resume）、时间旅行回放与“人在回路”审批节点；状态可高速缓存（cache policy）与跨 thread 记忆（store）。执行在宿主进程内（Python/TS），远程部署时由 server 托管；扩展点是节点函数与 MCP 工具；协议无标准，靠 SDK。代价是「图即代码」，可视化编辑器和版本迁移都要自己建，checkpoint schema 变更需要迁移策略。

n8n：自托管 Node 进程 + 内嵌 SQLite（或外部 Postgres）存 workflow 与 execution 数据，webhook/定时触发，节点既可是内置集成也可是 HTTP/代码节点；执行分「主进程」与可选「runner」分离模式，代码节点在沙箱化 VM 中运行但官方也提示其非硬安全边界。扩展点是自写节点包（npm 形式）与 MCP 工具节点；协议是 webhook + 自有 REST。代价是「画布上写任意代码」的便利直接变成供应链面，多租户与权限模型弱。

两者对 Marguerite 的意义相反：LangGraph 适合做「决策层的可回放状态机」，n8n 适合做「用户可见的自动化画布」，但 n8n 的代码节点正是原报告「明确别抄」的一项。

- 反馈的问题：n8n 用户反馈多在代码节点依赖与超时；LangGraph 用户反馈多在 checkpoint 迁移与中断恢复语义。
- 我发现的问题：两者都把「执行记录」当一等持久化对象，而 Marguerite 目前的决策日志更接近调试输出，不足以支撑恢复与审计。
- 灵感：把决策层建成可中断、可恢复、可回放的状态机，审批是一个节点而非一个弹窗。
- 启示：编排的持久化比编排的表达力更决定产品上限。
- 对 Marguerite 桌面端可借鉴点：会话执行记录结构化（step id、输入摘要、策略、结果），支持从任一步恢复；自动化画布只放声明式节点，代码节点禁用或强制沙箱进程。

### 案例 9 Tauri（桌面底座）

证据层级：【官方文档级】。

机制：前端是 WebView，后端是 Rust；所有前端到后端的调用走 IPC，权限由 `capabilities`（`.toml` 或嵌入式 JSON）按窗口标签授予，可精确到 core/app/plugin 的单个命令，并可限定 platforms、remote、webviews；官方原句「If a webview or its window matches no capability, it will be completely unable to access the IPC layer」，可用 `main-window` 精确名或 `admin-*` 通配符分组（`v2.tauri.org.cn/reference/acl/capability`）。插件命令同样进 ACL，权限集可组合成命名 permission 复用；窗口创建时可只给最小 capability，高权限操作放独立窗口。

对比 Electron：DSH Desktop 走 Electron + `contextIsolation` + IPC 桥（`dsh-host-webserver` 注释「carries fetch over an IPC bridge」），能力边界靠代码约定；Tauri 把边界写成声明式配置，并在编译/运行期强制，攻击面小、包体小，代价是 Rust 开发成本与 WebView 平台差异（Windows 用 WebView2，离线安装包需自带）。

- 反馈的问题：Tauri 用户最常见的是「命令被拒」排查困难，需要看 capability 匹配结果。
- 我发现的问题：capability 是「按窗口」而非「按插件来源」，若第三方插件前端与自家 UI 同一窗口，就无法按来源降权——这一点必须在插件架构里预先决定窗口划分。
- 灵感：把「设置/插件管理」放独立高权限窗口，主对话窗口只有会话与渲染权限。
- 启示：桌面端最便宜的安全收益来自「默认无权限 + 显式授予」，而不是运行时检查。
- 对 Marguerite 桌面端可借鉴点：若不自嵌 Node harness，优先 Tauri + 按窗口 capability；若自嵌，Electron 也要做等价的通道白名单与窗口分级，并在设置页展示「本窗口可调用的通道」。

### 案例 10 ACP 作为协议边界（跨项目案例）

证据层级：【官方规范】。

ACP 是 JSON-RPC 2.0 上的 Agent↔Client 协议：`initialize`（协商版本与能力）→ 可选 `authenticate` → `session/new` 或 `session/load` → `session/prompt`，Agent 用 `session/update` 推进度、反向请求文件操作或权限，`session/cancel` 中断，最后 `session/prompt` 响应带停止原因；规范明确「Agent … usually run as child processes of the Client」，典型传输是 stdio（`agentclientprotocol.cn/protocol/overview`）。DSH 的 `dsh --profile acp` 是 ACP 服务端，OpenHands Agent Canvas 是 ACP 客户端并拉起 Claude Code/Codex/Gemini CLI 的 ACP 端点。

代价：ACP 管会话与权限请求，不管插件、不管记忆、不管多 Agent 编排；跨实现的 `session/load` 能力可选，恢复行为不保证一致；stdio 意味着「一个客户端进程对一个 agent 子进程」，常驻多会话要自己池化。

- 反馈的问题：接入不同 harness 后「恢复会话」表现不一致。
- 我发现的问题：ACP 把权限请求标准化了，但「谁有权批准」仍在客户端，这正是 Marguerite 桌面端要补的审批 UI 与审计。
- 灵感：Marguerite 对外实现 ACP Server，对内可换任意 harness，桌面壳只做 Client。
- 启示：标准协议的价值在边界稳定，不在功能完整。
- 对 Marguerite 桌面端可借鉴点：对外 ACP、工具层 MCP、内部自有 RPC（对应 DSH 的 Typert），三层不混用；不自研 Agent 协议。

### 案例 11 BruceLanLan/dsh-tier-router（插件级案例）

证据层级：【已证实，全 19 文件】，HEAD 3950c75（v0.5.0）。

它如何实现「本地 Agent 的插件」：包自身是一个 bundle——`package.json:31-43` 声明 `dsh.bundle.patch = ./cordis.patch.yml` 与 client 注入项；host 侧 patch 只插一行 `tier-preset-discovery`（`name: dsh-tier-router`, `hostPresetSync: true`），作用是把包内 `agent-presets/tiered` 同步进 `$DSH_HOME/.agent-presets` 发现根（`cordis.patch.yml:1-9`）；真正的路由工具在 agent 平面，会话选中 `tiered` preset 时才挂载（`agent-presets/tiered/agent.cordis.yml`）。路由方式是「在每一步前写 session request/header（`agent/inbox/inserted` + plan/mode 事件），由 api-proxy 选择层读取」，子代理则在创建时直接拿 tier（`lib/index.js:15-21`）。持久配置进 `tier-router` settings namespace 并 `watch` 热更新（:116-139），每会话模式放 WeakMap 瞬时状态（:108-114）。

所有权与升级是本案最值钱的部分：`MANAGED_MARKER = '.dsh-tier-router-managed'`；目标目录带标记视为包管理可原地替换；无标记且内容分叉视为用户自有，先整树复制成 `tiered.backup-<ISO时间戳>` 再覆盖，同步后 `sameTree` 字节校验，失败抛错（`lib/preset-sync.js:65-111`）；测试断言「divergent user-owned preset is preserved as a backup」与「matching target is adopted as managed」（`tests/preset-sync.test.mjs:65-67,90,110-111`）。

代价：改私有 header 是耦合到宿主内部事件的做法，宿主升级即可能失效（对照 ZhangZhangCo 版走 `ctx.llm.registerAdapter(['tier-router'], router)` + `prepareCall().stream()`，是公开缝）；`hasRecursiveForceRm` 这类正则守卫注释自认绕得过；宿主 Node 要求 `^24.22.3||>=26.13.1` 而插件写 `^22.19 || >=24`（`package.json:45-47`）。

- 反馈的问题：升级后「我的 preset 自定义没了」——正是 marker+backup 要解的。
- 我发现的问题：同步失败只 `logger.warn` 后 `return`（`lib/index.js:61-70`），用户可能以为路由已生效而实际未挂载，需要状态回显。
- 灵感：所有权标记 + 备份再覆盖 + 同步后校验，三行逻辑就能消掉一整类升级投诉。
- 启示：插件的作者不控制宿主，能控制的是「不毁用户数据」。
- 对 Marguerite 桌面端可借鉴点：所有 App 代管文件（预设、主题、快捷键、工作流、技能）一律打 marker；无 marker 且被改过先备份；同步结果回显到设置页；插件只许走公开缝，私有事件写入需显式声明兼容区间。

### A 章横向判断

十一个案例收敛出四条规律。第一，控制面位置高度一致：默认回环 + 强制凭证（OpenCode 配对码、Jan API Key、DSH 加载期拒绝通配、OpenClaw loopback + pairing），Marguerite 是这组里唯一「回环但无凭证」的，这不是风格差异而是缺项。第二，隔离层次是选择而非对错：进程内 scope（DSH）、单 Gateway profile（OpenClaw）、OS 沙箱（Codex）、容器（OpenHands）、IPC capability（Tauri），越往下越重越安全，桌面端应按「任务危险度」分档而不是全局一档。第三，持久化都在往「事件日志 + 可重建索引 + 生效策略入史」走，Marguerite 的 7 层记忆若没有事件源支撑，每层都是不可恢复的写。第四，扩展点的共同趋势是「声明式组合 + 单一来源 + 所有权标记」，而不是「任意代码 + 多来源回退」。

## 3. B OpenClaw 与 DSH 插件管理的具体体现差异

两者差异的根因只有一句：OpenClaw 把插件当「来自外部注册表的、在受控核心旁运行的模块」，DSH 把插件当「组成运行时本身的声明式零件」。下面 12 项逐项写出造成差异的具体文件/命令/字段，并给出 Marguerite 的取舍与理由。除注明外，OpenClaw 侧均为官方文档原句【官方文档级，源码未获取】，DSH 侧均为本轮读取的一手文件【已证实】。

### B1 插件格式与 manifest

具体体现：OpenClaw 认两种格式——Native 是 `openclaw.plugin.json` 加「a runtime module loaded in process」；Compatible bundle 把 Agent Plugins / Codex / Claude / Cursor 的插件布局「mapped into OpenClaw plugin inventory」，即只映射清单元数据到自有契约。DSH 的插件就是一个 Node 包：入口 `export const name`、`export const inject = ['tools']`、`apply(ctx, config)`（Cordis Service Definition / Provider / Consumer），组合写在 `cordis.patch.yml`（`- insert:` / `- id:` / `name:` / `config:` / `disabled: !!js ...`），能力包是 `package.json` 里 `dsh.bundle.patch` 指向 patch 文件（Bl `package.json:31-34`）；「preset」是含 `agent.cordis.yml` 的目录，由 registry 当普通插件行挂载，「the registry neither scans directories nor accepts preset paths」（注册器 README:46）。

差异本质：OpenClaw 的 manifest 是「适配层」，DSH 的 manifest 就是「装配指令」，后者能换掉 agent loop 本身。

Marguerite 选择：主格式取 DSH 式声明式 manifest（能力声明 + 配置 schema + 依赖声明），但禁止插件替换核心 loop 与权限裁决器；同时提供 OpenClaw 式 compatible 适配层，用于接入 Claude/Codex 风格技能与插件目录。理由：声明式便于静态校验与「有效配置」展示，适配层决定生态可得性，核心不可替换决定可审计性。

### B2 发现与安装来源

具体体现：OpenClaw「Bare plugin ids without a version or tag are shortcuts」（命中内置或官方目录），而「All package names, including `@openclaw/*`, and versioned or tagged specs install through ClawHub, with no automatic npm fallback」。DSH 走 `dsh plugin --profile <name> <pnpm args>`——把插件管理直接转发给 profile 目录里的 pnpm（`apps/cli/README.md:19,38`），bundle 先从 dsh 安装目录解析、再从 profile 自身 `node_modules` 解析（:43-47）；市场是 `apps/plugin-market-generator` 生成的静态索引，只收录「declares `dsh.bundle` with `patch` set … and does not set `"private": true`」的版本。

差异本质：OpenClaw 单一来源、可验证信封（`clawhub.skill.verify.v1`）；DSH 多来源（本地目录、npm registry、Git 仓库、自建索引），灵活但信任面由用户自己扛。

Marguerite 选择：默认只走自家签名注册表，npm/Git/本地目录仅开发者模式且每次弹「将执行第三方代码」确认；索引生成器抄 market-generator 的收录条件与校验（tarball 校 integrity、≤64MiB、Git depth-1 无 checkout、禁 hooks）。理由：桌面用户不会判断来源优劣，多来源回退是把判断成本转嫁给用户。

### B3 配置与作用域

具体体现：OpenClaw 插件配置在 `plugins.entries.<id>.config`，白名单 `plugins.allow`、黑名单 `plugins.deny`（「`plugins.deny` wins over allow and per-plugin enablement」），作用域是 Gateway 级 + per-agent access profile。DSH 是五层覆盖：各 bundle 按 `dsh.profile.bundles` 顺序 → profile `cordis.patch.yml` → `$DSH_HOME/cordis.patch.yml` → `--patch`，且「A patch replaces the targeted row's whole `config`」而非合并（`bundle/web-app/cordis.patch.yml:5-6`、`apps/cli/README.md:43-45`）；可用 `--dump-config` / `--dump-default-config` / `--dump-config-schema` 不启动即看最终树；再叠加每会话 preset 选择（存会话头）。

差异本质：OpenClaw 是「键值配置 + 允许列表」，简单可预测；DSH 是「整树叠加 + 最后写入者胜」，表达力强但用户难推理「这个值从哪来」。

Marguerite 选择：底层用 DSH 式分层（便于渠道/工作区/用户/会话四级覆盖），但 UI 只暴露「有效值 + 来源层」只读视图，编辑写回最上层；同时保留 OpenClaw 式 `allow/deny` 作为硬门禁，deny 优先。理由：分层是工程需要，展示终态是 HCI 需要，两者不冲突。

### B4 启用、加载与热重载

具体体现：OpenClaw `openclaw plugins enable <plugin-id>`，「With the default hybrid reload mode, ordinary plugin config edits also apply automatically. By default, the Gateway replaces the affected plugin instance; a plugin's explicit restart policy can still require a Gateway restart」。DSH 两条路径：Host 层 `dsh-hmr` 监听 profile manifest、profile/home patch 与 `--patch` 文件，「recomposes all layers through one serialized reload」，无 HMR 时重启生效、Config Editor 保存会应用当前各层内容（`apps/cli/README.md:38`）；Agent 层 preset 切换只在空白会话允许，运行中返回 `agent-preset-locked`，切换是「先解析新挂载、再卸旧、失败回滚」（注册器 README:60-62；设计笔记:55）。挂载成本实测约 3ms/600KB（12 行），standard 约 135ms。

差异本质：OpenClaw 热替换「插件实例」，正在跑的会话基本无感；DSH 热重组「整棵组合树」，但对已产生历史的会话主动拒绝切换——宁可拒绝也不产生不一致历史。

Marguerite 选择：抄 DSH 的「运行中会话拒绝换能力集 + 先挂新后卸旧 + 失败回滚」，抄 OpenClaw 的「普通配置编辑即时生效、无需重启进程」；插件声明 `restartPolicy: required` 时明确提示「需重启，当前会话不受影响」。理由：桌面端用户会直接在跑着的会话里改设置，必须给出确定语义而不是「可能生效」。

### B5 进程边界与信任

具体体现：OpenClaw 插件 runtime module 在进程内，信任由 `plugins.allow/deny`、hook agent turns 与 Gateway scope elevation 需显式 trust、provenance 告警（「Provenance warnings and `plugins inspect` still report unverified sources; they do not block plugin-scoped storage or queues」）共同把守；信任模型是「One trust boundary per gateway」。DSH 同样在宿主进程内执行 JS 插件，注册器 README 直说「YAML and plugins can execute Host code」；`dsh-hmr` 的 `vmTimeoutMs: 5000` 只约束动态 host half 的同步段（`cordis-host-runner/README.md:35-40`），动态定义在重启后消失；安装期 `allowBuilds` 是 deny-by-default，被 pnpm 拦下的脚本以 `pendingBuilds` 列出、需 `approvedBuilds` 显式放行，且「existing denials and wildcard rules cannot be overridden」（`packages/boot/plugin-manager/README.md:74`）；更关键的一句：「installed Host code executes in-process outside the workspace sandbox」（同文件:31）。

差异本质：两者都不是进程隔离，OpenClaw 把信任收敛到「一个 Gateway + 允许列表 + trust 标记」，DSH 把信任分散到「每层配置 + 每次审批」，并明确承认宿主插件在有沙箱之外运行。

Marguerite 选择：插件分两类——「声明型」（只提供工具 schema/技能/提示词，跑在受限进程或 VM）默认可装；「原生型」（Node/原生模块，进程内）等同管理员权限，安装需二次确认、签名校验、并在设置页常驻红标「此插件可读取本机全部用户数据」。理由：桌面端用户分不清「插件」与「驱动」，必须按能力分级而不是按来源分级。

### B6 权限与沙箱如何作用于插件

具体体现：OpenClaw 权限清单把 Plugins、Sandboxing、`system.run`、dynamic skills、Sub-agent delegation guardrail、Read-only mode、Per-agent access profiles、Full access (no sandbox) 列为同一张策略面，可用 `openclaw policy` 检查与测试；技能密钥「inject secrets into the host process for that agent turn only — not into the sandbox」，安装前可跑 `security.installPolicy` 本地命令。DSH 是「工具执行进沙箱、插件本身不进」：三档 sandbox mode 由 `ctx.sandboxPolicy` 按会话解析并写进历史；`tool-plugin-manager` 的每个动作「requires `danger-full-access` or approval for that call」，低档位下 `ask` 走审批、`never` 直接拒绝（`plugin-manager/README.md:31`）；可信插件可经 `ctx.shell` 传 `stdin`/`env`，清洗顺序为 `scrub(process.env 含 DSH_*) → ENV_OVERRIDES → ordinary env → dshEnv`，且模型可见工具不暴露 `stdin`/`env`（设计笔记 2026-06-30:20-24）。

差异本质：OpenClaw 把「插件能不能装/跑」与「agent 能做什么」放在同一策略面统一裁决；DSH 把「装插件」当作比「跑工具」更高一级的特权，且严格区分可信调用方通道与模型通道。

Marguerite 选择：取 DSH 的通道分离（模型参数永远不能写 env/stdin，只有宿主代码能），取 OpenClaw 的统一策略面与 `policy` 自测命令；权限树最上层分「安装/更新插件」「改控制面设置」「执行工具」三棵，互不隐含。理由：安装插件是持久化提权，必须与一次性工具审批分开。

### B7 技能与插件的关系

具体体现：OpenClaw 技能是文件型 Markdown（`SKILL.md` frontmatter 至少 `name` + `description`，可选 `homepage`、`user-invocable`、`disable-model-invocation`、`command-dispatch`、`command-tool`、`command-arg-mode`），七级优先级中插件随包 skills 与 `skills.load.extraDirs` 同级、排在最低，同名被 workspace 覆盖；路径用 realpath 限定在根内。DSH 里技能是宿主 registry 按 scope 分层：`skill-filesystem` 发现目录、`tool-skill` 只把「排序后的持久 catalog」交给模型、全文按需加载；preset 内 `skill-filesystem` + `tool-skill` 注册进本 preset 的层，合并 catalog 还带全局注册项（Bl `agent.cordis.yml:76-87` 注释），切换 preset 时 slash catalog 随组合变化；且笔记记录过「preset 内插件用全局 `ctx.tools.get(name)` 自查会失败」的坑。

差异本质：OpenClaw 用「全局优先级」解决同名冲突（用户永远能覆盖插件）；DSH 用「scope 分层」解决（不同会话看到不同技能集，互不覆盖）。

Marguerite 选择：两者叠加——同层内用 OpenClaw 式优先级（工作区 > 用户 > 内置 > 插件随包，插件最低），跨会话用 DSH 式 scope（每会话技能集由能力组合决定）；技能正文按需加载，目录常驻。理由：桌面端既要「用户能压过插件」，又要「不同工作区不串技能」。

### B8 市场与分发

具体体现：OpenClaw 是公共注册表 ClawHub + `clawhub` CLI + `openclaw skills install/update/verify/workshop list/archive/restore`，`verify` 向 ClawHub 取信任信封，workshop 可归档/恢复；来源单一可审计。DSH 没有内置中心化市场服务，`apps/plugin-market-generator` 是「索引生成器」：读 npm registry 与 Git 仓库，按 release tag（`<name>@X.Y.Z` 优先于统一 `vX.Y.Z`）生成静态索引 + 图标，输出前经 `dsh-plugin-market-index` 校验，源读失败保留上次成功结果但退出码为 1，且明说「Index content is what the packages claim about themselves. Review the list you publish」（README:76）、star 数「are not a trust or quality signal」（:64）。

差异本质：OpenClaw 市场是「有运营方的平台」，DSH 市场是「可自建的目录编译产物」，信任责任留给发布索引的人。

Marguerite 选择：自建索引生成器（抄 generator 的确定性输出、原子写、校验、离线保留策略），但索引条目必须带签名与 `engines` 区间；不上「星标排序」作为质量信号；上架审核 + 签名 + 下架吊销列表。理由：桌面端市场是第三方代码执行平台，索引即合同（承接原报告第十一章判断）。

### B9 所有权、升级与回滚

具体体现：OpenClaw 侧是「provenance + inspect」：来源是否验证通过由 `plugins inspect` 与告警呈现，升级走 `openclaw skills update` / 插件版本化 spec；官方文档未描述「用户改过的插件目录如何备份」这一机制【未核/未获取到：OpenClaw 对用户改写插件文件的升级合并策略，官方文档未给出明确说明，不影响其注册表升级路径的判断】。DSH 侧有两层：宿主级「package updates retain disabled bundle selections」、版本不符需显式豁免（`apps/cli/README.md:38-40`）；插件级是 Bl 的 `.dsh-tier-router-managed` + `tiered.backup-<timestamp>` + 同步后 `sameTree` 校验（`lib/preset-sync.js:65-111`）；此外 DSH 规定 shipped preset 拒绝写入与删除，「duplicate, then edit」是唯一作者路径（设计笔记:57）。

差异本质：OpenClaw 管「来源与版本」，DSH 管「谁拥有这个文件」，后者才决定升级会不会毁用户数据。

Marguerite 选择：全量抄 DSH+Bl 的所有权模型（marker / 无 marker 先备份 / 校验 / 出厂只读 / 复制后编辑），叠加 OpenClaw 的版本与 provenance 字段；更新包保留本地禁用态与用户层 patch，回滚包与安装包同渠道发布。理由：这是本轮 12 项里投入产出比最高的一项，几十行代码消掉一整类「升级丢配置」投诉。

### B10 可观测、诊断与审计

具体体现：OpenClaw 有 `openclaw plugins inspect`（含 runtime/provenance）、`openclaw security`（audit + 自动修复）、`openclaw policy`（测试工具策略）、Gateway 事件与诊断面板；DSH 有 `--dump-config` / `--dump-config-schema`（不启动看最终树与 schema）、`plugin-inventory` 只读投影（「Read-only projection of current Loader entries for trusted client RPCs」，`web-app/cordis.patch.yml:124-126`）、preset 健康行与 `inspectCompositions()`（返回 preset id、活动模块引用与解析基址、泄漏的服务名，不含 Loader 树）、以及 Bl 的 `diag` 环形计数（requestSteps/guardDenies/escalations/fallbacks 等，`lib/index.js:114`）与 ZZ 的路由双分母（per-request 与 per-turn，原报告第五章）。DSH 还把生效沙箱策略写进会话历史，使回放可重建。

差异本质：OpenClaw 偏「运维时诊断」（进程在跑，问它现在是什么状态）；DSH 偏「构建时与回放时诊断」（没启动也能看最终树，事后能重建当时策略）。

Marguerite 选择：两者都要——设置页提供「有效配置/有效权限」只读面板（等价 dump-config + inspect），会话详情提供「本次执行生效策略 + 最近 N 条自动决策」(等价策略入史 + 环形缓冲)，并提供 `marguerite doctor` 离线自检（等价 security audit）。理由：桌面端没有运维控制台，诊断必须内嵌进 UI 且可导出为文本给用户贴工单。

### B11 升级链与版本兼容

具体体现：OpenClaw 靠版本化 spec 与 ClawHub、技能 `update`、`verify` 信封；DSH 装包时校验 `engines.dsh`（缺失则取 `@deepseek-ai/dsh` / `dsh-*` peer 区间交集），不兼容需 `allow-version` 显式豁免并记录 `version-exemptions`（`apps/cli/README.md:40`）；热重载下授权「takes effect on the next composition」，启动型 profile 返回 `restart-required`（`plugin-manager/README.md:83`）。

差异本质：OpenClaw 版本是「注册表坐标」，DSH 版本是「与运行时契约的相容性证明」。

Marguerite 选择：清单必须声明 `engines.app` 与所用内部缝的版本号，安装期校验、升级期复验；私有事件/header 依赖（如 Bl 写法）标为「不稳定缝」并禁止进入默认市场。理由：桌面端升级是无人值守的，兼容判断必须机器可做。

### B12 失败语义与「坏插件」的处置

具体体现：OpenClaw 侧，未验证来源只告警不阻塞存储与队列（`plugins inspect` 原句），`plugins.deny` 直接阻止加载；即「坏来源可跑、坏策略不跑」。DSH 侧，preset 定义激活审计检查 imports、缺失服务与全局泄漏，「Import failures, activation failures and leaks reject the mount」；等宿主服务的行保持挂载并在宿主树稳定后复审，所以「startup order does not decide the outcome」；失败定义仍可见、但拒绝新绑定到它；已运行会话保留原组合（注册器 README:56-62）。pnpm 构建脚本被拦则回滚 `package.json` 与 lockfile（刻意不回滚 `pnpm-workspace.yaml`，`plugin-manager/README.md:74`）。

差异本质：OpenClaw 失败偏「策略层拒绝」，DSH 失败偏「组合层事务回滚」，后者更接近数据库语义。

Marguerite 选择：插件激活做成事务（依赖就绪才激活、失败整体回滚、坏插件在列表里可见并标原因、不影响已运行会话），策略层 deny 优先于一切。理由：桌面端最怕「半装状态」，用户既看不到插件也删不掉。

### 收敛判断：两种范式各自适合什么规模与团队

OpenClaw 范式（受控注册表 + 进程内模块 + 单信任边界 + 热重载 + per-agent profile）适合：面向非技术终端用户、常驻后台、多渠道接入、插件数量大且由平台方审核的产品；团队规模约 10 人以上，需要有专人运营注册表、做签名与审计、维护 doctor/policy 工具。它的成本是「核心必须黑盒、插件只能走公开 API」，个人项目撑不起这套治理，硬撑就会出现「核心被插件改坏」的事故。

DSH 范式（声明式组合 + 服务缝 + profile 叠加 + preset 每会话隔离 + 自建索引）适合：1–5 人团队把 Agent 当可编程基础设施嵌进自己的桌面产品，需要按任务/工作区换能力集、需要可回放审计、需要无头 CI 运行。它的成本是学习曲线陡、失效模式隐蔽、没有进程隔离，用户规模一大就会被「配置从哪来」「插件把我的文件改了」淹没。

Marguerite 的定位（单团队维护多端产品、桌面为主、要上插件市场）落在两者之间，结论明确：运行模型与失败语义取 DSH，分发、信任门禁与诊断取 OpenClaw，进程隔离按能力分级自建，不照搬任何一方的进程模型。这是判断，成立条件是 Marguerite 自有运行时（自嵌 harness）；若最终决定只做 ACP 客户端驱动外部 Agent，则 DSH 的 Host/Agent 双平面大部可省，重点转到 ACP 权限请求与后端档位管理。

## 4. C 基于调研的 Marguerite 改进报告

本章只给「改法」，不重复原报告的风险排序。现状锚点全部来自既有三份报告已记录的代码位置与官网声明（`data_claims.csv` C01–C10），未获得 Marguerite 当前源码，故「现状」以诊断报告记录为准，补传材料后按第 0 章流程校准基线。责任面按桌面端团队常见分工写（客户端/运行时/平台/安全/文档），需按实际人员对应。

### P0 上线前必须完成（阻断项）

P0-1 控制面鉴权与 Origin/Host 校验（对应原报告 R1/R3）。现状证据锚点：`webchat.py:205-274` 用 `ThreadingHTTPServer` 绑 `127.0.0.1:8765`，`/api/chat` 无 token、无 Origin/Host 校验、无 CSRF，而 `tools/code.py:35-104` 的 `code_run`/`code_python`/`file_write` 可落任意代码【已证实，诊断报告 R1】；官网称「0 个对外开放端口仅监听 127.0.0.1:18790」但端口与实现未复验（`data_claims.csv` C03）【未核】。改动目标：回环监听只是网络层，控制面必须有应用层凭证与跨源防护，且配错即启动失败。具体做法：抄 OpenCode 的「一次性配对码 + 会话 cookie + 改密钥吊销全部会话」与 Jan 的「强制 Bearer key」；抄 DSH webserver 的「通配地址在加载期拒绝、只接受具体本地字面量」；每次请求校验 `Origin`/`Host` 与 CSRF token；工具调用必须携带会话授权句柄。验收口径：自动化用例覆盖 DNS-rebinding 形态的伪造 Host/Origin、跨源表单 POST、无 token 请求三类均被拒；`marguerite doctor` 报告监听地址与鉴权状态；红队复现报告归档。责任面：客户端（监听与配对）+ 安全（威胁模型与红队）+ 运行时（工具授权句柄）。

P0-2 工具执行的 OS 级沙箱与审批双轴。现状锚点：同上 `code_run` 走 `powershell -NoProfile -Command`、`code_python` 走 `exec/eval`，无沙箱记录【已证实】。改动目标：任何模型触发的执行都在 OS 强制边界内，越界走审批，且生效档位可查。具体做法：抄 Codex 的「sandbox 与 approval 两条正交轴」+ 平台后端（Windows 受限令牌/专用低权账户+防火墙，macOS Seatbelt，Linux bwrap+Landlock），抄 DSH 的 `ctx.sandboxPolicy` 把生效策略写进会话历史。验收口径：三平台各一组逃逸用例（写工作区外、连外网、读 `.env`）在 read-only/workspace-write 档被 OS 拒绝而非被提示词拒绝；会话导出 JSON 中含 `effectivePolicy{mode,backend,writableRoots,escalated}`。责任面：运行时 + 安全。

P0-3 插件/技能的所有权标记与升级备份。现状锚点：官网宣称「生态市场」但子页未获取到（`data_claims.csv` C10），既有报告判定「市场 = 第三方代码执行平台，而现在等于没有防线」【合理怀疑，基于官网声明与无公开安装校验文档】。改动目标：任何 App 代管文件升级都不毁用户数据，任何第三方代码安装都留所有权记录。具体做法：全量移植 Bl `lib/preset-sync.js` 的 marker + `backup-<timestamp>` + `sameTree` 校验 + 出厂只读 +「复制后编辑」；清单记录 `owner: app|user|plugin:<id>`、`source`、`version`、`signature`、`engines.app`；卸载只删 `owner=plugin:<id>` 的文件。验收口径：用户改过的预设/技能/主题在升级后原样保存在 `.backup-*`，同步失败有可见错误且不影响已运行会话；卸载后无残留文件（用文件清单 diff 验证）。责任面：平台（安装器与清单）+ 客户端（设置页状态）。

P0-4 更新签名、校验与回滚。现状锚点：官网称 0.2.25 + `SHA256SUMS.txt` 与 MSI 同目录，未获取 Release 目录与签名链（`data_claims.csv` C06）【未核】。改动目标：更新包与插件包都验签，失败自动回退上一可用版本。具体做法：抄 DSH Desktop 的通道化打包 + update-channel / local-updater / Windows-installer 三套测试；校验链用平台签名（Windows Authenticode、macOS 公证、Linux GPG/sigstore），`SHA256SUMS` 只作完整性不作真实性；保留上一版本包与用户层 patch，回滚时同样走 P0-3 的所有权规则。验收口径：篡改包、过期证书、中途断网三类故障均能回滚且用户配置不丢；CI 每次发版跑安装/更新/回滚三条自动化。责任面：平台 + 安全。

### 30 天内完成

P1-1 有效权限与有效策略可视化。锚点：原报告 F10 与 OpenCode 的 last-match-wins、`external_directory` 默认 allow【已证实，官方文档】。目标：用户能看到「这条工具调用为什么被允许/被拒、命中的是哪条规则、来自哪一层」。做法：设置页做只读「有效配置/有效权限」面板（等价 DSH `--dump-config` + OpenClaw `plugins inspect`/`policy`），每次工具执行在轨迹里显示生效档位与审批来源（含「由哪个 hook 代答」）。验收：随机抽 20 条权限决策，UI 显示与运行时裁决一致率 100%；提供一键导出诊断文本。责任面：客户端 + 运行时。

P1-2 桌面端进程拆分与控制面最小化。锚点：原报告 R1/R3 与 DSH Host/Client 双平面、Electron 走 `file://`+IPC【已证实】。目标：窗口进程不持有工具执行与凭据，控制面独立进程、只监听回环且带凭证。做法：若自嵌运行时，抄 DSH「Electron 只管窗口/托盘/签名/更新，Host 插件树 + Client 插件树」，`contextIsolation` 开启、IPC 通道白名单按窗口分级（设置/插件管理放独立高权限窗口，对应 Tauri capability 的思路）；若不自嵌，走 ACP over stdio 拉起外部 agent（OpenHands 模式）。验收：渲染进程被攻破后无法直连 shell 与凭据（用注入脚本验证）；进程崩溃不丢会话（从事件日志恢复）。责任面：客户端 + 运行时。

P1-3 协议边界固定为三层。锚点：原报告第八章与 DSH 的 ACP/MCP/Typert 分工、ACP 规范原句【已证实】。目标：对外 ACP、工具层 MCP、内部自有 RPC，三者不混用、不自研 Agent 协议。做法：实现 ACP Server（`initialize`/`session/new|load`/`session/prompt`/`session/update`/`session/cancel`）供 IDE 与外部客户端驱动；MCP 只做 Client，serverName 用用户配置的稳定本地标识、不使用远端自报名（抄 DSH mcp-client）；内部 RPC 由生成器从显式标注导出，未标注方法不可跨进程调用（抄 `docs/api-gateway.md`）。验收：用 OpenHands Agent Canvas 或任一 ACP 客户端能驱动 Marguerite 完成一轮含权限请求的会话；未标注方法跨进程调用被拒。责任面：运行时 + 平台。

P1-4 会话与配置分层持久化。锚点：DSH 会话头 + `agent-preset/selected` + 恢复按历史组合重建；Marguerite「7 层记忆」缺事件源支撑【合理怀疑，基于诊断报告对记忆层的描述】。目标：会话可恢复、可分叉、可回放，配置按「渠道/工作区/用户/会话」四级覆盖且显示来源。做法：事件追加日志为事实源，索引与向量库为可重建缓存；每次请求记录 `{preset/能力集, effectivePolicy, modelRoute, toolSchemaVersion}`；切换能力集只在空白会话允许，运行中返回锁定并给出解释文案。验收：杀进程后恢复，能力集、策略、工作区三者与退出前一致；分叉会话不污染父会话。责任面：运行时 + 客户端。

P1-5 可观测与计量双口径。锚点：ZZ router 的 per-request/per-turn 双分母（原报告第五章）、DSH 的 `diag` 环形缓冲与 tokenMeter 在 Host 平面【已证实】。目标：自动决策（路由、降级、压缩、拦截、升级审批）可回溯，计量与账单同源。做法：最近 50 条自动决策环形缓冲带原因与证据 id；计数同时给 per-request 与 per-turn 分母；token/费用账本与 UI 显示同一数据源，官网「约 400 亿 token」类估算（`data_claims.csv` C04）改为「仅展示本机可审计账本」。验收：随机重放一轮会话，决策序列与账本可逐条复算；断网时计量不丢、联网后不重复计。责任面：平台 + 客户端。

P1-6 技能体系改为分级优先级 + 按需加载。锚点：OpenClaw 七级优先级与插件随包最低、DSH catalog 常驻正文按需【已证实】。目标：用户技能永远能压过插件技能，跨工作区不串技能。做法：`工作区 > 用户 > 内置 > 插件随包`，同名覆盖有提示；`SKILL.md` frontmatter 对齐 `name`/`description` + `user-invocable`/`disable-model-invocation`；安装前跑可配置的本地策略命令（等价 `security.installPolicy`）；路径 realpath containment；密钥只注入宿主进程、不进沙箱。验收：同名技能覆盖顺序用例全通过；符号链接越界被拒；沙箱进程环境里查不到 API key。责任面：运行时 + 安全。

### 90 天内完成

P2-1 插件运行时分能力与事务化激活。锚点：DSH Cordis 的「依赖就绪才激活、失败回滚、泄漏服务拒绝挂载」与 OpenClaw「核心不可被插件篡改」【已证实】。目标：声明型插件默认可装且跑在受限进程/VM，原生型插件等同管理员权限并显著警示；激活失败不留半装状态。做法：DI 容器实现 scope/isolate、effect/disposer、启动审计（imports、缺失服务、全局泄漏）；插件只能注册到自己的 scope，禁止向 root 发布；坏插件在列表可见并带原因，不影响已运行会话；动态脚本在独立进程 VM 执行（抄 DSH 否决 `node:vm` 同进程的理由：同步死旋杀不掉）。验收：故障注入 10 类（依赖缺失、导入失败、激活抛错、disposer 抛错、超时）均回滚且 UI 状态正确。责任面：运行时 + 平台。

P2-2 自建签名市场与索引生成器。锚点：OpenClaw ClawHub 单一来源 + verify 信封；DSH `apps/plugin-market-generator` 的确定性索引与供应链校验【已证实】。目标：上架即合同，索引可重建、可审计、可下架。做法：生成器确定性输出、原子写、tarball 校 integrity 与大小上限、Git depth-1 无 checkout 禁 hooks、条目签名 + `engines.app` + 权限声明 + disposer 声明；不用 star 排序；下架吊销列表客户端每 24h 拉一次（离线 fail-closed 对已安装插件只告警）。验收：同输入两次生成字节一致；伪造索引被拒；下架插件在 24h 内停止自动更新。责任面：平台 + 安全。

P2-3 设计笔记与文档工程化门禁。锚点：DSH `.agents/notes` 与 `verify-md-links` / `doc-typecheck` / `verify-md-wrap` 门禁、随包发布但仓库相对链接会断（`apps/cli/README.md:57-61`）【已证实】。目标：每个非平凡设计决定有一份带 Status/Problem/Decision/Consequences/Alternatives 的笔记，且与代码同 CI。做法：仓库内 `.agents/notes/{archived,implemented}/`，CI 校验链接、代码块类型、行宽；最终用户文档单独切片随安装包发布，开发文档不进安装包；中英日多语一致性用同一键表。验收：CI 上三条文档门禁为必过；随机抽 5 个已上线特性都有对应笔记且状态为 implemented。责任面：文档 + 平台。

P2-4 官网声明与实现的能力—实现映射表。锚点：`data_claims.csv` C01–C10 全部为 Low/VLow（607 条 RPC、22 条 CLI 路由、0 端口、约 400 亿 token、500MB、签名链、85 秒/56BPM/16 道守卫、六件核心、五档与 MIT 边界、生态市场）【已证实为「无独立验证」】。目标：官网每一句可证伪的声明都挂到实现位置与可复跑验收，不能挂的降级或删除。做法：建 `capability-map.csv`（声明原文 → 代码/配置锚点 → 验收脚本 → 最近验证日期 → 证据等级），官网证据区只展示可复跑项；估算类数字标注「本机估算，非账本」；「0 个对外开放端口」改为「仅监听回环且需配对凭证」（因为 0 端口是错误抽象，见原诊断报告第三章）。验收：官网所有量化声明 100% 有映射行；每季度自动复跑并更新验证日期；无映射行的声明上线前删除。责任面：文档 + 安全 + 平台。

P2-5 执行后端档位化与 UI 明示。锚点：OpenHands 切到 Docker 运行时会监听 `0.0.0.0` 且不再内嵌 session key；Codex Windows 三档隔离强度不等价【已证实，官方文档】。目标：换后端即换安全档位，必须在 UI 明示并二次确认。做法：后端卡片写清「进程内受限 / OS 沙箱 / 容器 / 远程 VM」各自隔离强度与网络暴露；切到会放宽监听的档位弹确认并把档位写进会话头；远程后端强制 token + TLS。验收：切换后端前后 `doctor` 输出的监听地址与档位与 UI 一致；未确认不切换。责任面：客户端 + 运行时。

### 可延后

P3-1 是否引入 Tauri 重写壳：仅在确定「不自嵌 Node/Python harness、只做 ACP 客户端」时启动评估，否则 Electron + 严 IPC 已够，重写不产生安全收益（判断，依据第九章 Tauri 案例的「按窗口而非按来源」限制）。P3-2 Client 端插件化与声明式 UI（A2UI 式），先只做开发者设置页下发 JS，主对话区用声明式描述。P3-3 工作流/自动化画布：只放声明式节点，代码节点默认禁用；断点续跑与总超时自研（DSH 明确 deferred）。P3-4 多租户与团队共享、云端后端：等 P0/P1 的单机安全模型稳定后再做，且云端不得成为唯一控制面（原报告「明确别抄」第一条）。P3-5 游戏/作品/三维墙等 UGC 与股票研究 MCP 的合规审核体系：属独立产品线，需单独评估，不与 Agent 运行时混在一个进程权限域。

### 排期与依赖

P0 四项互不依赖、可并行，但 P0-1 是 P0-2 的前置（工具授权句柄要先有）；P1-2 依赖 P0-1 的凭证模型；P1-3 决定 P1-4 的会话头结构，应先定协议再写持久化；P2-1 依赖 P1-2 的进程边界；P2-4 依赖 P1-5 的账本同源。若只能做三件事：P0-1、P0-3、P1-1。这三件分别消掉「本机任意进程可驱动 Agent」「升级毁用户数据」「用户看不懂自己给了什么权限」三类最高频、最难事后补救的问题。

## 5. 跨学科补充启示

本章只写相对原报告第十一章的新增角度，不重复已有论述。

软件供应链：本轮最硬的一条新证据是 DSH market-generator 自述「Index content is what the packages claim about themselves」与「stars are not a trust or quality signal」（README:64,76）。这意味着市场索引不是信任根，只是「声明的编译产物」，信任根必须是签名 + 审核 + 吊销链。对 Marguerite 的直接推论：索引生成器与签名服务必须分离职责，生成器可被任何人复现，签名只由发布流水线持有；否则「可复现」与「可信」会互相污染。另一条是 pnpm `allowBuilds` 的 deny-by-default 与「已拒绝项不可被运行时覆盖」（`plugin-manager/README.md:74`）：安装期决策必须持久化且不可被后续对话提权，这是供应链里最容易被「智能体自己装依赖」绕过的环节。

权限工程：OpenClaw 的 `openclaw policy` 能「检查并测试工具策略」，DSH 把生效策略写进模型历史与会话日志，Codex 把 sandbox 与 approval 拆成两轴——三者合起来给出一条原则：权限系统必须可查询、可回放、可单测，否则它只是 if 语句。对桌面端尤其关键，因为没有服务器端审计日志，用户唯一的审计面就是 UI。推论：Marguerite 的权限裁决器应是纯函数（输入：工具调用、会话策略、工作区策略、审批记录；输出：allow/ask/deny + 命中规则 id），UI 与运行时调用同一个函数，杜绝「界面显示允许、实际拒绝」。

HCI：DSH 的 preset 切换「只允许空白会话，运行中返回 `agent-preset-locked`」是一条被代码强制的诚实交互——它不假装能热切。对照很多产品在运行中改模型/工具后界面已变、实际未变。对 Marguerite 的启示是：不确定或不可用的操作应该在 UI 上禁用并说明原因，而不是允许后静默失败；「有效权限」面板与「本次生效策略」属于同一类渐进式披露，默认折叠、点击展开到规则级。另一条是 OpenCode 配对链接 5 分钟过期、改密码登出全部会话：安全动作同时是更好的体验（不用手抄端口和 token）。

双边市场治理：OpenClaw 用单一注册表 + verify 信封 + workshop 归档，把「上架—验证—下架—恢复」做成平台责任；DSH 把索引做成可自建的编译产物，把责任交给索引发布者。Marguerite 若两者都要（既有官方市场又允许企业自建索引），必须明确「官方索引签名」与「第三方索引仅告警」两种信任级别在 UI 上用不同标识，否则用户会把自建索引当官方背书。另需规定插件作者的责任边界：声明的权限即合同，实际调用超出声明即自动下架并吊销（需运行时做 capability 计量，属 P2-1 的副产品）。

协议标准化：ACP 标准化了会话与权限请求，MCP 标准化了工具与资源，但两者都没标准化「插件」「记忆」「多 Agent 编排」「生效策略回传」。DSH 用 Typert 生成式契约补内部，OpenClaw 用 Compatible bundle 做外部适配，方向一致：标准管边界、私有管效率。对 Marguerite 的判断是：对外实现 ACP（拿到生态接入），对内自有 RPC（保留迭代速度），但「生效策略」建议作为 ACP 扩展字段提案的候选，因为它是桌面端审批 UI 的必需输入，长期靠私有字段会阻碍多 harness 切换。

文档工程：DSH 设计笔记里最有价值的不是架构图，而是「一个测试必须能失败」的自我约束（preset 笔记:45：第一版断言文件未改无法捕获 bug，因为 Loader 只在判定配置变化时才写；于是改成种一个会 self-dispose 的行，且放在临时根而非 `fixtures/`，否则跑测试本身会破坏提交进仓库的 fixture）。这是文档与测试同源的范式：笔记记录失效模式，测试固化失效模式，CI 守护两者。Marguerite 的「16 道架构守卫」（官网声明，无守卫清单，`data_claims.csv` C07）应改为「守卫清单随仓库发布、每条守卫对应一条设计笔记与一次故意破坏的验证」，否则数字只是装饰。

## 6. 新增与修正结论清单

表2：本轮相对原报告的新增、细化与修正项

| 编号 | 类型 | 结论 | 证据锚点 |
|---|---|---|---|
| N1 | 新增 | 本地 Agent 收敛为「常驻 Host + 可换 Client + 每会话能力组合」，隔离层次是选择而非对错 | DSH 设计笔记:20-23；OpenHands 产品页；ACP overview |
| N2 | 新增 | 控制面安全的行业基线是「回环 + 强制凭证 + 配错即失败」，Marguerite 缺凭证一项 | OpenCode web 文档；Jan api-server；DSH webserver README:39 |
| N3 | 新增 | 插件分「声明型/原生型」两级，原生型等同管理员权限，必须显著警示 | DSH plugin-manager README:31；OpenClaw plugins 页 in-process 原句 |
| N4 | 新增 | 所有权标记 + 备份再覆盖 + 同步后校验，是升级不毁数据的充分最小实现 | Bl lib/preset-sync.js:65-111 与测试:65-67 |
| N5 | 新增 | 生效策略必须可查询、可回放、可单测，并作为会话事实落盘 | DSH sandbox-policy 源码:8-16；Codex config 文档；OpenClaw policy 命令 |
| N6 | 新增 | 市场索引是「声明的编译产物」，不是信任根；star 不可作质量信号 | DSH market-generator README:64,76 |
| N7 | 新增 | 技能冲突用「同层优先级 + 跨层 scope」双机制，插件随包永远最低 | OpenClaw skills 页优先级表；DSH preset agent.cordis.yml:76-87 |
| M1 | 修正 | OpenClaw 插件管理「无需重启」改为「默认 hybrid reload 免重启，插件可声明 restart policy 强制重启」 | docs.openclaw.ai/plugins 原句 |
| M2 | 修正 | DSH preset 明确为组合边界、非安全边界，YAML 与插件均可执行宿主代码 | agent-preset-registry README:101 |
| M3 | 修正 | 底座建议由「优先评估 Tauri」改为三选一条件判断（自嵌→Electron 严 IPC；驱外部→ACP stdio；纯壳→Tauri capability） | Tauri capability 文档；DSH webserver:12；OpenHands docker-execution |
| M4 | 修正 | 官网「0 个对外开放端口」应改为「仅监听回环且需配对凭证」，0 端口是错误抽象 | data_claims.csv C03；原诊断报告第三章 |
| M5 | 收紧 | 原报告「插件仍在宿主进程内执行」由二手升级为一手确证，并补上「installed Host code executes in-process outside the workspace sandbox」 | plugin-manager README:31 |
| U1 | 未核 | OpenClaw 对用户改写插件文件的升级合并策略、其仓库源码、star 确定值均未获取 | 官方文档未描述；clone 失败；二手 100k–385k 冲突 |

## 7. 证据与出处总清单

一级（一手源码/设计笔记，本轮逐文件读取，路径相对 `deepseek-ai/deepseek-harness` HEAD bb6cdc3）：

- `apps/cli/README.md:5,11-21,36-51`：唯一启动器、profile 五层覆盖、`dsh plugin` 转发 pnpm、`--dump-config`、保留禁用选择、`engines.dsh` 校验。
- `packages/host/webserver/README.md:12,35-45`：只接受具体本地字面量、通配加载期拒绝、Electron 走 `file://`+IPC、TLS 失败不回退 HTTP。
- `packages/preset/agent-preset-registry/README.md:46,56-64,101`：registry 不扫目录、版本保留与审计、`agent-preset-locked`、preset 非安全沙箱。
- `packages/preset/agent-preset-registry/src/composition-inventory.ts:21-66`：组合行与 `AgentPresetInspection`（模块引用、泄漏服务）。
- `packages/bundle/base/cordis.patch.yml:1-13,55-58`：整 config 替换语义、远程访问插件为 Gateway 必需。
- `packages/bundle/web-app/cordis.patch.yml:1-13,124-126`：patch 叠加顺序、plugin-inventory 只读投影。
- `packages/bundle/web-app/presets/standard.patch.yml:21-43,86-136`：平台条件禁用 bash/pwsh、delegation 组、plugin-manager 工具默认态。
- `packages/sandbox/README.md:12,27-33`；`packages/sandbox/sandbox-policy/src/index.ts:8-16,63-78`：三档、四包分工、生效策略入史。
- `packages/extensions/cordis-host-runner/README.md:12,35-40`：`node:vm` realm、动态定义重启即失、`vmTimeoutMs`。
- `packages/boot/plugin-manager/README.md:31,74,83`：宿主插件在沙箱外进程内执行、`allowBuilds`/`pendingBuilds`/`approvedBuilds`、授权下次组合生效。
- `apps/plugin-market-generator/README.md:46-76`：收录条件、tag 规则、integrity 与 64MiB 限制、Git depth-1、索引即声明。
- `.agents/notes/archived/architecture/2026-08-03-per-session-agent-presets.md:20-29,35,41,49,55,57,65-67`：双平面、3ms/600KB、锁定语义、只读 preset 文件、权限即能力。
- `.agents/notes/archived/architecture/2026-06-30-bash-stdin-env-trusted-plugin-api.md:10-26`：hooks 契约与 env 清洗顺序。
- `.agents/notes/archived/architecture/2026-08-11-plugin-settings-tabs.md:16-36`：slot 注入与按需挂载。
- `BruceLanLan/dsh-tier-router`：`lib/preset-sync.js:65-111`、`lib/index.js:15-21,60-70,108-114`、`cordis.patch.yml:1-9`、`agent-presets/tiered/agent.cordis.yml:76-87`、`package.json:31-47`、`tests/preset-sync.test.mjs:65-67,90,110-111`。
- `ZhangZhangCo/dsh-tier-router`：`index.js:45-49`（`ctx.llm.registerAdapter`）、`lib/router.js:12`（`prepareCall().stream`）、路由健康与双分母计数。

二级（官方文档级，源码未获取）：

- [OpenClaw 插件文档](https://docs.openclaw.ai/plugins)：两类格式、ClawHub 无 npm 回退、`plugins.entries.<id>.config`、hybrid reload、provenance 不阻塞、allow/deny。
- [OpenClaw 安全文档](https://docs.openclaw.ai/security)：loopback、pairing、one trust boundary per gateway、权限清单、`openclaw security` / `openclaw policy`。
- [OpenClaw 技能文档](https://docs.openclaw.ai/tools/skills)：七级优先级、frontmatter 字段、插件技能最低、realpath、`security.installPolicy`、密钥只进宿主。
- [OpenClaw 发布博客](https://openclaw.ai/blog/introducing-openclaw)：命名沿革、34 个安全提交、prompt injection 未解。
- [OpenClaw 仓库](https://github.com/openclaw/openclaw)：主链接，本环境未取得源码。
- [OpenCode Web 文档](https://opencode.ai/docs/web?reader=1)：同 server 服务 TUI/Web、默认 localhost、端口 49374/28894、配对码 5 分钟、Basic auth。
- [Codex 配置基础](https://developers.openai.ac.cn/codex/local-config)：`approval_policy`、`sandbox_mode`、`[permissions.]`、`requirements.toml`。
- [Codex Windows 沙盒](https://developers.openai.ac.cn/codex/windows)：MXC/elevated/unelevated 与低权账户+防火墙。
- [Claude Code hooks 指南](https://docs.claude.com/zh-TW/docs/claude-code/hooks-guide)：PermissionRequest 代答与 updatedInput、FileChanged matcher。
- [Claude Code 扩展概览](https://code.claude.com/docs/zh-CN/features-overview)：CLAUDE.md 与 Skills 分工。
- [OpenHands Agent Canvas](https://openhands.dev/product/agent-canvas)、[Docker 后端](https://docs.openhands.dev/openhands/usage/agent-canvas/backend-setup/docker)、[每会话 Docker](https://docs.openhands.dev/openhands/usage/agent-canvas/backend-setup/docker-execution)：ACP 拉起 CLI、后端切换、0.0.0.0 与 key 不内嵌。
- [Jan 本地 API 服务器](https://jan.net.cn/docs/desktop/api-server)：127.0.0.1:1337 + 强制 API Key。
- [Open WebUI 服务端工具调用](https://docs.openwebui.cn/reference/server-side-tool-calling)：`tool_ids`/`terminal_id`、以调用者权限执行、legacy 一轮限制。
- [Tauri capabilities](https://v2.tauri.org.cn/reference/acl/capability)：不匹配即无 IPC、按窗口授权。
- [ACP overview](https://agentclientprotocol.cn/protocol/overview)：JSON-RPC 2.0 方法集、Agent 作为子进程。
- LangGraph / n8n：本轮为官方能力概述级理解，未逐页抓取原文细目，具体配置项标【未核】，落地前需按官方最新文档复核。

三级（既有报告与本项目材料）：《开源桌面Agent生态深调研与Marguerite启示报告》（716 行，第三/四/五/八/十一/十二章）、《Marguerite逐文件证据诊断与跨学科竞品研究报告》（R1/R3/R4、第三至五章）、《Marguerite项目内部诊断与生产就绪评估》（第二章声明核验、第五章盲区）、`data_claims.csv`（C01–C10）、`data_eval_v017.csv`（本轮不涉模型话题，未使用）。链接清单已由 72 行增至 94 行，新增 22 行备注均标「本轮补充」，原 72 行未改动。

## 8. 未核事项与补救动作

表3：未核事项、影响与补救

| 未核事项 | 影响 | 补救动作 |
|---|---|---|
| D:\Downloads\ 下全部 md 文件 | 用户本地实现细节、踩坑、自测无法并入，第四章基线未校准 | 按第 0 章四步增量并入，冲突以实机记录优先 |
| OpenClaw 仓库源码（三次 clone 失败） | 只能到官方文档级，不能下代码级判断（如 reload 具体实现、会话库 schema） | 换网络/镜像取源码后，重点核 hybrid reload 与 trust 标记落盘方式 |
| OpenClaw star 确定值 | 二手 100k–385k 冲突 | 不引用；如需引用以 GitHub API 实时取并标日期 |
| OpenClaw 对用户改写插件文件的升级合并策略 | B9 对比中 OpenClaw 侧只能写「官方文档未描述」 | 取源码查插件目录写入与 update 路径，或官方 issue 核实 |
| Marguerite 当前源码（本环境未获得） | P0/P1 的现状锚点沿用诊断报告记录，可能已部分修复 | 补传仓库或关键文件后逐项复验 R1/R3 与 C03/C06 |
| 官网 C01–C10 独立验证（RPC 脚本输出、doctor JSON、Release 目录与签名、守卫清单、档位协议） | 官网证据区可信度，P2-4 映射表缺行 | 发版流水线产出可复跑验收产物并归档，映射表自动更新验证日期 |
| LangGraph/n8n 具体版本配置项 | 案例 8 只能给机制级描述 | 落地前按官方当前文档逐项核对 checkpointer 与 runner 隔离语义 |
| `allowBuilds` 在 DSH 中的默认态 | 本报告称 deny-by-default，依据 pnpm 拦截与 `pendingBuilds` 流程，未逐行读 workspace 配置 | 读 `pnpm-workspace.yaml:32-68` 与 plugin-manager 实现确认默认键集合 |
| DSH 本地安装实机行为（端口、HMR、preset 成本） | 性能数字为上游设计笔记实测，非本机复现 | 在目标平台（含 Windows）跑一遍 `dsh web` 与 preset 挂载，记录实际值 |

证据纪律说明：本报告所有「已证实」均给出本地路径行号或官方原句；「合理怀疑/推断」均先给触发证据再给推断并标未确证；「未核/未获取到」只陈述缺口不下判断。凡涉及规模、star、issue 编号、许可的细节，未取得一手依据的一律未写具体数值。按比例原则，P0 四项属致命缺陷（可在用户不知情下导致本机任意代码执行或数据丢失），P1 属高影响可恢复问题，P2/P3 属工程债与体验问题，不应与 P0 同列排队。

## 引用来源

[1] https://docs.openclaw.ai/plugins
> All package names, including `@openclaw/*`, and versioned or tagged specs install through ClawHub, with no automatic npm fallback.

[2] https://docs.openclaw.ai/plugins
> With the default hybrid reload mode, ordinary plugin config edits also apply automatically. By default, the Gateway replaces the affected plugin instance; a plugin's explicit restart policy can still require a Gateway restart.

[3] https://docs.openclaw.ai/plugins
> Provenance warnings and `plugins inspect` still report unverified sources; they do not block plugin-scoped storage or queues.

[4] https://docs.openclaw.ai/security
> On a regular host install the Gateway binds to loopback; most chat channels answer an unknown DM sender with a pairing code instead of processing the message; and group access is allowlisted, usually behind a mention gate.

[5] https://docs.openclaw.ai/security
> `openclaw policy` - Inspect and test the tool policy the guidance above configures.

[6] https://docs.openclaw.ai/tools/skills
> Plugin skill directories merge at the same low-precedence level as `skills.load.extraDirs`, so a same-named bundled, managed, agent, or workspace skill overrides them.

[7] https://docs.openclaw.ai/tools/skills
> `skills.entries.*.env` and `skills.entries.*.apiKey` inject secrets into the **host** process for that agent turn only — not into the sandbox.

[8] https://openclaw.ai/blog/introducing-openclaw
> prompt injection 仍是行业未解问题（官方博客自述，34 个安全提交）

[9] https://github.com/openclaw/openclaw
> 仓库主链接；本环境未取得源码，仅作官方文档级引用

[10] https://opencode.ai/docs/web?reader=1
> OpenCode ships with a web UI that is served from the same server that powers the TUI. It's available by default and password-protected.

[11] https://opencode.ai/docs/web?reader=1
> By default the server listens only on localhost.

[12] https://developers.openai.ac.cn/codex/local-config
> sandbox_mode = "workspace-write" … 内置配置文件包括 :read-only、:workspace 和 :danger-full-access。

[13] https://developers.openai.ac.cn/codex/windows
> elevated 是首选的原生 Windows 沙盒。它使用专用的低权限沙盒用户、文件系统权限边界、防火墙规则以及沙盒内运行命令所需的本地策略更改。

[14] https://docs.claude.com/zh-TW/docs/claude-code/hooks-guide
> Claude Code 會在即將向您請求權限時執行 PermissionRequest hook,如果您的 hook 傳回 "behavior": "allow",Claude Code 便會代您回應該請求。

[15] https://code.claude.com/docs/zh-CN/features-overview
> CLAUDE.md 保存始终开启的规则;skills 保存按需加载的参考材料

[16] https://openhands.dev/product/agent-canvas
> Previously: a new container per conversation. Now: a single agent-server on your laptop, or anywhere you run agents. Docker is supported, but optional.

[17] https://docs.openhands.dev/openhands/usage/agent-canvas/backend-setup/docker-execution
> the launcher then listens on all network interfaces (0.0.0.0) so conversation containers can reach services on the host, and it no longer embeds the session API key in the page.

[18] https://docs.openhands.dev/openhands/usage/agent-canvas/backend-setup/docker
> The agent server can execute arbitrary shell commands inside the container.

[19] https://jan.net.cn/docs/desktop/api-server
> 127.0.0.1 (默认): 服务器只能从您自己的计算机访问。这是个人使用的最安全选项。

[20] https://docs.openwebui.cn/reference/server-side-tool-calling
> Open WebUI 询问任务模型该调用哪些工具,使用您的权限在服务端执行它们,将结果作为上下文注入提示词中,然后运行真正的补全。

[21] https://v2.tauri.org.cn/reference/acl/capability
> If a webview or its window matches no capability, it will be completely unable to access the IPC layer.

[22] https://agentclientprotocol.cn/protocol/overview
> Agent 是利用生成式 AI 自主修改代码的程序。它们通常作为 Client 的子进程运行。

[23] https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/preset/agent-preset-registry/README.md
> Presets are not security sandboxes: YAML and plugins can execute Host code.

[24] https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/boot/plugin-manager/README.md
> Profile changes persist across sessions, and installed Host code executes in-process outside the workspace sandbox.

[25] https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/host/webserver/README.md
> An unspecified address — including the IPv4-mapped forms Linux reads as IPv4 any — is rejected at load instead of opening the port on every interface at once.

[26] https://github.com/deepseek-ai/deepseek-harness/blob/master/apps/plugin-market-generator/README.md
> Index content is what the packages claim about themselves. Review the list you publish: a listed repository can use any package name.

[27] https://github.com/deepseek-ai/deepseek-harness/blob/master/.agents/notes/archived/architecture/2026-08-03-per-session-agent-presets.md
> Mounting is per-session by default. Measured cost for a twelve-row composition is ~3ms and ~600KB per session

[28] https://github.com/BruceLanLan/dsh-tier-router/blob/main/lib/preset-sync.js
> Ownership model: a target directory carrying the managed marker belongs to the package and may be replaced in place. A divergent target WITHOUT the marker is treated as user-owned

[29] https://github.com/ZhangZhangCo/dsh-tier-router/blob/main/index.js
> ctx.llm.registerAdapter([PROVIDER], router)

[30] /data/workspace/dr:20261213-marguerite/Marguerite逐文件证据诊断与跨学科竞品研究报告.md
> `webchat.py` 用 `ThreadingHTTPServer` 绑定 `127.0.0.1:8765`，POST `/api/chat` 直接把消息喂给 Agent，代码里没有 token、没有 Origin/Host 校验、没有 CSRF 防护（`webchat.py:205-274`）

[31] /data/workspace/survey/survey_evidence_index.md
> HEAD: bb6cdc38265d7e445b9ae6e18ff025cc918a9b87 2026-12-12 Merge pull request #10360 from deepseek-harness/worktree-release-dsh-0.3.0-rc.1
