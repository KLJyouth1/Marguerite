<!-- 本文件原为 AGENTS.md §4，2026-10-29 由 scripts/split-agents-md.mjs 逐字节搬运；
     2026-11-01 因体量超标（127,636 B / 1,045 行，超「分册 ≤ 32 KiB」约定 4 倍）再按主题下钻一层：
     **本文件现在只是索引，正文已全部逐字节搬进 gotchas/ 下的六个分册**（每册条目上方有
     `<!-- source: 04-gotchas.md L<a>-<b> -->` 行区间标记，可对账；对账脚本见 §「校验」）。 -->
<!-- 保留拆分前 `## 4. 已知坑（gotchas）` 的自动锚点，避免旧链接因索引后缀失效。 -->
<a id="4-已知坑gotchas"></a>
## 4. 已知坑（gotchas）—— 索引

> ⚠️ **本册不得再写正文。** 新增一条坑 = 找到主题对应的分册，把条目追加进那一册；
> 写回这里就是把 127 KB 往回堆，注入预算会把它从中间截断，于是最要紧的坑反而看不见。
> 分册体积由 `scripts/check-doc-size.py` 机械核对（`docs/agents/**/*.md` 每册 ≤ 32,768 字节）。

### 分册清单（2026-11-01 实测：正文条目 70 条 / 127,636 字节，拆后各册条目数之和 = 70，无增删改；2026-11-10 追加第七册 8 条，累计 78；2026-12-05 追加 01 册 4 条，累计 82）

| 分册 | 主题轴 | 条目 | 字节 |
|---|---|---:|---:|
| [`gotchas/01-toolchain-and-environment.md`](gotchas/01-toolchain-and-environment.md) | 工具链与本机环境：cp936/GBK 乱码、PowerShell BOM、假 `env` shim、`rm` 删除钩子、隔离解释器、构建文件锁与 stale core、CLI 旗标透传、进程列表漏报、ENOSPC 全链瘫痪、git quotePath 死路径、xargs grep 失效、并行会话在编文件、假 `link.exe`+MSVC 环境三件套 | 19 | 20,953 |
| [`gotchas/02-test-isolation-and-gate-coverage.md`](gotchas/02-test-isolation-and-gate-coverage.md) | 测试隔离、偶发与门禁覆盖：`HOME`/`USERPROFILE` 不隔离、断言过窄伪装成超时抖动、系统代理劫持 loopback、并行用例争用、夹具写进用户 `usage.db`、没人跑的死树测试目录 | 12 | 24,611 |
| [`gotchas/03-dual-engine-and-approval.md`](gotchas/03-dual-engine-and-approval.md) | 双引擎与审批面：只有一侧下发安全响应头、审批 REST 面缺失、两侧审批队列各说各话、状态查询被转给不持有它的一侧、会话键请求头改一半、事件 `kind` 复用不带来源标记、权限矩阵 `Confirm` 格 | 8 | 20,482 |
| [`gotchas/04-gateway-sidecar-and-engine-semantics.md`](gotchas/04-gateway-sidecar-and-engine-semantics.md) | 网关、侧车与引擎内部语义：产物 501/REST 兜底代理、`/health` 被自家限流 429、打包侧车探测不看 `resources/`、跨会话读走别人文件、`X-Forwarded-For` 限流键、Cython 端点被当 ASGI 类、参数指纹键序、FTS5 ghost 条目、`read_file` 去重存根 | 12 | 25,704 |
| [`gotchas/05-release-hygiene-and-delivery.md`](gotchas/05-release-hygiene-and-delivery.md) | 发布物卫生与交付：凭据目录即默认工作区、落盘 0600、真钥匙进过仓库、作者本机路径随代码发布、机器状态残留两种形态、构建快照目录入库、`git grep` 漏未跟踪文件、提交集快照验证全新 clone、lockfile 脱节与依赖审计假红 | 15 | 26,535 |
| [`gotchas/06-frontend-and-doc-claims.md`](gotchas/06-frontend-and-doc-claims.md) | 呈现层漂移：两份 README 各自漂移、官网硬事实无人核对、相对链接指到仓库外、`docs/assets/*.png` 随代码过期、`getBoundingClientRect` 重叠检测假阳性、侧栏布局契约、渐变贴图死区、i18n 两个盲区、校验器字段没有编辑器 | 9 | 22,788 |
| [`gotchas/07-two-day-failure-modes.md`](gotchas/07-two-day-failure-modes.md) | **判据坏了**（2026-11-10 新增，非拆分产物、无 `source:` 标记）：`ok:true` 但状态没变、`()`→`Value::Null` 被判未实现、「等等」etc./wait 歧义、`toBeTruthy()` 替空元素作证、strip/重复 dist/容器开销三个体积常识被实测推翻、硬编码端点的债只有「无覆盖入口 + 有外部副作用」一种形态、产物必须可归因到确定的源状态、门禁不在必经路径上等于不存在 | 8 | 见 `check-doc-size.py` 输出 |

### 分组依据

1. **按「坑作用在哪一层」分册，不按发现轮次（R##）分册** —— 轮次是时间轴，查坑要按主题轴。
- 一个主题只进一个分册：条目本身跨层时（例如既有网关侧又有前端侧）按其**根因所在层**归类，
  条目文字里已写清的「另一侧表现」不复制、不摘出，避免两处漂移。
- **07 与 02 的边界**：02 收的是「测试/门禁覆盖面不够」（坑在**覆盖**上）；07 收的是「判据本身算错」
  （坑在**判据**上，绿了也可能是错）。判「这条该进哪册」时问一句：是**没扫到**，还是**扫到了但算反了**？
  前者 02，后者 07。
- 每册上限留了余量（实测最大 26,535 B < 32,768 B）；**某册涨破上限时按 `###` 主题继续再拆**，
  并同步更新本表，不要为了塞进去而删内容。

### 条目顺序与对账

- 各分册内条目**按原册顺序**排列（原行区间见每册的 `source` 标记）。
- 把六个分册 `source` 标记之后的正文块**按原行区间排序拼接**，应与拆分前的原册第 5..1045 行**逐行等价**：
  覆盖无缺口、无重叠、字节未改。拆分与对账用的是同一份解析规则（顶层条目 = 行首 `- ` 的块，含其缩进续行与尾随空行）。

### 用法

- 动手前按需 `Read` 对应分册，**不要把六个分册都读进上下文**（合计仍约 134 KB）。
- 排查「门禁绿了但事情不对」：先看 02（假绿/偶发）与 05（卫生/没被跑），再看 01（本机环境）。
- 排查「控制台/审批/产物点不动」：03 与 04。
- 排查「发布/clone/依赖」：05。
