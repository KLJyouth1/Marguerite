# DECISION.md — packs.execute 的 image-design 分支（2026-11-30）

- 状态：**staged，未推送、未编译、未实测。**
- 基准：`muse-bridge` 头 `e6b8157d`（GitHub 连接器只读直读核查）。
- 交付目录：`~/workspace/marguerite-push-2026-11-30/delegated/packs-execute/`，
  其下按仓库真实路径组织；`patches/*.patch` 为统一 diff；
  `docs/design/packs-execute-2026-11-30.md` 为实现文档。
- 唯一任务：packs.execute 落地。模型转发 / L2/L3 与本批无关，见 §7。

## §0 先纠正任务书的前提（重要）

**`packs.execute` 这个 RPC 在头 `e6b8157d` 上已经存在且已分发，缺的只是
image-design 动作分支。** 任务书“core 里 packs.execute 根本没实现”是错的：

| 证据 | 位置 |
|---|---|
| 在异步方法表里 | `core/src/gateway/methods.rs:346`（`ASYNC_ONLY_METHODS` 含 `"packs.execute"`） |
| 分发已接线 | `core/src/gateway/methods.rs:932-937` → `crate::gateway::packs::packs_execute(&params)`（`tokio::task::spawn_blocking`） |
| 执行函数已实现 | `core/src/gateway/packs.rs:143` `packs_execute`（runner 子进程、输出目录、产物校验、台账登记） |
| 前端调用形状 | `webui/src/capabilities/packs/store.ts:331-338` `rpc.call('packs.execute', {packId, action, sessionKey, projectPath, params})` |

**后果**：本批不新增 Tauri 命令、不改 `lib.rs` / `build.rs` /
`capabilities/default.json`、不补 allowlist——`store.ts` 走 WebSocket 网关
RPC（`webui/src/lib/rpc.ts`，无 Tauri `invoke` 回退），新增的 Tauri 命令
永远不会被调用，加了就是死代码。第 13 批 `toolchain_probe` 的模式不适用
（那条命令是前端 `invoke()` 直调的）。

真正断的只有两处，本批只补这两处：
1. `scripts/packs/run_pack.py` 无 image-design 分支 → 命中 else，显式返回 `PACK_NOT_WIRED`；
2. 前端 `registry.ts` 的 image-design 是 `declared` → `store.ts:261-284` 短路，请求到不了 RPC。

## §1 决定

### D-01 服务商：默认用用户已配置的 OpenAI 兼容图像模型档案（BYOK），不新接服务商

- 复用 `models.json` 的模型档案 + `byok` 唯一密钥解析链
  （`core/src/model/byok.rs:322` `resolve_api_key_checked`）。
- 出图档案判定：`effective_capabilities().image_output`
  （`core/src/model/registry.rs:207`；声明优先，未声明时按名保守识别
  `gpt-image` / `dall-e` / `imagen` / `flux` / `sd3` / `stable-diffusion`）。
- 选择优先级：环境变量 `MARGUERITE_IMAGE_PROFILE` 显式点名 → 当前 active
  档案（若出图）→ 首个出图档案。点名的档案不出图时直接报
  `IMAGE_PROVIDER_UNRESOLVED`，不静默换一家。
- 端点：默认 `{base_url}/v1/images/generations`（base_url 已含 `/v1` 时不重复加）；
  档案声明 `image_endpoint` 时优先（`registry.rs:89-91`）。
- 切换点（不改代码）：换档案、设环境变量、或把 `image_endpoint` 指向本地
  OpenAI 兼容服务（回环 custom 端点按 `byok::is_keyless_endpoint` 免密钥）。
- 不选的方案：新接 Stability 等专用服务商（新增密钥存储与依赖，复用为零）、
  本地扩散引擎（仓库里没有）、写死某一家（计费与合规责任进代码，违背 BYOK 决议）。

### D-02 密钥：复用 byok 解析链；只以子进程环境变量传给 runner，绝不落盘

