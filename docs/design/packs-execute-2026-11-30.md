# packs.execute 的 image-design 分支：实现文档（2026-11-30）

- 状态：**已上桥（`scripts/packs/run_pack.py:641` image-design 分支与 `webui/src/capabilities/packs/registry.ts:161` image-design `wired` 均已在桥上）；未编译、未实测。**
- 基准：`muse-bridge` 分支头 `e6b8157d`（GitHub 连接器只读直读）。
- 前置设计：`docs/design/video-generation-wiring-2026-11-30.md`（§3 调用契约、
  §4 core 方案）。本文件是该方案的**实现记录**，不是新方案。

## 0. 一句话结论（先纠正任务书的前提）

**`packs.execute` 这个 RPC 在头 `e6b8157d` 上已经存在且已分发，缺的只是
image-design 动作分支。** 任务书“core 里 packs.execute 根本没实现”的说法
是错的（它写于 store.ts 的注释还停留在旧状态时）：

| 证据 | 位置 |
|---|---|
| `packs.execute` 在异步方法表里 | `core/src/gateway/methods.rs:346`（`ASYNC_ONLY_METHODS` 含 `"packs.execute"`） |
| 分发已接线（`spawn_blocking`，300s 级阻塞任务的既有纪律） | `core/src/gateway/methods.rs:932-937` → `crate::gateway::packs::packs_execute(&params)` |
| 执行函数已实现（runner 子进程、输出目录、产物校验、台账登记） | `core/src/gateway/packs.rs:143` `packs_execute` |
| 前端调用形状 | `webui/src/capabilities/packs/store.ts:331-338` `rpc.call('packs.execute', {packId, action, sessionKey, projectPath, params})` |

因此本批**不新增 Tauri 命令、不改 `lib.rs`、不补 capability allowlist**：
`store.ts` 走的是 WebSocket 网关 RPC（`useRpcStore().call`，见
`webui/src/lib/rpc.ts:291-343`，无 Tauri `invoke` 回退），一个名叫
`packs_execute` 的 Tauri 命令永远不会被调用，加了就是死代码。
第 13 批 `toolchain_probe` 的模式（Tauri 命令 + 两处 allowlist）不适用——
那条命令是前端 `invoke()` 直调的，本条不是。

真正断的只有两处（本批补的就是这两处）：
1. `scripts/packs/run_pack.py` 没有 image-design 分支——命中 else 分支，
   显式返回 `PACK_NOT_WIRED`。
2. 前端 `registry.ts` 的 image-design 是 `declared`——`store.ts:261-284`
   直接短路，请求根本到不了 RPC。

## 1. 服务商选型（决定）

**默认方案：用户已配置的 OpenAI 兼容图像模型档案（BYOK），不新接服务商。**

- 复用什么：`models.json` 里的模型档案（`ModelProfile`：`provider` /
  `base_url` / `model` / `capabilities`）+ `byok` 的唯一密钥解析链
  （`core/src/model/byok.rs:322` `resolve_api_key_checked`）。
- 怎么认出图档案：`effective_capabilities().image_output`
  （`core/src/model/registry.rs:207`）：用户显式声明优先（`declared` 时
  逐字采信），未声明时按 provider/model 名保守识别
  （`recognize`，`registry.rs:253-257`：`gpt-image` / `dall-e` / `imagen` /
  `flux` / `sd3` / `stable-diffusion` 才算出图）。
- 怎么调：POST `{base_url}/v1/images/generations`（OpenAI 兼容），body
  `{"model","prompt","size","n":1}`；档案声明了 `image_endpoint`
  （`ModelCapabilities.image_endpoint`，`registry.rs:89-91`）时优先用声明值。
- 备选与切换点（不改代码，只改配置）：
  - 换模型/换服务商：在设置页换档案，或设环境变量
    `MARGUERITE_IMAGE_PROFILE=<档案 id>` 显式点名（点名的档案不出图时
    直接报错，不静默换一家）。
  - 本地出图（如 LM Studio / llama.cpp 的 OpenAI 兼容图像端点）：
    建一个 `custom` + 回环 `base_url` 的档案即可；`byok::is_keyless_endpoint`
    的既有判据会判免密钥（`byok.rs:181`）。
  - 新接一家非 OpenAI 兼容的服务商（Stability / 火山等）：在
    `run_pack.py` 的 `image_design` 里加一个 provider 分支，并在档案里
    用 `image_endpoint` / `image_params` 声明端点与参数——本批不做，
    等 Noah 定了具体一家再排期。
- 为什么不选别的：
  - 新接专用服务商（如 Stability）：要新增密钥存储与 SDK 依赖，复用为零；
  - 本地扩散引擎（ComfyUI/SD）：仓库里没有本地引擎，runner 也没有；
  - 写死某一家：计费与合规责任跟着进代码，违背 BYOK（D-03）决议。

