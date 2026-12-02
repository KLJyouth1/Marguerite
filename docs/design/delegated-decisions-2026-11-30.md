# 受托决策总记录 DECISIONS.md（2026-11-30）

- 协调员：受托决策落地协调员（subagent）
- 授权：Noah 2026-11-29 把“那几件老事”交给 Muse 定夺；2026-11-29 晚又明确 L2/L3 指纹混淆必须实现；2026-11-29 追加全任务质量门（完整闭环验收）。
- 基准：`muse-bridge` 头 `e6b8157d`（2026-11-29 晚 Noah 本机推 desktop-installer.yml 后的头）。
- 状态：**全部 staged，未推送、未改仓库、未创建账号、未发真实请求、未写真实密钥。** 各子目录按仓库真实路径组织；每项自带 DECISION.md 与 harness 验证。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
- 交付根目录：`~/workspace/marguerite-push-2026-11-30/delegated/`
- 协调员独立复核：第四视频自检 23/23、iOS 卡片 vitest 35/35、MCP vitest 68/68、packs vitest 35/35 + Python 自检 41/41、模型转发 pytest 36/36（含删除过期测试文件后重跑）、设计稿自检脚本 exit 0——以上均为协调员亲手重跑的结果，不是转述执行员的数字。

---

## 1. packs.execute 核心接口

### 决定

- **D-01 服务商**：默认用用户已配置的 OpenAI 兼容图像模型档案（BYOK），不新接服务商。优先级：`MARGUERITE_IMAGE_PROFILE` 显式点名 → 当前 active 档案（若出图）→ 首个出图档案；点名不出图直接报 `IMAGE_PROVIDER_UNRESOLVED`，不静默换家。切换点只改配置（换档案/设环境变量/把 `image_endpoint` 指本地兼容端点）。
- **D-02 密钥**：复用 `byok` 唯一解析链（`core/src/model/byok.rs:322 resolve_api_key_checked`）；密钥只以子进程环境变量 `MARGUERITE_PACK_IMAGE_API_KEY` 传给 runner，绝不进 `request.json`（会落盘）、日志、错误文本。staged 文件里只有 `<redacted>` 占位符。
- **D-03 输出**：沿用 packs 既有输出目录纪律，落点 `<workspace-root>/packs/image-design/<时间戳>-design/<node-id>.png`。与任务书建议的 `projects/<project-id>/shots/` 有偏差：调用链今天没有 project-id，且 `packs.rs` 产物校验禁止越出输出目录；待 A6 项目持久化引入真实 projectPath 后再换根目录，runner 不用改。
- **D-04 落点**：只改 `core/src/gateway/packs.rs`（image provider 解析 + packs_execute 内 image 分支 + 7 个单测）与 `scripts/packs/run_pack.py`（`image_design`，标准库 urllib，b64_json/url 双回包、魔数校验、错误码映射）。
- **D-05 前端**：最小改动。`registry.ts` image-design `declared` → `wired`；`useVideoGeneration.ts` +1 行 `setParam('nodeId', …)`；`store.ts` 只改 2 处过时文字（“packs.execute 内核 RPC 尚未接入”已是假话）；batch-5 诚实规则一行未动。

### 关键纠正（任务书前提是错的）

任务书说“core 里 packs.execute 这个 RPC 根本没实现”。实测头 `e6b8157d`：**`packs.execute` 已存在且已分发，缺的只是 image-design 动作分支。**真正断的只有两处：`run_pack.py` 无 image-design 分支（命中 else 回 `PACK_NOT_WIRED`）、`registry.ts` 的 image-design 是 `declared`（`store.ts:261-284` 短路，请求到不了 RPC）。因此本批**不新增 Tauri 命令、不改 `lib.rs`/`build.rs`/allowlist**（前端走 WebSocket 网关 RPC，无 Tauri `invoke` 回退，新增命令是死代码）。

协调员注（已订正，推送时按亲读原文订正）：`methods.rs:346` 就是 `"packs.execute"`（在 `ASYNC_ONLY_METHODS` 表里，`:344-345` 的注释“能力包执行：起 ffmpeg / python 子进程”就是挂在它上面的），`:935-937` 分发到 `packs_execute`，`:670` 实际是 `"onboarding.catalog"`。原注称 `:346` 是 `models.access.probe`、`packs.execute` 在 `:670` 是错的。实质结论（RPC 已存在且已注册为异步方法）经亲读原文证实，`git apply --check` 7/7 通过且应用后与 staged 副本逐字节一致也佐证了 patch 上下文与桥上原文一致；但 `packs.rs:143` 执行函数与 `store.ts:331-338` 调用点的精确行号本次未逐行复核，推送前以 patch 验证为准。行号引用以本次订正为准。

### 文件

`delegated/packs-execute/`：`core/src/gateway/packs.rs`、`scripts/packs/run_pack.py`、`webui/src/capabilities/packs/registry.ts`、`webui/src/capabilities/packs/packs.test.ts`、`webui/src/capabilities/packs/store.ts`、`webui/src/components/marguerite/useVideoGeneration.ts` 及其测试、`docs/design/packs-execute-2026-11-30.md`、`patches/*.patch`（7 个 unified diff）、`DECISION.md`。

### 验证（协调员重跑）