- 解析链唯一实现 `byok.rs:322-411`：档案 `api_key_env` → 档案专属槽
  `MARGUERITE_API_KEY_<档案ID>` → 绑定过的全局 `MARGUERITE_API_KEY`
  （须 `MARGUERITE_API_KEY_BINDING` 精确绑定，否则 fail-closed
  `KeyIssue::UnboundGlobalKey`）→ 档案内密文（AES-256-GCM，`mg1:`）/明文回退。
- `ModelProfile.api_key` 带 `#[serde(skip_serializing)]`，**不落 `models.json`**
  （`registry.rs:309`；`llm_profile.rs:580`）。本批永远走 byok 解析，不假设
  “档案里存着密钥”。
- 传递：`Command::env("MARGUERITE_PACK_IMAGE_API_KEY", key)` 只给本次子进程；
  `request.json`（会落盘）只放 `{"provider","model","baseUrl","imageEndpoint"}`；
  runner 只从该环境变量读密钥，HTTP 报错只报状态码不回显错误体。
- 回归锁：Rust 单测 `image_request_json_never_contains_api_key`；
  Python 自检断言所有失败输出与 stdout 均不含密钥原文（§4）。

### D-03 输出位置：沿用 packs 既有输出目录纪律

- 落点：`<workspace-root>/packs/image-design/<时间戳>-design/<node-id>.png`；
  workspace root = `resolve_for_session(projectPath)`
  （`core/src/workspace.rs:299`；无绑定时 `Config::data_dir()`，
  `core/src/persistence/config.rs:929`）。
- 文件名取节点 id（前端新增 `setParam('nodeId', …)`），经 runner `safe_name`
  清洗；扩展名由图片魔数定（PNG/JPEG/WebP）；缺省 nodeId 时用 `shot`。
- **与任务书建议 `projects/<project-id>/shots/<node-id>.png` 的偏差**：
  (1) 调用链今天没有 project-id（`useVideoGeneration` 调 `run()` 时只传
  `sessionKey`，不传 `projectPath`）；(2) `packs.rs` 产物校验强制文件在本次
  输出目录内（canonicalize 后 `starts_with(output_root)`，越出即
  `PACK_ARTIFACT_INVALID`）。`projects/<id>/shots/` 待 A6 项目持久化引入
  真实 projectPath 后再排期，届时只换输出目录根，runner 不用改。
- 每次执行新时间戳目录，同一节点重生成不覆盖旧文件；产物由
  `record_artifact_with_session` 登记进台账（`sessionKey` 非空时）。

### D-04 Rust 落点：只改 `core/src/gateway/packs.rs` + `scripts/packs/run_pack.py`

- `packs.rs`：image provider 解析（`resolve_image_provider[_at]` /
  `finish_image_provider`）、`image_size_is_valid` / `image_endpoint_for` /
  `image_request_json`、packs_execute 内 image 分支（参数校验 → 解析 →
  request.json 添 `image` → 子进程 env 传密钥）+ 7 个单测。既有行为 0 处改动
  （image 分支只在 `pack_id == "image-design"` 时跑）。
- `run_pack.py`：`image_design`（只用标准库 urllib，120s 超时；`b64_json`
  优先、否则下载 `url`；魔数校验；401/403 → `IMAGE_AUTH_FAILED`、429 →
  `IMAGE_QUOTA_EXCEEDED`、超时 → `IMAGE_TIMEOUT`、其余 →
  `IMAGE_GENERATE_FAILED`）+ 分发分支。无新依赖。
- `methods.rs` 分发、`lib.rs` / `build.rs` / `default.json` 均不动（§0 原因）。

### D-05 前端：最小改动

- `registry.ts`：image-design `declared` → `wired`、`producesFiles: true`、
  删两条 blockers（`schema.ts:128`：declared 必须写 blockers，wired 不要求）。
- `packs.test.ts`：wired 3→4 / declared 4→3；新增 wired + producesFiles 断言。
- `useVideoGeneration.ts`：+1 行 `setParam('nodeId', req.nodeId)`；头注释更新
  （PACK_NOT_WIRED 今为兜底）。batch-5 诚实规则（ok 无文件按失败、空提示词
  不调 run、在途重复请求忽略）一行未动。
