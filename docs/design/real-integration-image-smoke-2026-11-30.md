# 出图档案冒烟测试（image-smoke.md）

- 日期：2026-11-30
- 基准：`muse-bridge` 头 `e6b8157d` + `delegated/packs-execute/` staged 补丁（未推送、未编译、未实测）
- 状态：**待办 —— 需 Noah 提供 BYOK 密钥后才能跑。未提供则本项不得跑、不得谎称跑过。**
- 依据：`delegated/packs-execute/DECISION.md`（§1 D-01–D-05、§4 验证、§6 Windows 清单）、`delegated/DECISIONS.md` §1
- 诚实红线：本文档只出现占位符（`<YOUR_API_KEY>`、`<PROFILE_ID>`、`<NODE_ID>` 等），绝无真实密钥、token 或账号。

## 0. 本项测的是什么（与不测什么）

- 测：一条真实出图链路全程走通 —— 前端 VideoCanvas 节点“生成” → `store.run()` → WebSocket 网关 RPC `packs.execute`（`core/src/gateway/methods.rs` 异步方法表内已存在并分发，见复盘勘误）→ Rust 侧解析出图档案、子进程环境变量传密钥 → `scripts/packs/run_pack.py` 的 `image_design` 分支调 OpenAI 兼容 `/images/generations` → 图片落盘 → 节点状态 `generating → ready`。
- 不测：批量生成、角色一致性参考图、项目持久化（A6 未做，刷新后项目仍丢失 —— 冒烟通过也不代表项目已持久化）、流式/重试/熔断（本批未做）。
- 关键纠正：`packs.execute` 这个 RPC 本来就存在，断的只是 image-design 动作分支与前端 registry 的 `declared` 状态；本批 staged 补丁补的正是这两处。因此冒烟失败时先分清是“补丁未合入”（报 `PACK_NOT_WIRED`）还是“服务商未联调”（报 `IMAGE_*` 错误码），两者排查路径完全不同。

## 1. 前置条件（全部满足才能开始第 2 步）

| # | 前置 | 核查方法 | 未满足时 |
|---|---|---|---|
| P1 | staged 补丁已合入工作分支（7 个 patch 干净应用） | 完整检出上 `git apply --check patches/*.patch` 全过；应用后与 staged 副本逐字节一致 | 停。先合补丁，不跑冒烟 |
| P2 | Rust 编译通过 | `cargo check -p marguerite-core` 通过，无 `dead_code` 警告 | 停。先修编译 |
| P3 | Rust 单测通过 | `cargo test -p marguerite-core --lib gateway::packs::tests`（含新增 7 个单测）全过；重点看夹具测试（`seed_revision: 9999` 抑制种子合并的假定） | 停。测试会直接证实或证伪该假定 |
| P4 | 前端类型检查通过 | 仓库级 `npm run typecheck` 通过 | 停。先修类型错误 |
| P5 | Noah 已提供 BYOK 密钥（见 §2） | 密钥已按 §2 方式配置，且未出现在任何文档/聊天记录里 | **停。本项为待办，不得跑** |
| P6 | 出图档案已建好 | 设置页里有一个出图模型档案（`image_output` 为真），见第 2 步 | 停。先建档案 |

> 注意：P1–P4 是 Windows 本机 / 完整检出上的工作（本环境无 cargo/rustc，无法代跑）。P5 是本项唯一的 Noah 依赖。

## 2. 配置出图档案与密钥（只写字段名与方式，不写值）

### 2.1 建出图档案（设置页）

1. 在 Marguerite 设置页新增一个模型档案，字段：
   - 档案 id：`<PROFILE_ID>`（例如 `gpt-image-1` —— 只是示例名，填 Noah 实际建的 id）
   - `base_url`：OpenAI 兼容服务商根地址（须以 `https` 开头；本地兼容端点可用回环地址）
   - 模型名：出图模型（如服务商文档所写的模型名）
   - 出图能力声明：`image_output` 为真（声明优先；未声明时按模型名保守识别 `gpt-image` / `dall-e` / `imagen` / `flux` / `sd3` / `stable-diffusion`）
   - 可选 `image_endpoint`：档案声明时优先于默认 `{base_url}/v1/images/generations`（`base_url` 已含 `/v1` 时不重复加）