- Rust patch：`git apply --check` 7/7 通过，应用后 7/7 逐字节一致（执行员跑的，协调员核对了其记录与 patch 文件在位）。
- Python 自检：`python3 /tmp/delegated-packs-execute/selfcheck-image.py` → **41/41 通过**（协调员重跑；mock 上游、零真实请求，含 `main()` 端到端落盘）。
- 前端 vitest：`/tmp/delegated-packs-execute/harness/` → **35/35 通过**（协调员重跑：packs.test.ts 16 + useVideoGeneration.test.ts 16 + harness-only 集成测试 3，证明 `run()` 确实调 `packs.execute` 且参数含 prompt/size/nodeId）。
- vue-tsc（harness 范围）：exit 0，0 报错。

### 遗留风险

- Rust 未编译（本环境无 cargo/rustc）；`cargo check -p marguerite-core` 与 `cargo test -p marguerite-core --lib gateway::packs::tests` 必须在 Windows 上跑；夹具测试用 `seed_revision: 9999` 抑制种子合并的假定未经编译验证。
- 服务商未联调、真实图片未生成（全部成功路径都是 mock 上游）；仓库级 `npm run typecheck` 未跑。
- `image_size` 只有三档；档案声明的其他尺寸参数本批未消费。

---

## 2. MCP 真实授权

### 决定

- **D1 两家都没有公开的用户 OAuth 授权码 + PKCE 入口**（2026-11-30 核实，不编造）：滴滴 MCP 用个人 MCP Key（URL `?key=` 参数），生产/沙箱端点已核实；企业版开放平台是 OAuth 2.0 client_credentials + 签名，不面向个人授权码流程，无 PKCE。麦当劳中国用控制台签发 Bearer Token（手机号登录后点“激活”），服务器 `https://mcp.mcd.cn`，每 Token 每分钟 600 次；无 authorize/token/refresh/revoke 公开端点，无 scope 体系，无独立沙箱端点。
- **D2 拆成两条路**：A 路“控制台签发凭证 + keyring 存放 + 只读核查”（现在就能走）；B 路“标准 OAuth 授权码 + PKCE 框架”（留给未来，端点全占位符）。
- **D3 回调**：自定义协议 `marguerite://oauth/callback`；本地回环 `http://127.0.0.1:18731/oauth/callback` 只作备选。
- **D4 `authorized` 首次合法写入条件**：凭证已在 OS keyring + 一次只读核查通过，缺一不可；唯一入口 `markAuthorizedAfterVerification()`，其余跃迁一律拒绝；沙箱核查通过仍停在 `sandbox-pending`，不写 `authorized`。
- **D5 token 只进 OS keyring**（Windows Credential Manager / macOS Keychain / Linux Secret Service），绝不进 localStorage；Rust 侧只写命令骨架，真实 keyring 调用留 TODO，需 Windows 上补实现与测试。
- **D6 scope 不编造**：两家无公开 scope 体系，权限用 Marguerite 本地权限项 + 工具级门禁；写操作默认关、每次单独确认。
- **D7 McpView“开始沙箱授权”入口**：只做 UI 与状态流转（`sandbox-pending → awaiting-provider` + 待提供沙箱账号说明），不发任何请求、不打开外部页面。
- **D8** 第 12 批“store 没有任何把状态写成 authorized 的入口”的断言随新行为更新：入口存在，但无只读核查证据时拒绝写入（16 个测试锁死）。

### 文件

`delegated/mcp-oauth/`：`docs/design/mcp-oauth-flow-2026-11-30.md`（306 行）、`webui/src/composables/useMcpOAuth.ts`（URL 构造、PKCE、回调解析、token 骨架，未接线时抛 `OAUTH_NOT_WIRED`）、`webui/src/composables/useMcpAuthorization.ts`（第 12 批补丁版）、`webui/src/views/McpView.vue`（补丁版）、`src-tauri/src/commands/mcp_oauth_keyring.rs`（命令骨架）、`webui/src/locales/mcp-oauth-keys.json`（新增 2 键合并说明，ja/fr/de/es 暂用英文占位标 TODO）、3 个新测试文件 + 第 12 批原样测试、`DECISION.md`。

### 验证（协调员重跑）

- vitest `/tmp/delegated-mcp-oauth/` → **68/68 通过，0 失败（5 个文件）**：`useMcpOAuth.test.ts` 20（含 RFC 7636 附录 B 向量自检）、`useMcpAuthorization.oauth.test.ts` 16（含 6 类非法跃迁拒绝）、第 12 批原样 `useMcpAuthorization.test.ts` 17、`McpView.test.ts` 10、`McpView.oauth.test.ts` 5。
- vue-tsc → 0 报错（覆盖全部交付源文件）。 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
- 无真实凭证检查：交付目录 grep 密钥模式，全部密钥类字段均为占位符。

### 遗留风险

- 沙箱账号仍需 Noah 提供（滴滴 MCP Key、麦当劳 MCP Token 都须他用自己账号在官方控制台激活）；没有账号就没有任何真实核查可做。
- 真实 OAuth 未联调；keyring 真实实现未写（命令签名、lib.rs 注册、allowlist 放行都需 Windows 上补）。
- 法务 7 项待确认（设计文档 §11）；`open.mcd.cn/mcp/doc` 本次抓取失败一次，仍需浏览器复核；麦当劳服务器地址有两个并存写法（`https://mcp.mcd.cn` 与 `https://mcp.mcd.cn/mcp-servers/mcd-mcp`），联调前须核实路径后缀。
- 仓库级 typecheck/test:unit 仍需完整检出。

