# KLJyouth1/Marguerite 公开暴露面应急排查（只读）

> 排查时间：2026-11-04T14:43:20+08:00（2026-11-04T06:43:20Z）  
> 目标：`https://github.com/KLJyouth1/Marguerite`  
> 执行边界：只读；未改可见性、未 push、未 commit、未改 settings、未删仓库、未读取或修改任何 CI secret 值、未运行构建/测试。  
> 掩码口径：完整 token 一律只保留前 6、后 4；过短的前缀/正则字面量保持原样，它们不是完整凭据。  
> 判定口径：`real` 仅指用户已经确认的已知 key；显式 fake/example/placeholder 形态记为 `fixture`；其余一律 `unknown`，不凭字符串形状断言真实有效。

## 1. 时间线（只列有证据的事实）

| 时间 | 事实 | 证据 |
|---|---|---|
| 2026-08-18T11:31:54Z | 提交 `9362b1f717afc4eca20fb955a5d25f73f4476734` 创建，父提交为空；其 `smoke_orchestrate.sh` 含已知 key | GitHub commit API、contents API、匿名 raw 请求 |
| 2026-10-17T03:36:54Z | GitHub 仓库对象创建 | 仓库 API `created_at` |
| 2026-10-27 至 2026-10-29 | 创建 `v0.2.17`、`v0.2.18`、`v0.2.19` 三个 Release | Release API |
| 2026-11-02T02:54:24Z | 当前远程 `master` 顶点 `75450aa501912afe302e39f36646a5135ee0c55c` 的提交/推送时间 | commit API、仓库 API |
| 2026-11-04T06:43:20Z | 本次只读排查；仓库仍为 `PUBLIC`，已知 key 可匿名读取 | 仓库 API、匿名 raw HTTP 200 |

**不能从现有证据确定首次公开的具体时刻。** `created_at` 不是“开始公开”的同义词，commit 日期也不是公开日期。

## 2. 三项直接结论

1. **这是本地 `d:\Downloads\Marguerite` 的对应远程，不是另一个东西。** 本地 `origin` 精确指向它；远程 `origin/master=75450aa…` 在本地也是同一 Git commit；本地 HEAD 与远程 HEAD 有共同祖先 `2b54346…`，当前为本地 ahead 3、远程 ahead 4 的分叉状态。
2. **已知 key 在远程同样可达，而且可匿名读取。** 未使用 `gh` 凭据请求 `9362b1f7:smoke_orchestrate.sh` 的 raw URL，返回 HTTP 200、3066 字节、命中 `sk-bfd…29f4` 一次。31/31 个本地已确认提交均可从远程 `master` 与 `v0.2.17` / `v0.2.18` / `v0.2.19` 到达。
3. **转 private 会破坏现有公开入口，但不等于凭据处置。** 该账号是 GitHub Free：Pages 会自动取消发布；2 个 stars 会被清空；匿名 clone/raw、主仓库 Release 下载、公开 badge/Actions 页面会失效。主仓库工作流不会仅因转 private 被删除，但私有仓库 Actions 用量进入私有额度/计费口径。独立公开仓库 `Marguerite-Releases` 不会因主仓库转 private 自动变私有。**最小动作是“立即吊销/轮换 key + 将主仓库转 private”，不是只做其中一个，也不是先做历史改写。**

## 3. 暴露面清单

| 对象 | 当前可见性/状态 | 风险 | 证据 |
|---|---|---|---|
| `KLJyouth1/Marguerite` | `PUBLIC`，默认分支 `master`，API size 176854 KB（172.71 MiB） | 任何人可读取源码与可达历史 | 仓库 API |
| 提交 `9362b1f7` | 远程存在，匿名 raw HTTP 200 | 已知真实 key `sk-bfd…29f4` 可读取 | contents API + 无凭据 raw 请求 |
| `master`、`v0.2.17`、`v0.2.18`、`v0.2.19` | 均公开 | 31/31 个含 key 提交全部可从这些 ref 到达 | branch/tag API + `merge-base` 对账 |
| 当前 `master` 树 | `smoke_orchestrate.sh` 仍存在，但 blob 已变为 `d4cac454…` | 当前文件的指定 `sk-` token 正则命中为 0；历史风险仍成立 | tree/contents API |
| 默认分支全树 | 9353 个 blob；67 个候选文件 | `real=0 / fixture=17 / unknown=99`；`unknown` 需复核，不能直接当作安全 | 完整 blob 扫描 |
| GitHub Pages | 已启用，`https://kljyouth1.github.io/Marguerite/`，workflow 部署 | 网站公开；Free 账号转 private 会自动取消发布 | Pages API、账号 plan、GitHub 官方文档 |
| Releases | `v0.2.17` / `v0.2.18` / `v0.2.19`，共 5 个主仓库资产 | 转 private 后匿名下载与公开链接失效 | Release API |
| Packages | 关联 Package 数 0 | 当前无 Package 暴露/迁移影响 | GraphQL `packages.totalCount=0` |
| Actions secrets | 仓库级名称 `[]`；`github-pages` 环境名称 `[]` | 本次未发现已配置 secret 名称；未读取任何值 | Actions secrets API（只取名称） |
| Actions workflows | CI / Deploy website / Release 均 active | 转 private 不删除工作流；公开 badge/日志入口不再匿名可用；私有额度口径改变 | Actions API |
| Issues / PR | 全部状态均 0 | 没有标题层面的敏感内容暴露面；未展开正文 | issue/pr API，仅标题字段 |
| Fork / star / watcher | fork 0、star 2、subscriber 0 | 无现存公开 fork 要处理；转 private 会清空 stars/watchers | 仓库、fork、stargazer API |
| 协作者 | API 仅返回 `KLJyouth1`，admin | 转 private 后公开访问被收回，现有协作者保留权限 | collaborators API |
| 近 14 天流量 | clone 486 次 / 116 unique；view 25 次 / 2 unique | 不能撤回已有复制；unique 含本人、CI、自动工具，不等于攻击者人数 | traffic API |
| 账号其他公开仓库 | 除本仓库外另有 7 个公开仓库 | 可能存在独立暴露面；本次只列清单，未扫描其内容 | `gh repo list --visibility=public` |

### 账号下全部公开仓库（8 个）

1. `KLJyouth1/Marguerite`
2. `KLJyouth1/Marguerite-Releases`
3. `KLJyouth1/KLJyouth-office-Modle`
4. `KLJyouth1/ddos_security_labs`
5. `KLJyouth1/ccd-recovery-pro`
6. `KLJyouth1/KLJyouth1`
7. `KLJyouth1/zerophone`
8. `KLJyouth1/caisiqi`

## 4. 立即处置建议

### 4.1 可以自动化，但本次未执行（需要另行明确授权）

1. **先确认旧 key 已在签发平台吊销，再改变可见性。** 可见性命令可自动化，但吊销 key 必须在真正的签发平台完成，GitHub CLI 无法代替。
2. 授权后可执行：

```powershell
gh repo edit KLJyouth1/Marguerite --visibility private
gh repo view KLJyouth1/Marguerite --json visibility
```

   验收标准：返回 `PRIVATE`；再用无凭据 raw 请求确认旧的公开 URL 不再匿名可读。
3. 冻结所有 push / Release，保存 refs 与 bundle，复核协作者和其他 clone 后，才评估历史改写。既有方案见 `docs/audit/2026-11-04-history-rewrite-plan.md`；**本次未执行其中任何写操作。**
4. 对其余 7 个公开仓库分别运行同口径的只读凭据扫描；本报告没有扫描它们，不能将本报告的默认分支结论外推过去。
5. 对默认分支 99 条 `unknown` 做人工复核，尤其是完整 token 形态；不要把 bare prefix（例如单独的 `ghp_`、`AKIA`、`xoxb-`）当成已证实凭据，也不要把完整测试 token 自动当成无效。

### 4.2 不能只靠自动化，需要判断/人工处置

- **吊销与轮换是第一动作。** 转 private、删文件、改历史都不能使已泄露 key 失效。
- 如果官网不能中断：先把静态官网迁到一个**只含公开网站资产**的独立公开仓库，再把主仓库转 private；不要为了保留 Pages 而推迟 key 吊销。
- 如果需要继续公开下载：优先使用已经独立公开的 `KLJyouth1/Marguerite-Releases`，不要把含敏感历史的源码仓库重新公开。
- 如果依赖主仓库的匿名 raw / Release / badge / Actions 链接：先列出消费者并迁移链接，再转 private；互联网上的全部外部引用无法由 GitHub API 穷举。
- 如果以后执行历史改写：先 private、备份、停 push、通知协作者，再单独审批强制更新；历史改写不能代替轮换，也不能收回已有 clone。

