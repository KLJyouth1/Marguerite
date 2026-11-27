# 玛格丽特工作台 · 基于真实使用轨迹的能力体检（2026-11-15）

> 证据来源：仓库内 `artifacts/`、`docs/`、`pyengine/`、`core/`、`gui/`、`webui/` 的实际文件与读数，
> 不引用会话记忆里的结论。每条问题都挂「文件 + 行号」或「读数文件」。
> 四类「假成功」定义：
> **A 声明没做**（自述/文档/工具描述声称有，实现没有）、**B 接口没接**（实现存在但调用面无通路）、
> **C 逻辑错**（实现存在但顺序/判据错）、**D 一触发就静默**（失败或降级不上报）。

---

## 1. 问题清单

### P1 · webui 构建产物副本优先级：C + D —— **本批已修**

| 项 | 内容 |
|---|---|
| 现象 | `npm run build` 成功、`webui/dist` 确实更新，界面仍是旧版 |
| 原实现 | 候选顺序固定为 `resource_dir → exe 同级 → exe 上溯 6 级 → cwd`，取**第一个**含 `index.html` 的（[lib.rs](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L5314-L5318) 改造前） |
| 现场 | `E:\cargo-target\debug\webui\dist`（exe 旁旧副本）排在仓库 `webui/dist` 之前 → 命中旧副本（[runtime-acceptance.md](file:///d:/Downloads/Marguerite/artifacts/agent-layer/runtime-acceptance.md#L69-L95)，第 3 节逐路径探测表） |
| 归类 | C（顺序优先于新鲜度）+ D（日志只报「使用 x」，没有任何副本不一致的提示） |
| 判据 | 三份副本的 `webui-artifact-manifest.json` 的 `sourceFingerprint` 才是一份构建的身份；探测顺序不是 |

### P2 · 打包改写点写错位置：C —— 已被 Step 5e 修正，留作回归样本

| 项 | 内容 |
|---|---|
| 现象 | 在该盖章的地方盖章，但**真正复制资源的步骤在它之后**，改完等于没改 |
| 证据 | `package_channel.ps1` 现在明确写着「不在这里盖章」及其理由（[package_channel.ps1](file:///d:/Downloads/Marguerite/scripts/package_channel.ps1#L177-L181)）；真正的盖章在 Step 4 复制之后、Step 5c 原生重写之后（[package_full.cmd](file:///d:/Downloads/Marguerite/scripts/package_full.cmd#L414-L425)），读回校验在打包器之后、读的是**真正随包走的那棵树**（[package_full.cmd](file:///d:/Downloads/Marguerite/scripts/package_full.cmd#L470-L477)） |
| 归类 | C（执行顺序错） |
| 状态 | 已修（有写回 + 读回两半）。**残留风险**：修复靠「注释 + 两道闸」，缺一条「任何人都不能在 `package_channel.ps1` 里再写字」的静态门禁 |

### P3 · 侧车被复用 → 新接口不生效：B + D —— **本批已加可见化（不自动重启）**

| 项 | 内容 |
|---|---|
| 机制 | 复用已在运行的侧车是**有意设计**（避免抢锁）：`attach()` 不 spawn，只起守护任务（[sidecar.rs](file:///d:/Downloads/Marguerite/core/src/pyengine/sidecar.rs#L986-L1040)） |
| 后果 | 改了 pyengine 的 RPC、重启桌面壳，回答请求的仍是跑旧字节的老进程；`/health` 永远 200，**全程绿灯** |
| 旁证 | 历史会话已记录该性质：「stale sidecar (running old code) persists across gateway restarts」（[06.md](file:///d:/Downloads/Marguerite/artifacts/trae-export-2026-11-02/a2clean/06.md#L4142)） |
| 归类 | B（调用面没有「新鲜度」这条通路）+ D（旧代码不报错、不告警） |

### P4 · 测量口径混用 → 假读数与真证据并存：C + D（部分已修）

| 项 | 内容 |
|---|---|
| 0.167 作废 | 整片 spec 的 `segment_checks` 窗口是分镜**意图**（`[0,5][5,8][8,10]`），成片实际切点是 `0–5.5 / 5.5–6.958 / 6.958–9.958`；窗口跨段 → `sh02.face_detected_ratio=0.167` 无意义，v2 用真实窗口复算得 **0.2286**（[design-2026-11-15.md](file:///d:/Downloads/Marguerite/artifacts/studio/design-2026-11-15.md#L486-L488)、[同文件](file:///d:/Downloads/Marguerite/artifacts/studio/design-2026-11-15.md#L511-L529)） |
| 两把尺子 | LRA 在同一份交付里先报 2.7 LU、后报 5.8 LU（[L404](file:///d:/Downloads/Marguerite/artifacts/studio/design-2026-11-15.md#L404) vs [L469-L472](file:///d:/Downloads/Marguerite/artifacts/studio/design-2026-11-15.md#L469-L472)），差异来自「旧声轨 vs 重做声轨」，但两份读数并排出现时没有口径标签，读者会当成同一物的两次测量 |
| 检测器失效却与结论并列 | 侧脸段 FaceLandmarker 检不出（`0.708`），而逐帧红线图证明 72/72 帧整脸在框；两套口径已并列但**没有机器可读的「检测器失效」标记**（[design-2026-11-15.md](file:///d:/Downloads/Marguerite/artifacts/studio/design-2026-11-15.md#L387-L388)） |
| 归类 | C（窗口与切点不同源）+ D（检测器失效只写在散文里，读数是裸数字） |
| 状态 | v2 spec 已按实测切点建立；**残留**：窗口仍是**手填**，没有任何工具从实测切点投影，下一次换片必然重犯 |

### P5 · 视频参数不可信：A + C

| 项 | 内容 |
|---|---|
| 声明没做 | `video_generate` 工具声明 `duration/size/fps/...` 可选，实现只是把它们并进请求体（[video_gen.rs](file:///d:/Downloads/Marguerite/core/src/tools/video_gen.rs#L422-L441)、schema 在 [L581-L598](file:///d:/Downloads/Marguerite/core/src/tools/video_gen.rs#L581-L598)），**从不回读产物**核对时长/帧数/分辨率 |
| 逻辑面 | `duration` 只是一个键名；不同服务商认 `duration` / `seconds` / `num_frames`，同名不同义时工具无法察觉 |
| 归类 | A（描述暗示「可指定时长」）+ C（没有任何「请求 vs 产物」的判据） |
| 现场 | 同一交付里 240 帧→239 帧、9.958 s 的改动全靠人工 ffprobe，工具链不参与（[design-2026-11-15.md](file:///d:/Downloads/Marguerite/artifacts/studio/design-2026-11-15.md#L479-L482)） |

### P6 · i2v 只锁首帧、不锁运动：A（把「首帧一致」当成「构图稳定」）

| 项 | 内容 |
|---|---|
| 证据 | 「i2v 只锁首帧，不锁运动。首帧逐像素一致 ≠ 段内构图稳定：S1 段内推近 +221.5%、S2 +304.6%，一条『锁定构图』的提示词挡不住默认运镜。验收要看段内尺度曲线，不看首帧。」（[design-2026-11-15.md](file:///d:/Downloads/Marguerite/artifacts/studio/design-2026-11-15.md#L538-L539)） |
| 身份 | 同片三镜「服装/围巾/甲板对上了，脸是两个人」，属 provider 的 i2v 身份保持上限（[REPORT.md](file:///d:/Downloads/Marguerite/artifacts/studio-acceptance/REPORT.md#L41-L49)） |
| 归类 | A（能力被写成「图生视频」即隐含运动可控） |

### P7 · 托盘图标对 UIA 不可见 → 菜单只能单测取证：B

| 项 | 内容 |
|---|---|
| 证据 | 通知区图标无名称、无 chevron 溢出入口、键盘焦点进不去 → 「缺一个可见的托盘图标定位手段」，右键外观**未验证**（[runtime-acceptance.md](file:///d:/Downloads/Marguerite/artifacts/agent-layer/runtime-acceptance.md#L97-L134)） |
| 现状 | 代码级两层已跑绿（规格 + 分发 8 项单测），但「用户眼睛看到的菜单」只能靠人 |
| 归类 | B（缺「定位图标」这条接口；不是菜单不存在） |

### P8 · 半隔离：C + D（部分已修）

| 项 | 内容 |
|---|---|
| 机制 | 只设 `MARGUERITE_DATA_DIR` / `MARGUERITE_CONFIG_DIR` 时，Python 侧车状态仍指向真实 `~/.opensquilla/state`（[upgrade_guard.rs](file:///d:/Downloads/Marguerite/core/src/persistence/upgrade_guard.rs#L2807-L2835)） |
| 残留 | 这条告警挂在 `default_paths()`（升级预检路径）里；**普通网关启动不经过它**，所以日常启动仍然静默 |
| 已修的一半 | `instances/<port>.json` 改为跟随数据目录 + 陈旧清理（[runtime-acceptance.md](file:///d:/Downloads/Marguerite/artifacts/agent-layer/runtime-acceptance.md#L159-L171)） |
| 归类 | C（判定放错路径）+ D（日常启动无提示） |

> 门禁自身缺陷（G01–G06）与 `session.thinking` 镜像无消费（D18）已登记在
> [2026-11-09-known-defects-backlog.md](file:///d:/Downloads/Marguerite/docs/audit/2026-11-09-known-defects-backlog.md#L41-L52)，本文不重复计数。

---

## 2. 联网对标（只写「别人怎么解 → 能否融合 → 代价」）

### 2.1 陈旧构建产物遮蔽新产物（对应 P1）

- **别人怎么解**：Turborepo / Nx 把「任务输入」哈希成 fingerprint，缓存命中以哈希为准而不是路径或时间；Turborepo 还对远端缓存产物做 HMAC-SHA256 签名，验签失败按 miss 处理（[Turborepo Caching](https://turborepo.org/docs/crafting-your-repository/caching)、[Remote Caching](https://turborepo.dev/docs/core-concepts/remote-caching)、[Nx 计算缓存](https://20.nx.dev/ci/features/remote-cache)）。
- **能否直接融合**：能，且我们**已经有指纹**（`webui-artifact-manifest.json` 的 `sourceFingerprint`，[verify-dist.mjs](file:///d:/Downloads/Marguerite/webui/scripts/verify-dist.mjs#L14-L20)）。缺的只是「启动时按指纹择优 + 不一致必须出声」。
- **代价**：低。不需要引入 Turborepo/Nx 任何依赖（两者 MIT，但引入会改写构建链）；只借思想。
- **本批做法**：按 manifest mtime 选最新构建，指纹不一致时打警告并列出被忽略的副本。

### 2.2 陈旧进程（侧车/插件）不重启（对应 P3）

- **别人怎么解**：VS Code 更新扩展后**明确提示** `Restart Extensions` / `Reload Window`，不自作主张杀进程；重连是显式动作（[Extension Marketplace 文档](https://code.visualstudio.com/docs/configure/extensions/extension-marketplace)、[Restart VS Code](https://tms-outsource.com/blog/posts/how-to-restart-vs-code/)）。
- **能否直接融合**：能。把「进程活着但跑旧字节」变成 `/ready` 上的一个布尔字段，由壳一次性告警 —— 与本仓库「不自动杀进程」的约束一致。
- **代价**：低（已落地）。真正自动重启仍需「在飞 turn 是否可中断」的产品决策，本轮不做。

### 2.3 i2v 只锁首帧（对应 P6）

- **别人怎么解**：Kling 提供 **start + end frame** 双端锚定（`start_image_url` / `end_image_url`），并支持参考主体做角色一致性（[fal.ai Kling 文档](https://fal.ai/models/fal-ai/kling-video/v3/4k/image-to-video)、[阿里云百炼 Kling 参数](https://help.aliyun.com/en/model-studio/kling-video-generation-api-reference)）；开源侧 Wan2.2-Fun-Inp / FLF2V 在扩散过程内部对 t=0 与 t=1 同时施加边界条件（[ComfyUI Wan2.2](https://docs.comfy.org/tutorials/video/wan/wan2_2)、[FLF2V 工作流](https://comfy.org/zh-TW/workflows/video_wan2_2_14B_flf2v-7016f027bcf1/)）。
- **许可**：Wan2.2 系列 **Apache-2.0，明确可商用**（ComfyUI 官方页原文）。
- **能否直接融合**：两条路 —— ①**选型硬指标**：视频档案必须声明 `supports_end_frame` / `supports_reference_subject`，不支持的模型在 UI 上直接标「仅首帧」；②**本地兜底**：接 Wan2.2 FLF2V 做「首尾帧约束」的离线出片。
- **代价**：①低（档案字段 + 提示）；②高（ComfyUI 运行时与显存，绝不能进 MSI 主包，只能作为可选组件）。

### 2.4 托盘图标不可定位（对应 P7）

- **别人怎么解**：Win32 官方提供 `Shell_NotifyIconGetRect`，用注册时的 `NOTIFYICONIDENTIFIER` 直接取图标**屏幕矩形**（[Shell_NotifyIconGetRect](https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyicongetrect)、[通知区域](https://learn.microsoft.com/zh-cn/windows/win32/shell/notification-area)）；UIA 名字缺失时也可用 `IAccPropServices` 注解补名（[命名 UI 元素](https://learn.microsoft.com/fr-ch/windows/win32/winauto/ensure-that-ui-elements-are-named-correctly)）。
- **能否直接融合**：能。`Shell_NotifyIconGetRect` 是系统 API，无许可问题；注册托盘时保存 identifier，加一个诊断命令返回 rect，就能「精确点一次」而不是瞎点。
- **代价**：低（一个 Win32 调用 + 一条命令）。

### 2.5 视频时长不可信（对应 P5）

- **别人怎么解**：成熟交付链把「元数据存活」和「时长真值」分成两道闸，用 `ffprobe` 对**产物**（不是 provider 回执）取 `nb_frames` / `duration` 再与请求比对（[ffprobe 时长/采样率校验矩阵](https://www.gamineai.com/blog/ffprobe-duration-sample-rate-verification-matrix-highlight-reel-audio-2026)）。
- **能否直接融合**：能，且本仓库已有 ffprobe 调用面（`core/src/tools/media.rs`）。缺的是把它接进 `video_generate` 的**返回路径**。
- **代价**：中（需要产物落盘后再探测一次，且要处理「上游给的是 m3u8/重定向」的情况）。

---

## 3. Plan（按 影响面 × 成本 排序，3 批）

口径统一说明：
- 「生效」= 请求参数与**产物实测**一致，不是 provider 返回 200。
- 「陈旧」= 磁盘源码最新 mtime > 进程启动时刻 + 2 s（写成常量 `DEFAULT_GRACE_SECS`）。
- 「新鲜副本」= `sourceFingerprint` 不同时取 manifest mtime 新者；相同时退回探测顺序（确定性）。

### 第 1 批（本批已落地，成本低 / 影响面：每一次前端与后端改动）

| 改动 | 类型 | 验收读数 |
|---|---|---|
| `resolve_webui_dir` 改为「按构建新鲜度择优 + 副本不一致必须告警」 | **自研**（借 Turborepo 指纹思想，不引依赖） | `cargo test -p marguerite-gui --lib webui_dir_freshness` → **5 passed**；其中 `legacy_probe_order_would_have_picked_the_stale_copy` 在同一 fixture 上钉死「改前选旧、改后选新」 |
| pyengine `/ready` 增 `started_at` / `code_stale` / `code_newer_files`，壳侧一次性告警 | **自研**（VS Code 只提示重启；我们把它做成可机读字段） | `pytest pyengine/tests/test_code_freshness.py` → **7 passed**；`cargo test -p marguerite-core --lib stability_hardening_tests` → **10 passed**（含 2 条新增） |

### 第 2 批（成本中 / 影响面：视频交付可信度、桌面端可验证性）

| 改动 | 类型 | 验收读数 |
|---|---|---|
| `video_generate` 落盘后用 ffprobe 回读 `duration/fps/宽高/帧数`，与请求比对；不一致时结果带 `param_mismatch` 明细（不静默成功） | **融合**（ffprobe 校验矩阵做法） | 同一提示词 `duration=5` 与 `=10` 各跑 3 次：产物时长偏差 ≤1 帧记 `MATCH`，否则记 `MISMATCH`（读数落 `artifacts/video-param-audit-*/`） |
| 视频档案增 `supports_end_frame` / `supports_reference_subject`；不支持的模型在 UI 标「仅首帧」 | **自研**（Kling/Wan 的能力事实，落到本地档案契约） | 能力矩阵渲染截图；同一档案在 UI 与 RPC 回包里的字段一致 |
| 托盘注册时保存 `NOTIFYICONIDENTIFIER`，新增诊断命令返回 `Shell_NotifyIconGetRect` 的屏幕矩形 | **融合**（Win32 官方 API） | 命令输出 rect；按 rect 右键一次后，枚举 `#32768` 菜单窗口数 = 1；菜单项数与 `tray_menu` 规格一致 |

### 第 3 批（成本中高 / 影响面：测量可信度、门禁可信度）

| 改动 | 类型 | 验收读数 |
|---|---|---|
| studio spec 的 `segment_checks` 窗口改为**从实测切点自动投影**（禁止手填），读数带 `spec_version` 与 `window_source=measured` | **自研**（把「投影 spec」从人工流程变成工具） | 对 v2 成片重跑：`sh02.face_detected_ratio` 用投影窗口复算 = 0.2286，与逐帧红线图结论一致率 100%（目标验收读数；边界：仅限 v2 成片 sh02 单段，且 0.2286 复算未跑——见 §6.1「未跑」；投影逻辑另有 8 条单测） |
| 检测器失效标记：`face_detected_ratio` 旁必须有 `detector_status=blind|ok` 与替代证据指针 | **自研** | 侧脸段读数带 `detector_status=blind`，不再出现裸数字 |
| 半隔离告警从 `default_paths()` 前移到**普通启动路径**（网关/sidecar 启动时判定一次） | **自研** | 只设 `MARGUERITE_DATA_DIR` 启动 → 日志出现 WARN 且 `/ready` 带 `half_isolated=true` |
| G01/G02 门禁接线（脚本零调度点 → `verify.sh` 真实调用行 + manifest 两处成立） | 融合（既有门禁体系） | `verify.sh` 实际执行行 grep 命中；`gate-guard-manifest.json` 两条记录 |

> 明确不做：自动杀侧车重启（在飞 turn 会丢，属产品决策）；把像素截图升成电脑操控主路线
> （`pixel_evidence.rs` 已把像素降级为证据轨，升格会削弱唯一强断言的 UIA 面）。

---

## 4. 第 1 批执行记录（改前 / 改后）

### 4.1 webui 副本择优

- 改前：`candidates.into_iter().find(|p| p.join("index.html").is_file())` —— 顺序优先。
- 改后：[lib.rs](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L5314-L5433) 的 `probe_webui_candidates` + `pick_freshest_webui` + 告警日志。
- 读数（2026-11-15 本机）：

```
cargo test -p marguerite-gui --lib webui_dir_freshness
running 5 tests
... legacy_probe_order_would_have_picked_the_stale_copy ... ok
... fresh_build_wins_even_when_probe_order_prefers_the_stale_copy ... ok
test result: ok. 5 passed; 0 failed; 87 filtered out
```

  同一组 fixture（旧副本 1_700_000_000 / 真源 1_700_000_900，且旧副本排在前面）：
  **旧规则 → Some(0)（旧副本）**，**新规则 → Some(1)（真源）**，两条断言同文件互证。

- 当前三份副本的实际指纹（证明本机此刻是一致的，修复针对的是「不一致时」）：

```
webui\dist                     manifestSHA16=6CDC6B17CBC3D20D  fp=a093a6ff7533cdab
gui\src-tauri\webui\dist        manifestSHA16=6CDC6B17CBC3D20D  fp=a093a6ff7533cdab
E:\cargo-target\debug\webui\dist manifestSHA16=6CDC6B17CBC3D20D  fp=a093a6ff7533cdab
```

### 4.2 侧车代码陈旧可见化

- 改前：`/ready` 只回 `ready/status/uptime_ms/stalled`（[app.py](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/gateway/app.py#L167-L188) 改造前），壳只读状态码，不读 body。
- 改后：`/ready` 增 `started_at` / `code_stale` / `code_newest_mtime` / `code_newer_files`（TTL 30s 缓存，避免每 2s 遍历 1000+ 文件）；壳在探活成功时解析 body，`code_stale=true` 只告警一次（[sidecar.rs](file:///d:/Downloads/Marguerite/core/src/pyengine/sidecar.rs#L1801-L1875)）。
- 读数：

```
pytest pyengine\tests\test_code_freshness.py -q
7 passed in 5.31s

cargo test -p marguerite-core --lib stability_hardening_tests
10 passed; 0 failed   (含 stale_sidecar_payload_yields_the_newer_files / fresh_sidecar_payload_is_not_flagged)

# 真实源码树读数（pyengine/src/opensquilla，1074 个 .py）
started_now      -> {'stale': False, 'started_at': 1794754650.289, 'code_newest_mtime': 1794754604.598}
started_1h_ago   -> stale True  newest 1794754604.598
                    files ['gateway\\app.py', 'gateway\\code_freshness.py', 'gateway\\content_index.py']

# 导入自检
app import OK; probe = CachedProbe
```

### 4.3 未跑 / 未验证（如实记录）

- 未跑：整包 `cargo test`（全量 `--lib` 本就有 3 条已知 flaky，见 backlog G 节）、`verify.sh`、打包链。
- 未跑：真实启动壳 + 真实侧车复用的端到端验证（需要构建 GUI 并隔离 5 个环境变量；本批只做了单元与函数级读数）。
- 未验证：托盘右键外观（P7，仍缺定位手段，需求在第 2 批）。
- 未验证：视频参数回读（P5，第 2 批）。

---

## 5. 第 2 批执行记录（video 回读 / 尾帧能力位 / 托盘定位）

### 5.1 P1 的**真实现场复现**（不是合成 fixture）

第 1 批的单元测试用的是构造数据；本批做完 `npm run build` 之后，三份副本在磁盘上
真的分叉了，这就是「构建成功、界面仍旧」的现场：

| 副本 | index.html mtime | 文件数 | sourceFingerprint |
|---|---|---|---|
| `webui/dist`（真源，刚构建） | 2026-11-16 08:43:53 | 311 | `229711d53f163d1d…` |
| `gui/src-tauri/webui/dist`（暂存） | 2026-11-15 23:13:35 | 309 | 无 manifest |
| `E:\cargo-target\debug\webui\dist`（exe 旁） | 2026-11-15 23:13:35 | 2315 | `a093a6ff7533cdab…` |

- **旧规则**：开发态 `resource_dir` = exe 目录 → 第一个候选命中 exe 旁副本 →
  界面比真源**旧 9.5 小时**。
- **新规则**：按 manifest / index 的构建时刻取最新 → 命中 `webui/dist`。
- 副产物：内容不一致时日志会点名被忽略的副本，不再「一切正常」。

### 5.2 视频参数回读（P5：A + C）

| 项 | 内容 |
|---|---|
| 位置 | [video_gen.rs](file:///d:/Downloads/Marguerite/core/src/tools/video_gen.rs#L455-L600) 的 `VideoFacts` / `parse_video_facts` / `compare_requested` / `probe_video_file` |
| 判据 | 时长 ±1 帧（按实测帧率折算，兜底 24fps）＋ 50ms 封装余量；帧率 ±0.01；`size` 必须精确相等；`resolution=720p/1080p/2k/4k` 只比高度 |
| 结果字段 | `probe{duration_s,fps,width,height,frames}`、`paramCheck{ok,mismatches[]}`；**ffprobe 不可用或解析失败时 `ok=null` + `reason`**，绝不写成一致 |
| 读数 | `cargo test -p marguerite-core --lib video_gen` → **18 passed**（新增 5 条：JSON 解析、1 帧容差 vs 真不符、size/resolution、缺键不误报、end_image 门控） |
| 未跑 | 真实 provider 出片后比对（本机无可用视频密钥/配额，未跑） |

### 5.3 尾帧 / 主体参考能力位（P6：A）

| 层 | 改动 |
|---|---|
| 能力契约 | `ModelCapabilities` 增 `video_end_frame` / `video_reference_subject`（camelCase 与 snake_case 都认，见 [registry.rs](file:///d:/Downloads/Marguerite/core/src/model/registry.rs)） |
| 端点解析 | `MediaEndpoint` 透传两个布尔位，非视频类型恒 false（[media_capability.rs](file:///d:/Downloads/Marguerite/core/src/model/media_capability.rs)） |
| 工具 | 未声明尾帧时 `build_body` **不发** `end_image`；显式传了则返回 `VIDEO_END_FRAME_UNSUPPORTED` 并给出修复路径。结果里带 `capabilities` 与 `capabilityWarnings`（i2v 无主体参考时明确写「只锁首帧、不锁运动」） |
| 设置页 | `MultimodalCapabilitiesPanel.vue` 增加「视频尾帧」「视频主体参考」两个开关，保存进 `capabilities`（否则能力位没人能设 = 又一次「接口没接」） |
| 读数 | `npm run build` → **EXIT=0**；architecture 15 道守卫全过；`hardcoded CJK in <template>: 43 line(s)，baseline 43 — no growth`；`Web UI artifact verified: 310 files` |
| 未跑 | 启动壳+真机手点这两个开关（构建与类型检查通过，UI 交互未跑） |

### 5.4 托盘定位（P7：B）

| 项 | 内容 |
|---|---|
| 位置 | [tray_probe.rs](file:///d:/Downloads/Marguerite/gui/src-tauri/src/tray_probe.rs) + 命令 `tray_probe_state` + `MARGUERITE_TRAY_PROBE=<path>` 启动即落盘 |
| 口径 | `TrayIcon::rect()` 内部即 `Shell_NotifyIconGetRect`；返回屏幕矩形与 `clickCenter`；**取不到时 `rect=null` + 原因**，不返回 `{0,0}` 假装成功 |
| 菜单对照 | 同时回 `menuItems`（把子菜单摊平），定位到图标之后可以核对「菜单里应有哪些项」 |
| 读数 | `cargo test -p marguerite-gui --lib tray_probe` → **6 passed**（Physical / Logical 两种坐标、菜单顺序、null 不零值、source 名称、分隔符不泄漏） |
| 未跑 | 启动壳读真实 rect（会占用用户桌面，未跑）；右键外观仍需人眼一次 |

### 5.5 本批的边界与串行纪律

- 未 commit；未碰 edition/privacy；工作区约定未改（文档仍在 `docs/audit/`，诊断输出在 `E:\cargo-target\*.log`）。
- 串行纪律：期间检测到**另一个会话**在跑 `cargo test -p marguerite-core --test tmp_mount_verify`（PID 2880），
  等它退出后才开始本批编译；没有并发编译线，也没有杀任何进程。

---

## 6. 第 3 批执行记录（窗口投影 / 检测器失效 / 半隔离 / 门禁接线）

### 6.1 段内窗口从实测切点投影（P4：C + D）

| 项 | 内容 |
|---|---|
| 位置 | [studio.py](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/gateway/studio.py#L1139-L1215) 的 `project_windows_from_cuts` / `_cut_seconds` |
| 判据 | 切点数必须等于「分镜数 − 1」；对不上就**拒绝投影**（`complete=false` + 原因），不猜、不插值 |
| 消费点 | `_summarize_review` 增 `windowProjection.{source,complete,toleranceSec,reason,rows}`，每行给 `specWindow / measuredWindow / deltaSec / readingsValid` |
| 容差 | 0.4 s。起止任一端错位超过它 → 该段所有段内读数进 `invalidReadings` |
| 三态 | `readingsValid = true / false / null`：`null` 表示「没有实测切点、无从判定」，不是通过 |
| 读数 | `pytest pyengine/tests/test_gateway/test_studio_windows.py` → **8 passed**（投影正确 / 数量不符拒绝 / dict 切点 / 错位判不可信 / 对齐判可信 / 无切点为 null / 0 人脸判 blind / 非人脸指标不误判） |
| 未跑 | 拿朝信杯那份真实 `report.json` 重放（本机没有该产物），因此 0.2286 的复算仍是**未跑** |

### 6.2 检测器失效标记（P4：D）

- `_detector_status(metric, actual)`：`face*` 指标且 `actual == 0` → `{"status":"blind"}`，
  理由写明「可能是真无脸，也可能是检测器在该段失效（侧脸/遮挡/低光）」。
- 汇总里出 `blindMetrics`（`shots:metric`）与 `readingsTrustworthy`；
  为 `false` 时表示**这份交付的读数不足以支撑结论**，而不是「全部通过」。
- 这条不改既有 FAIL/WARN 计数（避免悄悄放宽或收紧），只把「裸 0」变成带状态的读数。

### 6.3 半隔离告警前移（P8：C + D）

| 项 | 内容 |
|---|---|
| 改动 | `warn_half_isolation_once` 由私有改为 `pub`（[upgrade_guard.rs](file:///d:/Downloads/Marguerite/core/src/persistence/upgrade_guard.rs#L2795-L2810)），并在窗口创建时调用（[lib.rs](file:///d:/Downloads/Marguerite/gui/src-tauri/src/lib.rs#L6558-L6566)） |
| 原因 | 原调用点在 `default_paths()`，只在升级预检 / 设置页读备份时触发；日常启动一声不响 |
| 未跑 | 真机启动验证（需开壳占桌面）；本轮只做编译级确认 |

### 6.4 G01 / G02 门禁台账

**G02 复核结论：11-09 的台账条目已过期。** `check-commit-consistency.py` 现在**真的接上了**：
`verify.sh` 里有 `check_commit_consistency()` 函数体（内含真实 `run_check`）并在预备链上分发，
不是「只有注释引用」。因此本轮不动它，只把台账标成已闭环。

**G01 实做：接线 2 个，其余 8 个登记为「环境阻塞」，不假接。**

| 脚本 | 处理 | 依据 |
|---|---|---|
| `check-lfs-models.py` | **已接线**（`check_lfs_models`，进 `--all`） | 实测 EXIT=0 |
| `check-doc-quality.py` | **已接线**（`check_doc_quality_selftest`，只跑 `--selftest`） | 实测 EXIT=0；逐篇篇幅/错链仍由 `check_doc_size` / `check_doc_links` 负责，避免两把尺子 |
| `check-website-claims.py` | 不接 | 实测红：官网宣称 21 / 实测 22（内容漂移） |
| `check-effective-chain.py` | 不接 | 实测红：缺 release 产物与安装目录 |
| `check-pyengine-collection.py` | 不接 | 实测红：环境缺 pymupdf |
| `check-disk-budget.py` | 不接 | 实测红：磁盘快照 UNVERIFIED |
| `check-build-edition.py` | 不接 | 需 `--channel` 与真实打包树；且本轮明确不碰 edition |
| `check-simple-task-latency.mjs` | 不接 | 需真实网关与模型首字时延 |
| `check-website-runtime.cjs` | 不接 | 需 Playwright 与真实浏览器 |
| `check-installed-build.py` | 不接 | 需已安装版本与注册表状态 |

读数：`check-gate-coverage.py` 的孤儿 **10 → 8**（`referenced=46 / scanned=54`），
基线文件删掉两条已接通的记录（策略是「只许减」）。
**仍是红**：`[FAIL] 未登记在基线里的孤儿: check-build-edition.py` —— 这是本轮之前就存在的红，
成因是要真实打包树，本轮不碰 edition，故不掩盖、也不靠改基线放行。

### 6.5 本批未跑

- 真实 `report.json` 重放（无产物）。
- 真机启动看半隔离 WARN（需占桌面）。
- `verify.sh --all` 全量（本机无 bash；且全量会长时间占用编译线）。

---

## 7. 中断恢复核对（2026-11-16）

上一回合被配额（4008）中断，恢复时逐项核对了工作树，结论如下。

### 7.1 逐项判定

| 改动 | 判定 | 依据 |
|---|---|---|
| `core/`：registry / media_capability / video_gen / image_gen / audio / upgrade_guard | **完整** | `cargo test -p marguerite-core --lib video_gen` → 18 passed（含新增 5 条） |
| `gui/src-tauri/src/tray_probe.rs` + 命令注册 + 半隔离调用 | **完整** | 独立 target 目录全量编译通过，`tray_probe` 6 passed |
| `pyengine/.../studio.py`（投影 + 检测器状态） | **完整** | 8 passed |
| `pyengine/.../code_freshness.py` + `app.py` | **完整** | 7 passed |
| `scripts/verify.sh` | **半截 → 已补齐** | 中断前误删了 `check_doc_drift` 分发（替换文本时被吃掉），已恢复；两个新函数与分发均在位 |
| `scripts/gate-coverage-baseline.json` | **半截 → 已补齐** | 两条已接通的基线条目已删除（策略只许减） |
| `scripts/gate-guard-manifest.json` | **完整** | JSON 可解析；两条新守卫已登记 |
| 本文档 §6 | **半截 → 已补齐** | `verify.sh` 注释与 manifest 都指向「本文 §6」，而当时文档只到 §5，属自造悬空引用；现补 §6 |
| `webui/` 两个文件 | **完整** | `npm run build` EXIT=0，310 files，CJK 基线未增长 |

**无需回退的项：** 全部。没有出现「改了不完整的函数体」或「漏掉的注册点」——
注册点（`generate_handler!` 的 `tray_probe_state`、`verify.sh` 的 `--all` 分发、
`FLAGS` 数组的两个新开关）都已逐条 grep 到。

### 7.2 恢复期的环境事实（不是代码问题）

- 本机有**其他会话**在跑 cargo（PID 2880 / 41364 等），共用 `E:\cargo-target`，
  导致 `tauri-build` 连报三次 `另一个程序正在使用此文件 (os error 32)`。
- 处理：等待对方进程退出后仍冲突，最终改用**独立 target 目录** `E:\cargo-target-recover`
  完成 GUI 编译验证（10m05s）。没有杀任何进程，也没有并发占用同一编译线。
- 该目录只是验证产物，不在仓库内，可随时删除。

### 7.3 当前工作树可用性

| 面 | 状态 |
|---|---|
| `marguerite-core` | 可编译，`video_gen` 18 passed |
| `marguerite-gui` | 可编译，`tray_probe` 6 passed |
| `pyengine` | 15 passed（两文件） |
| `webui` | 可构建（EXIT=0） |
| `verify.sh` | **未做语法校验**：本机无 bash；`verify.sh --all` 未跑 |