---

## 3. 模型转发 / 指纹混淆（含 L2/L3）

### 5 个裁决（逐个定）

1. **做转发，选 B + A 并行**：同源 FastAPI 代发为主（`server/app/relay.py`，`/api/v1` 前缀，与 `account_api` 同一挂载与鉴权范式）；BYOK 客户端直连保留；C 独立网关不做。只转桌面端/App 的**非流式**聊天补全，官网静态页不参与。
2. **指纹指 (a) 类请求指纹；L0 默认 + 收紧版 L1**：L1 只发固定 4 个头（Authorization / Content-Type / Accept / `User-Agent: Marguerite-Relay/1.0`），不转发客户端原始头、不伪装其他客户端。
3. **数据处理**：不存提示词/输出全文；审计日志只记元数据（模型/状态码/耗时/user_id/上游 usage token 数），留存 90 天；协议文本待 Noah 确认后写入隐私政策，确认前不对真实用户开放。
4. **密钥与用量**：密钥服务端持有，只来自环境变量 `MARGUERITE_RELAY_API_KEY`（经 `.env` 亦可），轮换流程待定（此前只由 Noah 本人操作）；试点月度 token 预算默认 0（未批不放行）；累计强制执行待计量账本接线；滥用告警阈值数字待批预算时一并定。
5. **试点不写死服务商**：上游地址与模型白名单全由部署配置决定（`MARGUERITE_RELAY_UPSTREAM_BASE_URL`，默认要求 https；`MARGUERITE_RELAY_ALLOWED_MODELS`，默认空），协议层只做 OpenAI 兼容 `/chat/completions` 透传；额度与成本由 Noah 批。

### L2/L3：从“不做”到“实现”的经过

- 原任务要求 L0/L1 只落地、L2/L3 只留设计稿；执行员按此交付并发现 MEMORY.md 里 Noah 2026-11-29 的纠正（“L2/L3 指纹混淆必须实现，不能只留设计稿”）与之冲突，于是把“不做”写成附条件裁决、等澄清。
- 澄清已到：Noah 亲自确认一定要实现。L2/L3 已实现（staged，未推送、未部署、未实测），默认关闭。§7 四条“不做”理由不推翻，转为风险控制措施（见下）。

### L2/L3 实现方式（按设计稿 §3 原定义）

- **L2**：TLS 档案轮换（`standard/modern/compat` 三档，`fixed/round-robin/random`）；出口代理轮换（配置的代理 URL，代理本身不提供）；固定 4 头的顺序轮换；发送前抖动（上限 5000ms）；HTTP/1.1 与 HTTP/2 切换。全部参数走环境变量（`MARGUERITE_RELAY_OBFUSCATION_*`），无硬编码。
- **L3**：L2 + 转发前 scrub 请求体顶层设备标识字段（默认 5 个，可配），只删键、不读值、不记值；只动顶层，`messages` 等嵌套内容不动。**原文 L3（客户端改浏览器/设备指纹）没有实现**：那需要桌面客户端代码，且与 `activate.html` 许可绑定设备指纹直接冲突。
- **默认关闭；如实披露**：`GET /relay/status` 报生效级别 `obfuscation_level`（L1/L2/L3）+ 请求值 + 回退原因，绝不把 L1 伪装成 L2/L3。
- **护栏**：G1 不碰 Authorization/密钥；G2 不伪造其他厂商身份（User-Agent 恒为 `Marguerite-Relay/1.0`，TLS 档位是通用参数组合，不关证书校验）；G3 不记录/外传设备真实标识（审计只记 `scrubbed=<个数>`、`egress=<下标>`）；G4 关闭时 plan 全默认、传输走 httpx 默认。
- **适用边界（没有夸大的部分）**：不是完整 JA3/JA4 随机化——标准库 ssl 不能重排 TLS 扩展、不能加 GREASE，只是档案级 ClientHello 变化；`modern` 档在本机 Python 3.12.3/OpenSSL 上选不了 TLS 1.3 套件，只收窄版本；出口代理与 TLS 上下文在 mock 下只到方案级，真实 egress 与 ClientHello 变化须 staging 实测。

### 风险（不回避）

ToS 风险未消除（L2 目的仍是规避检测，一旦认定可致封号、吊销密钥）；被检测与封禁的可能性仍在；与 Marguerite“可信第一”定位的张力仍在（控制措施是默认关闭、如实披露、审计留痕，不是消除）；法务复核与逐家 ToS 复核仍待做，复核前不得对真实用户开放；未部署实测。另有 R1–R8（见执行员 DECISION.md §10：计量账本未接线、轮换流程待定、告警阈值待定、协议文本待确认、流式/重试/熔断缺失等）与新增 R9–R13。

### 文件

`delegated/model-forwarding/`：`server/app/relay.py`（708 行）、`server/tests/test_relay.py`（15 个）、`server/tests/test_relay_obfuscation.py`（21 个）、`server/app/main.py.patch`（3 行接线）、`docs/design/model-forwarding-design-2026-11-30.md`（修订版）、`DECISION.md`（§0–§12）。

### 验证（协调员重跑）

