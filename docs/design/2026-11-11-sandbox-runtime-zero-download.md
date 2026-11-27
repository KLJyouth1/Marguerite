# 安全沙箱「开箱可用、零二次下载」设计与落地（2026-11-11）

> 核实时刻：2026-11-11，`HEAD=2101092`，工作树 `git status --short` = 337 行（本仓长期有未提交改动，未 commit）。
> 本文每条现状结论都附可直接运行的命令；`unknown` 一律写 unknown，不写 ready。
> 本轮未运行 `verify.sh --clean --all`（按约束）；未修改 `scripts/package_full.cmd` / `scripts/package_app.cmd`。

---

## 0. 一句话结论

用户看到的「Rust 网关未内置 OS 级沙箱运行时」**不是资产缺失**，而是 Rust 网关用硬编码
`state="unavailable"` **抢答**了 `sandbox.setup.status`，并且 `sandbox.setup.ensure`（重试安装）
被 Rust 桩挡住、**从未到达 pyengine**。pyengine 里早已有一整套 **Windows 原生隔离**
（离线本地账户 + 防火墙/WFP 网络边界 + 文件 ACL），**不需要 WSL、不需要 Docker、不需要联网、不需要重启**，
只需要一次 UAC 提权。

因此推荐路线是 **A（Windows 原生）**，沙箱目标（开箱可用、零二次下载）由 A 单独满足；
WSL/Docker 只在「用户明确要容器执行」时才进入路线 C，且必须如实标注「需要启用可选功能 + 重启」。

---

## 1. 取证

### 1.1 这条文案在哪产生、命中哪个分支