- `useVideoGeneration.test.ts`：+1 个 nodeId 测试（顺序 prompt/size/nodeId）。
- `store.ts`：只改 2 处**过时文字**（catch 分支注释与 blocker 文本里
  “packs.execute 内核 RPC 尚未接入 / 内核未接入”已是假话，见 §3；run() 的
  分发逻辑一行未动——registry 一翻 wired 自然走既有 RPC 路径）。
- 错误码：`IMAGE_PROVIDER_UNRESOLVED` / `IMAGE_BAD_PARAMS` / `IMAGE_BAD_SIZE` /
  `IMAGE_AUTH_FAILED` / `IMAGE_QUOTA_EXCEEDED` / `IMAGE_TIMEOUT` /
  `IMAGE_GENERATE_FAILED`；`PACK_NOT_WIRED` 只作兜底（registry 被改回 declared 时）。

## §2 文件清单（staged，全部在 delegated/packs-execute/ 下）

| 文件 | 改动 |
|---|---|
| `core/src/gateway/packs.rs` | +约 230 行（image 解析 + 分支 + 7 个单测） |
| `scripts/packs/run_pack.py` | +约 130 行（`image_design` + 分发） |
| `webui/src/capabilities/packs/registry.ts` | image-design 翻 wired |
| `webui/src/capabilities/packs/packs.test.ts` | 计数 4/3 + 新断言 |
| `webui/src/capabilities/packs/store.ts` | 仅 2 处过时文字（catch 注释 + blocker 文本） |
| `webui/src/components/marguerite/useVideoGeneration.ts` | +1 行 nodeId + 注释 |
| `webui/src/components/marguerite/useVideoGeneration.test.ts` | +1 个测试 |
| `docs/design/packs-execute-2026-11-30.md` | 实现文档 |
| `patches/*.patch` | 7 个文件的 unified diff（`git apply --check` 已验证，§4） |
| `DECISION.md` | 本文件 |

**故意没做**：不新增 Tauri 命令；不做流式/重试/熔断；不做项目持久化（A6）；
不做角色一致性参考图（只做到提示词后缀）；不做新服务商接入。

## §3 前端有没有调后端不存在的接口——结论：没有

逐项核查（头 `e6b8157d` + 本批 staged）：

| 前端调用 | 后端是否存在 | 结论 |
|---|---|---|
| `store.run()` → `rpc.call('packs.execute', …)`（image-design，registry 翻 wired 后） | 存在：`methods.rs:346,932-937` 分发 + `packs.rs:143` 执行；image 分支在本批 staged `packs.rs` 里 | **存在**。harness 集成测试 3/3 证明 run() 确实调到它且参数齐全（§4）。但注意：image 分支只在 staged 文件里，桥上今天的 runner 会回 `PACK_NOT_WIRED`——这是**明确的失败码**，不是悬空调用。 |
| `store.run()` → `/api/office/*`（office-docs） | 存在（第 12 批前已接通，与本批无关） | 无关 |
| `store.run()` → three-d-gaussian | 不调任何接口（前端降级计划） | 无关 |
| `useVideoGeneration` → `PacksRunner`（`useCapabilityPacks`） | 存在 | 无关 |

修正过的假话：`store.ts:350` 注释与 `blockers` 文本曾写“packs.execute 内核
RPC 尚未接入”，失败时会在界面上显示这句假话——已改成“调用失败（见 error）”
（§1 D-05）。除此之外前端没有调任何不存在的接口，**没有留着假装能跑的调用**。

## §4 验证（真实跑出的数，命令与结果）

### 4.1 Rust patch 验证（`git apply --check`，临时 git 仓 + 桥上原文）