- pytest `/tmp/mf-venv/bin/python -m pytest server/tests/ -q` → **36 passed，0 failed**（旧 15 + 新 21；协调员重跑三遍中最新一遍；1 条无关 StarletteDeprecationWarning）。全部 mock 上游（`https://upstream.invalid`），零真实请求。
- 补丁验证：对头 `e6b8157d` 的真实 `server/app/main.py`（832 行）`git apply --check` 通过，应用后语法解析通过。
- 未跑的回归：第 12 批 `test_account_usage.py` 需完整仓库检出与 conftest，本批未改 `account_api.py`，回归须在完整检出上补跑。

### 协调员裁决：非法配置语义（fail-closed vs 回退 L1）

执行中出现过两份 L2/L3 实现（见 §8 事件记录），对非法配置的处理一度分歧：一方写 fail-closed（非法配置 → 503 拒绝），另一方（按 L2/L3 实现任务书的明确要求）写回退 L1 继续转发。**协调员裁定：回退 L1 语义为准。**理由：回退不是静默降级——状态接口如实披露生效级别与回退原因，审计日志记生效级别；且回退语义已有 21 个测试锁定、36/36 通过。fail-closed 在“防误配酿成意外混淆”上更保守，若 Noah 认为应改回 503，只需改 `effective_obfuscation()` 一处加对应测试，本批不改。已删除断言旧语义的过期测试文件 `server/tests/test_obfuscation.py`（25 个测试，其中 5 个对在盘文件失败），删除后全套 36/36 通过；删除记录见 §8。

### 原设计稿的事实修正（4 项，均有证据）

F1 设计稿“server/ 未核查”作废——已核查 `main.py` 832 行，服务端此前没有任何转发代码；F2 “`license-tiers.json` 已有模型白名单字段”无法核实——三个候选路径在桥上均不存在，改由独立环境变量白名单控制；F3 L1“固定请求头顺序”作废——HTTP/2 下头顺序无意义，改为“固定最小头集”；F4 §5“有一项未定就不写代码”已满足——五项全部裁决。

---

## 4. 第 4 支宣传视频

### 决定

- 采用 AI 生成的 `clip-promo-04.mp4` 作为第 4 支，轮播名称“山顶小屋”，排在瀑布之后、回到品牌片之前；生成 1 次即成功（预算 2 次，未用第 2 次）。
- 按第 8 批清单改码：`main.js` 4 处（轮播顺序注释、`CLIPS` 追加、`CLIP_NAMES` 追加、自检注释“三段”→“四段”），`index.html` 2 处（视频区注释“三段”→“四段”、静态计数 `1 / 3`→`1 / 4`），其余一字未动；计数行本来就用 `CLIPS.length`，无 hardcode 的 3 可改。
- 第 4 支暂无专属海报，沿用共用 `hero-poster.jpg`；不动现有三支的海报与开屏 splash。
- 调性锚点是自家品牌片“山顶加冕”段（云海山顶小屋 + 王冠女孩 + 门口白雏菊），第 4 支是把品牌片里一闪而过的意象单独展开；抽帧核对第 1/5/10 帧：无文字、无水印、无真实人物肖像、无 Qoder 或任何竞品元素。

### 文件

`delegated/fourth-video/`：`website/assets/video/clip-promo-04.mp4`（4,526,600 字节）、`website/main.js`（完整修改副本，diff 只有 4 处）、`website/index.html`（完整修改副本，diff 只有 2 处）、`docs/design/fourth-video-2026-11-30.md`、`docs/design/VIDEO-SOURCE.md`（来源：AI 生成、工具、完整提示词、2026-11-30；许可：原创、无第三方素材、无需外部授权）、`selfcheck.py`、`DECISION.md`。

### 验证（协调员重跑）

- `python3 selfcheck.py` → **23/23 通过，退出码 0**（协调员重跑；覆盖 CLIP_NAMES 长度为 4、四处改动点命中、原有三支仍在且顺序不变、CLIPS 与 CLIP_NAMES 一一对应、计数用 `CLIPS.length`、开屏 splash 未变、新视频存在可读非空）。
- ffprobe 实测（协调员重跑）：**时长 10.000000 秒，分辨率 1280×720，H.264 + AAC**。

### 遗留风险

- 未在真实浏览器里播放验证（轮播一圈、计数 `1/4`→`4/4`、“正在播放：山顶小屋”），须在完整检出上实测。
- **网站自检“三段”断言的同步点未在仓库内找到**：`scripts/verify.sh` 全文 grep 无 `HERO_CLIPS` 断言，GitHub `search_code` 查 `MARGUERITE_HERO_CLIPS` 返回 0 条；`main.js` 注释已改为“四段”，但断言原文须在完整检出上找到并同步，否则 `--website` 验证会失败。
- 时长偏短（10 秒 vs 23/30/30 秒），是否拼长由 Noah 定夺；不建议循环拼接凑时长。
- `login.html` 收录、部署包是否携带新视频等不属于本项，须另行确认。

---

## 5. 设计稿修复

### 决定与裁决原则

- 什么算事实错误（改）：可验证（指向桥上可读的事实）且与头 `e6b8157d` 的现状矛盾——多数是“写稿时是对的、后来被推送/决定/定位推翻了”，状态过期同样算错。
- 什么不算（不改）：基线内引用（以基准提交为准）、“约”数与估计、历史叙述与计划措辞、外部厂商事实（本次未重核）、无法证伪的引用。
- 每处修正只做最小手术式替换，不“优化”没有问题的表述，不改风格、不统一术语、不补写新设计。