2. 预期：档案保存后在设置页可见，且出图能力显示为可用。
3. 失败排查：档案不出图 → 检查 `image_output` 声明或模型名是否命中保守识别清单；换档案比重写代码优先。

### 2.2 配密钥（BYOK 解析链，密钥只进解析链，不进文档）

密钥解析链唯一实现是 `core/src/model/byok.rs` 的 `resolve_api_key_checked`，按以下顺序解析（先命中的为准）：

1. 档案 `api_key_env` 指向的环境变量；
2. 档案专属槽 `MARGUERITE_API_KEY_<PROFILE_ID>`（`<PROFILE_ID>` 为档案 id 大写形式，以实际档案 id 为准）；
3. 绑定过的全局 `MARGUERITE_API_KEY`（须 `MARGUERITE_API_KEY_BINDING` 精确绑定，否则 fail-closed 报 `KeyIssue::UnboundGlobalKey`）；
4. 档案内密文（AES-256-GCM，`mg1:` 前缀）/ 明文回退。

操作（二选一，推荐第 1 种）：

- **方式 A（推荐）：在设置页为该档案配置密钥** —— 走档案内密文存储，不碰 shell 历史。
- **方式 B（临场注入）：在当前 PowerShell 会话里设环境变量，仅对本次冒烟会话有效，关窗口即失效：**

```powershell
$env:MARGUERITE_API_KEY_<PROFILE_ID> = "<YOUR_API_KEY>"
$env:MARGUERITE_IMAGE_PROFILE = "<PROFILE_ID>"
```

> ⚠️ 红线：
> - **绝不**把密钥写进 `request.json`（会落盘）、日志、错误文本、本文档或任何聊天记录。`MARGUERITE_PACK_IMAGE_API_KEY` 是 Rust 网关在 spawn 子进程时注入的变量，**不要手动设置它** —— 手动设置不会生效于正确路径，反而容易把密钥留在 shell 历史里。
> - `ModelProfile.api_key` 带 `#[serde(skip_serializing)]`，不落 `models.json`；不要绕过这一点把密钥写进 `models.json`。
> - 密钥只在本次会话的环境变量或设置页密文槽里；冒烟结束后按 §6 清理。

### 2.3 点名档案（可选，但推荐冒烟时显式点名）

```powershell
$env:MARGUERITE_IMAGE_PROFILE = "<PROFILE_ID>"
```

- 选择优先级：`MARGUERITE_IMAGE_PROFILE` 显式点名 → 当前 active 档案（若出图）→ 首个出图档案。
- 点名的档案不出图时直接报 `IMAGE_PROVIDER_UNRESOLVED`，**不静默换家** —— 这是预期行为，不是 bug。

## 3. 冒烟步骤（精确命令）

> 执行环境：Windows 本机，Marguerite 仓库完整检出根目录。以下命令分两段：A 段是不花钱的 runner 直调（先验证链路与密钥配置），B 段是真实 UI 全链路（最终通过标准以 B 段为准）。

### A 段：runner 直调（不经过 UI，先验证密钥 + 服务商 + 落盘）

**A1. 检查 runner 自身状态：**

```powershell
python scripts\packs\run_pack.py --status
```

- 预期输出：一行 JSON，`{"ok": true, "ffmpeg": "<路径或 null>", "python": "<解释器路径>", "pptx": true/false, "openpyxl": true/false}`。
- 失败排查：`python` 找不到 → 用仓库约定的 Python 解释器（见 Windows 清单）；命令直接报 `PACK_BAD_INPUT` 以外的错误 → 先确认 `run_pack.py` 是 staged 补丁版（含 `image_design` 分支），不是桥上旧版。

**A2. 写请求文件（不含密钥 —— 密钥只走环境变量，见 §2.2）：**

