<!-- 本册为 2026-11-10 新增分册（不是 2026-10-29/11-01 两次逐字节拆分产物，故无 `source:` 行区间标记）。
     收录 2026-11-09～11-10 两天里「判据本身坏了」的实例：症状、现场、一眼判别、去哪看规则。
     ⚠️ 本册只放实例与排障路径，**不放规则**。规则在 docs/agents/08-kickoff-contract.md 的 R28/R29/R30。 -->

# 07 · 两天失败模式（判据坏了）

> 为什么单开一册：01–06 收的是「产品/环境踩过的坑」，这一册收的是**「判定本身出错」**——
> 门禁绿了、读数有了、结论却反了。它们的共同点是：**看起来完全正常**。
> 规则条文在 `08-kickoff-contract.md` R28（成功判定）/ R29（判红归因）/ R30（门禁三要素）；
> 完整案例与出处见 `docs/audit/2026-11-10-lessons-two-days.md`。

---

## 7.1 `ok:true` 不是罪证，「写参数被丢弃仍回 ok」才是

- **症状**：写类 RPC 回 `{ok:true}`，界面显示成功，但目标状态没变；重进页面又回到原样。
- **现场**：`models.local.start` / `models.local.stop` 共用一个函数体，只写运行态字段 `m.started`；
  `models.local.download` 不发起下载，只把台账写回 `not_installed`；`desktop.stop` 的
  `close_apps=true` 回 `closed_apps:true`，而 UIA 驱动只解绑窗口、COM 驱动自认 no-op。
  出处：`docs/audit/2026-11-10-rpc-write-path-readback-sweep.md` §7.3（确认 4 条）。
- **更隐蔽的一层**：后端已经改诚实了，前端仍弹「已触发」——用户看到的就是假成功。
  `PokerView.vue:190-205` 连调 `poker.create` → `join`×3 → `start` → `auto`，只判 `created.ok`。
- **一眼判别**：把「写动作返回 Ok」换成「最终状态是什么」之后，答案会不会变？会变就是假成功。
  取证 token 四选一：进程在跑 / 端口在听 / 行数 +1 / 产物非空。
- **规则**：R28；机器载体 `scripts/check-action-evidence.py`（`models.local.start` 是固定判红夹具）。

## 7.2 成功态是 `()` 时回 `Value::Null`，会被判成「未实现」

- **症状**：动作明明做成了，调用方收到「Rust 未实现 / py_unavailable」，于是重试 → 重复执行。
- **现场**：`poker.start` 六环——`native.rs:66-73` 调 `hub.start_room()` → `poker.rs:911` 返回
  `Result<(), String>` → `_helpers.rs:13-17` 序列化成 `Value::Null` →
  `methods.rs:1375-1377` 的 `if !res.is_null()` 不成立 → 落进「Rust 未实现 → 试 Python」→
  `methods.rs:3827-3832` 同步路径再判一次 `is_null()` → `not_implemented`。
  出处：rpc sweep §9（含「上一轮误把 `poker.join` 算进来，读签名后纠正」）。
- **一眼判别**：这个 RPC 的成功值可不可能等于 `null`？可能，就不能用 null 表达「未实现」。
- **改法**：成功回 `{}` 或 `{"ok":true}`；「未实现」用独立第三态（`Option<Value>::None`）。
- **规则**：R28 判据第 2 条。

## 7.3 「等等」有两种语义，判错哪一种都出事

- **症状 A（把 wait 当 etc.）**：用户说「你先等等」，智能体开始凭空发明需求。
- **症状 B（把 etc. 当 wait）**：用户说「还有导出、导入等等」，智能体只做了这两件就收工。
- **现状**：`core/src/agent/personas/senior-dev-engineer.md:19-21` 的 A6 只覆盖 A 的反面——
  「等等/还有/顺便/另外/并且」之后**一律按存在未列出需求处理**，**绝不把「等等」当修辞**。
  **wait 一侧没有载体**（本轮 grep 未命中，不等于不存在，见经验册 §3 U5）。
- **一眼判别（6 行表）**：

| 语境 | 判为 | 依据 |
|---|---|---|
| 跟在列举之后（`A、B、C 等等`） | etc. | 前面有 ≥2 个同类项 |
| 句末（`…配置文件等等。`） | etc. | 无后续动作 |
| 带「、如 / 以及」并列 | etc. | 并列标记在场 |
| **单独成句**（`等等。`） | wait | 无列举对象 |
| **前面是「你 / 先」**（`你先等等`） | wait | 祈使 + 等待动词位 |
| **带宾语**（`等等我`） | wait | 及物用法 |