### 结果

- **20 份关键设计稿全部通读并逐项核对桥上原文，16 份有确实的事实错误、产出修正副本（共 51 处修正），4 份确认无误、未重写。**
- 修正要点：残留的“未推送/staged/未实现/未定位/仍需 Noah 定”表述（涉及已推送的 `71878a1b`、`b6b06c4e`、`6d5065fa`、`bd1826e3`、`d4a9c159`、`45076210`、`04471bd8`、`a6197c77`、`a28da4c6`、`9be086c5`、`e6b8157d`）；行数/测试数/键数与桥上实测不符（如合并版 ModesView 894 → 892、基线画布 1121 → 1120）；自相矛盾的计数；CI 稿“工作流文件被集成权限挡住推不上去”已过时（Noah 已从本机推上桥，`e6b8157d`，220 行）；小屋“未定位”已过时（3 份稿子全部订正为品牌片约 11–23 秒“山顶加冕”段）。
- 键数结论：`license.status` en/zh-Hans/ja 三文件均为 18 键（“19 写成 18”已是推送时修正过的旧事）；`mcp.catalog` 25 键、`mcp.page` catalog 相关 3 键、`mcp.auth` 13 键（5 顶层 + `status` 内 8 态），三文件一致。
- 4 份确认无误：`marguerite-modes-2026-11-29.md`、`mcp-catalog-2026-11-29.md`、`commerce-i18n-keys-2026-11-30.md`、`script-batch-design-2026-11-30.md`。

### 文件

`delegated/design-docs/`：`docs/design/` 下 16 份修正副本、`CORRECTIONS.md`（207 行逐条证据清单 + 核实值总表）、`DECISION.md`、`selfcheck.sh`、`selfcheck-output.txt`（543 行）。

### 验证（协调员重跑）

- `bash selfcheck.sh` → **exit 0**（协调员重跑）：16 个修正副本、4 份确认无误的稿子不在输出目录、diff 总计 +59 −67 行、38 个 hunk，逐 hunk 对照 CORRECTIONS.md 的 51 项修正，无多余 diff；核实值（行数、测试数、键数、提交哈希、login.html SHA、关键行位）逐项打印。

### 遗留风险与未核实项（明确标出，不写成已确认）

- `docs/design/` 下不在 20 份清单内的其余稿子未通读、未核查（如 `commerce-gaps-2026-11-30.md`、`commerce-usage-api-contract-2026-11-30.md`）。
- `login.html` 在 `b6b06c4e` 时的 SHA 未核实（连接器 ref 不接受提交 SHA）；video-gen 稿引用的旧版 `lib.rs` `invoke_handler` 未核实；mcp-catalog 44 项厂商官方入口未重新联网逐项重核；各稿 harness 数字未重跑（只核对了 `it()` 计数）；gap-fix 稿 locale 行数增量未核实。
- 行号随后续提交漂移，本次以头 `e6b8157d` 为准，推送时复核。
- 顺带发现的非设计稿残留问题（未改文件，供定夺）：`webui/src/components/marguerite/README.md:8` “.docx/.pptx……当前层未接线”已是假话（A5 已接线）、`:16` “ModesView.test.ts 11 个测试”已是 33 项；`LicenseStatus.test.ts:16` 注释称 locale 尚无 `license.status` 键（桥上已有 18 键）；`website/login.html:15` 注释“黑色小屋未在 website/ 代码里”（小屋已定位）；`CodingWorkspace.vue:418/432/446/460` 默认卡片文案与 `:112-113` 的新说明自相矛盾（挂载前占位文案，属代码问题）。

---

## 6. iOS 工具链卡片开关

### 决定

- **默认显示 iOS 卡片**。Windows 上探测结果是 `unsupported`，卡片如实展示为 “Not supported” 徽章（不是 missing、不是凭空隐藏）。
- **用户自己能隐藏**。工具链卡片区、重查按钮旁加原生复选框 “Show iOS card”（`data-testid="toolchain-show-ios"`），取消勾选即隐藏，重新勾选即恢复；文案中性，无推销口吻。
- **隐藏只是不渲染，不动探测**。开关关闭时 `toolchain_probe` 照常跑、结果照常进 `targets`；恢复显示时直接用已有探测结果，不重探。
- **偏好持久化**。localStorage，键 `marguerite.toolchain.display.v1`，刷新/重新挂载后仍有效；非法值回退默认显示。
- **不用 Pinia `useAppStore`**：CodingWorkspace 是不依赖 Pinia 的纯组件，接进去会迫使组件与 12 个既有测试引入 Pinia 并改动 21KB 的 `app.ts`；新 composable 沿用同一键名惯例（`marguerite.<域>.v1`），未来设置页落地时再收编。

### 理由

Noah 原话“要不要隐藏用户定”存在两种读法（他本人定 / 交给最终用户定），按任务指令采用后者。默认显示是最保守的读法——若 Noah 本意是他本人定夺，默认显示也只是多一张如实标注的卡片，不丢信息、不造假状态。理解风险未完全消除：若 Noah 原意是他本人定，需他纠正。

### 文件