## 2. 密钥存放（决定）

**复用 `byok` 解析链；密钥只以子进程环境变量传给 runner，绝不落盘。**

- 解析链（`byok.rs:322-411`，唯一实现，禁止再抄一份）：
  档案声明的 `api_key_env` → 档案专属槽 `MARGUERITE_API_KEY_<档案ID>` →
  绑定过的全局 `MARGUERITE_API_KEY`（须 `MARGUERITE_API_KEY_BINDING` 精确
  绑定到 `profile:<id>` 或 `endpoint:<base_url>`，否则 fail-closed）→
  档案内密文（AES-256-GCM，`mg1:` 令牌）/明文回退。
- 关键事实：`ModelProfile.api_key` 带 `#[serde(skip_serializing)]`，
  **不落 `models.json`**（`registry.rs:309` 字段注释；`llm_profile.rs:580`
  亦有说明）。持久化密钥只来自 `.env` / 环境变量槽，`stored` 参数只是
  内存残值——本批 `packs.rs` 永远走 `resolve_api_key_checked`，绝不假设
  “档案里存着密钥”。
- 传递：Rust 侧解析出密钥后，`Command::env("MARGUERITE_PACK_IMAGE_API_KEY", key)`
  只传给本次 spawn 的子进程；`request.json`（会落盘）里只放
  `{"provider","model","baseUrl","imageEndpoint"}`（见 `image_request_json`，
  回归锁 `image_request_json_never_contains_api_key`）。
- runner 侧：只从该环境变量读密钥；HTTP 报错只报状态码，不回显错误体；
  不打印任何环境变量。错误文本断言见自检脚本（`selfcheck` §7）。
- 未绑定全局密钥时：`KeyIssue::UnboundGlobalKey` → `IMAGE_AUTH_FAILED` +
  绑定路径（`issue.message()` 原样返回），不静默用错密钥。

## 3. 输出位置（决定）

**沿用 packs 既有的输出目录纪律，不另起一套落盘路径。**

- 实际落点：`<workspace-root>/packs/image-design/<时间戳>-design/<node-id>.png`，
  其中 workspace root = `resolve_for_session(projectPath)`
  （`core/src/workspace.rs:299`：显式绑定的项目目录，否则
  `Config::data_dir()`，即 `MARGUERITE_DATA_DIR` 或平台本地数据目录，
  `core/src/persistence/config.rs:929`）。
- 文件名取节点 id（前端 `useVideoGeneration` 新增 `setParam('nodeId', …)`），
  经 runner 的 `safe_name` 清洗（`../../etc/passwd` → `etc-passwd.png`）；
  扩展名由图片魔数定（PNG/JPEG/WebP），缺省 nodeId 时用 `shot`。
- 任务书建议的 `projects/<project-id>/shots/<node-id>.png` **本批未采用**，
  原因有二：(1) 调用链今天没有 project-id（ModesView 传 `projectPath: ''`，
  A6 项目持久化未做）；(2) `packs.rs` 的产物校验强制要求文件在本次输出
  目录内（canonicalize 后 `starts_with(output_root)`，越出即
  `PACK_ARTIFACT_INVALID`），另起路径会撞上这条安全不变量。
  `projects/<id>/shots/` 待 A6（项目持久化）引入真实 projectPath 后再排期，
  届时只需把 `packs_execute` 的输出目录根换掉，runner 不用改。
- 每次执行都是新的时间戳目录：同一节点重生成不覆盖旧文件；产物由
  `record_artifact_with_session` 登记进产物台账（`sessionKey` 非空时）。

## 4. 改动清单（staged，全按仓库相对路径）

| 文件 | 改动 |
|---|---|
| `core/src/gateway/packs.rs` | +约 230 行：image provider 解析（`resolve_image_provider[_at]` / `finish_image_provider`）、`image_size_is_valid` / `image_endpoint_for` / `image_request_json`、packs_execute 内 image 分支（参数校验 → 解析 → request.json 添 `image` → 子进程 env 传密钥）+ 7 个单测。0 处改动既有行为（image 分支只在 `pack_id == "image-design"` 时跑）。 |
| `scripts/packs/run_pack.py` | +约 130 行：`image_design`（stdlib urllib、120s 超时、b64_json/url 两种回包、魔数校验、错误码映射）+ `elif pack_id == "image-design"` 分发。无新依赖。 |
| `webui/src/capabilities/packs/registry.ts` | image-design：`declared` → `wired`，`producesFiles: false` → `true`，删两条 blockers（`validatePack` 要求 declared 必须写 blockers，wired 不要求——`schema.ts:128`）。 |
| `webui/src/capabilities/packs/packs.test.ts` | wired 3→4 / declared 4→3；新增 image-design wired + producesFiles 断言。 |
| `webui/src/components/marguerite/useVideoGeneration.ts` | +1 行：`setParam('nodeId', req.nodeId)`；头注释更新（PACK_NOT_WIRED 今为兜底，不再是预期路径）。诚实规则一行未动。 |
| `webui/src/components/marguerite/useVideoGeneration.test.ts` | +1 个测试：nodeId 随参数进后端（顺序 prompt/size/nodeId）。其余 15 个一字未动。 |
| `webui/src/capabilities/packs/store.ts` | 仅 2 处过时文字（catch 注释 + blocker 文本里“packs.execute 内核 RPC 尚未接入”已是假话，改成“调用失败”；run() 逻辑一行未动） |
| `docs/design/packs-execute-2026-11-30.md` | 本文件。 |
| `DECISION.md`（本目录根部） | 决定、理由、证据、遗留风险、质量门全链走查、模型转发误发事件说明。 |
| `patches/*.patch` | 上述 7 个代码文件的 unified diff（供 `git apply --check` 验证）。 |