## 5. 转 private 的影响与最小动作

| 项目 | 影响 | 本仓库具体情况 |
|---|---|---|
| 已知 key | **不会失效**；旧 URL 的匿名访问会被阻断，但已有复制不可撤回 | 必须先吊销/轮换 |
| Pages | GitHub Free 下已发布 Pages 会自动取消发布 | 当前有公开 Pages，无自定义域名（`cname=null`） |
| Stars / watchers | 官方说明转 private 会清空 stars/watchers | 当前 star 2、subscriber 0 |
| Fork | 现存公开 fork 会保持公开并脱离网络 | 当前 fork 0，无现存 fork 影响 |
| 主仓库 Releases | 页面与资产不再匿名下载 | 3 个 Release、5 个资产 |
| `Marguerite-Releases` | 不受主仓库可见性变化自动影响 | 它仍是独立 `PUBLIC` 仓库 |
| README / 官网链接 | 主仓库 clone、 Pages、badge 等公开链接失效；指向独立 Releases 仓库的链接不因主仓库 private 自动失效 | 已发现 README 与 website 中的相关 URL |
| CI / Release workflows | 工作流与配置不会仅因 private 被删除；公开 badge/日志不再匿名可见；私有仓库用量进入私有额度/计费口径 | 三条工作流 active；私有额度口径改变 |
| Actions secrets | 不需要通过转 private 来“清除”；本报告未读取值 | 仓库级与 `github-pages` 环境 secret 名称均为空 |
| Code scanning / Dependabot 自定义规则 | 官方说明 Free 私有仓库部分安全能力会受限 | 本次未核验这些功能是否启用，不声称它们当前存在 |

**建议的最小动作组合：**

1. 用户立即在 key 签发平台 **Revoke/Delete 旧 key**，再签发并配置新 key。
2. 接受 Pages 暂停与 stars 清空后，将主仓库改为 **private**。若 Pages 不能停，先迁移公开静态站，再改 private；不得因此延迟第 1 步。
3. 保持独立 `Marguerite-Releases` 公开，以保留安装包分发；主仓库历史清理另走备份与审批流程。

## 6. 需要用户本人动手的事项

### 6.1 吊销已暴露 key（最高优先级）

1. 打开签发该 `sk-` key 的服务商控制台，进入 **API Keys / Credentials / 密钥管理**。
2. 按尾号 `29f4` 找到旧 key，点击 **Revoke / Delete / 吊销 / 删除** 并确认。不要在 issue、聊天或报告中粘贴完整值。
3. 创建新 key，只更新本地私密配置或 CI Secrets；新值不得写入仓库。
4. 在服务商控制台确认旧 key 状态已是 revoked/deleted，并检查用量/日志是否有异常调用。服务商未由现有证据确定，因此不能给出更具体的供应商菜单名。

### 6.2 将 GitHub 仓库转 private

在 `https://github.com/KLJyouth1/Marguerite`：

1. 点击仓库名下方 **Settings**。
2. 滚到 **Danger Zone**。
3. 在 **Change repository visibility** 右侧点击 **Change visibility**。
4. 选择 **Private**。
5. 按对话框要求确认仓库名，点击 **I have read and understand these effects**。
6. 点击 **Make this repository private**。
7. 回到仓库页确认出现 **Private** 标记；再进入 **Settings → Pages**，确认 Free 计划下网站已取消发布。

官方操作路径与后果：<https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility>

### 6.3 检查其余公开仓库

打开 `https://github.com/KLJyouth1?tab=repositories`，在可见性筛选中选择 **Public**，逐个检查上面列出的另外 7 个仓库；本报告没有对它们做内容扫描。

## 7. 命令与原始输出

### 7.1 本地与远程是不是同一份代码

命令：

```powershell
git remote -v
git rev-parse HEAD origin/master
git merge-base HEAD origin/master
git rev-list --left-right --count HEAD...origin/master
git show -s --format='%H %cI %s' HEAD origin/master
```

原始输出：

```text
origin	https://github.com/KLJyouth1/Marguerite.git (fetch)
origin	https://github.com/KLJyouth1/Marguerite.git (push)
526c0a7463fa42ea0f116a48577ef66a3aadf551
75450aa501912afe302e39f36646a5135ee0c55c
2b54346cb3b5039b46e30d76a9eba4638030c462
3	4
526c0a7463fa42ea0f116a48577ef66a3aadf551 2026-11-02T10:44:17+08:00 feat(website): 0.2.20 发版换版——changelog 线A/B/C条目 + 0.2.19 归档 + 版本展示升版
75450aa501912afe302e39f36646a5135ee0c55c 2026-11-02T10:54:24+08:00 feat(website): 0.2.20 发版换版——changelog 线A/B/C条目 + 0.2.19 归档 + 版本展示升版
```

### 7.2 仓库身份、大小、默认分支与最近推送

命令：

```powershell
gh api repos/KLJyouth1/Marguerite --jq '{full_name,visibility,private,default_branch,size,created_at,updated_at,pushed_at,forks_count,stargazers_count,open_issues_count,has_pages,homepage,archived,disabled}'
gh api repos/KLJyouth1/Marguerite/commits/master --jq '{sha:.sha,committer_date:.commit.committer.date,author_date:.commit.author.date,message:.commit.message,parents:[.parents[].sha]}'
```

原始输出：

```json
{"archived":false,"created_at":"2026-10-17T03:36:54Z","default_branch":"master","disabled":false,"forks_count":0,"full_name":"KLJyouth1/Marguerite","has_pages":true,"homepage":null,"open_issues_count":0,"private":false,"pushed_at":"2026-11-02T02:54:24Z","size":176854,"stargazers_count":2,"updated_at":"2026-11-02T02:54:26Z","visibility":"public"}
{"author_date":"2026-11-02T02:54:24Z","committer_date":"2026-11-02T02:54:24Z","message":"feat(website): 0.2.20 发版换版——changelog 线A/B/C条目 + 0.2.19 归档 + 版本展示升版","parents":["c345165041db1d9bd8550efa535c9ab25d7bca77"],"sha":"75450aa501912afe302e39f36646a5135ee0c55c"}
```

大小换算命令与输出：

```powershell
[pscustomobject]@{github_size_kb=176854;derived_mib=[math]::Round(176854/1024,2)} | ConvertTo-Json -Compress
```

```json
{"github_size_kb":176854,"derived_mib":172.71}
```

### 7.3 分支与 tag

命令：

```powershell
gh api repos/KLJyouth1/Marguerite/branches --paginate --jq '.[] | {name,sha:.commit.sha,protected}'
gh api repos/KLJyouth1/Marguerite/tags --paginate --jq '.[] | {name,sha:.commit.sha}'
git rev-parse 'v0.2.19^{}' 'v0.2.18^{}' 'v0.2.17^{}'
```

原始输出：

```json
{"name":"master","protected":false,"sha":"75450aa501912afe302e39f36646a5135ee0c55c"}
{"name":"v0.2.19","sha":"9a6ceb065ac411287f02cc0902bf6ce4698f361e"}
{"name":"v0.2.18","sha":"43158daa4fd836dd624e17f68ca2d8a054268bca"}
{"name":"v0.2.17","sha":"478da2e0a2b152c67a6362e3cf6e70048bd3388b"}
```

```text
9a6ceb065ac411287f02cc0902bf6ce4698f361e
43158daa4fd836dd624e17f68ca2d8a054268bca
478da2e0a2b152c67a6362e3cf6e70048bd3388b
```

### 7.4 已知 key 的远程内容与匿名可达性

提交元数据命令：

```powershell
gh api repos/KLJyouth1/Marguerite/commits/9362b1f7 --jq '{sha:.sha,committer_date:.commit.committer.date,message:.commit.message,parents:[.parents[].sha]}'
```

原始输出：

```json
{"committer_date":"2026-08-18T11:31:54Z","message":"chore(repo): 初始化 git 仓库并锁定双编译门禁绿态\n\n- 后端 cargo check -p marguerite-core: EXIT=0, 0 warning\n- 前端 npm run build: 12 门禁 + vue-tsc 0 err + vite 产出 210 文件\n- 前端 npm run test:unit: 3095 条全部通过\n- 本轮修复: lib.rs 重复 mod(E0428) / Cargo.toml 重复表头 / com.rs Windows 0.62.2 COM API 修正 / RouterFxStrip routeTokenTitle 显式泛型暴露\n- .gitignore 锁定: third_party(101G外部快照) / target(19G) / release(519M) / dist(任意层) / webui/node_modules(134M) / webui/dist / **/node_modules / __pycache__ / .venv / egg-info / _*.txt","parents":[],"sha":"9362b1f717afc4eca20fb955a5d25f73f4476734"}
```

