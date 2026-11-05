# 自更新四条故障路径实测（2026-11-03）

## 结论

| 故障路径 | 结果 | 生产返回码 | 证据 |
|---|---|---|---|
| 下载中网络中断 | 已实测 | `download_failed` | 本地 HTTP 渠道发送 131072 / 315392 字节后以 `SO_LINGER=0` 强制 TCP RST；无最终安装包、无 pending |
| 磁盘满/写失败 | 已实测（写失败分支） | `disk_write_failed` | 对隔离下载目录设置真实 NTFS `WD,AD` 拒绝 ACL，保存安装包时报 `os error 5`；ACL 已恢复 |
| 签名校验失败 | 已实测 | `integrity_failed` | 改的是 minisign 内层签名载荷，不是注释；返回 `The signature verification failed`；无 pending |
| 包损坏或版本回退 | 已实测（包损坏分支） | `installer_corrupt` | 完整下载 157696 字节后真实截断为 1024 字节，安装前即拒绝 |
| 版本回退 | 未验证 | — | 本轮选择用户允许的“包损坏”分支；没有声称验证安装中途失败、旧版恢复或回滚 |

> **退出码口径**：探针动作进程四条均为 `EXIT=0`，表示它成功执行并把结构化结果打印出来；更新是否成功必须看 JSON 的 `ok` / `code`。四条故障的 JSON 均为 `ok:false`，不能把进程退出码 0 误报成更新成功。
>
> 每条 pretty JSON 的**首行原文均为 `{**；下面同时给出首行与决定结论的后续原文，避免只引用一个没有信息量的 `{`。

## 测试真实性与隔离

- 被测入口：`gui/src-tauri/examples/update_probe.rs`，构造最小 Tauri App，把真实 `AppHandle` 交给 `update_probe_dispatch`，调用生产 `download_update` / `install_downloaded_update`；不是 mock `invoke`。
- 渠道：`E:\mqt-update-failure\channel_server.py` 在 `127.0.0.1:18099` 提供真实 TCP / HTTP 字节流；安装器由真实 minisign 测试密钥签名。
- 隔离：`MARGUERITE_CONFIG_DIR=E:\mqt-update-failure\config`，`MARGUERITE_DATA_DIR=E:\mqt-update-failure\data`，探针 exe 在 `E:\mqt-update-failure\install\marguerite-gui.exe`。未读写真实安装目录或真实 `~/.marguerite` 用户数据。
- 探针续编译：`cargo build -p marguerite-gui --example update_probe --release`，`UPDATE_PROBE_RELEASE_BUILD_EXIT=0`。仅为探针临时放开 `update_probe_dispatch` 的编译门禁，构建后已恢复；更新逻辑未改。
- Windows 加载修正：用主程序 manifest 补入探针后，heartbeat `MANIFEST_PROBE_EXIT=0`。此前 `0xC0000139` 是探针未进入 `main` 的加载失败，不计作任何故障路径证据。

公共环境（每条均实际设置）：

```powershell
$root = 'E:\mqt-update-failure'
$exe = "$root\install\marguerite-gui.exe"
$env:MARGUERITE_CONFIG_DIR = "$root\config"
$env:MARGUERITE_DATA_DIR = "$root\data"
$env:MARGUERITE_UPDATE_PROBE_PUBKEY = [IO.File]::ReadAllText("$root\keys\test.key.pub").Trim()
$env:MARGUERITE_UPDATE_PROBE_INSECURE = '1'
$env:MARGUERITE_UPDATE_PROBE_INSTALLER_ARGS_JSON = '["--probe-evidence=E:/mqt-update-failure/evidence/installer-evidence.txt","--probe-install-dir=E:/mqt-update-failure/install"]'
```

## 1. 下载中网络中断

实测命令：

```powershell
$env:MARGUERITE_UPDATE_PROBE_ENDPOINT = 'http://127.0.0.1:18099/slow/latest.json'
& $exe download
```

结果：

```text
NETWORK_RST_EXIT=0
FIRST_LINE={
```

```json
{
  "ok": false,
  "code": "download_failed",
  "phase": "download",
  "error": "error decoding response body",
  "installerPath": "E:\\mqt-update-failure\\data\\updates\\downloads\\Marguerite_0.2.21_windows-setup.exe",
  "logPath": "E:\\mqt-update-failure\\data\\updates\\last-update.log"
}
```

文件与渠道证据：

```text
PENDING_EXISTS=False
[1793717796.877] slow: sent 131072/315392 bytes, forcing RST
```

下载目录没有最终安装包或 `.part` 文件。stdout：`E:\mqt-update-failure\logs\network-rst-stdout.log`；stderr：`network-rst-stderr.log`。

## 2. 磁盘满/写失败

本轮选择用户允许的“写失败”分支，未伪称物理磁盘已写满。实测命令：

```powershell
$dir = 'E:\mqt-update-failure\data\updates\downloads'
$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
icacls.exe $dir /deny "${user}:(WD,AD)"
$env:MARGUERITE_UPDATE_PROBE_ENDPOINT = 'http://127.0.0.1:18099/ok/latest.json'
& $exe download
icacls.exe $dir /remove:d $user
```

结果：

```text
ACL_DENY_EXIT=0
WRITE_DENIED_PROBE_EXIT=0
FIRST_LINE={
ACL_RESTORE_EXIT=0
PENDING_EXISTS=False
```

```json
{
  "ok": false,
  "code": "disk_write_failed",
  "phase": "download",
  "error": "安装包保存失败: 写入安装包失败: 拒绝访问。 (os error 5)",
  "installerPath": "E:\\mqt-update-failure\\data\\updates\\downloads\\Marguerite_0.2.21_windows-setup.exe",
  "logPath": "E:\\mqt-update-failure\\data\\updates\\last-update.log"
}
```

下载目录没有最终安装包或 `.part` 文件。stdout：`E:\mqt-update-failure\logs\write-denied-stdout.log`；stderr：`write-denied-stderr.log`。

## 3. 签名校验失败

夹具将 base64 解码后的 minisign 内层签名行第 20 个字节替换，保留算法标识，只破坏签名载荷。实测命令：

```powershell
$env:MARGUERITE_UPDATE_PROBE_ENDPOINT = 'http://127.0.0.1:18099/badsig/latest.json'
& $exe download
```

结果：

```text
BAD_SIGNATURE_PAYLOAD_EXIT=0
FIRST_LINE={
PENDING_EXISTS=False
```

```json
{
  "ok": false,
  "code": "integrity_failed",
  "phase": "download",
  "error": "The signature verification failed",
  "installerPath": "E:\\mqt-update-failure\\data\\updates\\downloads\\Marguerite_0.2.21_windows-setup.exe",
  "logPath": "E:\\mqt-update-failure\\data\\updates\\last-update.log"
}
```

下载目录没有最终安装包。stdout：`E:\mqt-update-failure\logs\bad-signature-payload-stdout.log`；stderr：`bad-signature-payload-stderr.log`。

夹具纠偏记录：第一次只改了外层 base64 的注释，下载返回 `ok:true`，该次明确不计为签名失败验证；改为真实签名载荷后才得到上述结果。

## 4. 包损坏

先真实下载完整包：

```powershell
$env:MARGUERITE_UPDATE_PROBE_ENDPOINT = 'http://127.0.0.1:18099/ok/latest.json'
& $exe download
```

```text
CORRUPT_SETUP_DOWNLOAD_EXIT=0
DOWNLOAD_FIRST_LINE={
```

```json
{
  "ok": true,
  "version": "0.2.21",
  "path": "E:\\mqt-update-failure\\data\\updates\\downloads\\Marguerite_0.2.21_windows-setup.exe",
  "bytes": 157696,
  "logPath": "E:\\mqt-update-failure\\data\\updates\\last-update.log"
}
```

再把该隔离安装包截断为 1024 字节并调用生产安装命令：

```powershell
$pkg = 'E:\mqt-update-failure\data\updates\downloads\Marguerite_0.2.21_windows-setup.exe'
$fs = [IO.File]::Open($pkg, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
$fs.SetLength(1024)
$fs.Dispose()
& $exe install
```

结果：

```text
TRUNCATED_BYTES=157696->1024
CORRUPT_INSTALL_EXIT=0
INSTALL_FIRST_LINE={
```

```json
{
  "ok": false,
  "code": "installer_corrupt",
  "phase": "install",
  "error": "安装包不完整：记录 157696 字节，实际 1024 字节，请重新下载",
  "installerPath": "E:\\mqt-update-failure\\data\\updates\\downloads\\Marguerite_0.2.21_windows-setup.exe",
  "logPath": "E:\\mqt-update-failure\\data\\updates\\last-update.log"
}
```

失败发生在联网复查、签名验证、备份和启动安装器之前，损坏包没有被当作完整包安装。下载 stdout：`E:\mqt-update-failure\logs\corrupt-setup-download-stdout.log`；安装 stdout：`corrupt-install-stdout.log`；对应 stderr 同目录。

## 未覆盖边界

- 没有构造物理磁盘剩余 0 字节；实测的是同级“写失败”分支，真实 NTFS `os error 5`。
- 没有实测安装器启动后的中途失败、旧版本恢复、版本回滚和重启 pending；本轮只选择“包损坏”分支。
- 本文不构成 `scripts/verify.sh --clean --all` 全量门禁通过声明，只记录上述四个真实故障动作的证据。
