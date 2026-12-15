const auditSchema = {
  type: "object",
  required: ["domain","files_read","coverage","reviewed","new_findings","long_run_assessment","boundaries"],
  properties: {
    domain: {type:"string"},
    files_read: {type:"array", items:{type:"string"}},
    coverage: {type:"object", required:["deep","medium","scan_only","unread"], properties:{deep:{type:"number"},medium:{type:"number"},scan_only:{type:"number"},unread:{type:"number"}}},
    reviewed: {type:"array", items:{type:"object", required:["id","verdict","severity","file","line","evidence","impact","confidence"], properties:{id:{type:"string"},verdict:{type:"string", enum:["confirmed","refuted","partial","stale"]},severity:{type:"string", enum:["P0","P1","P2","P3"]},file:{type:"string"},line:{type:"string"},evidence:{type:"string"},impact:{type:"string"},confidence:{type:"string", enum:["high","medium","low"]}}}},
    new_findings: {type:"array", items:{type:"object", required:["id","severity","category","title","file","line","evidence","impact","trigger","recommendation","confidence"], properties:{id:{type:"string"},severity:{type:"string", enum:["P0","P1","P2","P3"]},category:{type:"string"},title:{type:"string"},file:{type:"string"},line:{type:"string"},evidence:{type:"string"},impact:{type:"string"},trigger:{type:"string"},recommendation:{type:"string"},confidence:{type:"string", enum:["high","medium","low"]}}}},
    long_run_assessment: {type:"string"},
    boundaries: {type:"array", items:{type:"string"}}
  }
};
const verifySchema = {
  type:"object", required:["cluster","verdicts","deferred","missed"], properties:{
    cluster:{type:"string"},
    verdicts:{type:"array", items:{type:"object", required:["id","verdict","corrected_severity","evidence","notes"], properties:{id:{type:"string"},verdict:{type:"string",enum:["confirmed","refuted","partial","stale"]},corrected_severity:{type:"string",enum:["P0","P1","P2","P3","none"]},evidence:{type:"string"},notes:{type:"string"}}}},
    deferred:{type:"array", items:{type:"string"}},
    missed:{type:"array", items:{type:"string"}}
  }
};
const criticSchema = {
  type:"object", required:["coverage_gaps","false_positive_risks","missing_domains","contradictions","summary"], properties:{
    coverage_gaps:{type:"array",items:{type:"string"}},
    false_positive_risks:{type:"array",items:{type:"string"}},
    missing_domains:{type:"array",items:{type:"string"}},
    contradictions:{type:"array",items:{type:"string"}},
    summary:{type:"string"}
  }
};
const common = `你是 Marguerite 仓库的只读深度审计员。工作目录 D:/Downloads/Marguerite，分支 muse-bridge。硬约束：禁止修改/创建/删除任何仓库文件；禁止运行 cargo/npm/pytest/verify.sh/构建/测试/安装；禁止 git 写操作；禁止 kill/干扰进程。外部 cargo 与 marguerite_core 正在运行，必须忽略。不要读取或输出 .env/密钥值。只允许 read_file/search_files/find_files/list_directory 和只读 shell（rg/git show/git status/git diff）。\n现有审计快照 audit/full-scan-2026-12-05 有 14,848 文件、251 条发现，但当前树已变为 14,884 文件；上轮结论可能已过期。必须打开当前源码复核，不能照抄旧报告。当前新增源码文件：core/src/gateway/session_refs/parser/markdown.rs、core/src/gateway/session_refs/parser/mod.rs、server/app/multitenant/migrations/016_usage_event_detail.sql、server/app/multitenant/usage_events.py。\n输出要求：只报高置信、可复核发现；每条给当前路径与行号、触发条件、长期运行影响。旧发现用 reviewed 给出 confirmed/refuted/partial/stale；新发现用 new_findings。明确 files_read 与 coverage，不得把 scan-only 说成 deep。重点找漏做、半成品、被埋没能力、无界增长、泄漏、超时失真、恢复缺失、数据损坏、并发竞态、安全默认值和门禁盲区。`;
const domains = [
  {key:"core-runtime", task:`域：core agent/gateway/model/events/ACP。复核旧 CRT-01..CRT-12、CRT-15..CRT-25，并深读 core/src/gateway/chat.rs、server.rs、methods.rs、agent/stream_loop.rs、tool_cycle.rs、model/llm.rs、events/bus.rs、serve/acp/*。重点：90s 看门狗与长工具、2 线程 runtime、RPC panic 不回包、SSE UTF-8 分片、graceful shutdown、背压、限流、子进程泄漏、重连补齐。`},
  {key:"core-safety-state", task:`域：core 工具安全与持久化。复核 CTL-01..CTL-12、CST-01..CST-06，并深读 core/src/tools/builtin/helpers.rs、fs.rs、file_ops.rs、security/exec.rs、win_spawn.rs、sandbox/*、persistence/mod.rs、upgrade_guard.rs、tui/src/main.rs。重点：符号链接递归、读文件无上限、非原子写、永久删除、进程树等待、unsafe/FFI、写闸门。注意当前 tui/src/main.rs 已出现 startup_preflight，必须验证 CST-01 是否已关闭。`},
  {key:"core-longrun", task:`域：core 长跑状态层。复核 CST-02..CST-18、CTE-04/05，并深读 core/src/memory/*、usage/*、schedule/*、audit_store/*、observability/rotation.rs、tui/workbench/state.rs、plugins/*、collab/*。重点：记忆/审计/日志/数据库无界增长、索引缺失、全表扫描、锁与 busy_timeout、retention、事件风暴、未接线能力。`},
  {key:"gui", task:`域：Tauri 桌面与更新。复核 GUI-01..GUI-05 及 gui 报告，深读 gui/src-tauri/src/lib.rs、licensing.rs、build.rs、device_control.rs、commands/mcp_oauth_keyring.rs、capabilities/default.json、更新/备份/侧车生命周期。重点：窗口 URL、ACL 缺口、授权 kid、更新原子性/回滚、sidecar 退出、托盘 Quit、未编译模块。`},
  {key:"webui", task:`域：Vue WebUI 长连接与工作室。复核 WEB-01..WEB-04 及 webui 报告，深读 webui/src/views/ChatView.vue、composables/chat/*、RPC 订阅、studio/store.ts、StudioCanvas.vue、设置面板。重点：订阅/KeepAlive 泄漏、全局 RPC 未解除、缺 import、演示壳、能力门控、长会话渲染、工作室持久化与并发。`},
  {key:"pyengine-engine", task:`域：Python 引擎/会话/模型。复核 PY-RT-02、PY-BILL-01、PY-SES-01 及 pyengine 引擎发现，深读 pyengine/src/opensquilla/engine/agent.py、runtime.py、session/storage.py、provider/*、engine/pricing.py、recovery/consolidate.py。重点：后台 task 句柄、上下文/compaction 增长、阻塞调用、会话 retention/VACUUM、计费口径、取消与恢复。`},
  {key:"pyengine-gateway", task:`域：Python 网关/沙箱/恢复。复核 PY-RT-01、PY-API-01、PY-TEST-01 及网关发现，深读 pyengine/src/opensquilla/gateway/studio.py、boot.py、task_runtime.py、rpc_sessions.py、websocket.py、sandbox/backend/windows_default_*、recovery/*。重点：async 内同步 ffmpeg/IO、request.body 无上限、task 泄漏、沙箱进程树、超时/取消、迁移与锁。`},
  {key:"server", task:`域：server 多租户/支付/ERP/新 usage_events。复核 SRV-01..SRV-19 及 server 报告，深读 server/app/multitenant/db.py、auth.py、quota.py、payments.py、wechat_pay.py、billing/*、license_*、relay.py、guardian/*、新 usage_events.py 与 migration 016。重点：迁移原子性、连接池、退款幂等、事务边界、health、备份、配额、默认生产配置。`},
  {key:"mobile-workbench-tui-installer", task:`域：上轮未深读的移动/工作台/TUI/安装器。深读 mobile/android/src/main/java/app/marguerite/phone/{Net,Ws,Rpc,BridgeService,Life,Model}.kt 及 handoff/reminders/shot/video；workbench frontend 路由与 drama/office；core/src/tui/*；installer C#/XAML。复核 SRV-12/13、CTE-04/05。重点：重连/生命周期/持久化/路由注册/长跑内存/安装升级失败恢复。`},
  {key:"release-repo-supply", task:`域：CI/发布/仓库卫生/技能供应链。复核 SD-01..SD-03、CA-01..CA-22、CTE-01..CTE-03、PY-SUPPLY-01，检查 .github/workflows、scripts/verify.sh、package_*.cmd、deploy/baota requirements/wheels、skills loader、21 个无 .gitmodules 的 gitlink、170 个 tracked DB WAL/SHM、模型来源。重点：可复现构建、门禁覆盖、许可证、生成物入库、ignored 但打包进安装目录的文件。`}
];
phase("并行只读深审 10 个高风险域");
const audits = (await parallel(domains.map((d,i)=>()=>agent(common+"\n"+d.task,{label:"audit-"+d.key,schema:auditSchema,readOnly:["D:/Downloads/Marguerite"]})))).filter(Boolean);
log("audit domains completed: "+audits.length+"/"+domains.length);
const reviewed = audits.flatMap(a=>a.reviewed.map(r=>({...r,domain:a.domain})));
const fresh = audits.flatMap(a=>a.new_findings.map(r=>({...r,domain:a.domain})));
const candidates = [...reviewed,...fresh];
const groups=[[],[],[]];
candidates.forEach((f,i)=>{const s=f.severity||f.corrected_severity; if(s==="P0"||s==="P1"||/长|增长|泄漏|超时|恢复|并发|安全|数据|门禁|供应链/.test(f.category||"")) groups[i%3].push(f);});
const deferred = candidates.filter((f,i)=>!groups[i%3].includes(f)).map(f=>f.id);
log("verification candidates: "+candidates.length+", deferred lower-priority: "+deferred.length);
phase("3 路独立对抗复核");
const verifications = (await parallel(groups.map((g,i)=>()=>agent(common+`\n你是独立复核员，集群 ${i}。下面 JSON 是其他审计员的主张。逐条打开当前源码反证，检查行号、触发条件、是否已被当前工作树修复、是否把测试/生成物误当生产。输出 verdicts；无法核实的放 deferred；发现遗漏放 missed。\n${JSON.stringify(g)}`,{label:"verify-"+i,schema:verifySchema,readOnly:["D:/Downloads/Marguerite"]})))).filter(Boolean);
phase("完整性与覆盖边界批判");
const critic = await agent(common+`\n你是完整性审查员。阅读当前 audits 与 verifications 的 JSON，并抽查 audit/full-scan-2026-12-05/REPORT.md 的未覆盖边界。找出：仍未覆盖的高风险目录/文件、可能误报、缺失域、报告间矛盾。不要重复列举已确认问题，聚焦“还缺什么”。\nAUDITS=${JSON.stringify(audits)}\nVERIFICATIONS=${JSON.stringify(verifications)}`,{label:"completeness-critic",schema:criticSchema,readOnly:["D:/Downloads/Marguerite"]});
return {audits,verifications,critic,deferred};