内容查询命令（只在内存中解码和掩码，不打印完整文件）：

```powershell
$r = gh api 'repos/KLJyouth1/Marguerite/contents/smoke_orchestrate.sh?ref=9362b1f717afc4eca20fb955a5d25f73f4476734' | ConvertFrom-Json
$text = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String(($r.content -replace '\s','')))
$ms = [regex]::Matches($text,'sk-[A-Za-z0-9]{20,}')
$masked = @($ms | ForEach-Object { $v=$_.Value; $v.Substring(0,6)+'…'+$v.Substring($v.Length-4) })
[pscustomobject]@{path=$r.path;blob_sha=$r.sha;size=$r.size;match_count=$ms.Count;masked_matches=$masked} | ConvertTo-Json -Compress
git ls-tree 9362b1f717afc4eca20fb955a5d25f73f4476734 -- smoke_orchestrate.sh
```

原始输出：

```text
{"path":"smoke_orchestrate.sh","blob_sha":"8ae151f4dc22c7a2ac7b80f48324678fde025aeb","size":3066,"match_count":1,"masked_matches":["sk-bfd…29f4"]}
100644 blob 8ae151f4dc22c7a2ac7b80f48324678fde025aeb	smoke_orchestrate.sh
```

无 GitHub 凭据的匿名 raw 请求：

```powershell
$uri='https://raw.githubusercontent.com/KLJyouth1/Marguerite/9362b1f717afc4eca20fb955a5d25f73f4476734/smoke_orchestrate.sh'
$resp=Invoke-WebRequest -UseBasicParsing -Uri $uri -TimeoutSec 30
$ms=[regex]::Matches($resp.Content,'sk-[A-Za-z0-9]{20,}')
$masked=@($ms | ForEach-Object { $v=$_.Value; $v.Substring(0,6)+'…'+$v.Substring($v.Length-4) })
[pscustomobject]@{authentication='none (no gh credentials used)';status=[int]$resp.StatusCode;bytes=$resp.RawContentLength;match_count=$ms.Count;masked_matches=$masked} | ConvertTo-Json -Compress
```

原始输出：

```json
{"authentication":"none (no gh credentials used)","status":200,"bytes":3066,"match_count":1,"masked_matches":["sk-bfd…29f4"]}
```

当前 `master` 中该文件的状态：

```powershell
$r = gh api 'repos/KLJyouth1/Marguerite/git/trees/master?recursive=1' | ConvertFrom-Json
[pscustomobject]@{sha=$r.sha;truncated=$r.truncated;tree_entries=$r.tree.Count;smoke_orchestrate_entries=@($r.tree | Where-Object { $_.path -eq 'smoke_orchestrate.sh' } | Select-Object path,sha)} | ConvertTo-Json -Compress -Depth 4

$r = gh api 'repos/KLJyouth1/Marguerite/contents/smoke_orchestrate.sh?ref=master' | ConvertFrom-Json
$text = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String(($r.content -replace '\s','')))
$ms = [regex]::Matches($text,'sk-[A-Za-z0-9]{20,}')
$masked = @($ms | ForEach-Object { $v=$_.Value; if ($v.Length -gt 10) { $v.Substring(0,6)+'…'+$v.Substring($v.Length-4) } else { $v } })
[pscustomobject]@{path=$r.path;blob_sha=$r.sha;size=$r.size;sk_match_count=$ms.Count;masked_matches=$masked} | ConvertTo-Json -Compress
```

原始输出：

```json
{"sha":"75450aa501912afe302e39f36646a5135ee0c55c","truncated":false,"tree_entries":10958,"smoke_orchestrate_entries":[{"path":"smoke_orchestrate.sh","sha":"d4cac4548c9c75606c7abd9e2236e9712e37da4b"}]}
{"path":"smoke_orchestrate.sh","blob_sha":"d4cac4548c9c75606c7abd9e2236e9712e37da4b","size":4097,"sk_match_count":0,"masked_matches":[]}
```

### 7.5 31 个提交与远程 refs 的对账

方法：远程 API 已确认唯一分支 `master` 与三个 tag 的 commit SHA；这些 SHA 均存在于本地对象库。对每个本地已确认提交执行 `git merge-base --is-ancestor <commit> <remote-ref-commit>`，输出其可达远程 ref。

命令核心：

```powershell
$refs = [ordered]@{
  master='75450aa501912afe302e39f36646a5135ee0c55c'
  'v0.2.19'='9a6ceb065ac411287f02cc0902bf6ce4698f361e'
  'v0.2.18'='43158daa4fd836dd624e17f68ca2d8a054268bca'
  'v0.2.17'='478da2e0a2b152c67a6362e3cf6e70048bd3388b'
}
# 对 31 个短 SHA 分别执行：
git merge-base --is-ancestor <commit> <remote-ref-commit>
```

原始汇总输出：

```json
{"total":31,"reachable":31,"not_reachable":0,"known_9362b1f7_refs":["master","v0.2.19","v0.2.18","v0.2.17"]}
```

31 条逐项结果（`M`=`master`，`19`=`v0.2.19`，`18`=`v0.2.18`，`17`=`v0.2.17`；每项均来自上述原始逐项 JSON 输出）：

| commit | 可达远程 refs |
|---|---|
| `109db3c5d77f3554eb87190b9c93cb9c95a3feda` | M, 19, 18, 17 |
| `f29a465a7570f00b8eaad7ba39da83cc90d78604` | M, 19, 18, 17 |
| `126e79080a8dae34c36f266536268308bf4e1b22` | M, 19, 18, 17 |
| `b6d6362dd127cc6801d34cf2b9d0a6e5e1f46a70` | M, 19, 18, 17 |
| `cb659f61f449bb92044631ec0aaf2394763a4df8` | M, 19, 18, 17 |
| `453c6e06a6b13c0ace9087fd001c79ac9664e9ee` | M, 19, 18, 17 |
| `a136eb8aab92a432544c02a49146b6a552f9eb4c` | M, 19, 18, 17 |
| `642c1716e49387b5d24f31d15257eaa85281d45b` | M, 19, 18, 17 |
| `ea0b5254a884c1329f9da2311531478fe772050c` | M, 19, 18, 17 |
| `3e60dfc92ed990a1ca6676e959c159dff2fb18a5` | M, 19, 18, 17 |
| `53a5c33e94e0c994b3e9d86c92990c1a1baa33ab` | M, 19, 18, 17 |
| `c4ee2525828ebcbf7fa80797ad81fdc861645794` | M, 19, 18, 17 |
| `f1d39832b54ff45d8dcd7756ea63d7e39763b81b` | M, 19, 18, 17 |
| `adf9be84b1d1dc582075d800e531030212d876b9` | M, 19, 18, 17 |
| `ddd0bb4b3c78a57122f6b404c9c4a76f5641f57d` | M, 19, 18, 17 |
| `29163a28f0adf3871a9f6f12bc78a0e82f051314` | M, 19, 18, 17 |
| `722bccf382d4bca9f3a88f2155c4e60ec9f74fbf` | M, 19, 18, 17 |
| `72f1f1365bc83728cafef6488f033a7f57c41548` | M, 19, 18, 17 |
| `f39b6f0ef071d5e9ca24c7aab33d5ff11e7544f6` | M, 19, 18, 17 |
| `6e85a83ac683ce07b006f189488532a9d93332f1` | M, 19, 18, 17 |
| `01e6e2192ab2a2b324aeb1d8c1e014dd7857cf0f` | M, 19, 18, 17 |
| `725aefa2079640b65e41d555ad3b377afd4d075b` | M, 19, 18, 17 |
| `7d75c705b4fda44ec39ba8026544b2d5d80ab1fd` | M, 19, 18, 17 |
| `e43ffffb1be2926294d0f9541c94bf831bdb4c15` | M, 19, 18, 17 |
| `3639742f2bca3b0da9015572fd39d96446855a05` | M, 19, 18, 17 |
| `0cdbab299a91b3f82ac3bd1b7d593e9bf890876a` | M, 19, 18, 17 |
| `1a5e467dd38d819bfac1a4951bce07650b6849c7` | M, 19, 18, 17 |
| `df86860735180169d03f1db5b8888c672010b2e2` | M, 19, 18, 17 |
| `268de52cb13ed45c8da2317c4a9b5be21b85b565` | M, 19, 18, 17 |
| `f2942c3c3b33ba8a61a723294ece712d3926662f` | M, 19, 18, 17 |
| `9362b1f717afc4eca20fb955a5d25f73f4476734` | M, 19, 18, 17 |