```text
$ git apply --check patches/*.patch        # 7 个文件全部 CHECK_OK
$ git apply patches/*.patch                # 应用后与 staged 完整副本逐字节比对
BYTE_IDENTICAL core/src/gateway/packs.rs
BYTE_IDENTICAL scripts/packs/run_pack.py
BYTE_IDENTICAL webui/src/capabilities/packs/registry.ts
BYTE_IDENTICAL webui/src/capabilities/packs/packs.test.ts
BYTE_IDENTICAL webui/src/capabilities/packs/store.ts
BYTE_IDENTICAL webui/src/components/marguerite/useVideoGeneration.ts
BYTE_IDENTICAL webui/src/components/marguerite/useVideoGeneration.test.ts
```

验证中发现并已修复的两个问题（写进这里，不藏着）：
1. 测试插入时丢了 `mod tests` 的收尾 `}`（文件以 `}\n\n\n` 结尾）——已补回，
   括号平衡启发式复查：`{`/`}` 129/129、`(`/`)` 平衡、`[`/`]` 40/40。
2. `git apply` 曾报 packs.rs 末尾空行警告——随问题 1 一并消除。
   重新生成 patch 后 7/7 CHECK_OK、7/7 字节一致（上面贴的就是最终结果）。

### 4.2 Python 自检（runner 侧，mock 上游、零真实请求）

```text
$ python3 /tmp/delegated-packs-execute/selfcheck-image.py
41 passed, 0 failed
```

覆盖：魔数识别 PNG/JPEG/WebP/垃圾/空（5）；参数校验（4）；b64_json 成功落盘
`<nodeId>.png`、非空、字节与 mime、Authorization 头、请求体形状（10）；
url 回包下载分支（3）；nodeId `../../etc/passwd` 清洗后仍在输出目录内（3）；
401 → `IMAGE_AUTH_FAILED` + remedy + 错误文本无密钥、429 →
`IMAGE_QUOTA_EXCEEDED`、超时 → `IMAGE_TIMEOUT`（7）；非图片回包拒收（2）；
`main()` 端到端：request.json → 分发 → 落盘 → stdout 一行 JSON、密钥不进
stdout、本地 mock 上游收到正确 Authorization 与 model（8）。（脚本在
`/tmp/delegated-packs-execute/selfcheck-image.py`，harness 产物，不进 staged。）

### 4.3 前端独立 vitest harness（`/tmp/delegated-packs-execute/harness/`）

待推精确文件（registry / packs.test / useVideoGeneration / 其测试 / store）
+ 桥上取回的 `schema.ts` / `intents.ts` / `office.ts` 作依赖；
`@/stores/rpc` 用最小桩（集成测试里再用 `vi.mock` 替掉）：

```text
$ npx vitest run
Test Files  3 passed (3)
     Tests  35 passed (35)
```

- `packs.test.ts` 16/16（含翻 wired 后的计数与新断言）
- `useVideoGeneration.test.ts` 16/16（含新增 nodeId 测试，其余 15 个一字未动）
- `store-run-image-design.test.ts` 3/3（**harness-only，不进 staged**）：
  成功时 `rpc.call` 确实以 `('packs.execute', {packId:'image-design', action:'design',
  sessionKey, projectPath, params:{prompt,size,nodeId}})` 被调一次且状态 done；
  `IMAGE_AUTH_FAILED` 原样透出且状态 failed；调用抛错走 `PACK_RPC_PENDING`
  且结果里不再出现“未接入”。

### 4.4 vue-tsc（harness 范围）

```text
$ npx vue-tsc --noEmit -p tsconfig.json
exit: 0，0 报错
```

说明：这是 harness 范围（上述 8 个文件 + 桩）的类型检查，不是仓库级
`npm run typecheck`；后者仍需在完整检出上跑（§6）。第一次跑曾报
`vitest.config.ts` 缺 `@types/node`，是 harness 自身缺类型，与 staged 文件无关，
装上后 0 报错。

### 4.5 没跑成的（诚实写明）

- **Rust 未编译**：本环境无 cargo/rustc（`which cargo rustc` 无结果）。
  `cargo check` / `cargo test -p marguerite-core --lib gateway::packs::tests`
  必须在 Windows 上跑。尤其注意：夹具测试用 `seed_revision: 9999` 抑制种子合并
  的假定未经编译验证，`cargo test` 会直接证明或证伪它。