**故意没做的事**：不新增 Tauri 命令、不改 `lib.rs` / `build.rs` /
`capabilities/default.json`（无命令可注册）；不改 `store.ts`（wired 后
`run()` 自然走到既有的 `rpc.call('packs.execute')`）；不改 `methods.rs`
（分发已存在）；不做流式/重试/熔断；不做项目持久化（A6）；不做角色一致性
参考图（只做到提示词后缀，见 video-generation 设计稿 §4.3）。

## 5. 错误码（前端已识别的 + 本批新增的）

| 错误码 | 含义 | 前端表现 |
|---|---|---|
| `IMAGE_PROVIDER_UNRESOLVED` | 无出图档案 / 显式档案不存在或不出图 / models.json 读失败 | failed + 横幅 + remedy |
| `IMAGE_BAD_PARAMS` | prompt 为空 | failed + 横幅 |
| `IMAGE_BAD_SIZE` | size 不在三档内 | failed + 横幅 |
| `IMAGE_AUTH_FAILED` | 密钥无效/未配置/全局密钥未绑定 | failed + 横幅 + remedy（去设置页配密钥/绑定） |
| `IMAGE_QUOTA_EXCEEDED` | 上游 429 | failed + 横幅 + remedy |
| `IMAGE_TIMEOUT` | 上游 120s 超时 | failed + 横幅 |
| `IMAGE_GENERATE_FAILED` | 其他生成失败（含非图片回包、空回包、下载失败） | failed + 横幅 |
| `PACK_NOT_WIRED` | 兜底：registry 被改回 declared 时 store 短路 | failed + 未就绪横幅 |
| `NO_FILES` | 前端侧判定：ok 但无文件（core 不应主动返回） | failed + 横幅 |

通用规则与既有约定一致：失败优先返回 `ok:false` + 码 + 人可读 `error` +
可执行的 `remedy`，不抛到前端 `catch`。

## 6. Windows 本机验证清单（本批在 VM 上做不了）

```text
cargo check -p marguerite-core            # 新代码编译通过，无 dead_code 警告
cargo test -p marguerite-core --lib gateway::packs::tests
                                          # 含新增 7 个单测（其中 2 个读夹具 models.json）
npm run typecheck                         # 前端：registry / useVideoGeneration 改动
npm run test:unit -- src/components/marguerite/ src/capabilities/packs/
# 真生成冒烟（沙箱/小额度，先只读验证，不批量生成）：
#  1. 在设置页加一个出图档案（如 gpt-image-1，OpenAI 兼容 base_url + 密钥进 .env 槽）
#  2. 进 /modes/video，点 Shot 1 的 Regenerate this shot
#  3. 断言：节点 generating → ready；packs/image-design/<stamp>-design/ 下有真实 png；
#     文件能打开、字节数 > 0；request.json 里无密钥原文
#  4. 拔掉密钥再点一次：节点 failed，横幅为 IMAGE_AUTH_FAILED，不假装成功
#  5. 再点一次同一镜头：新时间戳目录、不覆盖旧文件
```

## 7. 自检（本批在 VM 上真实跑出的数）

- Rust patch 验证：`git apply --check`（临时 git 仓 + 桥上原文）7 个文件
  全部干净应用；应用后与 staged 完整副本逐字节一致。见 DECISION.md §4.1。
- Python 自检脚本（`selfcheck-image.py`，mock 上游、零真实请求）：**41/41 通过**。
  见 DECISION.md §4.2。
- 前端独立 vitest harness（`/tmp/delegated-packs-execute/`，待推精确文件 +
  桥上取回的 `store.ts`/`schema.ts`/`intents.ts` 作依赖）：**35/35 通过**
  （packs.test.ts 16 + useVideoGeneration.test.ts 16 + harness-only 集成测试 3）。
  见 DECISION.md §4.3。
- `vue-tsc`：harness 范围 0 报错（exit 0）；仓库级 `npm run typecheck` 仍需在
  完整检出上跑。见 DECISION.md §4.4。
