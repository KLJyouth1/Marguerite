# 2026-12-07 · 硬编码基线变更审计（ops_api 重写）

> 载体：`scripts/hardcoded-baseline.json` 的 1 条 change_log（`add server/app/ops_api.py / 900`）。
> 触发：`server/app/ops_api.py` 的 `/api/admin/ops/backup` 与 `/api/admin/ops/migrate-status`
> 重写（见 `audit/full-scan-2026-12-05/CLOSURE-2026-12-05.md` §6 与本轮 P1 修复）。
>
> 关于 `15` 与 `600`：这两条基线条目是上一轮（2026-12-06）随生产文件取回时登记的，
> **从未进入 HEAD**（`git show HEAD:scripts/hardcoded-baseline.json` 里没有它们）。
> 本轮重写后这两个字面量在源码中消失，条目与对应的 add 记录一并删除，因此相对 HEAD
> 的真实 diff 只有 `add 900` 一条 —— 门禁按 HEAD 对账，多登记 prune 会被判
> 「change_log 与实际基线 diff 不匹配」。

## 1. 为什么改 ops_api

生产实测（root@45.207.195.85，2026-12-07）：

| 事实 | 证据 |
|---|---|
| 站点服务以 `marguerite` 账号运行 | `ps -eo user,args \| grep uvicorn` → `marguerite` |
| `/etc/marguerite-site.env` 与 `/etc/marguerite-mysql.cnf` 是 `600 root` | `sudo -u marguerite test -r` → 两个都 `READ_DENIED` |
| 因此 `/migrate-status` 把生产 MySQL 误报成 `sqlite`、`mysql_ping` 恒为 `failed` | 重写后在生产跑 `ops_migrate_status()` → `current_backend=mysql, db_ping=ok` |
| `/backup` 在进程内直跑脚本必然失败（读不到 cnf） | 改触发 systemd 单元后，以 `marguerite` 身份 `systemctl start marguerite-backup.service` → exit 0，产出 `full-20261207T094536Z`（`status=ok`，5 个产物） |

## 2. 三条基线变更的语义审查

| action | file | line_pattern | 语义审查结论 |
|---|---|---|---|
| prune | `server/app/ops_api.py` | `15` | 原 `mysqladmin ping` 的 `timeout=15`。该调用连同 `mysqladmin` 一起被移除：它依赖服务账号读不到的 `/etc/marguerite-mysql.cnf`，恒返回失败，属于「量具坏」而非真实连通性。改用应用自己的 `connect(DATABASE_URL)` + `SELECT 1`，字面量随调用消失，不是被搬去别处。 |
| prune | `server/app/ops_api.py` | `600` | 原进程内直跑备份脚本的 `timeout=600`。备份改由 systemd 单元执行（`systemctl start`，oneshot，root 身份），进程内不再跑备份脚本，超时参数随之消失；`systemctl start` 的等待上限改为 `900`（见下条 add），因为含 `--with-downloads` 的全量备份实测约 74 s、下载资产达 1.17 GB。 |
| add | `server/app/ops_api.py` | `900` | `systemctl start marguerite-backup.service` 的子进程超时。语义审查：这是「等 oneshot 单元跑完」的上限，取值依据是生产实测耗时（74 s）加约 10 倍余量；它不是幂等性或正确性判据，单元自身失败仍以非零码返回并由端点转成 503/500。暂无配置化必要（仅 owner 可触发，且与 `MANAGED_SERVICES` 白名单同类操作）。 |

## 3. 未登记为基线的部分

- `server/scripts/backup_full.py`（本轮从生产取回并纳入版本控制）、`deploy/systemd/*`、
  `server/tests/test_ops_api.py` 均不在硬编码扫描面内（`check-hardcoded-values.py`
  本轮输出 `new=1`，即上表 add 的 `900`，无其它新增命中）。
- `backup_full.py` 里的 `/var/lib/marguerite-backups`、`/etc/marguerite-mysql.cnf` 等是
  宿主机部署契约，不是可配置项：它由 `deploy/systemd/marguerite-backup.service` 以
  固定 `ExecStart` 调用，与单元文件一起构成一份不可分拆的部署事实。