### 7.6 默认分支文件树的完整扫描

扫描对象是远程 API 返回的 `master=75450aa…`，不是本地 Dirty Worktree。由于该完全相同 SHA 的 commit 与 blob 已在本地对象库，使用内容寻址的 blob SHA 读取，与远程默认分支内容一一对应。检测正则覆盖用户指定的七类；为便于掩码和分类，若前缀后连续字符构成已知 token 形态，则扩展取完整 token 后再掩码。首次按路径读取有 3 个非 ASCII 长路径失败，已弃用该次结果；以下最终扫描改为 blob SHA，进程退出码 0、无读取错误。

命令（PowerShell 执行 Python 3.14.0）：

```powershell
$code = @'
import json, re, subprocess, sys
commit = '75450aa501912afe302e39f36646a5135ee0c55c'
patterns = [
    ('sk', rb'sk-[A-Za-z0-9]{20,}', rb'sk-[A-Za-z0-9]{20,}'),
    ('ghp', rb'ghp_', rb'ghp_[A-Za-z0-9]{20,}'),
    ('github_pat', rb'github_pat_', rb'github_pat_[A-Za-z0-9_]{20,}'),
    ('AKIA', rb'AKIA', rb'AKIA[0-9A-Z]{16}'),
    ('xox', rb'xox[baprs]-', rb'xox[baprs]-[A-Za-z0-9-]{8,}'),
    ('AIza', rb'AIza', rb'AIza[0-9A-Za-z_-]{30,}'),
    ('PRIVATE_KEY', rb'-----BEGIN .*PRIVATE KEY-----', rb'-----BEGIN .*PRIVATE KEY-----'),
]
combined = b'|'.join(b'(' + p[1] + b')' for p in patterns)
tree_raw = subprocess.check_output(['git', 'ls-tree', '-r', '-z', commit])
blob_by_path = {}
for entry in tree_raw.split(b'\0'):
    if not entry:
        continue
    meta, path = entry.split(b'\t', 1)
    parts = meta.split()
    if len(parts) == 3 and parts[1] == b'blob':
        blob_by_path[path] = parts[2].decode('ascii')
grep = subprocess.run(['git', 'grep', '-I', '-l', '-z', '-E', combined, commit, '--'], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
if grep.returncode not in (0, 1):
    raise SystemExit('git grep failed: ' + grep.stderr.decode('utf-8', 'replace'))
items = [x for x in grep.stdout.split(b'\0') if x]
seen, rows, raw_match_count = set(), [], 0
for item in items:
    path = item.split(b':', 1)[1]
    content = subprocess.check_output(['git', 'cat-file', 'blob', blob_by_path[path]])
    for kind, detection, expansion in patterns:
        detector, expander = re.compile(detection), re.compile(expansion)
        for match in detector.finditer(content):
            raw_match_count += 1
            expanded = expander.match(content, match.start())
            value = expanded.group(0) if expanded else match.group(0)
            key = (path, kind, value)
            if key in seen:
                continue
            seen.add(key)
            text = value.decode('ascii', 'replace')
            masked = text[:6] + '…' + text[-4:] if len(text) > 10 else text
            if value.startswith(b'sk-bfd59'):
                classification = 'real'
            elif re.search(rb'fake|example|placeholder|dummy|xxxx', value, re.I):
                classification = 'fixture'
            else:
                classification = 'unknown'
            rows.append({'path': path.decode('utf-8', 'replace'), 'type': kind, 'masked': masked, 'classification': classification})
rows.sort(key=lambda r: (r['path'], r['type'], r['masked']))
for row in rows:
    print(json.dumps(row, ensure_ascii=False, separators=(',', ':')))
summary = {
    'commit': commit, 'tree_blob_entries': len(blob_by_path),
    'candidate_files': len(items), 'raw_match_count': raw_match_count,
    'unique_rows': len(rows),
    'real': sum(r['classification'] == 'real' for r in rows),
    'fixture': sum(r['classification'] == 'fixture' for r in rows),
    'unknown': sum(r['classification'] == 'unknown' for r in rows),
    'python': sys.version.split()[0],
}
print(json.dumps(summary, ensure_ascii=False, separators=(',', ':')))
'@; python -c $code
```

原始输出（116 条去重命中 + 汇总）：