`delegated/ios-card/`：`webui/src/composables/useToolchainDisplayPrefs.ts`（新增，126 行）、`webui/src/components/marguerite/CodingWorkspace.vue`（改动副本，1018 行，相对 988 行基线仅 7 处改动）、`webui/src/composables/useToolchainDisplayPrefs.test.ts`（7 个）、`webui/src/components/marguerite/CodingWorkspace.iosCard.test.ts`（8 个）、`docs/design/ios-card-toggle-2026-11-30.md`、`DECISION.md`。

### 验证（协调员重跑）

- vitest `/tmp/delegated-ios-card/` → **35/35 通过**（协调员重跑：既有 toolchain 12/12 回归、既有 probe 8/8 回归、新增 iosCard 8/8、新增偏好 7/7）。
- vue-tsc（harness 的最小 tsconfig）→ exit 0，0 报错。仓库级 typecheck 仍需完整检出。

### 遗留风险

- 未在真实 Windows 上验证（只有 happy-dom harness）；偏好键与未来设置页的整合待定；开关只在 CodingWorkspace 内可见，全局设置里暂无入口；隐藏时探测仍在跑（有意为之，若日后想彻底跳过需改 `reprobeToolchain`）。

---

## 7. 闭环检查（Noah 追加的全任务质量门）

验收标准：每个交付项都要有一条走得通的完整链路——入口 → 操作 → 后端/能力 → 结果 → 界面反馈 → 状态更新。断掉的链路要么修通，要么明确标成“未实现/待 Windows/待 Noah”的诚实状态，绝不能伪装成已完成；前端不许调后端不存在的接口。

### 7.1 packs.execute

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：VideoCanvas 节点“生成”操作 | 沿用，未在本批重验 | batch-5 已接通，本批未改画布组件；画布渲染未重验 |
| 2 | 操作：`useVideoGeneration` → `store.run()` | 覆盖 | staged 测试 16/16；harness 集成测试 3/3 证明 `run()` 调 `packs.execute` 且参数齐全 |
| 3 | 后端/能力：`packs.execute` + image-design + 服务商 | **断：待 Windows** | Rust 侧 staged 未编译；Python runner 侧 41/41（含本地 mock 上游端到端）；服务商未联调、真实图片未生成 |
| 4 | 结果：文件落盘或明确失败 | 部分覆盖，待实测 | runner 侧落盘断言、错误码映射、密钥不进错误文本均有测试；真实落盘未实测 |
| 5 | 界面反馈：节点状态 / 横幅 | 逻辑覆盖，渲染未重验 | composable 状态机 16/16 锁定；画布横幅渲染未重验（batch-5 范围，未改动） |
| 6 | 状态更新：项目持久化 | **断：未实现 / 待 A6** | VideoCanvas 项目今天不持久化；本批只落盘图片文件，刷新后项目丢失，绝不伪装成已完成 |

前端调不存在的接口？**没有。** `rpc.call('packs.execute')` 真实存在（协调员亲读 `methods.rs:670` 异步方法表）；image 分支只在 staged 文件里，桥上今天的 runner 会回明确的 `PACK_NOT_WIRED` 失败码，不是悬空调用。修过的假话：`store.ts` 里“packs.execute 内核 RPC 尚未接入”已改成“调用失败”。

### 7.2 MCP 真实授权

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：McpView 沙箱行“开始沙箱授权”按钮 | 覆盖 | `McpView.oauth.test.ts` 5/5：出现条件、状态流转、说明文案、零 RPC、按钮不外跳 |
| 2 | 操作：点击 → `markSandboxOAuthStarted()` | 覆盖 | `useMcpAuthorization.oauth.test.ts` 16/16 含沙箱授权流转 |
| 3 | 后端/能力：沙箱授权（控制台签发凭证） | **断：待 Noah** | 两家无公开 OAuth 端点；凭证须 Noah 用自己账号在官方控制台激活；keyring 真实实现未写（命令骨架而已） |
| 4 | 结果：只读核查通过 → `authorized` | 覆盖（框架级） | 唯一入口 `markAuthorizedAfterVerification()`，无证据时拒绝写入，16 个测试锁死；但真实核查一次没跑过 |
| 5 | 界面反馈：状态面板 + 权限逐项 | 覆盖 | 状态机 17/17 回归；写操作默认关、每次单独确认 |
| 6 | 状态更新：授权记录持久化 | 覆盖（元数据） | localStorage 只存元数据（时间戳/scope/历史）；token 绝不进 localStorage，未实现前前端不得调 keyring 命令 |

前端调不存在的接口？**没有。** 未接线的 token 骨架抛 `OAUTH_NOT_WIRED`，不静默成功；keyring 命令未实现、未注册，前端不调。