```powershell
$req = @{
  packId    = "image-design"
  action    = "design"
  params    = @{ prompt = "a small white daisy on a hilltop at sunrise, watercolor"; size = "1024x1024"; nodeId = "<NODE_ID>" }
  outputDir = "$env:TEMP\marguerite-image-smoke"
} | ConvertTo-Json -Depth 5
$req | Out-File -Encoding utf8 "$env:TEMP\marguerite-image-smoke-request.json"
Get-Content "$env:TEMP\marguerite-image-smoke-request.json"
```

- 预期：文件内容与上面一致，`prompt` 非空，`size` 为三档之一（`1024x1024` / `1536x1024` / `1024x1536`），**文件里没有任何密钥字段**。
- 失败排查：`size` 不在三档内 → 后续报 `IMAGE_BAD_SIZE`，改 `size`；`prompt` 为空 → 报 `IMAGE_BAD_PARAMS`，补提示词。

**A3. 调 runner（密钥由当前会话环境变量提供，见 §2.2 方式 B；或先按方式 A 在设置页配好密钥再跑本步 —— 但直调 runner 时密钥必须在进程环境里，方式 A 的档案密文只在 Rust 网关解析链里生效，直调 runner 绕过了网关，因此 A 段必须用方式 B 把密钥放进本次会话环境变量）：**

```powershell
$env:MARGUERITE_PACK_IMAGE_API_KEY = "<YOUR_API_KEY>"
python scripts\packs\run_pack.py --request "$env:TEMP\marguerite-image-smoke-request.json"
```

- 预期输出：stdout 一行 JSON，`{"ok": true, ...}`，且 `files` 数组含一个文件路径（形如 `<outputDir>\<NODE_ID>.png`，扩展名由图片魔数定）；**stdout 里不出现密钥原文**。
- 失败排查（按错误码）：
  - `IMAGE_PROVIDER_UNRESOLVED` → `imageEndpoint`/`model` 缺失：检查档案是否解析出图（Rust 侧未参与直调时，`image_cfg` 由请求文件提供 —— 直调需在请求 JSON 里补 `image` 字段，见 A3 注；若不确定，直接跳到 B 段走真实网关路径）。
  - `IMAGE_AUTH_FAILED`（上游 401/403）→ 密钥错或未绑定：重核 §2.2 的解析链，确认 `MARGUERITE_API_KEY_BINDING` 与档案 id 一致；**不要**把上游错误体原文贴进任何记录（runner 已屏蔽错误体回显）。
  - `IMAGE_QUOTA_EXCEEDED`（上游 429）→ 额度不足或被限流：稍后重试，或换有额度的档案；不要连续重试撞限流。
  - `IMAGE_TIMEOUT`（>120s）→ 上游慢：单次重试一次，仍超时则记录后停手，不要循环重试。
  - `IMAGE_GENERATE_FAILED` → 上游返回了非图片/空数据/不可解析响应：检查 `image_endpoint` 是否指向 OpenAI 兼容端点；非兼容端点需另加分支，不在本批范围。
  - `PACK_NOT_WIRED` → `run_pack.py` 是桥上旧版（无 `image_design` 分支）：停，先合补丁（P1）。
- A3 注：直调 runner 时，`image_cfg`（`model` / `imageEndpoint`）须由调用方放进请求 JSON 的 `image` 字段（Rust 网关在真实链路里会代填）。若请求 JSON 里没有 `image` 字段，直调会报 `IMAGE_PROVIDER_UNRESOLVED` —— 这是直调方式的局限，不是服务商问题；此时以 B 段为准。

**A4. 校验产物落盘与图片魔数：**

```powershell
$files = Get-ChildItem "$env:TEMP\marguerite-image-smoke" -Recurse -File
$files | Select-Object Name, Length, LastWriteTime
python -c "import sys; p = sys.argv[1]; d = open(p,'rb').read(12); print('PNG' if d.startswith(b'\x89PNG\r\n\x1a\n') else 'JPEG' if d.startswith(b'\xff\xd8\xff') else 'WEBP' if d.startswith(b'RIFF') and d[8:12]==b'WEBP' else 'NOT-AN-IMAGE')" "$($files[0].FullName)"
```