```json
{"path":"core/src/doctor/tests.rs","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"core/src/gateway/content_moderation.rs","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"core/src/gateway/content_moderation.rs","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"core/src/gateway/content_moderation.rs","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"core/src/gateway/content_moderation.rs","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"core/src/gateway/content_moderation.rs","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"core/src/gateway/content_moderation.rs","type":"xox","masked":"xoxp-","classification":"unknown"}
{"path":"core/src/gateway/onboarding.rs","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"core/src/observability/bundle.rs","type":"sk","masked":"sk-FAK…1234","classification":"fixture"}
{"path":"core/src/observability/redact.rs","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"core/src/observability/redact.rs","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"core/src/observability/redact.rs","type":"ghp","masked":"ghp_FA…1234","classification":"fixture"}
{"path":"core/src/observability/redact.rs","type":"github_pat","masked":"github…pat_","classification":"unknown"}
{"path":"core/src/observability/redact.rs","type":"sk","masked":"sk-FAK…1234","classification":"fixture"}
{"path":"core/src/security/preflight.rs","type":"AKIA","masked":"AKIAIO…MPLE","classification":"fixture"}
{"path":"core/src/security/scanner_l2.rs","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"core/src/security/scanner_l2.rs","type":"AKIA","masked":"AKIAIO…MPLE","classification":"fixture"}
{"path":"core/src/security/scanner_l2.rs","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"core/src/security/scanner_l2.rs","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"core/src/security/skill_scan.rs","type":"AKIA","masked":"AKIAIO…MPLE","classification":"fixture"}
{"path":"pyengine/opensquilla.toml.example","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/src/opensquilla/gateway/approval_events.py","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"pyengine/src/opensquilla/migration/openclaw.py","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"pyengine/src/opensquilla/migration/openclaw.py","type":"github_pat","masked":"github…pat_","classification":"unknown"}
{"path":"pyengine/src/opensquilla/observability/redact.py","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"pyengine/src/opensquilla/observability/redact.py","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"pyengine/src/opensquilla/observability/redact.py","type":"github_pat","masked":"github…pat_","classification":"unknown"}
{"path":"pyengine/src/opensquilla/onboarding/channel_specs.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/src/opensquilla/persistence/meta_run_writer.py","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"pyengine/src/opensquilla/persistence/meta_run_writer.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/src/opensquilla/persistence/meta_run_writer.py","type":"xox","masked":"xoxp-","classification":"unknown"}
{"path":"pyengine/src/opensquilla/redaction.py","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"pyengine/src/opensquilla/skills/exp/meta-codereview-current-diff/SKILL.md","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"pyengine/src/opensquilla/skills/exp/meta-codereview-current-diff/SKILL.md","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"pyengine/src/opensquilla/skills/exp/meta-security-review-bundle/SKILL.md","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"pyengine/src/opensquilla/skills/exp/meta-security-review-bundle/SKILL.md","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"pyengine/src/opensquilla/skills/exp/meta-security-review-bundle/SKILL.md","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"pyengine/src/opensquilla/skills/exp/meta-security-review-bundle/SKILL.md","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"pyengine/src/opensquilla/tools/builtin/web.py","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"pyengine/tests/test_channels/test_channel_capabilities.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_channels/test_channel_dedupe.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_channels/test_channel_native_file_uploads.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_channels/test_length_declaration_conformance.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_channels/test_slack_socket_mode.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_channels/test_stream_terminal_routing.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_channels/test_streaming_edit_errors.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_cli/test_channels_cmd.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_cli/test_channels_cmd.py","type":"xox","masked":"xoxb-o…inal","classification":"unknown"}
{"path":"pyengine/tests/test_cli/test_onboard_cmd.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_cli/test_onboard_cmd_headless_semantics.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_gateway/test_approval_event_push.py","type":"sk","masked":"sk-abc…1234","classification":"unknown"}
{"path":"pyengine/tests/test_gateway/test_rpc_channels.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_gateway/test_rpc_channels.py","type":"xox","masked":"xoxb-g…cret","classification":"unknown"}
{"path":"pyengine/tests/test_gateway/test_rpc_channels.py","type":"xox","masked":"xoxb-s…cret","classification":"unknown"}
{"path":"pyengine/tests/test_gateway/test_rpc_config_memory_embedding.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_gateway/test_rpc_config_memory_embedding.py","type":"xox","masked":"xoxb-t…oken","classification":"unknown"}
{"path":"pyengine/tests/test_migration/test_openclaw_e2e.py","type":"xox","masked":"xoxb-s…oken","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_bundle.py","type":"sk","masked":"sk-FAK…cdef","classification":"fixture"}
{"path":"pyengine/tests/test_observability/test_bundle.py","type":"sk","masked":"sk-TAI…cdef","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_decision_log_contract.py","type":"sk","masked":"sk-123…cdef","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"AIza","masked":"AIzaFA…rstu","classification":"fixture"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"AKIA","masked":"AKIAFA…89AB","classification":"fixture"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"github_pat","masked":"github…pat_","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"sk","masked":"sk-FAK…cdef","classification":"fixture"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"sk","masked":"sk-FAK…i789","classification":"fixture"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"xox","masked":"xoxb-F…0000","classification":"fixture"}
{"path":"pyengine/tests/test_observability/test_redact.py","type":"xox","masked":"xoxb-F…ghij","classification":"fixture"}
{"path":"pyengine/tests/test_onboarding/test_flow.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_onboarding/test_flow_cancel.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_onboarding/test_flow_validation.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_onboarding/test_mutations.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"pyengine/tests/test_onboarding/test_mutations.py","type":"xox","masked":"xoxb-o…inal","classification":"unknown"}
{"path":"pyengine/tests/test_onboarding/test_provider_probe.py","type":"sk","masked":"sk-ver…n123","classification":"unknown"}
{"path":"pyengine/tests/test_persistence/test_turn_error_writer.py","type":"sk","masked":"sk-FAK…cdef","classification":"fixture"}
{"path":"pyengine/tests/test_provider/test_error_secret_boundary.py","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"pyengine/tests/test_provider_ensemble.py","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"pyengine/tests/test_public_release_hygiene.py","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"pyengine/tests/test_redaction.py","type":"AIza","masked":"AIza","classification":"unknown"}
{"path":"pyengine/tests/test_safety/test_secret_redaction.py","type":"sk","masked":"sk-123…1234","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/src/gep/sanitize.js","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/src/gep/sanitize.js","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/src/gep/sanitize.js","type":"github_pat","masked":"github…pat_","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"AKIA","masked":"AKIAIO…MPLE","classification":"fixture"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"ghp","masked":"ghp_xx…1234","classification":"fixture"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"ghp","masked":"ghp_xx…5678","classification":"fixture"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"github_pat","masked":"github…3456","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"github_pat","masked":"github…pat_","classification":"unknown"}
{"path":"skills/codebuddy/capability-evolver/test/sanitize.test.js","type":"sk","masked":"sk-abc…wxyz","classification":"unknown"}
{"path":"skills/codebuddy/colleague-skill/tools/slack_auto_collector.py","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"skills/codebuddy/mcp-builder/reference/evaluation.md","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"skills/codebuddy/wechatpay-basic-payment/references/1-商户/示例代码/Java/14-SDK工具类/WXPayUtility.java","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"skills/codebuddy/wechatpay-product-coupon/references/1-品牌/代码示例/Java/9-SDK工具类/WXPayBrandUtility.java","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"skills/codebuddy/wechatpay-product-coupon/references/2-服务商/代码示例/Java/9-SDK工具类/WXPayUtility.java","type":"PRIVATE_KEY","masked":"-----B…----","classification":"unknown"}
{"path":"skills/trae/gh-cli/SKILL.md","type":"ghp","masked":"ghp_","classification":"unknown"}
{"path":"webui/src/components/errorBoundaryDetails.ts","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"webui/src/composables/channels/useChannelEditor.test.ts","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/composables/channels/useChannelEditor.test.ts","type":"xox","masked":"xoxb-t…lled","classification":"unknown"}
{"path":"webui/src/composables/setup/useChannelCatalogI18n.test.ts","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/composables/setup/useSetupChannelsForm.edit.test.ts","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/locales/de.json","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/locales/en.json","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/locales/es.json","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/locales/fr.json","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/locales/ja.json","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/locales/zh-Hans.json","type":"xox","masked":"xoxb-","classification":"unknown"}
{"path":"webui/src/utils/chat/activityToolDetails.test.ts","type":"ghp","masked":"ghp_ab…wxyz","classification":"unknown"}
{"path":"webui/src/utils/chat/activityToolDetails.ts","type":"AKIA","masked":"AKIA","classification":"unknown"}
{"path":"webui/src/views/ChannelsView.test.ts","type":"xox","masked":"xoxb-f…oken","classification":"unknown"}
{"path":"webui/src/views/ChannelsView.test.ts","type":"xox","masked":"xoxb-t…lled","classification":"unknown"}
{"commit":"75450aa501912afe302e39f36646a5135ee0c55c","tree_blob_entries":9353,"candidate_files":67,"raw_match_count":189,"unique_rows":116,"real":0,"fixture":17,"unknown":99,"python":"3.14.0"}
```

### 7.7 Pages、Releases、Packages 与 Actions secret 名称

命令：

```powershell
gh api repos/KLJyouth1/Marguerite/pages --jq '{status,html_url,cname,source,build_type,https_enforced}'
gh api repos/KLJyouth1/Marguerite/releases --paginate --jq '.[] | {tag_name,name,draft,prerelease,html_url,assets:[.assets[].name]}'
gh api repos/KLJyouth1/Marguerite/actions/secrets --jq '{total_count,names:[.secrets[].name]}'
gh api repos/KLJyouth1/Marguerite/environments --jq '{total_count,environments:[.environments[].name]}'
gh api repos/KLJyouth1/Marguerite/environments/github-pages/secrets --jq '{total_count,names:[.secrets[].name]}'
gh api graphql -F owner=KLJyouth1 -F name=Marguerite -f query='query($owner:String!, $name:String!) { repository(owner:$owner, name:$name) { packages(first:100) { totalCount nodes { name packageType repository { nameWithOwner visibility } } } } }'
gh api repos/KLJyouth1/Marguerite/actions/workflows --paginate --jq '.workflows[] | {name,path,state,badge_url}'
gh api user --jq '{login,plan:.plan.name}'
```

原始输出：

```json
{"build_type":"workflow","cname":null,"html_url":"https://kljyouth1.github.io/Marguerite/","https_enforced":true,"source":{"branch":"master","path":"/"},"status":null}
{"assets":["marguerite-core-v0.2.19-aarch64-apple-darwin.tar.gz","marguerite-core-v0.2.19-x86_64-pc-windows-msvc.zip","marguerite-core-v0.2.19-x86_64-unknown-linux-gnu.tar.gz"],"draft":false,"html_url":"https://github.com/KLJyouth1/Marguerite/releases/tag/v0.2.19","name":"v0.2.19","prerelease":false,"tag_name":"v0.2.19"}
{"assets":["marguerite-core-v0.2.18-x86_64-pc-windows-msvc.zip"],"draft":false,"html_url":"https://github.com/KLJyouth1/Marguerite/releases/tag/v0.2.18","name":"v0.2.18","prerelease":false,"tag_name":"v0.2.18"}
{"assets":["marguerite-core-v0.2.17-x86_64-pc-windows-msvc.zip"],"draft":false,"html_url":"https://github.com/KLJyouth1/Marguerite/releases/tag/v0.2.17","name":"v0.2.17","prerelease":false,"tag_name":"v0.2.17"}
{"names":[],"total_count":0}
{"environments":["github-pages"],"total_count":1}
{"names":[],"total_count":0}
{"data":{"repository":{"packages":{"totalCount":0,"nodes":[]}}}}
{"badge_url":"https://github.com/KLJyouth1/Marguerite/workflows/CI/badge.svg","name":"CI","path":".github/workflows/ci.yml","state":"active"}
{"badge_url":"https://github.com/KLJyouth1/Marguerite/workflows/Deploy%20website/badge.svg","name":"Deploy website","path":".github/workflows/pages.yml","state":"active"}
{"badge_url":"https://github.com/KLJyouth1/Marguerite/workflows/Release/badge.svg","name":"Release","path":".github/workflows/release.yml","state":"active"}
{"login":"KLJyouth1","plan":"free"}
```

### 7.8 Fork、star、Issue/PR 与可见访问者

命令：