- **补全纪律**：用户没说完时补出来的需求必须标明「推断」、可一句话撤销、绝不当作原话。
- **规则**：本册只给判别表；是否进本体由 `08-kickoff-contract.md` R25（结论强度降级）+ 分层清单 A-4 决定。

## 7.4 `toBeTruthy()` 会替一个空元素作证

- **症状**：前端单测全绿，但页面上的提示文案是错的、或者弹了个空 alert。
- **现场**：`webui/src/views/ReviewReportView.test.ts:233` 断言 `[role="alert"]` truthy、
  `:235` 断言 `[data-testid="review-gateway"]` truthy；**同一测试块**的 `:234` 却是正确的真值形态
  （`expect(el.textContent).toContain('Gateway not connected')`）——说明作者会写，只是漏了两处。
- **一眼判别**：这个 `toBeTruthy()` 旁边能不能写出「它应该等于什么」？能写就说明该换成真值断言。
- **改法**：`toBe` / `toContain` / `toHaveAttribute`；**不许**改基线或删断言（R13）。
- **规则**：R7 / R13；机器载体 `scripts/check-assertion-strength.mjs`。

## 7.5 体积/性能的三个「常识」全被实测推翻

- **症状**：凭常识估体积，结论与成品字节对不上，而且错的方向一致——**都高估了可优化空间**。
- **现场**（对成品取字节，未重新打包）：

| 旧判断 | 实测 |
|---|---|
| 本体 101.7 MB 是因为没 `strip` | `strip --strip-all` 前后同为 **101,722,624 B，省 0 B**（MSVC 本就丢 COFF 符号表，包内 `.pdb` 命中 0） |
| 两份 `webui/dist` 重复 → 安装包多 39.9 MB | 两份**紧邻**，LZMA 对消，第二份**只值 5,661 B**；白占的是**安装后磁盘 39.9 MB** |
| 安装器容器本身占几十 MB | NSIS 容器外开销 **52,740 B** ≈ `Embedded Stub Size 52,736` + 4 B |

- **最大单一成因**：WebView2 离线安装器 214,990,032 B（占 50.4%），且它自身已压缩，
  再压一次反而大 1.31%。**不砍能力能动的是 ~2.78 MB。**
- **一眼判别**：这个数字是从磁盘对象上量的，还是从「应该大约」推的？估算项必须与实测项分表。
- **规则**：R27（代理量 ≠ 真值）+ R14（文档数字对账）；完整报告见 worktree `Marguerite-wt-size-attr` 的
  `docs/audit/2026-11-10-installer-size-attribution.md`（未随本仓发布）。

## 7.6 硬编码端点的「债」只有一种形态：无覆盖入口 + 有外部副作用

- **症状**：扫描器报一批 IP / 域名，见到一个就当债删掉或改成本机探测，结果默认配置不可用，
  或者把用户的网络探测发给第三方主机。
- **现场**：
  - 真债：`pyengine/src/opensquilla/channels/dingtalk.py:330` 的 `_host_ip()` 用 `sock.connect(("8.8.8.8", 80))`
    借公网 DNS 探本机出口地址——离线 / 纯内网必失败，且每次预检都向第三方主机发探测。
  - 合法默认值：同一次扫描里的 `api.openai.com`×3、`openrouter.ai`、`api.elevenlabs.io`、
    `tokenrhythm.studio`（两套区域端点）——这 **5 组（7 个端点）逐条核对过**，都能被配置覆盖
    （`base_url` / endpoint 字段），删掉只会让默认配置不可用。核对范围只限这 5 组，其余端点未逐条判。
- **一眼判别**：这个值**能不能被配置覆盖**？能 → 合法默认值，结案不修；**不能 且 带外部副作用** → 债。
- **改法**：`getaddrinfo(gethostname())` 读本机解析，跳过 `127.` / `0.0.0.0` / `169.254.`；
  一个都拿不到就回 `"unknown"`——**不拿 `127.0.0.1` 冒充「本机出口地址」**（伪值比缺失更难查）。
- **回归**：两条——① 禁止创建 socket（`monkeypatch.setattr(socket, "socket", …raise)`，把「向外部主机探测」
  变成测试失败）；② 解析失败回 `"unknown"`。改动后 `17 passed`。
- **为什么以前没拦住**：**不是门禁放过它，是没有门禁**。`scripts/check-hardcoded-values.py` 的
  `SCOPES = ("core/src", "webui/src", "server", "website")` **不含 `pyengine/src`**；
  且 `EXCLUDED_PARTS` 含 tests，生产地址写在测试里也不扫。