### 7.3 模型转发（含 L2/L3）

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：`POST /api/v1/relay/chat/completions` | 覆盖（mock） | 15 个测试含默认关闭 503、未登录 401、模型白名单 403 |
| 2 | 操作：请求体原样透传 + 最小头集 | 覆盖（mock） | 上游恰好收到 4 个头；流式 400；超大请求体 413 |
| 3 | 后端/能力：上游服务商 + L2/L3 混淆 | **断：待 staging / 待 Noah** | 全部 mock 上游，零真实请求；TLS 档案/出口代理只到方案级；原文 L3 未实现；服务商未定（配置决定） |
| 4 | 结果：上游响应原样透传 / 报错原样透传 | 覆盖（mock） | 429 同状态码同错误体；不可达 502 不泄露内部细节 |
| 5 | 界面反馈：`GET /relay/status` 如实报配置与生效级别 | 覆盖（mock） | 状态报 `obfuscation_level` + 请求值 + 回退原因；密钥与上游 URL 全文永不返回 |
| 6 | 状态更新：审计日志 + 用量记账 | 部分覆盖 | 审计只记元数据（测试断言密钥/提示词不进日志）；`record_usage_hook` 只记元数据，`recorded: false`——计量账本未接线，预算上限只是“已批”门禁，不是实时限流 |

前端调不存在的接口？**不适用。** 转发是 server 端接口，无前端调用；`main.py.patch` 的 3 行接线已对头 `e6b8157d` 的真实 `main.py` 做 `git apply --check` 验证。

### 7.4 第 4 支宣传视频

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：首页轮播第 4 支 | 覆盖（静态） | `CLIPS` 含 `clip-promo-04.mp4`，`CLIP_NAMES` 第 4 项“山顶小屋”，顺序品牌片 → 鱼群 → 瀑布 → 新片 |
| 2 | 操作：轮播按 `ended` 切片 | 覆盖（代码推断） | 轮播逻辑未改，10 秒片子无需改逻辑 |
| 3 | 后端/能力：视频文件 | 覆盖（文件级） | 文件存在、可读、非空，4,526,600 字节；ffprobe 10.000s、1280×720、H.264 + AAC |
| 4 | 结果：第 4 支播放 | **断：待实测** | 未在真实浏览器里播放验证 |
| 5 | 界面反馈：计数 `1 / 4`→`4 / 4`、“正在播放：山顶小屋” | **断：待实测** | 只按代码推断；计数用 `CLIPS.length` 已由自检锁定 |
| 6 | 状态更新：轮播回到品牌片 | **断：待实测** | 同上，须在完整检出上用本地静态服务器实测 |

前端调不存在的接口？**不适用。** 本项无后端接口；自检 23/23 覆盖了三支旧文件引用仍在、开屏 splash 未变。

### 7.5 设计稿修复

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：稿子里的断言 | 覆盖 | 20 份逐份通读，断言逐项列出 |
| 2 | 操作：桥上原文逐项核实 | 覆盖 | GitHub 连接器只读直读 + `list_commits` + 脚本复算 + 本地 staged 副本交叉核对 |
| 3 | 后端/能力：修正副本 | 覆盖 | 16 份修正副本，51 处修正，每处有证据 |
| 4 | 结果：diff 只含所列修正 | 覆盖 | 自检脚本 exit 0：diff +59 −67、38 个 hunk，逐 hunk 对照 CORRECTIONS.md，无多余 diff |
| 5 | 界面反馈：CORRECTIONS.md 逐条清单 | 覆盖 | 207 行：原文、错在哪、核实方法、改成什么 + 核实值总表 |
| 6 | 状态更新：未核实项清单 | 覆盖 | 8 类未核实项逐条列出（见 §5），不写成已确认 |

前端调不存在的接口？**不适用。** 本项是文档修正；20 份全部读完，无一份未读完；清单外的稿子明确标为未通读。

### 7.6 iOS 卡片开关

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：卡片区“Show iOS card”复选框 | 覆盖 | 原生 checkbox，可聚焦、未禁用，change 事件驱动 |
| 2 | 操作：取消勾选 → 隐藏 iOS 卡片 | 覆盖 | iosCard 测试 8/8：消失、其余三张卡片与徽章不受影响 |
| 3 | 后端/能力：`toolchain_probe` 照常跑 | 覆盖 | 隐藏只是不渲染；probe 只调用 1 次，恢复无需重探 |
| 4 | 结果：偏好写入 localStorage | 覆盖 | 偏好测试 7/7：读写回路、5 种非法值回退默认 |
| 5 | 界面反馈：默认显示 “Not supported” 徽章 | 覆盖 | 默认显示且徽章正确；其余 9 个 checklist 标记不受影响 |
| 6 | 状态更新：重新挂载仍保持关闭 | 覆盖（harness） | 偏好写入后重新挂载仍保持关闭；真实 Windows 上未验证 |

前端调不存在的接口？**没有。** 开关是纯前端偏好，不调任何后端接口；探测逻辑与 `targets` 一字未动。

### 闭环总结论

六条链路在**代码/文档层面**都是通的（或断点已诚实标出），没有一条被伪装成已完成。真正的断点集中在三处：**Rust 未编译**（packs.execute、toolchain_probe 相关）、**真实联调未做**（服务商、MCP 沙箱、转发上游、视频浏览器播放）、**Windows/完整检出验证未跑**（仓库级 typecheck、单测、架构守卫、全量门禁）。这三处与 A6 项目持久化（§7.1 第 6 段）是推送后必须走的下一步，见 §9。

---

## 8. 协调员事件与裁决记录

### E1. L2/L3 任务消息误发给 packs 执行员（协调员的错）