- **服务商未联调、真实图片未生成**：全部成功路径都是 mock 上游。
- **仓库级 `npm run typecheck` 未跑**：需完整检出（§6 清单）。

## §5 质量门全链走查（Noah 2026-11-29 追加的验收标准）

链：入口 → 操作 → 后端/能力 → 结果 → 界面反馈 → 状态更新。

| # | 段 | 状态 | 证据 / 断点 |
|---|---|---|---|
| 1 | 入口：VideoCanvas 节点“生成”操作 | **沿用，未在本批重验** | batch-5 已接通，本批未改画布组件；画布渲染未重验。 |
| 2 | 操作：`useVideoGeneration` 调 `store.run()` | **覆盖** | staged 测试 16/16（含 nodeId）；harness 集成测试 3/3 证明 run() 调 `packs.execute` 且参数齐全。 |
| 3 | 后端/能力：`packs.execute` + image-design 包 + 服务商 | **断：待 Windows** | Rust 侧 staged 未编译（§4.5）；Python runner 侧 41/41（含本地 mock 上游的端到端）；**服务商未联调、真实图片未生成**。 |
| 4 | 结果：文件落盘或明确失败 | **部分覆盖，待实测** | runner 侧：落盘断言、错误码映射、密钥不进错误文本均有测试；Rust 侧产物校验沿用既有 packs.rs 逻辑未改；**真实落盘未实测**（需 Windows 真生成冒烟）。 |
| 5 | 界面反馈：节点状态 / 横幅 | **逻辑覆盖，渲染未重验** | composable 层状态机（generating→ready/failed、失败带码+remedy）由 16/16 测试锁定；画布组件的横幅渲染未在本批重验（batch-5 范围，未改动）。 |
| 6 | 状态更新：项目持久化 | **断：未实现 / 待 A6** | VideoCanvas 项目今天**不持久化**（A6 未做）；本批只把图片文件落盘，不保存项目/节点状态——刷新后项目丢失。**这不是本批的范围**，需 A6 另排期；绝不伪装成已完成。 |

**结论**：链路在代码层面是通的（前端调的接口真实存在，见 §3），但第 3、4 段
缺真实联调、第 6 段缺项目持久化。**本批交付的是“staged 实现 + 诚实断点”，
不是“已上线 / 已实测通过”。**

## §6 遗留风险与 Windows 验证清单

```text
cargo check -p marguerite-core            # 新代码编译通过，无 dead_code 警告
cargo test -p marguerite-core --lib gateway::packs::tests
                                          # 含新增 7 个单测；重点看夹具测试
                                          # （seed_revision: 9999 抑制种子合并的假定）
npm run typecheck                         # 仓库级（完整检出）
npm run test:unit -- src/components/marguerite/ src/capabilities/packs/
# 真生成冒烟（沙箱/小额度，不批量生成）：
#  1. 在设置页加一个出图档案（如 gpt-image-1，OpenAI 兼容 base_url + 密钥进 .env 槽）
#  2. 进 /modes/video，点 Shot 1 的 Regenerate this shot
#  3. 断言：节点 generating → ready；packs/image-design/<stamp>-design/ 下有真实 png；
#     文件能打开、字节数 > 0；request.json 里无密钥原文
#  4. 拔掉密钥再点一次：节点 failed，横幅为 IMAGE_AUTH_FAILED，不假装成功
#  5. 再点一次同一镜头：新时间戳目录、不覆盖旧文件
#  6. MARGUERITE_IMAGE_PROFILE=<档案 id> 时确实只用该档案（点名不出图时报错不换家）
```

其他风险：
- 档案声明的 `image_endpoint` 若指向非 OpenAI 兼容端点，请求体会失败——
  失败码是 `IMAGE_GENERATE_FAILED`，不静默；新接一家非兼容服务商需另加分支。
- `image_size` 只有三档（1024x1024 / 1024x1536 / 1536x1024）；档案若声明
  其他尺寸参数（`image_params`），本批未消费，待需要时接。