- **规则**：本册只给判别口径；扩面（`pyengine/src` 立项、`gui/src-tauri` 抽 `const LOOPBACK`、
  测试内生产地址）见分层清单 L13 分期——**每一步都要扩基线，不得顺手改**。

## 7.7 产物必须可归因到确定的源状态

- **症状**：安装包/镜像做出来了，但说不清它对应哪一版源码；事后排查「这个行为到底修没修」时，
  既不能断定修了，也不能断定没修——排查失去锚点。
- **现场（2026-11-10 实测）**：会话 A 在主树合并墙钟门禁（`plan/runner.rs`、`guard/escalation.rs`、
  `pyengine/sidecar.rs` 三个文件，mtime **18:10:53**）；会话 B 的
  `cargo tauri build --config D:\Downloads\Marguerite\artifacts\package\public\overlay-0.2.24.json`
  在同一棵主树上 18:01 起跑，`CARGO_TARGET_DIR=D:\cargo-target\warmup-public`，并在 **18:21:05**
  重新编译了 `marguerite-core`（`release/deps/marguerite_core-*.d` 的 mtime）。于是这份产物
  **既不是合并前的状态，也不是合并后的状态**——它取决于 cargo 恰好什么时候轮到那个 crate。
- **一眼判别**：能不能用一条命令说出「这个产物 = 哪个 commit + 哪些未提交文件」？说不出来就是不可归因。
  更硬的一问：构建窗口内有人写过源码吗？——`git status --porcelain` 构建前后各拍一次，两份不一致即污染。
- **改法**：构建前后各记一次源状态指纹（`git rev-parse HEAD` + `git status --porcelain` 的哈希，
  或 `git stash create` 给出的快照 id），把指纹写进产物旁的 `build-manifest.json`；
  不可归因的产物作废重打，不做「大概是这一版」的推断。
- **为什么以前没拦住**：流水线只记版本号（`0.2.23` / `0.2.24`），版本号与源状态不是一一对应；
  而且这次是**两条会话并发**，谁都没越权改别人的文件，**单看每一方都合规**，问题只在时间窗重叠。
- **规则**：本册只给判据；并发隔离见 `08-kickoff-contract.md` R9——**独立 `CARGO_TARGET_DIR`
  只隔离 target，不隔离源码**，两件事不能互相顶替。

## 7.8 门禁不在必经路径上，等于不存在

- **症状**：门禁写好了、自检全绿、也确实咬得动人，但**没有任何流水线会调用它**；
  它的绿只代表「上次有人手动跑过」。
- **现场**：`scripts/check-wallclock-assertions.py` 于 2026-11-10 合并落地（自检 13/13、负控可判红），
  但 `scripts/verify.sh` 对它是**零引用**（`grep -n wallclock scripts/verify.sh` 无命中）。
  当天它靠人工在会话里跑；同一时间窗里打包线正在跑 `cargo tauri build`，那条路径上不会执行它。
- **为什么这是「已经发生的风险」而不是待办**：风险不需要等到真有人绕过才算发生——**从合并那一刻起，
  它就处于「可被绕过」的常态**。今天绕过它的是打包流水线，明天可能是任何一个不读 AGENTS.md 的贡献者。
  记成待办，等于默认「接线之前这段时间是安全的」，而事实相反。
- **一眼判别**：`grep -n '<gate-script>' scripts/verify.sh` 有命中吗？没有，且 CI job 也没调它，
  那它的通过就只是本地一次性读数。
- **改法**：接线进 `verify.sh` 的某一档，并同步 `scripts/gate-guard-manifest.json` 与
  `scripts/gate-facts.json`；**单独排期**，不塞进别的合并收尾。接线完成前，任何「门禁全绿」
  的表述都要补一句「该门禁当前不在 `verify.sh` 里」。
- **规则**：R30（门禁三要素）与门禁覆盖审计。

---

## 用法

- 排查「界面说成功但没生效」：7.1 → 7.2 → 再看 `check-action-evidence.py` 是否覆盖该方法。
- 排查「智能体多做了/少做了需求」：7.3 的 6 行表逐句判一次。
- 排查「单测绿但页面不对」：7.4。
- 排查「体积/性能优化没效果」：7.5，先量再改。
- 排查「硬编码 IP / 域名该不该删」：7.6，先问「能不能被配置覆盖」。
- 排查「安装包说不清对应哪版源码 / 构建期间有人在改代码」：7.7，先比构建前后的 `git status` 指纹。
- 排查「门禁一直是绿的但没人跑过」：7.8，先 `grep -n '<gate-script>' scripts/verify.sh`。
- 规则全文一律回 `08-kickoff-contract.md`；本册不新增规则。
