---
name: agent-browser-forensics
description: 用外部 agent-browser CLI 做网页取证：抓 HAR、读 localStorage/sessionStorage、列标签页、独立会话截图。仅在这些内置 browser 没有的能力上使用；导航、点击、填表、关闭页面一律用内置 browser。本机可用、不可随包分发。
version: 1.0.0
author: 玛格丽特适配（基于 SCNet 客户端内置 agent-browser 0.39.0）
intent:
  - 抓包
  - HAR
  - 取证
  - localStorage
  - 读存储
  - 标签页
  - 网页截图
allowed-tools: [shell_exec]
---

# 网页取证（agent-browser CLI）

## 什么时候用

**只有这四类任务用它**（内置 `browser` 拿不到）：

1. **HAR 抓包**：要看某个页面的完整请求/响应头与响应体。
2. **Web Storage**：要读 `localStorage` / `sessionStorage` 的真实键值。
3. **标签页清单**：要知道当前浏览器会话开了哪些标签页。
4. **独立会话截图落盘**：要一个与用户日常浏览器隔离的会话截图。

**其余一律用内置 `browser`**：`open` / `click` / `fill` / `type` / `close` / `evaluate` / `a11y`。两套都开会让动作互相打架，不要混用。

## 前置

- 可执行文件：`C:\Program Files\scnet-client\resources\agent-browser\agent-browser.exe`（Windows，无版本资源，签名曙光）
- **必须指定会话名**：`--session <name>`，同一取证任务从头到尾用同一个名字；不指定会落到默认会话，跟别的任务串味。
- 依赖本机已装 Chrome（本机路径 `C:\Program Files\Google\Chrome\Application\chrome.exe`）。

## 调用姿势（关键坑，先看再抄）

**不要**在 PowerShell 里写 `& $exe ... | Out-String`：CLI 拉起的浏览器子进程会继承 stdout 句柄，管道永远不返回，看起来像卡死。

**正确姿势**：输出重定向到文件，再读文件。

```powershell
$EXE = "C:\Program Files\scnet-client\resources\agent-browser\agent-browser.exe"
$OUT = "$env:TEMP\forensics"; New-Item -ItemType Directory -Force -Path $OUT | Out-Null

function AB([string[]]$argv, [string]$name) {
  $o = Join-Path $OUT "$name.log"
  $p = Start-Process -FilePath $EXE -ArgumentList $argv -RedirectStandardOutput $o `
       -RedirectStandardError "$o.err" -PassThru -WindowStyle Hidden
  $null = $p.WaitForExit(20000)      # 20s 足够；超时不代表失败，先看日志
  Get-Content $o -Raw
}

AB @('--session','forensic','open','http://127.0.0.1:8080/page.html') 'open'
```

## 命令模板（可直接照抄）

```powershell
# 0) 先起一个干净会话（about:blank 不会触发网络）
AB @('--session','forensic','open','about:blank') 'boot'

# 1) HAR：start 不带路径，stop 才落盘
AB @('--session','forensic','network','har','start') 'har-start'
AB @('--session','forensic','open','http://127.0.0.1:8080/page.html') 'nav'
AB @('--session','forensic','network','requests') 'reqs'
AB @('--session','forensic','network','har','stop',"$OUT\page.har") 'har-stop'

# 2) Storage（--json 便于解析；不带 key 读全部）
AB @('--session','forensic','storage','local','get','token','--json') 'store-get'
AB @('--session','forensic','storage','local','--json') 'store-all'
AB @('--session','forensic','storage','session','--json') 'store-session'

# 3) 标签页
AB @('--session','forensic','tab','list') 'tabs'

# 4) 截图落盘
AB @('--session','forensic','screenshot',"$OUT\page.png") 'shot'
```

## 读 HAR 看什么

- `log.entries[].request.{method,url,headers}`：请求与请求头。
- `log.entries[].response.{status,headers,bodySize}`：状态码、响应头、体积。
- `log.entries[].response.content.{mimeType,text,size}`：响应体（文本类会带 `text`）。
- 空 HAR（`entries: []`）= HAR 在导航之后才 start；顺序必须是 **har start → 导航 → har stop**。抓不到就先检查这一步。

## 失败对照

| 现象 | 原因 | 处理 |
| --- | --- | --- |
| `ERR_CONNECTION_REFUSED` | 目标本地服务没起，或服务在命令返回后被杀 | 起服务后**在同一轮**再导航；确认端口在监听 |
| `✓` 但没有 HAR 条目 | HAR 起点晚于导航 | 按"start → 导航 → stop"重跑 |
| 命令像卡死 | PowerShell 管道等浏览器子进程句柄 | 用上面的 `AB` 函数（重定向到文件） |
| 会话串味 | 没带 `--session` | 同一任务固定一个会话名 |

## 许可与边界（重要）

- **本机可用、不可随包分发**：该二进制无 LICENSE/EULA，签名主体为曙光；只能挂在"用户本机已装 SCNet 客户端"的前提上用，**不得进玛格丽特安装包、不得进仓库、不得对外分发**。
- 若上游补上 LICENSE（或明确许可条款），才可重新评估分发。
- 读取到的 HAR 与 storage 可能含 token、Cookie、个人信息：落盘路径用 `%TEMP%`，交付前提示用户自行脱敏。