- 预期：目录下恰好 1 个文件（`<NODE_ID>.png|jpg|webp`），字节数 > 0；魔数打印 `PNG` / `JPEG` / `WEBP` 之一；用系统图片查看器能打开。
- 失败排查：`NOT-AN-IMAGE` → runner 的魔数校验本应拒收（不落盘），若已落盘说明用的是旧版 runner，先合补丁；文件 0 字节 → 上游返回空数据，见 A3 的 `IMAGE_GENERATE_FAILED` 排查；目录为空 → 看 A3 的 stdout 错误码，不要只看目录。

### B 段：真实 UI 全链路（通过标准以本段为准）

**B1. 进 `/modes/video`，点 Shot 1 的 Regenerate this shot：**

- 预期：节点状态 `generating` → `ready`；`packs/image-design/<时间戳>-design/` 下出现真实 png（每次执行新时间戳目录，同一节点重生成不覆盖旧文件）。
- 失败排查：节点 `failed` → 看横幅错误码，按 §4 错误码表排查；横幅仍写“packs.execute 内核 RPC 尚未接入” → 前端是旧版 `store.ts`（staged 补丁已把这句过时文字改掉），先合补丁。

**B2. 校验真实落盘位置与魔数：**

```powershell
$root = "<workspace-root>\packs\image-design"
Get-ChildItem $root -Recurse -File | Sort-Object LastWriteTime -Descending | Select-Object -First 5 FullName, Length, LastWriteTime
```

- 预期：最新时间戳目录下有 `<NODE_ID>.png`（或 `.jpg`/`.webp`，由魔数定），字节数 > 0，魔数校验同 A4，能打开。
- 另查：`request.json`（落盘在该次输出目录内）里**无密钥原文** —— 用文本搜索核对（搜密钥前 4 位以外的特征串时不得把完整密钥贴进命令历史；最稳妥是搜 `MARGUERITE_PACK_IMAGE_API_KEY` 与 `api_key` 字段名，确认其不存在）。

**B3. 拔掉密钥再点一次（负向验证）：**

- 操作：清掉本次会话的环境变量（`Remove-Item Env:\MARGUERITE_API_KEY_<PROFILE_ID>`）并在设置页移除该档案密钥（如用方式 A 配的），再点一次同一镜头生成。
- 预期：节点 `failed`，横幅为 `IMAGE_AUTH_FAILED`，不假装成功；不生成新文件。
- 失败排查：拔掉密钥后仍成功 → 密钥还缓存在别处（另一环境变量槽 / 全局绑定密钥 / 档案密文），逐项排查解析链（§2.2），直到负向验证确实失败为止 —— 否则“密钥已拔”这个前提就是假的。

**B4. 同一镜头再点一次（不覆盖验证）：**

- 预期：新时间戳目录，旧文件原样保留；节点再次 `ready`。
- 失败排查：旧文件被覆盖 → 输出目录纪律被破坏，停手并记录（Rust 侧 `record_artifact_with_session` 与时间戳目录逻辑需复查）。

**B5. 点名档案验证（`MARGUERITE_IMAGE_PROFILE`）：**

```powershell
$env:MARGUERITE_IMAGE_PROFILE = "<PROFILE_ID>"
```

- 预期：生成走该档案（可从落盘 `request.json` 的 `provider`/`model` 字段核对，不含密钥）；把 `<PROFILE_ID>` 换成一个**不出图**的档案 id 再点一次 → 报 `IMAGE_PROVIDER_UNRESOLVED`，不静默换家。
- 失败排查：点名不出图却成功出图 → 选择优先级逻辑被绕过，停手并记录（这是 fail-closed 语义被破坏，比失败更严重）。

## 4. 错误码速查表

