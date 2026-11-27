# 2026-11-17 链 5（一句话生成图片）端到端验证

> 目标：证伪/证实「在对话页发一句话 → 模型调用工具 → 产物落盘 → 界面可见」这条范式。
> 结论：**通了**（在本地 mock provider 上完整跑通，零真实费用）。
> 零源码提交；除下述两处修复外未改动产品代码。

## 1. 环境（全部隔离）

| 件 | 值 |
|---|---|
| 网关 | `pyengine/.venv/Scripts/opensquilla.exe gateway run --bind 127.0.0.1 --port 18821 --config <隔离 config.toml>` |
| HOME / STATE | `temp/2026-11-17-chain5-probe/gw2/{home,data/state}` |
| 模型 provider | `[llm] provider="custom" base_url=http://127.0.0.1:18813/v1`（本地 mock） |
| 图片 provider | `[image_generation] enabled=true primary="openai/mock-image"` + `[image_generation.providers.openai] base_url=…/v1` |
| 前端 | `npm run dev -- --host localhost --port 18812`（**必须 localhost**，IP 会 403） |
| mock | `temp/2026-11-17-chain5-probe/mock_provider.py`：`/v1/chat/completions`（含 tool_call）+ `/v1/images/generations`（返回 1×1 PNG b64） |

关键配置陷阱（已踩实）：
1. `state_dir` 不能写在 `[llm]` 表后面（TOML 作用域 → pydantic `extra_forbidden`），改用 `OPENSQUILLA_STATE_DIR`。
2. 自定义 provider 默认上下文窗口太小：工具 schema 48k 字符 + system prompt 36k 字符会被判
   `provider_request_too_large`。必须加 `[models.<provider>."<model>"] context_window = 131072`。
3. 没配图片 provider 时 `image_generate` 会被**正确隐藏**（`policy_runtime.py:139` 的
   `if not caps.image_generation: denied_tools |= _IMAGE_GENERATION_TOOL_NAMES`）——
   这不是缺陷，是能力门禁。

## 2. 实测结果（`PROBE_EXIT=0`）

输入（对话页一句话）：`请生成一张图片：一只戴着帽子的猫，柔光`

- 出站帧：`chat.send` **1 次**（无重复发送）、`artifacts.list` 3 次
- mock 侧：`POST /v1/images/generations` **1 次**；`POST /v1/chat/completions` 3 次
- 产物落盘：`temp/.../gw2/data/state/workspace/generated-image-68cb91eb916f.png`（真实文件）
- 界面渲染（`replyTextSample` 原文）：
  - `Turn ended · 34s`｜`First output 20s`｜**`First tool 3.8s`**｜**`Tools 1 call(s)`**
  - `Used tools` + 产物名 `generated-image-68cb91eb916f.p…`
  - 过程 toast：`Waiting for a tool to finish · 16s`
- 正文长度 929 → 1042。

⇒ **「一句话 → 工具调用 → 产物落盘 → 界面可见（含工具计时与产物名）」整链成立。**

## 3. 过程中修掉/发现的问题

### 3.1 已修：发送被项目门禁拦下时零解释（B1）
`useChatSend.onSend` 在被 `validateActiveProjectBeforeSend` 拦下时静默 `return`。现在：
- `refreshedActiveProjectBlocksSend()` 返回**原因字符串**（`workspace-required` / `session-changed` /
  `preflight-failed`）而不是 bool；
- `onSend` 在拦截时就地 toast（6 语言键 `chat.toast.workspaceRequiredBeforeSend` /
  `chat.toast.sendBlockedPreflight`），草稿仍保留；
- 单测：`useChatSend.attachments.test.ts` 138 passed（新增 1 条），`vue-tsc` 干净。

### 3.2 已修：选完「使用默认工作区」仍被判 `workspace-required`
`useChatProjectController`：草稿→真实会话的 `sessionKey` 在「点按钮」与「自动重发」之间变化，
按 key 记忆的放行失效。新增**一次性放行** `defaultWorkspaceAllowOnce`：点过就放行下一次校验，
用完即焚，绑定成功后清理，不泄漏到其它会话。

### 3.3 待查：一次点击产生多条同文案 toast
修复前的采集里，**两次点击出现 3 条** `workspace-required` toast。成功路径下 `chat.send` 只有 1 次，
所以不是重复发送；但「一次点击触发多次 onSend」仍需确认（E1 未定位），
影响仅限阻断态提示重复，列为 P2。

## 4. 未覆盖

- 真实 provider（本机 `.env` 的 `MARGUERITE_API_KEY`）**未跑**：它属于 Rust core 的凭据，
  pyengine 侧 provider 需要 `TOKENRHYTHM_API_KEY` 之类，名字未映射（见
  `docs/audit/2026-11-17-send-path-verdict.md` §8）。
- 产物面板可点开/预览未验证（只验证了 `artifacts.list` 调用与文件名回显）。
- 图片质量不可评（mock 返回 1×1 PNG）；真实出图需真实图片 provider。