- `seed_revision: 9999` 的假定若错，夹具测试会在 `cargo test` 里直接失败——
  这是好事（测试会说话），不是隐藏风险。

## §7 模型转发误发事件（如实记录）

2026-11-30 20:21（PST）左右，父代理误发一条关于“L2/L3 指纹混淆必须实现”的
子任务消息（本是给模型转发执行员的）。我按该消息工作了一段时间；父代理于
20:29 纠正：消息发错了人，应忽略，不要再做任何模型转发 / L2/L3 相关工作；
任务仍是且只是 packs.execute。此后我再没动过 model-forwarding 的任何文件。

在误发消息期间，我**确实动过**
`~/workspace/marguerite-push-2026-11-30/delegated/model-forwarding/` 下的文件：

- `server/app/relay.py`：大幅编辑，实现了 L2/L3（模块 docstring、imports 增加
  `itertools/random/ssl/types`、RelaySettings 增加混淆配置字段与
  `obfuscation_config_error()`、常量 `MAX_JITTER_MS=5000` 与 `TLS_PROFILES`
  （standard/modern/compat 三档）、`L1_HEADER_ORDER`、混淆段：`SLEEPER` 注入点、
  轮换计数器、`reset_obfuscation_state`、`_rng_for`、`_pick_index`、
  `ObfuscationPlan`、`build_tls_context`、`plan_obfuscation`、
  `scrub_device_fields`、`build_upstream_transport`、`_upstream_headers` 加顺序参数、
  `_audit_log` 加混淆元数据、`relay_status` 加混淆状态字段、端点内配置校验→
  定方案→L3 scrub→抖动→发请求的接线）。我写的是 **fail-closed 语义**：
  非法配置 → 503 `RELAY_OBFUSCATION_CONFIG_INVALID` /
  `RELAY_OBFUSCATION_UNAVAILABLE`。
- `server/app/main.py.patch`：改了一行注释（“L0/L1 限定版”→“L0/L1 + L2/L3”）。
- 新建 `server/tests/test_obfuscation.py`（25 个测试，mock 上游、零真实请求）。
- 其后发现**另一 lane 并发改写了同一目录**：`server/app/relay.py`（04:26，
  33,213 字节，708 行）以我的实现为底、改成了**非法配置回退到 L1**的语义
  （新增 `effective_obfuscation()`、状态报生效级别 `L1`、端点用
  `dataclasses.replace` 关混淆后继续转发）；另有
  `server/tests/test_relay_obfuscation.py`（21 个测试）与 `DECISION.md`
  （26,108 字节，§0–§12，含 §11 冲突说明与 §12 L2/L3 实现、ToS/封禁/
  可信第一张力/法务待复核等内容），设计稿也已同步修订。我的 fail-closed 测试
  因此对在盘文件 6 败（全套当时 55 通过 / 6 失败）。
- 我随后只改了自己的测试文件两处（TLS 断言方向修正；
  `test_obfuscation_off_by_default` 的状态断言改为回退语义 + 模块 docstring
  第 5 点改为回退表述），**未再改 `relay.py`**。纠正消息到达时，还有 5 个测试
  仍断言 503（invalid level / unknown TLS profile / invalid rotation /
  jitter 超限 / 缺 h2 的 HTTP/2），未改。按纠正要求，此后**不再动**
  model-forwarding 的任何文件，留待父代理或正确 lane 裁决（fail-closed vs
  回退 L1 的语义选择 + 我的测试文件去留）。
- 未动过的文件：`DECISION.md`、设计稿、`test_relay.py`、`test_relay_obfuscation.py`
  （只读）。

**改动是否还在文件里**：`relay.py` 里我的 L2/L3 实现结构仍在（函数名、TLS 档案、
plan 逻辑均在），但配置错误语义已被另一 lane 改为回退 L1；`main.py.patch` 的
一行注释改动仍在；`test_obfuscation.py` 仍在且其中 5 个测试对在盘 relay.py
会失败；`DECISION.md` 与设计稿的修订是另一 lane 写的，不是我写的。