| 错误码 | 含义 | 排查方向 |
|---|---|---|
| `IMAGE_PROVIDER_UNRESOLVED` | 无可用出图档案 / 点名档案不出图 / 配置不完整 | 建档案、检查 `image_output` 声明、核对 `MARGUERITE_IMAGE_PROFILE` |
| `IMAGE_BAD_PARAMS` | 提示词为空 | 补提示词 |
| `IMAGE_BAD_SIZE` | 尺寸不在三档内 | 改为 `1024x1024` / `1536x1024` / `1024x1536` |
| `IMAGE_AUTH_FAILED` | 上游 401/403 | 密钥错 / 未绑定 / 档案密文未配（见 §2.2） |
| `IMAGE_QUOTA_EXCEEDED` | 上游 429 | 额度不足 / 限流，稍后重试或换档案 |
| `IMAGE_TIMEOUT` | 生成超时 >120s | 单次重试，仍超时则停手记录 |
| `IMAGE_GENERATE_FAILED` | 上游非图片 / 空数据 / 不可解析 / 非兼容端点 | 检查 `image_endpoint` 是否 OpenAI 兼容 |
| `PACK_NOT_WIRED` | 旧版 runner / 旧版 registry（补丁未合入） | 停，先合补丁（P1） |
| `PACK_RPC_PENDING` | RPC 调用抛错（前端 harness 语义） | 看 `error` 原文，不再出现“未接入”即为新版 |

## 5. 通过标准（什么算跑通）

全部满足才算跑通，缺一项即未通过：

1. B1 节点 `generating → ready`，无假成功；
2. B2 真实 png 落盘在 `packs/image-design/<时间戳>-design/` 下，字节数 > 0，魔数校验通过，能打开；
3. B2 `request.json` 里无密钥原文，stdout/日志里无密钥原文；
4. B3 拔密钥后确实失败（`IMAGE_AUTH_FAILED`），不生成新文件；
5. B4 重生成不覆盖旧文件（新时间戳目录）；
6. B5 点名档案生效，点名不出图时报 `IMAGE_PROVIDER_UNRESOLVED` 不换家。

> A 段通过不等于整项通过 —— A 段只证明 runner + 服务商通，B 段才证明 Rust 网关 + 前端 + 产物校验全程通。

## 6. 清理（跑完必做）

```powershell
Remove-Item Env:\MARGUERITE_PACK_IMAGE_API_KEY -ErrorAction SilentlyContinue
Remove-Item Env:\MARGUERITE_API_KEY_<PROFILE_ID> -ErrorAction SilentlyContinue
Remove-Item Env:\MARGUERITE_IMAGE_PROFILE -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force "$env:TEMP\marguerite-image-smoke" -ErrorAction SilentlyContinue
Remove-Item -Force "$env:TEMP\marguerite-image-smoke-request.json" -ErrorAction SilentlyContinue
```

- 另：若用方式 A 在设置页配了密钥，冒烟结束后由 Noah 决定是保留（日常使用）还是移除（仅冒烟用）；**不要**把决定写成默认保留。
- 冒烟产物（`packs/image-design/<时间戳>-design/` 下的真实图片）默认保留 1 份作通过证据，其余由 Noah 决定删留；不要批量删除通过证据。
- 清理后核查：新开一个 PowerShell 会话，`Get-ChildItem Env: | Select-String "MARGUERITE"` 应不再出现本次冒烟设过的密钥类变量（`MARGUERITE_IMAGE_PROFILE` 为非敏感配置，可留可清）。

## 7. 待 Noah 提供的部分（未提供则本项为待办）

| 待提供项 | 用途 | 未提供时的状态 |
|---|---|---|
| BYOK 密钥（OpenAI 兼容出图服务商） | §2.2、A3、B1 的真实调用 | **本项待办，不得跑** |
| 出图档案 id 与模型名（若 Noah 希望用指定档案） | §2.1、§2.3 点名验证 | 可用任意已建出图档案代替，但须 Noah 确认用哪家计费 |
| 冒烟额度上限（跑几次、花多少） | B1–B5 共约 4–5 次真实生成 | 未明确时默认只跑通过标准所需的次数，不批量生成 |

## 8. 记录模板（跑完填写，附在总清单后）

- 执行日期 / 执行人：
- 档案 id / 模型（不写密钥）：
- A 段结果（A1–A4 各步 ok/失败 + 错误码）：
- B 段结果（B1–B5 各步 ok/失败 + 错误码）：
- 落盘文件（相对路径 + 字节数 + 魔数）：
- 负向验证（B3）结果：
- 未通过项与下一步：
