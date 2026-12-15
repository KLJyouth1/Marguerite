# 安全事件与处置单（2026-12-05）

> 来源：`security-report.md` 逐条核实 + git 历史取证（详见 `reports/upload-check.md` B 节）。
> 本文件只做取证与处置建议；未改任何密钥、脚本或 git 历史。

## 1. 结论

| 编号 | 事件 | 严重度 | 状态 |
|---|---|---|---|
| SEC-INC-1 | DeepSeek API Key 进入 `origin/master` / `origin/muse-bridge` 历史 | **P0** | 待轮换（用户动作） |
| SEC-INC-2 | 本机 8 处明文后台管理员口令 `168KLJyouth.`（6 个审计脚本） | **P0** | 待改密/删脚本 |
| SEC-INC-3 | 本机真实 PEM 私钥 `loopback-preview-key.pem` | **P0** | 待删除/轮换 |
| SEC-INC-4 | `.workbuddy-ai/tmp/recover_en_from_bundle.cjs:73` 使用 `new Function` | P0（本机、临时） | 待替换/删除 |
| SEC-INC-5 | `.env:3` 仍保存 SEC-INC-1 同一把 Key | P1 | 随轮换更新 |

## 2. SEC-INC-1：Key 进入远端历史

### 2.1 证据（可复跑）

```bash
cd D:/Downloads/Marguerite
git log --all --oneline -S 'sk-bfd5…[REDACTED]' -- .
# 95f1d3f8 feat(core): 后端既有改动落库 + 修 doctor 项数与 ModelProfile 字段缺失
# 9362b1f7 chore(repo): 初始化 git 仓库并锁定双编译门禁绿态
git merge-base --is-ancestor 9362b1f7 origin/master; echo $?   # 0
git branch -r --contains 9362b1f7 | grep origin                # origin/master, origin/muse-bridge
```

- 当前树 `smoke_orchestrate.sh` 已改为从环境变量/`.env` 读取，**当前 HEAD 不含明文**；但 git 对象仍保留。
- `.env` 从未被跟踪，但磁盘上仍是同一把 Key。
- 远端：`ssh://git@ssh.github.com:443/KLJyouth1/Marguerite.git`。

### 2.2 必做（按顺序）

1. **轮换**：DeepSeek 控制台 revoke `sk-bfd5…`，生成新 Key；只写入本机凭据库或 `~/.marguerite/config.yaml`，不要写进仓库内文件。
2. **更新本机**：`D:/Downloads/Marguerite/.env` 第 3 行替换为新 Key；确认 `.env` 权限仅当前用户；清理 shell 历史/脚本里的旧值。
3. **决定是否改写历史**：
   - 若仓库是 **private** 且访问者可信：轮换即可，历史改写可选；仍在泄露面上，建议排期。
   - 若仓库 **public 或曾 public**：必须改写。推荐 `git filter-repo`：
     ```bash
     git filter-repo --replace-text <(printf 'sk-bfd5…[REDACTED]==>***REMOVED***\n')
     # 然后 force-push 所有受影响分支（master + muse-bridge + 备份分支）
     ```
   - **注意**：本仓有 166 个领先 origin/master 的提交、756 处未提交改动、大量未跟踪证据；改写前先做完整 bundle 备份（`git bundle create ../marguerite-pre-rewrite.bundle --all`），并让所有并发会话停手。
4. **验证**：`git log --all -S 'sk-bfd59e' --oneline` 应为空；`git grep -n 'sk-bfd5' HEAD` 应为空；`python scripts/check-secrets.py` 通过。

## 3. SEC-INC-2：明文管理员口令（本机未跟踪）

| 文件 | 行 |
|---|---|
| `artifacts/account-order-audit.mjs` | 5 |
| `artifacts/admin-gate-audit.mjs` | 15, 18, 19 |
| `artifacts/admin-mobile-audit.mjs` | 13 |
| `artifacts/admin-plan-audit.mjs` | 15 |
| `artifacts/admin-view-audit.mjs` | 13 |
| `artifacts/admin-views-audit.mjs` | 13 |

处置：到 `gxggm.com` / 本地 `127.0.0.1:8790` 后台改密（按已泄露处理）；删除这 6 个一次性审计脚本，或改为 `process.env.AUDIT_PASSWORD`；排查同一口令是否在别处复用。

## 4. SEC-INC-3：PEM 私钥

- 路径：`artifacts/e2e-private-browser-results/preview-origin-csp-Control-…/loopback-preview-key.pem`。
- 处置：删除；若它保护过任何可达服务，重新生成密钥对并更新信任端。

## 5. SEC-INC-4/5：动态执行与 .env

- `.workbuddy-ai/tmp/recover_en_from_bundle.cjs:73`：`new Function('return (' + literal + ')')()` → 改 `JSON.parse(literal)` 或直接删除（tmp 文件）。
- `.env:3`：随 SEC-INC-1 轮换；不要提交。

## 6. 防止复发

1. 根目录新增 `.code-security.json`（本机策略，可选提交）：
   ```json
   {
     "exclude": ["artifacts/**", ".workbuddy*/**", ".zcode/**", ".zwork/**", ".screenshots/**", "docs/archive/**", "third_party/**", "target/**", "node_modules/**"],
     "failOn": "high"
   }
   ```
2. 规则降噪：SEC-001 加 Playwright `$$eval` 例外；SEC-201 只在源码生效；SEC-008 要求污点链；SEC-304 跳过 JSON/夹具。
3. pre-commit 增加 `check-secrets.py` 与 `git diff --cached | grep -E 'sk-[A-Za-z0-9]{20,}'` 双保险。
4. 所有一次性审计脚本从 `artifacts/` 生成时不得写死口令；统一读环境变量。
5. 轮换后重扫：`secure_scan` + `secure_report`，目标 `critical=0, high=0`（排除目录后）。

## 7. 边界

- 本单未执行轮换、未删除任何本机文件、未改写 git 历史（这些动作不可逆或需要账号权限）。
- 密钥全文只在 `reports/upload-check.md` 与 git 对象中存在；本单用前缀 `sk-bfd5…`。
- `168KLJyouth.` 口令属于用户资产，本单只列位置与处置，不复制到新文件。