```powershell
gh api repos/KLJyouth1/Marguerite/forks --paginate --jq '[.[] | {full_name,visibility,html_url}] | {fork_count:length,forks:.}'
gh api repos/KLJyouth1/Marguerite/stargazers --paginate --jq '[.[] | .login] | {returned_stargazer_count:length,logins:.}'
gh api repos/KLJyouth1/Marguerite --jq '{stargazers_count,subscribers_count,watchers_count,forks_count,network_count}'
gh issue list --repo KLJyouth1/Marguerite --state all --limit 1000 --json number,title,state,url --jq '{count:length,items:map({number,title,state,url})}'
gh pr list --repo KLJyouth1/Marguerite --state all --limit 1000 --json number,title,state,url --jq '{count:length,items:map({number,title,state,url})}'
gh api repos/KLJyouth1/Marguerite/collaborators --paginate --jq '.[] | {login,permissions}'
```

原始输出：

```json
{"fork_count":0,"forks":[]}
{"logins":["wuooo339","KLJyouth1"],"returned_stargazer_count":2}
{"forks_count":0,"network_count":0,"stargazers_count":2,"subscribers_count":0,"watchers_count":2}
{"count":0,"items":[]}
{"count":0,"items":[]}
{"login":"KLJyouth1","permissions":{"admin":true,"maintain":true,"pull":true,"push":true,"triage":true}}
```

说明：公开仓库的匿名访问者名单不可得；stars、views、clones 都不是完整访问者清单。Issue/PR 查询只请求了编号、标题、状态、URL，未读取正文。

### 7.9 账号公开仓库清单

命令：

```powershell
gh repo list KLJyouth1 --visibility=public --limit 1000 --json nameWithOwner,visibility --jq '{public_count:length,repos:map(.nameWithOwner)}'
```

原始输出：

```json
{"public_count":8,"repos":["KLJyouth1/Marguerite","KLJyouth1/Marguerite-Releases","KLJyouth1/KLJyouth-office-Modle","KLJyouth1/ddos_security_labs","KLJyouth1/ccd-recovery-pro","KLJyouth1/KLJyouth1","KLJyouth1/zerophone","KLJyouth1/caisiqi"]}
```

### 7.10 流量与外部引用线索

命令：

```powershell
gh api repos/KLJyouth1/Marguerite/traffic/popular/referrers
gh api repos/KLJyouth1/Marguerite/traffic/popular/paths
gh api repos/KLJyouth1/Marguerite/traffic/clones --jq '{count,uniques}'
gh api repos/KLJyouth1/Marguerite/traffic/views --jq '{count,uniques}'
```

原始输出：

```json
[{"referrer":"github.com","count":12,"uniques":1}]
[{"path":"/KLJyouth1/Marguerite","title":"Overview","count":19,"uniques":2},{"path":"/KLJyouth1/Marguerite/deployments/github-pages","title":"/deployments/github-pages","count":5,"uniques":1},{"path":"/KLJyouth1/Marguerite/blob/master/docs/assets/tui-workbench.png","title":"/blob/master/docs/assets/tui-workbench.png","count":1,"uniques":1}]
{"count":486,"uniques":116}
{"count":25,"uniques":2}
```

仓库内公开链接检查命令：

```powershell
git grep -n -I -e 'github.com/KLJyouth1/Marguerite' -e 'kljyouth1.github.io/Marguerite' 75450aa501912afe302e39f36646a5135ee0c55c -- .github README.md README.zh-Hans.md website docs/cli-reference.md
```

原始输出（保留全部命中）：

```text
75450aa501912afe302e39f36646a5135ee0c55c:README.md:11:[![CI](https://github.com/KLJyouth1/Marguerite/actions/workflows/ci.yml/badge.svg)](https://github.com/KLJyouth1/Marguerite/actions/workflows/ci.yml)
75450aa501912afe302e39f36646a5135ee0c55c:README.md:102:> [website](https://kljyouth1.github.io/Marguerite/#story).
75450aa501912afe302e39f36646a5135ee0c55c:README.md:250:git clone https://github.com/KLJyouth1/Marguerite.git
75450aa501912afe302e39f36646a5135ee0c55c:README.md:581:| **[Marguerite](https://github.com/KLJyouth1/Marguerite)** — this repo | Rust engine, TUI, Tauri desktop app, loopback web console, Python sidecar |
75450aa501912afe302e39f36646a5135ee0c55c:README.md:582:| **[Marguerite-Releases](https://github.com/KLJyouth1/Marguerite-Releases)** | Installers: `.msi` (WiX) and `-setup.exe` (NSIS), each release with `SHA256SUMS.txt` |
75450aa501912afe302e39f36646a5135ee0c55c:README.md:586:[Marguerite-Releases](https://github.com/KLJyouth1/Marguerite-Releases/releases/latest).
75450aa501912afe302e39f36646a5135ee0c55c:README.zh-Hans.md:10:[![CI](https://github.com/KLJyouth1/Marguerite/actions/workflows/ci.yml/badge.svg)](https://github.com/KLJyouth1/Marguerite/actions/workflows/ci.yml)
75450aa501912afe302e39f36646a5135ee0c55c:README.zh-Hans.md:91:> [故事板块](https://kljyouth1.github.io/Marguerite/#story)。
75450aa501912afe302e39f36646a5135ee0c55c:README.zh-Hans.md:226:git clone https://github.com/KLJyouth1/Marguerite.git
75450aa501912afe302e39f36646a5135ee0c55c:README.zh-Hans.md:507:| **[Marguerite](https://github.com/KLJyouth1/Marguerite)** —— 本仓库 | Rust 引擎、TUI、Tauri 桌面端、回环 Web 控制台、Python 侧车 |
75450aa501912afe302e39f36646a5135ee0c55c:README.zh-Hans.md:508:| **[Marguerite-Releases](https://github.com/KLJyouth1/Marguerite-Releases)** | 安装包：`.msi`（WiX）与 `-setup.exe`（NSIS），每个版本附 `SHA256SUMS.txt` |
75450aa501912afe302e39f36646a5135ee0c55c:README.zh-Hans.md:512:[Marguerite-Releases](https://github.com/KLJyouth1/Marguerite-Releases/releases/latest) 下载安装包。
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:15:<meta property="og:url" content="https://kljyouth1.github.io/Marguerite/index.en.html">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:16:<meta property="og:image" content="https://kljyouth1.github.io/Marguerite/assets/og-card.jpg">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:20:<meta name="twitter:image" content="https://kljyouth1.github.io/Marguerite/assets/og-card.jpg">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:21:<link rel="canonical" href="https://kljyouth1.github.io/Marguerite/index.en.html">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:24:<link rel="alternate" hreflang="zh-CN" href="https://kljyouth1.github.io/Marguerite/">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:25:<link rel="alternate" hreflang="en" href="https://kljyouth1.github.io/Marguerite/index.en.html">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:26:<link rel="alternate" hreflang="x-default" href="https://kljyouth1.github.io/Marguerite/">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:74:        <a class="btn btn--solid" href="https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe" rel="noopener">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:227:        <a class="btn btn--solid" href="https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe" rel="noopener">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:231:        <a class="btn btn--ghost" href="https://github.com/KLJyouth1/Marguerite-Releases/releases" rel="noopener">All releases &amp; checksums</a>
75450aa501912afe302e39f36646a5135ee0c55c:website/index.en.html:248:        <li><a href="https://github.com/KLJyouth1/Marguerite-Releases/releases" rel="noopener">Releases</a></li>
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:16:<meta property="og:url" content="https://kljyouth1.github.io/Marguerite/">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:17:<meta property="og:image" content="https://kljyouth1.github.io/Marguerite/assets/og-card.jpg">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:22:<meta name="twitter:image" content="https://kljyouth1.github.io/Marguerite/assets/og-card.jpg">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:23:<link rel="canonical" href="https://kljyouth1.github.io/Marguerite/">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:24:<link rel="alternate" hreflang="zh-CN" href="https://kljyouth1.github.io/Marguerite/">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:25:<link rel="alternate" hreflang="en" href="https://kljyouth1.github.io/Marguerite/index.en.html">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:26:<link rel="alternate" hreflang="x-default" href="https://kljyouth1.github.io/Marguerite/">
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:161:           href="https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe"
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:1820:               href="https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe"
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:1826:               href="https://github.com/KLJyouth1/Marguerite-Releases/releases"
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:1912:             href="https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe"
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:1923:          <p class="dl__m">github.com/KLJyouth1/Marguerite-Releases</p>
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:1925:             href="https://github.com/KLJyouth1/Marguerite-Releases/releases/latest"
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:2145:        <li><a href="https://github.com/KLJyouth1/Marguerite-Releases" target="_blank" rel="noopener noreferrer">安装包 · Marguerite-Releases</a></li>
75450aa501912afe302e39f36646a5135ee0c55c:website/index.html:2171:     href="https://github.com/KLJyouth1/Marguerite-Releases/releases/latest/download/MargueriteDownloader.exe"
```