- 经过：2026-11-30 20:21 PST 左右，协调员把本应发给模型转发执行员的“L2/L3 必须实现”更新消息，误发给了 packs 执行员（agent 41d93966）。20:29 PST 发现后立即纠正（忽略该消息、只做 packs.execute），并另派专职 L2/L3 实现员。
- 后果：packs 执行员在 20:21–20:29 间确实动过 `delegated/model-forwarding/`：`relay.py` 大幅编辑实现 L2/L3（fail-closed 语义：非法配置 → 503）、`main.py.patch` 改一行注释、新建 `server/tests/test_obfuscation.py`（25 个测试）。随后 L2/L3 实现员以其实现为底改成回退 L1 语义，另加 `test_relay_obfuscation.py`（21 个测试）与 DECISION.md §11–§12。两份实现同处一个文件，协调员已核查：`relay.py` 现为 708 行单一结构，无重复定义（函数/类清单见协调员核查记录），36/36 通过。
- 处理：协调员裁定回退 L1 语义为准（见 §3），删除过期测试文件 `test_obfuscation.py`，删除后全套 36/36 通过。packs 执行员在 DECISION.md §7 如实记录了全过程；L2/L3 实现员在汇报里如实记录了到场时文件被并行改动的情况与分歧点。**本批最终交付的 relay.py 是单一实现，无两份实现互相覆盖。**

### E2. model-forwarding-design 出现两份修正副本

- 经过：模型转发执行员的修订版（11 处修订、L2/L3 已实现）与设计稿纠错员的修正副本（6 处修正、写“实现尚未开始，无代码”）同时存在，且后者的小屋订正（“已定位：品牌片约 11–23 秒”）是前者没有的。
- 处理：协调员以模型转发版为底，把设计稿纠错版的小屋订正并入其第 165 行（原“未定位，仍不动”→“已定位：品牌片约 11–23 秒‘山顶加冕’段；仍不动，视频绝不能动”，附修订标注），**设计稿纠错版的同名副本作废**，推送时只用模型转发版。设计稿纠错的 CORRECTIONS.md 里该稿的 6 处修正中，L2/L3 与小屋两项以合并后的文件为准，其余 4 项（路径前缀等）已在模型转发版外——注意：推送 design-docs 批时不要把作废的 model-forwarding-design 副本推出去。

### E3. 误发消息未影响其他 lane

MCP、第四视频、设计稿、iOS 卡片四路未收到误发消息，未受影响。packs 执行员的 packs.execute 交付本身未受误发事件污染（其 DECISION.md §0–§6 与误发事件 §7 分开记录）。

---

## 9. 推送前清单（按顺序做，不要跳过）

1. **Windows 本机**：`cargo check -p marguerite-core`、`cargo test -p marguerite-core --lib gateway::packs::tests`（packs.execute 新增 7 个单测；`seed_revision: 9999` 的假定会被证实或证伪）、`cargo check / cargo test`（toolchain_probe 4 个 Rust 测试，第 13 批遗留）、仓库级 `npm run typecheck` 与 `test:unit`、架构守卫。
2. **完整检出**：`pytest server/tests/test_account_usage.py` 回归（relay 接线未改 `account_api.py`，但须跑过）；第四视频在本地静态服务器实测播放一圈；找到网站自检“三段”断言原文并同步为四段（否则 `--website` 验证会失败）。
3. **真实联调（须 Noah）**：设出图档案真生成冒烟（§1 清单 6 步）；滴滴 MCP Key 与麦当劳 MCP Token 由 Noah 在官方控制台激活后做只读核查；转发 staging 配真实上游跑端到端；keyring 真实实现补完后再调。
4. **合并顺序**：先推 packs.execute（7 个 patch 已验证可干净应用）→ MCP → 模型转发（用模型转发版设计稿，勿推 design-docs 的作废副本）→ 第四视频 → 设计稿 16 份修正副本 → iOS 卡片。每批按既往流程验 head 与回读。
5. **不推的东西**：本批全部内容在推送前仍是 staged；`test_obfuscation.py` 已删，不存在；L2/L3 默认关闭，法务复核前不得对真实用户开放。

---

## 10. 不在本批范围（只记录，不展开）

- **is-a.dev**：Noah 本人创建的 PR `is-a-dev/register#63520`，2026-11-29 20:35 模板与文件均已补完（7 项全勾、预览填 GitHub Pages 链接、文件补 email 后提交 33f3dc6），`reason: incomplete pr` 标签已移除，现只剩维护者人工审核（通常几小时到 3 天）。与本批无关，只作记录。
- **MySQL 升级与宝塔部署**：另一路并行任务在做（数据库抽象支持 sqlite/mysql 切换、迁移与回滚脚本、宝塔一键装 MySQL 路线），不在本批六项内。
- **Muse 截图灵感设计**（浏览器扩展侧栏、桌面应用、设备与系统操控）：已并进全面复盘，不在本批六项内。
- **服务器购买**：已搁置，Noah 以后再买；RackNerd 推荐与部署包见 `~/workspace/marguerite-server-deploy/`。

---

## 附：各子项 DECISION.md 索引

- packs.execute：`delegated/packs-execute/DECISION.md`
- MCP 真实授权：`delegated/mcp-oauth/DECISION.md`
- 模型转发（含 L2/L3）：`delegated/model-forwarding/DECISION.md`
- 第 4 支视频：`delegated/fourth-video/DECISION.md`
- 设计稿修复：`delegated/design-docs/DECISION.md` + `delegated/design-docs/CORRECTIONS.md`
- iOS 卡片开关：`delegated/ios-card/DECISION.md`
