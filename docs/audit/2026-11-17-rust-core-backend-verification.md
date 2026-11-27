# 2026-11-17 Rust core 后端首次启动验证

> 背景：此前三轮审计的桌面端结论都建立在 **Python 侧车（pyengine）** 上，因为 `target/` 为空、cargo 属禁用项。
> 本轮首次构建并启动了真正的桌面后端 `marguerite-core`，用它核对审计里标记为
> `METHOD_NOT_FOUND` 的那批方法。

## 1. 隔离启动（这次三个隔离闸全开）

```bash
MARGUERITE_CONFIG_DIR=<tmp>/home/.marguerite \
MARGUERITE_DATA_DIR=<tmp>/home/AppData \
MARGUERITE_UPGRADE_BACKUP_ROOT=<tmp>/home/backups \
MARGUERITE_UPGRADE_BACKUP_DRY_RUN=1 \
HOME=<tmp>/home USERPROFILE=<tmp>/home \
MARGUERITE_WEBUI_DIST=<repo>/webui/dist \
marguerite-core.exe gateway --port 18841
```

关键教训（代码里早有注释，我前两次没读到）：
`core/src/persistence/config.rs:883-905` 明写 —— **`dirs::home_dir()` 在 Windows 走 Known Folder API，
不认 `HOME`/`USERPROFILE`**；隔离必须用 `MARGUERITE_CONFIG_DIR` + `MARGUERITE_DATA_DIR`。
启动日志还会主动警告「半隔离环境」（未设 `OPENSQUILLA_STATE_DIR` 时会提示 Python 侧车仍指向真实 state）。

**隔离自证**：`/api/health` 返回 `data_dir` = 隔离目录（不是真实 `~/.marguerite`）。

## 2. 后端起来了

```
GET /api/health → 200
{"status":"ok","engine":"rust","version":"0.2.24","uptime_ms":…,"data_dir":"<tmp>/home/AppData"}
```

WS 握手正常：`connect.challenge` → `connect`（带 token）→
`{"ok":true,"protocol":3,"auth":{"principal":{"isOwner":true,"kind":"local"}}}`。

## 3. 审计里那 7 个「缺失」方法：**全部 ok:true**

| 方法 | 结果 | 关键载荷 |
|---|---|---|
| `mode.get` | ok | `kind:"agent"`，`available:["plan","agent","ensemble","bloom","omni-transcend"]` + catalog |
| `context.status` | ok | `used_tokens/budget:128000/token_estimate…` |
| `capabilities.groups` | ok | `groups:[{id:"core-loop",label:"核心编码循环",capabilities:[…tier/maturity…]}, …]` |
| `workspace.status` | ok | `root/bound/guidance`（明确写「未绑定项目目录，当前使用应用数据目录」） |
| `escalation.pending` | ok | `count:0, escalations:[]` |
| `host.exit_evidence` | ok | `exited:false, sidecar_present:false` |
| `media.edit.state` | ok | `project:null` + `capabilities`（逐项给出 `available:false` 与**人话原因**） |
| `artifacts.list` | ok | `artifacts:[]` |
| `agents.list` | ok | 含 `main` 智能体档案 |

⇒ **P0-2「一批 RPC 导致面板恒空」是 pyengine 预览后端的能力缺口，不是桌面端的缺陷。**
桌面端（Tauri → Rust core）这些面板有真数据源。pyengine 侧应补同名方法或让 UI 明确区分后端，
而不是让用户看到 METHOD_NOT_FOUND。

## 4. 同时暴露的两个真实问题

1. **侧车启动失败 → 静默降级**：隔离环境下 Python 侧车 90s 未健康，日志：
   `侧车启动失败：已降级纯 Rust 模式；全部 Python 方法（logs.tail / config.get / onboarding.* / channels.* …）会返回 NOT_IMPLEMENTED`。
   降级本身是设计好的，但**用户界面没有被告知**——`logs.*`/`config.get` 等会在界面上变成 NOT_IMPLEMENTED。
   这是「诚实降级」的缺口，应把该状态通过事件/健康态暴露到 UI。
2. **`/health` 返回 308**，真实健康端点是 `/api/health`。审计 P2-1 记的「每 5s 404」发生在 pyengine；
   core 上 `/api/health` 是 200。UI 轮询路径与后端端点需要在两端钉死（否则换后端就 404）。

## 5. 复现命令

```bash
# 构建
CARGO_TARGET_DIR=<repo>/temp/target-a2 cargo build -p marguerite-core --bin marguerite-core
# 起服务（环境变量见 §1），取 token
TOKEN=$(cat <tmp>/home/AppData/gateway-token)
# 方法面探测（自带 connect 握手）
pyengine/.venv/Scripts/python.exe temp/2026-11-17-core-gateway/probe_core.py 18841 "$TOKEN"
```

`PROBE_EXIT=0`（9 个方法全部返回）。探针脚本 `temp/2026-11-17-core-gateway/probe_core.py`。