GitHub 官方文档依据：

- Pages 可用计划：<https://docs.github.com/en/pages/getting-started-with-github-pages/about-github-pages>。原文明确：GitHub Free 支持公开仓库 Pages；Pro/Team/Enterprise 才支持私有仓库 Pages。
- 可见性变化：<https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility>。原文明确：GitHub Free 下 public → private 会自动取消发布 Pages，并清空 stars/watchers；现存公开 fork 保持公开并脱离网络。

## 8. 限制与未做事项

- 本次没有修改任何远程状态，因此 key 在排查结束时仍应视为暴露，直到用户在服务商侧确认吊销。
- 没有读取任何 Actions secret 值；仅读取名称，仓库级和 `github-pages` 环境名称均为空。
- 没有展开 Issue/PR 正文，因为全部状态计数均为 0，没有正文可读。
- 没有扫描全历史中的“其他凭据”；这是按要求只扫默认分支文件树。已知 key 的历史范围沿用本地既有 31 提交名单，并用远程 refs 重新对账。
- 没有扫描另外 7 个公开仓库的内容，只列出名称与可见性。
- GitHub traffic 只覆盖近 14 天且为聚合数据；无法据此识别匿名访问者、全部外部链接或已有副本。
- 未运行全量构建、测试或 `verify.sh`；本任务为只读远程暴露排查，唯一落盘产物是本报告。

## 9. Pages 与域名现状（2026-11-04T15:05:22+08:00 追加）

### 9.1 结论

| 检查项 | 实测结论 |
|---|---|
| Pages 是否跑在主仓库 | **是。** `public=true`、`build_type=workflow`，来源为 `master` 根目录；`Deploy website` 工作流把 `website/` 原样发布 |
| `html_url` | `https://kljyouth1.github.io/Marguerite/`，本次匿名请求首页返回 HTTP 200 |
| `cname` | **`null`；不是 `mg.gxggm.com`，当前没有配置自定义域名** |
| 最近一次部署 | Actions run `41380178627`：`completed / success`，开始 `2026-11-02T02:54:26Z`，更新 `2026-11-02T02:54:57Z` |
| legacy Pages build API | `/pages/builds/latest` 返回 404；本仓库是 workflow 部署，使用上面的 Actions run 作为最近部署证据，不把 404 解读为网站不存在 |
| 线上站点来源 | 首页响应与 `75450aa:website/index.html` **155,699 字节逐字节相同，SHA256 完全一致**；标题及全部 H1/H2 也一致 |
| 首页直接外部依赖 | `<script>` 共 6 个，其中 4 个带 `src`，跨源外部脚本 0；`<link>` 共 6 个、均有 `href`，跨源外部链接 0 |
| `mg.gxggm.com` | A 与 CNAME 查询均返回 `DNS_ERROR_RCODE_NAME_ERROR`，即 **NXDOMAIN / 当前未解析**；没有证据指向 GitHub Pages 或其他主机 |

“外部”口径：把 `src` / `href` 解析为绝对 URL 后，scheme 为 HTTP(S) 且 host 与 `kljyouth1.github.io` 不同。这里只统计 HTML 中的直接标签，不推断 CSS/JS 运行时是否还会发起请求。

### 9.2 Pages 配置与最近构建：命令和原始输出

命令：

```powershell
gh api repos/KLJyouth1/Marguerite/pages
```

原始输出，退出码 0：

```json
{"url":"https://api.github.com/repos/KLJyouth1/Marguerite/pages","status":null,"cname":null,"custom_404":false,"html_url":"https://kljyouth1.github.io/Marguerite/","build_type":"workflow","source":{"branch":"master","path":"/"},"public":true,"protected_domain_state":null,"pending_domain_unverified_at":null,"https_enforced":true}
```

命令：

```powershell
gh api repos/KLJyouth1/Marguerite/pages/builds/latest
```

原始输出，退出码 1：

```text
{"message":"Not Found","documentation_url":"https://docs.github.com/rest/pages/pages#get-latest-pages-build","status":"404"}gh: Not Found (HTTP 404)
```

命令：

```powershell
gh api 'repos/KLJyouth1/Marguerite/actions/workflows/pages.yml/runs?per_page=1' --jq '{total_count,runs:[.workflow_runs[] | {id,name,status,conclusion,event,head_branch,head_sha,created_at,run_started_at,updated_at,html_url}]}'
```

原始输出，退出码 0：

```json
{"runs":[{"conclusion":"success","created_at":"2026-11-02T02:54:26Z","event":"push","head_branch":"master","head_sha":"75450aa501912afe302e39f36646a5135ee0c55c","html_url":"https://github.com/KLJyouth1/Marguerite/actions/runs/41380178627","id":41380178627,"name":"Deploy website","run_started_at":"2026-11-02T02:54:26Z","status":"completed","updated_at":"2026-11-02T02:54:57Z"}],"total_count":23}
```

部署目录核对命令：

```powershell
git grep -n -E 'upload-pages-artifact|deploy-pages|website|path:' 75450aa501912afe302e39f36646a5135ee0c55c -- .github/workflows/pages.yml
```

原始输出：

```text
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:1:name: Deploy website
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:3:# 官网源码在 website/，随 master 一起版本化；这里只做一件事：
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:4:# 把 website/ 原样作为 Pages 产物发布，避免再维护第二份副本（gh-pages 分支）。
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:9:      - 'website/**'
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:32:      # 站点无构建步骤（纯静态 + 相对路径资源）。upload-pages-artifact 会以
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:33:      # website/ 为产物根目录，index.html 直接在根上，因此 / 即首页。
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:35:        uses: actions/upload-pages-artifact@v3
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:37:          path: website
75450aa501912afe302e39f36646a5135ee0c55c:.github/workflows/pages.yml:48:        uses: actions/deploy-pages@v4
```

### 9.3 首页抓取：命令和原始输出

以下脚本只对 `html_url` 发起一次成功 HTTP 请求，不执行页面脚本、不抓取其资源；再用本地已有的同一远程 commit 对象做比对。

命令：

```powershell
$code = @'
import hashlib, html as html_lib, json, re, subprocess
from urllib.request import Request, urlopen
from urllib.parse import urljoin, urlparse, urlunsplit
url = 'https://kljyouth1.github.io/Marguerite/'
request = Request(url, headers={'User-Agent': 'Marguerite-readonly-pages-audit/1.0'})
with urlopen(request, timeout=30) as response:
    body = response.read()
    status = response.status
    final_url = response.url
    content_type = response.headers.get('Content-Type')
page = body.decode('utf-8', 'replace')
commit = '75450aa501912afe302e39f36646a5135ee0c55c'
local_page = subprocess.check_output(['git', 'show', commit + ':website/index.html']).decode('utf-8', 'replace')
def title_of(text):
    match = re.search(r'(?is)<title[^>]*>(.*?)</title>', text)
    return re.sub(r'\s+', ' ', html_lib.unescape(match.group(1))).strip() if match else None
def headings_of(text):
    values = []
    for match in re.finditer(r'(?is)<h[12]\b[^>]*>(.*?)</h[12]>', text):
        value = re.sub(r'(?s)<[^>]+>', ' ', match.group(1))
        value = re.sub(r'\s+', ' ', html_lib.unescape(value)).strip()
        if value:
            values.append(value)
    return values
def description_of(text):
    for tag in re.findall(r'(?is)<meta\b[^>]*>', text):
        name = re.search(r'(?is)\bname\s*=\s*(\x22|\x27)description\1', tag)
        content = re.search(r'(?is)\bcontent\s*=\s*(\x22|\x27)(.*?)\1', tag)
        if name and content:
            return re.sub(r'\s+', ' ', html_lib.unescape(content.group(2))).strip()
    return None
def external_assets(text, tag_name, attribute):
    tags = re.findall(r'(?is)<' + tag_name + r'\b[^>]*>', text)
    with_value, external = [], []
    for tag in tags:
        match = re.search(r'(?is)\b' + attribute + r'\s*=\s*(\x22|\x27)(.*?)\1', tag)
        if not match:
            continue
        raw_value = html_lib.unescape(match.group(2))
        with_value.append(raw_value)
        absolute = urljoin(final_url, raw_value)
        parsed = urlparse(absolute)
        if parsed.scheme in ('http', 'https') and parsed.netloc != urlparse(final_url).netloc:
            external.append(urlunsplit((parsed.scheme, parsed.netloc, parsed.path, '', '')))
    return {'tag_count': len(tags), 'with_' + attribute: len(with_value), 'external_count': len(external), 'external_urls_without_query': external}
remote_headings = headings_of(page)
local_headings = headings_of(local_page)
result = {
    'request_count': 1, 'credentials_used': False,
    'requested_url': url, 'final_url': final_url,
    'http_status': status, 'content_type': content_type,
    'response_bytes': len(body), 'html_sha256': hashlib.sha256(body).hexdigest(),
    'title': title_of(page), 'description': description_of(page),
    'h1_h2': remote_headings[:12],
    'scripts': external_assets(page, 'script', 'src'),
    'links': external_assets(page, 'link', 'href'),
    'website_source_commit': commit,
    'website_source_title': title_of(local_page),
    'title_matches_website_source': title_of(page) == title_of(local_page),
    'h1_h2_matches_website_source': remote_headings == local_headings,
}
print(json.dumps(result, ensure_ascii=False, indent=2))
'@; python -c $code
```