| 证据 | 位置 | 说明 |
|---|---|---|
| reason 原文 | [core/src/gateway/sandbox.rs:125](../../core/src/gateway/sandbox.rs#L125)（修改前） | `state="unavailable"` + `"Rust 网关未内置 OS 级沙箱运行时（策略层与本地进程后端可用）"` |
| 方法常量 | [core/src/gateway/sandbox.rs:17](../../core/src/gateway/sandbox.rs#L17) | `SANDBOX_SETUP_STATUS = "sandbox.setup.status"` |
| Rust 抢答清单 | [core/src/gateway/methods.rs:531](../../core/src/gateway/methods.rs#L531) | `sandbox.setup.status` 在 `RUST_FIRST_METHODS` 中，`:1354` 命中即 **永不询问侧车**（插入 ensure 分支前为 1331） |
| 分发分支 | [core/src/gateway/methods.rs:3532](../../core/src/gateway/methods.rs#L3532)（修改前 3505） | status/ensure 都落到同一个桩 |
| 前端 toast | [webui/src/composables/chat/useChatRunModeController.ts:169-170](../../webui/src/composables/chat/useChatRunModeController.ts#L169) | `unavailableToastWithReason`，`reason` 直接取 `status.message` |
| 文案模板 | [webui/src/locales/zh-Hans.json:2093-2094](../../webui/src/locales/zh-Hans.json#L2093) | 「安全沙箱未安装或不可用：{reason}…」 |
| 「重试安装」入口 | [webui/src/composables/chat/useSandboxSetupRecovery.ts:50-51](../../webui/src/composables/chat/useSandboxSetupRecovery.ts#L50) | `canSetup = isWindows && state ∈ {not_setup, failed}` |
| 安装对话框 | [webui/src/components/sandbox/SandboxSetupDialog.vue](../../webui/src/components/sandbox/SandboxSetupDialog.vue) | 点击后调 `sandbox.setup.ensure`（[sandboxSetupCoordinator.ts:59](../../webui/src/composables/sandboxSetupCoordinator.ts#L59)） |
| 设置页安装入口 | [SandboxSettingsPanel.vue:48](../../webui/src/components/settings/SandboxSettingsPanel.vue#L48)、[:504-511](../../webui/src/components/settings/SandboxSettingsPanel.vue#L504) | 选「安全模式」→ 确认框 → 同一 Dialog。**注意**：面板里 `:34` 的「重试」按钮只重拉状态，不是安装按钮（文案「重试安装」在设置页没有一一对应的按钮，属已知缺口） |
| 前端动作判定 | [webui/src/composables/chat/composerRunMode.ts:86-99](../../webui/src/composables/chat/composerRunMode.ts#L86) | `unavailable` → `notice`（只弹提示）；`not_setup/failed` → `setup`（真装） |

**修改前的真实行为链**：
1. 前端选「安全模式」→ 读 `sandbox.setup.status` → 命中 `RUST_FIRST` → Rust 恒回 `unavailable`。
2. `canSetup = false`（因为 state 不是 `not_setup/failed`）→ 只弹红条，**连安装按钮都不给**。
3. 即便绕过界面直接调 `sandbox.setup.ensure`，`dispatch_rust` 也返回同一个 `unavailable` 桩，
   `sandbox.` 不在 `PY_ENGINE_PREFIXES` 里，**侧车的 `sandbox.setup.ensure`（含 UAC 提权安装）永远不被调用**。

### 1.2 「OS 级沙箱运行时」在代码里到底指什么

- Rust 侧注释原话是「重型原生桥，单独排期」。全仓 `core/src` 对以下符号 **命中 0 处**：
  `CreateJobObject` / `CreateRestrictedToken` / `AppContainer` / `CreateProcessWithLogon`。
  Rust `security::exec` 的真实约束是 **cwd + 命令护栏 + 进程树清理**（见 [core/src/security/exec.rs](../../core/src/security/exec.rs)）。
  `pyengine/memfence.rs` 里的 Job Object 只用于侧车内存围栏，**不是命令沙箱**。
- 真正实现「OS 级」的是 **pyengine 的 Windows 原生后端**：
  - [pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py](../../pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py)：离线本地账户 + 防火墙 + WFP + ACL，`SETUP_VERSION = 2`；
  - [pyengine/src/opensquilla/sandbox/setup_state.py](../../pyengine/src/opensquilla/sandbox/setup_state.py)：状态机与 marker 读写；
  - [pyengine/src/opensquilla/gateway/rpc_sandbox.py:725](../../pyengine/src/opensquilla/gateway/rpc_sandbox.py#L725) `sandbox.setup.status`、[:875](../../pyengine/src/opensquilla/gateway/rpc_sandbox.py#L875) `sandbox.setup.ensure`。
- 所以「OS 级沙箱运行时」= **Windows 内核隔离原语**（受限身份/令牌 + Job Object + AppContainer + ACL/防火墙），
  **不是** WSL2、不是容器、不是 gVisor。WSL/Docker 在这套设计里只是「可选替代执行环境」。

### 1.3 能力状态枚举

pyengine `setup_state.py` 的 marker 状态（`state` 字段，5 态）：
`not_setup`（未安装）/ `setting_up`（安装中）/ `ready`（就绪）/ `failed`（装坏/安装失败）/ `unavailable`（本机装不了）。
本轮 Rust 侧新增的是**原因分类**（`reasonCode`，4 值）：`ready` / `not_installed` / `cannot_install` / `broken`，
与 5 态一一映射（`not_installed→not_setup`、`broken→failed`、`cannot_install→unavailable`）。

### 1.4 安装包里已经带了什么

```powershell
# 安装包（实测 427,046,321 B）
Get-ChildItem artifacts\package\internal\*.exe | Select FullName,Length
# 资源体积（staging 目录实测 20,893 文件 / 489,140,828 B）
Get-ChildItem gui\src-tauri\resources -Recurse -File | Measure-Object -Sum Length
```

| 子树 | 体积（B） | 说明 |
|---|---:|---|
| `resources/pyengine` | 279.5 MB | 含 `resources/python` 209 MB 可移植 CPython |
| `resources/skills` | 45 MB | |
| `resources/webui/dist` + `gateway/static/dist` | 39.9 MB | |
| 其他（modes/docs/scripts/btpanel-mcp/licenses） | 少量 | |
| **`resources/sandbox`** | **不存在** | 无 WSL rootfs、无 docker/moby、无原生 helper |

结论：**沙箱这块一个资产都没带**；缺的不是文件，而是路由与探测（见 §0）。

### 1.5 本机实测（2026-11-11，命令原文可复现）

```powershell
wsl --status                     # EXIT=50（WSL 可选功能未启用）
wsl -l -v                        # 只回帮助，EXIT=1（无发行版）
Get-WindowsOptionalFeature -Online -FeatureName Microsoft-Windows-Subsystem-Linux   # Disabled
Get-WindowsOptionalFeature -Online -FeatureName VirtualMachinePlatform              # Enabled
Get-WindowsOptionalFeature -Online -FeatureName Containers                          # Disabled
Get-WindowsOptionalFeature -Online -FeatureName Microsoft-Hyper-V-All               # Disabled
Get-AppxPackage MicrosoftCorporationII.WindowsSubsystemForLinux                     # 空（未安装 Store 版 WSL）
(Get-Command docker -ErrorAction SilentlyContinue)                                  # 空
Test-Path 'C:\Program Files\Docker\Docker\Docker Desktop.exe'                       # False
([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrator')  # True
(Get-CimInstance Win32_ComputerSystem).HypervisorPresent                             # True（VBS 引起，不等于 Hyper-V 可用）
(Get-CimInstance Win32_OperatingSystem).Caption/Version                             # Windows 11 Pro / 10.0.22631
```

---

## 2. 方案对比（至少三条路线）

| 维度 | **A 纯 Windows 原生** | **B 随包 WSL2 rootfs + docker 静态** | **C 混合（默认 A，容器按需 B）** |
|---|---|---|---|
| 能否真正「零二次下载」 | **能**（不下载任何运行时；用的是 OS 自带的账户/防火墙/WFP/ACL API） | **不能**。WSL 是 Windows 可选功能，装 rootfs 不等于有 WSL：还必须启用 `Microsoft-Windows-Subsystem-Linux`（+ `VirtualMachinePlatform`），这步只能由 OS 完成 | 安全沙箱默认 A = 能；**容器能力**按需 B = 需二次下载，必须如实说 |
| 管理员权限 / 重启 | 一次 UAC 提权（可以在安装器内或首次启用时）；**不重启** | 管理员 + **通常必须重启**（启用可选功能）；Windows 容器还要再加 `Containers` 功能与重启 | 同 A；启用容器包时同 B |
| 体积增量（压缩后估算） | **+0 B** 运行时（本轮新增 Rust 代码 < 0.1 MB；若另写 Job Object 原生桥约 +2–4 MB，未做） | WSL rootfs：Alpine tar ≈ 8 MB / Debian ≈ 45 MB 压缩；dockerd+containerd+runc+cli 静态包 ≈ 35–70 MB 压缩 → **+45–115 MB**，安装包 427 MB → **≈ 472–542 MB**。若选 Ubuntu 系 + Windows 容器镜像，上探 +150–300 MB | 安装包不变（A）；容器包另发（+45–160 MB，用户下载） |
| 隔离强度 | 中：独立离线身份 + 文件 ACL + 网络边界（防火墙/WFP）+ 可加 Job Object 资源限制；**没有系统调用过滤**（无 seccomp/gVisor 等价物） | 较强：独立内核 namespace（轻量 VM），可用容器镜像做依赖隔离 | A 的安全基线 + B 的强隔离（仅容器路径） |
| 失败时的降级行为 | 保留策略层（文件/命令/网络护栏）+ `local-process` 后端；status 给 `not_installed/cannot_install/broken` 三分类人读原因，可重试 | 若开启 WSL 失败/未重启：容器路径 `cannot_install`，安全沙箱仍走 A | 同 A；容器不可用时明确报容器不可用，不拖垮安全沙箱 |
| 硬限制（**必须承认做不到的部分**） | Windows-only；ACL/WFP 是**静态边界**，对「同账户内提权」防护有限；Rust `exec` 尚未绑定（见 §5 未实现） | **Docker Desktop 不可随包分发**（授权限制），只有 docker engine 静态二进制（Apache-2.0）可以；WSL 发行版导入后仍需用户接受发行版条款；rootfs + engine 需要字节级 sha256 校验与首次导入 | 两条链都要维护；容器包必须明示「这一次要下载」 |

> 不允许把「需要一次提权 + 重启」写成「完全无感」：上表 B 的重启是硬事实（本机 `wsl --status` exit 50 即证据）。
> 也不允许把探测写成恒 true：见 §3 的单测反例。

---

## 3. 推荐路线

**推荐 A，并把 C 作为产品姿态**（A 是安全沙箱的唯一默认路径；B 只作为「容器执行」可选包，且明确需要一次下载 + 重启）。

理由：
1. 用户的验收目标是「装完就能用、不二次下载」，A 是唯一同时满足「零下载 + 零重启」的路线；
2. pyengine 已经把 A 的安装器写完了（离线账户 + 防火墙/WFP + ACL），本轮只需把 Rust 的抢答改成真实探测并把 ensure 路由到侧车；
3. B 的「零二次下载」在 Windows 上不成立——WSL 是 OS 可选功能，安装包无法携带；
4. C 保留了容器用户的出路，但不会把重启成本强加给所有用户。

---

## 4. 落地清单（`文件:行 → 改什么`）

### 4.1 本轮已改（Rust）

| 文件:行 | 旧值 → 新值 |
|---|---|
| `core/src/sandbox/mod.rs:14` | 新增 `pub mod runtime;` |
| `core/src/sandbox/runtime.rs`（新文件） | 新增只读探测模块：marker / WSL / docker / 包内资产清单 + 三分类 `classify()` + 8 条单测 |
| `core/src/gateway/sandbox.rs:20` `sandbox_status` | `"isolation": "not_bundled"` → 动态 `isolation.runtime.code()`；新增 `isolationState`、`rustExecIsolated:false` |
| `core/src/gateway/sandbox.rs:61` `sandbox_capability_status` | `"isolation": "not_bundled"` → 探测结果；`"setupSupported": false` → `cfg!(windows)`；`probeVersion 1 → 2`；新增 `isolationState/isolationDetail/isolationAppliesTo/rustExecIsolated/setupState/downloadRequired` |
| `core/src/gateway/sandbox.rs:152` `sandbox_setup_status` | 恒 `unavailable` 桩 → `runtime::probe(refresh).to_json()`（支持 `params.refresh`） |
| `core/src/gateway/sandbox.rs:165` `sandbox_setup_ensure_fallback`（新） | 新增侧车离线/超时的诚实降级（`sidecar_offline` / `sidecar_timeout`） |
| `core/src/gateway/methods.rs:1288-1310` | 新增 `sandbox.setup.ensure` 专属分支：侧车在线 → 直连 `c.call`，预算 **900s**（UAC 可停几分钟）；离线/超时 → 上面的诚实降级 |
| `core/src/gateway/methods.rs:3532-3536` | `sandbox_setup_status()` → `sandbox_setup_status(params)`；ensure 桩 → `sandbox_setup_ensure_fallback("sidecar_offline")` |

### 4.2 打包脚本 hunk 规格（**不改脚本**，由你排进去）

目标：包内**可以**带可选沙箱资产，但**默认不带**；带了就校验，不带就如实报 `not_installed`。

**A. `scripts/package_full.cmd`** —— 插在 Step 4c（pyengine 复制结束）之后、`4c-bis`（Control UI）之前。
**准确插入行：第 245 行 `)`（`if exist "%REPO_ROOT%\pyengine"` 块闭合）与第 247 行 `REM 4c-bis.` 之间**
（第 246 行是空行，hunk 落在这里；2026-11-11 复核脚本实测行号，旧的「218/220」是错的——那是 4b/4c 边界，
插进去会跑到 pyengine 复制**之前**）：

```bat
REM --------- 4c-ter. 沙箱运行时资产（可选；默认不带，零二次下载主路径不需要） ---------
REM 只有 vendor\sandbox\runtime-manifest.json 存在时才复制；不存在时保持现状，
REM 探测会如实返回 not_installed（Windows 原生路线无需任何资产）。
set "SANDBOX_SRC=%REPO_ROOT%\vendor\sandbox"
set "SANDBOX_DST=%RES%\sandbox"
if exist "%SANDBOX_SRC%\runtime-manifest.json" (
    if exist "%SANDBOX_DST%" rmdir /s /q "%SANDBOX_DST%" 2>nul
    robocopy "%SANDBOX_SRC%" "%SANDBOX_DST%" /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 >nul
    if errorlevel 8 (
        echo [ERROR] 沙箱运行时资产复制失败（robocopy）
        exit /b 1
    )
    echo [4c-ter] sandbox assets -^> resources\sandbox
) else (
    echo [4c-ter] sandbox assets: absent (probe reports not_installed)
)
```

**B. `scripts/package_app.cmd`** —— **准确插入行：第 144 行 `echo [pkg] static/dist index.html + pets/ .`
与第 146 行 `REM ---- 3. cargo ----` 之间**（第 145 行空行处）：

```bat
REM ---- 2z. 沙箱运行时资产（可选，默认不带） ----
set "SANDBOX_SRC=%REPO_ROOT%\vendor\sandbox"
set "SANDBOX_DST=%TAURI_DIR%\resources\sandbox"
if exist "%SANDBOX_SRC%\runtime-manifest.json" (
    if exist "%SANDBOX_DST%" rmdir /s /q "%SANDBOX_DST%" 2>nul
    robocopy "%SANDBOX_SRC%" "%SANDBOX_DST%" /E /NFL /NDL /NJH /NJS /NP /R:1 /W:1 >nul
    if errorlevel 8 (
        echo [pkg][ERROR] sandbox assets copy failed
        exit /b 1
    )
    echo [pkg] sandbox assets -^> resources\sandbox
) else (
    echo [pkg] sandbox assets: absent (probe reports not_installed)
)
```

**C. 清单格式**（`vendor/sandbox/runtime-manifest.json`，Rust 侧已实现校验）：

```json
{
  "version": 1,
  "artifacts": [
    {
      "kind": "wsl-rootfs",
      "file": "sandbox/wsl/debian-bookworm-rootfs.tar",
      "bytes": 123456789,
      "sha256": "<小写十六进制>"
    }
  ]
}
```

校验口径（与 [runtime.rs:684-725](file:///d:/Downloads/Marguerite/core/src/sandbox/runtime.rs#L684-L725) 逐字段对齐）：

| 字段 | 必填 | 现在是否强制 |
|---|---|---|
| `version` | 建议 | **不校验**（仅文档用途；解析层只读 `artifacts`） |
| `artifacts[]` | 是 | 缺失/非数组 → `broken`（"清单缺少 artifacts 数组"） |
| `artifacts[].kind` | 否 | 缺省 `unknown` |
| `artifacts[].file` | 是 | 缺失 → 记一条 problem；文件必须存在于 `<资源根>/sandbox/` 下 |
| `artifacts[].bytes` | 否 | 填了就**必须**与实际字节数相等（每次 status 都查，免费） |
| `artifacts[].sha256` | 否 | 仅在 `sandbox.setup.status { refresh: true }` 时校验（避免每次读 100 MB） |

### 4.3 包体积影响

| 项 | 数值 |
|---|---|
| 当前安装包 | **427,046,321 B** |
| A（本轮） | **427,046,321 B + < 0.1 MB**（新增代码；实测未打包，按目标文件体积估算，不宣称精确） |
| A + Rust Job Object 原生桥（未做） | +2–4 MB（需引入 windows crate 调用；仍未做） |
| C 的容器包（可选、单独发布） | +45–160 MB（WSL rootfs + docker engine 压缩后），**不进入默认安装包** |

---

## 5. 已实现 / 未实现

| 已实现（本轮） | 未实现（明确不做/做不了） |
|---|---|
| 只读、离线探测：marker / WSL / Docker / 包内资产 | **Rust `exec` 未绑定 Job Object / 受限令牌**（隔离只覆盖 pyengine 工具） |
| 三分类原因码：`not_installed` / `cannot_install` / `broken`（+`ready`） | **WSL rootfs / dockerd 的导入执行器**（无资产可验，只做清单校验） |
| `sandbox.setup.status` 真实探测（不再恒 unavailable） | **`setting_up` 异步轮询**（ensure 仍阻塞等提权助手） |
| `sandbox.capability.status` 的 isolation/setupSupported 动态化 | **设置页证据展示**（`evidence/remediation` 已返回但未渲染） |
| `sandbox.setup.ensure` 直连侧车（900s），离线/超时诚实降级 | **打包脚本 hunk 落地**（按约束只给 §4.2 规格） |
| 8 条单测（含反例：marker 缺段不得 ready、WSL 探测失败必须 unknown） | **全量门禁**（按约束未跑 `verify.sh --clean --all`） |

> 非本线文件的一次机械修复：`core/src/agent/subagent.rs:1456`（他人未提交改动，`Some(Ok(Err(e)))` 导致
> `:1479` 对 `result` 二次使用编译失败）改为 `ref e`。不改语义，只为让 `--lib` 测试目标可编译；如该线另有安排，以该线为准。

### 已实现（本轮，可离线复现）

1. **真实探测**（`core/src/sandbox/runtime.rs`）：只读、不联网——
   - pyengine setup marker：`OPENSQUILLA_STATE_DIR` → `<data_dir>/pyengine-home/default`（侧车实际位置，
     `pyengine/sidecar.rs:1646` 注入 `OPENSQUILLA_HOME`、`paths.py:96` 默认 profile `default`）→
     `<temp>/marguerite-pyhome/default`（降级 home）→ `$HOME/.opensquilla` → Desktop 遗留目录；
     校验 `setupVersion==2` 且 `network.offlineUserSid/allowedProxyPorts` 齐全；
   - WSL：`wsl --status` 退出码（0=启用 / 50=未启用 / 其它=unknown）+ `wsl -l -q` 发行版数，60s 缓存；
   - Docker：`DOCKER_HOST` 或 PATH 上的 `docker(.exe)`，不执行、不联网；
   - 包内资产：资源根候选（`MARGUERITE_RESOURCES_DIR` → `exe/resources` → macOS `Contents/Resources` → `cwd/resources`）+ `sandbox/runtime-manifest.json` 存在性/字节数/sha256 校验。
2. **三分类原因码 + 人读原因**：`not_installed`（可修，一次 UAC，无需下载/无需重启）/ `cannot_install`（本平台无安装链）/ `broken`（marker 缺段、旧版本、JSON 损坏、资产字节数不符）/ `ready`。
3. **status 不再恒 unavailable**：`sandbox.setup.status` 返回真实探测；`sandbox.capability.status` 的 `isolation/setupSupported/setupState` 全部动态。
4. **「重试安装」不再死路**：`sandbox.setup.ensure` 直连侧车（900s 预算，适配 UAC），离线/超时回 `sidecar_offline` / `sidecar_timeout` 的诚实原因。
5. **降级**：任何未就绪状态都保留「策略层 + local-process 后端」，并把原因写进 `message/detail/evidence/remediation`。
6. **单测 8 条**（`cargo test -p marguerite-core --lib sandbox::runtime`）：marker 缺失/齐全/缺 network/旧版本/JSON 损坏、非 Windows、WSL exit 50 映射、资产缺失必须报出。

### 未实现（明确列出，不粉饰）

1. **Rust `exec` 未绑定 OS 级隔离**：Windows 原生沙箱在 pyengine 侧生效，Rust 自己的 shell 工具仍只有 cwd + 命令护栏 + 进程树清理。
   `sandbox.capability.status` 已用 `isolationAppliesTo:"pyengine-tools"` 与 `rustExecIsolated:false` 如实标注。
   要补齐需要 `CreateProcessWithLogonW`（离线账户）+ Job Object + ACL 继承，属于独立改动（+2–4 MB，不重启）。
2. **WSL/Docker 的「导入执行器」未实现**：只实现了资产校验与清单；`wsl --import` / `dockerd` 启动的可执行路径没有落地——
   本安装包没有对应资产，无法在离线环境验证，写一个跑不起来的导入器等于假能力。
3. **`setting_up` 异步化未做**：pyengine `sandbox.setup.ensure` 目前阻塞等待提权助手结束，900s 预算内能返回；
   若用户一直不点 UAC，状态仍停在 `failed/sidecar_timeout`，没有中间态轮询。
4. **前端未渲染新证据**：`evidence/remediation/probeVersion` 已返回，但设置页未展示（本轮不改 `webui/`）。
5. **打包脚本 hunk 未落地**：按约束只给 §4.2 规格，未改 `scripts/package_full.cmd` / `package_app.cmd`。
6. **未跑全量门禁**：按约束未运行 `verify.sh --clean --all`；本轮只做了定向编译/单测（见 §6）。

---

## 6. 复现与验证命令

**本轮实测结果（2026-11-11，`CARGO_TARGET_DIR=D:\cargo-target-sandbox` 隔离，未跑全量门禁）**：

```text
cargo check  -p marguerite-core --lib                         → CHECK2_EXIT=0（4m50s）
cargo clippy -p marguerite-core --lib -- -D warnings          → CLIPPY2_EXIT=0
cargo test   -p marguerite-core --lib sandbox                 → 121 passed; 0 failed; 1 ignored
  其中本轮 8 条 sandbox::runtime::tests::* 全绿（含反例：缺 network 段不得 ready、WSL 探测失败必须 unknown）
```

```powershell
# 1) 探测 + 单测（离线；不需要联网）
cargo test -p marguerite-core --lib sandbox::runtime -- --nocapture
cargo test -p marguerite-core --lib gateway::sandbox -- --nocapture

# 2) 编译 / clippy（隔离 target，避免抢锁）
$env:CARGO_TARGET_DIR='D:\cargo-target-sandbox'
cargo check  -p marguerite-core --lib
cargo clippy -p marguerite-core --lib -- -D warnings

# 3) 本机能力（与 §1.5 同源）
wsl --status; wsl -l -v
Get-WindowsOptionalFeature -Online -FeatureName Microsoft-Windows-Subsystem-Linux
(Get-Command docker -ErrorAction SilentlyContinue)
Test-Path "$env:LOCALAPPDATA\Marguerite\pyengine-home\default\sandbox\setup_marker.json"   # 桌面端真实 marker
```

> 本轮测试目标一度被他人未提交改动阻断：`core/src/agent/subagent.rs:1479`（E0382）。
> 已做最小机械修复（`:1456` 改 `ref e`，不改语义）。修复后 121 条 sandbox 测试全绿。

## 7. 端到端真实安装：系统改动范围与回滚（执行前清单）

> 目的：把「重试安装」真正走到 pyengine 的 `windows_default_setup.py`，而不是只看桩换没换。
> **在做任何改动之前**，先把它会改的系统状态逐项列清，并准备好可执行回滚。

### 7.1 它会改哪些系统状态（逐项可核对）

| 类别 | 具体对象 | 产生位置 | 回滚动作 |
|---|---|---|---|
| 本地账户 | `OpenSquillaSandbox`（SAM 条目；随机密码以 DPAPI 形式写进 marker） | [windows_default_setup.py:24](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py#L24)、`:915-962` | `Remove-LocalUser` |
| 防火墙 | 9 条 `opensquilla_sandbox_offline_*`（非回环 / ICMP v4/v6 / DNS 53·853 / 回环 ICMP·UDP / 回环 TCP 除代理端口），作用域=离线账户 SID | [windows_default_firewall.py:40-120](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_firewall.py#L40-L128) | `Remove-NetFirewallRule` ×9 |
| WFP | provider `8ec0b46b-…a901`、sublayer `b7c0560c-…b401`、16 条 persistent filter `7f67c090-…9001..9016` | [windows_default_wfp.py:61-62](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_wfp.py#L61-L62)、`:87-160` | `FwpmFilterDeleteByKey0` ×16 → `FwpmSubLayerDeleteByKey0` → `FwpmProviderDeleteByKey0`（`netsh wfp` 无删除子命令，已实测） |
| 文件 ACL | `<state-root>/sandbox`、`sandbox-secrets`、`sandbox-bin`：`/inheritance:r`，显式授予 当前用户 + SYSTEM + Administrators，移除离线 SID，子项 `/reset` | [windows_default_setup.py:965-1023](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py#L965-L1023) | `icacls <dir> /reset /t` + `/inheritance:e` |
| 文件 | `<state-root>/sandbox/setup_marker.json`、`setup_helper_report.json` | [windows_default_setup.py:57-70](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py#L57-L70)、`:213-233` | 删除两个文件 |
| 注册表 | **产品不写注册表**；只读 `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\<sid>\ProfileImagePath` | [windows_default_setup.py:459](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py#L459) | 无需回滚（未写入） |
| 瞬时对象 | 命名互斥体 `Local\OpenSquillaSandboxSetup-<hash>`；`ShellExecuteExW(verb="runas")` 拉起的高权限 helper 进程 | [windows_default_setup.py:486-514](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py#L486-L514)、`:831-890` | 进程退出即释放；无需持久回滚 |
| 审计日志 | Windows 安全日志的账户创建事件（4720 等），防火墙/WFP 变更也可能留痕 | OS 行为 | **不可回滚**（如实告知） |

已核实本机执行条件：当前 shell `Mandatory Label\High Mandatory Level`（已提权），因此
`_windows_process_is_admin()` 为真，`_ensure_windows_setup_sync` 走**同进程直接安装**
（[setup_state.py:169-197](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/setup_state.py#L169-L197)），不会弹 UAC。

### 7.2 回滚脚本

[scripts/sandbox/rollback-windows-sandbox.ps1](file:///d:/Downloads/Marguerite/scripts/sandbox/rollback-windows-sandbox.ps1)

- 默认 `StateRoot=%LOCALAPPDATA%\Marguerite\pyengine-home\default`，可用参数覆盖；
- 逐项撤销上表 1–5，**不删除** `sandbox` / `sandbox-secrets` / `sandbox-bin` 里的业务数据（只放开 ACL）；
- 结束重新探测账户 / 9 条防火墙 / WFP provider / marker / ACL 继承，打印
  `ROLLBACK_VERDICT=clean|dirty`，`dirty` 退出码 1；
- `-KeepAccount` 用于只撤网络边界、保留账户排障。

### 7.3 执行顺序（为什么先回滚再安装）

本机**已经装过**沙箱（账户 + 9 条规则 + marker v2 都在），直接点「重试安装」只会命中
`existing_setup_acl_repaired`，证明不了完整安装路径。因此按：

1. 起网关 → `sandbox.setup.status` 记录**已装**状态（同时验证桩已被真实探测替换）；
2. 跑回滚 → 复核 `not_installed`（证明回滚可复原，也得到干净的安装起点）；
3. `sandbox.setup.ensure` → 走完整 `New-LocalUser` + 防火墙 + WFP + ACL + marker；
4. 再取 status，确认 `ready` 与 marker 内容。

最终机器状态 = 执行前状态（已装），不留下「测试后沙箱被拆掉」的副作用。


---

## 8. 端到端实测证据（2026-11-11，本机 Windows 11 Pro 22631，已提权）

> 结论：**点的是一次真的安装**，`sandbox.setup.ensure` 由 Rust 网关转发给 pyengine 侧车，
> 最终走完 `New-LocalUser` → 9 条防火墙 → WFP 16 filter → 三个存储目录 → ACL → marker，
> 返回 `state=ready`。回滚脚本在安装前实跑过，`ROLLBACK_VERDICT=clean`。

### 8.1 时序（每一步都有落盘证据，`artifacts/sandbox-e2e/`）

| 步骤 | 命令 | 结果 | 证据文件 |
|---|---|---|---|
| 起网关 | `marguerite-core gateway --port 18799` + `MARGUERITE_PYENGINE_SRC` | 侧车 pid/port 就绪 | `gateway.log` / `gateway2.log` |
| 回滚（安装前） | `powershell -File scripts/sandbox/rollback-windows-sandbox.ps1` | `ROLLBACK_VERDICT=clean`、`ROLLBACK_EXIT=0` | `rollback.log` |
| 回滚后 status | `sandbox.setup.status {refresh:true}` | `state=not_setup`、`reasonCode=not_installed` | `status_before.txt`（上一轮） |
| **重试安装** | `sandbox.setup.ensure` | `state=ready`，**20,543 ms** | `ensure_after_fix.txt` |
| 安装后 status | `sandbox.setup.status {refresh:true}` | `state=ready`、`isolation=windows-native`、`storageDirs=true`、`offlineAccount=true` | `status_final.txt` |
| 侧车离线 | 杀掉侧车后 `sandbox.setup.ensure` | `state=failed`、`reasonCode=sidecar_offline`，**291 ms** | `ensure_sidecar_offline2.txt` |

### 8.2 原始响应（未转述）

```text
# sandbox.setup.ensure（成功）
{"type":"res","id":"r1","ok":true,"payload":{"state":"ready","platform":"win32",
 "message":"Windows default sandbox is ready.","requiresAdmin":false,"detail":"proxy_allowlist=ready"}}
PROBE_EXIT=0  ELAPSED_MS=20543

# sandbox.setup.ensure（侧车刚被杀）
{"type":"res","id":"r1","ok":true,"payload":{"state":"failed","reasonCode":"sidecar_offline",...}}
PROBE_EXIT=0  ELAPSED_MS=291

# 修复前那次真实失败（pyengine 原始 detail，未改写）
"sandbox=true but no real sandbox backend is available for backend=auto;
 Windows sandbox setup diagnostics: ctypes=ready, windows_default=not ready, network boundary=ready"
```

### 8.3 机器物证（安装后实测）

| 项 | 值 |
|---|---|
| 本地账户 | `OpenSquillaSandbox` → `S-1-5-21-1084272627-2003631630-87189619-1004` |
| 防火墙 | `Get-NetFirewallRule -Name 'opensquilla_sandbox_offline_*'` = **9**（按 `DisplayName` 模糊匹配是 0，规则名在 `Name` 上） |
| WFP | `netsh wfp show filters` 中 provider `8ec0b46b-…a901` 命中 17（1 provider 定义 + **16 filter**），sublayer `b7c0560c-…b401` 命中 16 |
| 存储目录 | `sandbox` / `sandbox-secrets` / `sandbox-bin` 均存在（安装前后两者为 False） |
| ACL | 三目录 `/inheritance:r`，仅 `SYSTEM` / `Administrators` / `PC-…\Administrator` 显式 `(OI)(CI)(F)`；离线 SID 无授权 ACE（按拒绝处理） |
| marker | `<state-root>/sandbox/setup_marker.json`，mtime 刷新为本次安装时刻 |

### 8.4 本轮实测发现并修掉的三个真实缺陷

1. **pyengine 半装**：已提权直接分支只调 `_establish_windows_network_setup`（账户+防火墙+WFP），
   跳过 `_secure_setup_directory_lease` 与 `lock_persistent_sandbox_dirs`，于是 `sandbox-secrets` /
   `sandbox-bin` 不存在、`storage_ready=False`，刷新后端时抛错并包装成误导性 detail。
   修复：[windows_default_setup.py](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/backend/windows_default_setup.py)
   新增 `establish_windows_setup_in_process`（数据库顺序：先写 marker 再收紧 ACL），
   [setup_state.py:309](file:///d:/Downloads/Marguerite/pyengine/src/opensquilla/sandbox/setup_state.py#L309) 改调它。
2. **Rust 探测假阳性**：只看 marker 就报 `ready`。实测「marker 在、目录不在」时 pyengine 判 failed
   而 Rust 判 ready。修复：[runtime.rs](file:///d:/Downloads/Marguerite/core/src/sandbox/runtime.rs)
   增加 `storage_dirs_present` + `offline_account_present`（`net user`，3s 超时，只读），
   任一缺失 → `broken`（可重试）。负向对照：临时移走 `sandbox-bin` → status 立刻变 `broken`，移回即 `ready`。
3. **ensure 的传输层错误没落到 `sidecar_offline`**：侧车断开时返回 `INTERNAL_ERROR`。修复：
   [methods.rs](file:///d:/Downloads/Marguerite/core/src/gateway/methods.rs) 把 `Ok(Err(_))` 映射为
   `sidecar_offline`（并 `tracing::warn` 原始 message），不再等满 900s。

### 8.5 仍未验证 / 未做（不粉饰）

- 本轮**未跑** `verify.sh --clean --all`（按约束），也未重新跑全量 `cargo test --lib`；
  仅跑了 `sandbox::runtime` 定向单测与 `cargo build -p marguerite-core --bin marguerite-core`。
- 复核时刻（09:29 之后）他人正在改 `mcp/client.rs`、`gateway/mcp.rs`、`mcp/host.rs`、
  `orchestration/mod.rs`，`cargo build` 因此被判红（错误全部落在这些文件，不在本轮改动内）；
  Job Object 改动的编译/单测要等那条线收敛后才能给绿证据。
- Rust `exec` 的 Job Object 已接入（超时走 `TerminateJobObject`），但**不是安全隔离**：
  `rustExecIsolated` 仍为 `false`，只新增 `rustExecContainment:"job-object"`。
  受限令牌需要改 `CreateProcessAsUserW` 的 spawn 路径（`std/tokio` 的 `Command` 没有传令牌入口）。

### 8.6 安装后再回滚 → 再安装（可复原性双向证明，2026-11-11 补做）

| 步骤 | 结果 | 证据 |
|---|---|---|
| 安装成功后执行 `rollback-windows-sandbox.ps1` | `ROLLBACK_EXIT=0`；防火墙 9/9 删除、WFP 16 filter+sublayer+provider 全 `0x0`、3 目录 ACL 恢复继承、账户 removed、marker/report removed；`ROLLBACK_VERDICT=clean` | `rollback_after_install.log` |
| 回滚后 `sandbox.setup.status {refresh}` | `state=not_setup`、`reasonCode=not_installed`；`evidence.marker.storageDirs=false`、`offlineAccount=null` | `status_after_rollback2.txt` |
| 回滚后立刻 `sandbox.setup.ensure`（侧车尚未连上） | `state=failed`、`reasonCode=sidecar_offline`，**254 ms**（未等 900s） | 同上命令输出 |
| 侧车就绪后 `sandbox.setup.ensure` | `state=ready`，**9,736 ms** | `ensure_reinstall.txt` |
| 最终 `status {refresh}` | `ready`、`isolation=windows-native`、`storageDirs=true`、`offlineAccount=true`；9 条规则、账户 `…-1005`、三目录齐全 | 见本节命令输出 |

**新踩到的坑（已记入执行注意事项）**：回滚脚本删 `setup_marker.json` 时，若网关正处于启动预检
（`persistence::upgrade_guard` 会收集 data 目录下的文件并算指纹），会出现
`UPGRADE_PREFLIGHT_FAILED: 读取已有 SQLite 存储失败 <...>\setup_marker.json: 文件不存在`，
网关按只读态拒绝启动（exit 2）。**回滚必须在网关闭停之后执行**，或回滚完再启动网关；
这不是守卫的缺陷——文件在预检中途消失，拒绝启动是正确动作。