原始输出，退出码 0：

```json
{
  "request_count": 1,
  "credentials_used": false,
  "requested_url": "https://kljyouth1.github.io/Marguerite/",
  "final_url": "https://kljyouth1.github.io/Marguerite/",
  "http_status": 200,
  "content_type": "text/html; charset=utf-8",
  "response_bytes": 155699,
  "html_sha256": "c97e942f0d025c0ba9bcf29b785922b81ff765b12f0cba41b4fbccc39c5df3ca",
  "title": "Marguerite — 本地优先的桌面 AI Agent 工作台",
  "description": "Marguerite 把 Agent 运行时、分层记忆与幻觉护栏写进同一个 Rust 核心。85 秒卡点短片、真实界面实录与可验证的交付证据，都在这一页。",
  "h1_h2": [
    "让思考 成为你的 工作台",
    "鼓点落下的地方，画面才切",
    "一台只为你干活的机器",
    "一次排查，最后只留一页纸",
    "一个引擎，四个入口",
    "不是渲染图，是实录",
    "打字、点击、生成，一气呵成",
    "三种形态，三种代价",
    "一个核心，九项硬功夫",
    "开火之前，先让失败发生一次",
    "纪律不是口号，是会拦你合并的脚本",
    "六个查了很久的问题，和它们真正的根因"
  ],
  "scripts": {
    "tag_count": 6,
    "with_src": 4,
    "external_count": 0,
    "external_urls_without_query": []
  },
  "links": {
    "tag_count": 6,
    "with_href": 6,
    "external_count": 0,
    "external_urls_without_query": []
  },
  "website_source_commit": "75450aa501912afe302e39f36646a5135ee0c55c",
  "website_source_title": "Marguerite — 本地优先的桌面 AI Agent 工作台",
  "title_matches_website_source": true,
  "h1_h2_matches_website_source": true
}
```

逐字节复核命令：

```powershell
$code = @'
import hashlib, json, subprocess
body = subprocess.check_output(['git', 'show', '75450aa501912afe302e39f36646a5135ee0c55c:website/index.html'])
result = {'local_bytes': len(body), 'local_sha256': hashlib.sha256(body).hexdigest(), 'fetched_html_sha256': 'c97e942f0d025c0ba9bcf29b785922b81ff765b12f0cba41b4fbccc39c5df3ca', 'exact_bytes_match': hashlib.sha256(body).hexdigest() == 'c97e942f0d025c0ba9bcf29b785922b81ff765b12f0cba41b4fbccc39c5df3ca'}
print(json.dumps(result, indent=2))
'@; python -c $code
```

原始输出，退出码 0：

```json
{
  "local_bytes": 155699,
  "local_sha256": "c97e942f0d025c0ba9bcf29b785922b81ff765b12f0cba41b4fbccc39c5df3ca",
  "fetched_html_sha256": "c97e942f0d025c0ba9bcf29b785922b81ff765b12f0cba41b4fbccc39c5df3ca",
  "exact_bytes_match": true
}
```

### 9.4 DNS：命令和原始输出

命令：

```powershell
Resolve-DnsName mg.gxggm.com -Type A -ErrorAction Continue
Resolve-DnsName mg.gxggm.com -Type CNAME -ErrorAction Continue
```

原始输出，退出码 1；两次均为 `DNS_ERROR_RCODE_NAME_ERROR`：

```text
Resolve-DnsName : mg.gxggm.com : DNS name does not exist
    + CategoryInfo          : ResourceUnavailable: (mg.gxggm.com:String) [Resolve-DnsName], Win32Exception
    + FullyQualifiedErrorId : DNS_ERROR_RCODE_NAME_ERROR,Microsoft.DnsClient.Commands.ResolveDnsName

Resolve-DnsName : mg.gxggm.com : DNS name does not exist
    + CategoryInfo          : ResourceUnavailable: (mg.gxggm.com:String) [Resolve-DnsName], Win32Exception
    + FullyQualifiedErrorId : DNS_ERROR_RCODE_NAME_ERROR,Microsoft.DnsClient.Commands.ResolveDnsName
```

结论：`mg.gxggm.com` **未解析**，不是 GitHub Pages IP，也不是其他可识别主机；它当前不能作为主站的备用入口。

### 9.5 迁移顺序表

| 顺序 | 动作 | 现在转 private 会立刻断什么 | 满足什么条件才可按 private | 如果必须立刻转 private |
|---|---|---|---|---|
| 0 | 吊销并轮换已暴露 key | 不断站，但这是止损前提 | 旧 key 已在服务商侧 revoked/deleted | 先做这一步，不等网站迁移 |
| 1 | 决定“冻结站”还是“保连续访问” | 原 `https://kljyouth1.github.io/Marguerite/` 不再提供当前首页 | 若允许断站：接受旧 URL 变为 Pages 404；若不允许：继续第 2 步 | 来不及迁移就先冻结网站、发布维护说明并接受 404，不要宣称无断站 |
| 2 | 把 `website/` 单独迁到公开静态仓库，例如 `Marguerite-Releases` | 主仓库 private 后，旧 `/Marguerite/` 地址会断；新仓库默认会是 `/Marguerite-Releases/` 不同地址 | 新 Pages 首页及资源均返回 200，安装包下载链接已验证，README / canonical / OG / 分享链接已改为新地址 | 若必须保持访问，先完成迁移与实测再按；仅复制目录但未验证不算条件满足 |
| 3 | 可选：启用 `mg.gxggm.com` 自定义域 | 当前本来就 NXDOMAIN，没有现成自定义域可断 | 在新的**公开** Pages 仓库配置 custom domain，DNS 建 CNAME，证书就绪且 HTTPS 200 | 不能把 `mg.gxggm.com` 当现有退路；它现在不可用 |
| 4 | 将源码主仓库转 private | Pages、匿名 raw/clone、主仓库 Release 资产、公开 badge/Actions 页面 | key 已轮换；已选择冻结或新站 200；接受旧 URL 的处置结果 | 至少先冻结站并明确旧 URL 将 404；独立 `Marguerite-Releases` 的下载内容不会因主仓库 private 自动消失 |

**旧 URL 不能被 `Marguerite-Releases` 自动继承。** 若必须让 `https://kljyouth1.github.io/Marguerite/` 原地址继续在线，需要另行设计“保留原名字的公开纯网站仓库”方案（涉及源码仓库改名/新仓库边界），不是简单把 `website/` 复制到 `Marguerite-Releases` 就能实现。

### 9.6 断站风险评估

- **当前已实测：** `https://kljyouth1.github.io/Marguerite/` 返回 200，内容就是当前 `website/index.html`。
- **由 GitHub 官方规则可确认：** 该账号为 Free，主仓库转 private 会自动取消发布 Pages，因此旧 URL 不再继续提供当前首页。
- **预期用户结果（未做转 private 实验）：** 旧 URL 访问者将看到 GitHub Pages 的 404/站点不可用页面，而不是当前首页。具体变更后响应码未实测，不能写成“已实测 404”。
- **自定义域结果（已实测当前状态）：** `mg.gxggm.com` 当前 NXDOMAIN，浏览器会得到域名解析失败；转 private 不会改变这一 DNS 事实，也没有现成自定义域仍能继续服务。
- **迁移有利条件：** 首页 HTML 中直接跨源 `<script src>` 与 `<link href>` 均为 0，且部署工作流只是原样发布 `website/`，适合先迁移为独立纯静态公开站；这不等于已验证所有 CSS/JS 运行时请求。

