# 2026-11-10 RPC 写路径回读审计（只读）

> 审计采集时刻（B 桶补读开始）：2026-11-10 16:36:12 +08:00，`git status --porcelain` = **219** 条未提交改动。
> 报告封稿时刻：2026-11-10 16:44:55 +08:00，同一条命令 = **228** 条（主树同时有其它会话写入，含本报告）。
> 改判与门禁落地时刻：2026-11-10 17:15:05 +08:00，同一条命令 = **232** 条（新增 `scripts/check-action-evidence.py` 并已入索引）。
> 已知红台账落地时刻：2026-11-10 17:21:27 +08:00，同一条命令 = **251** 条（新增 `scripts/action-evidence-known-reds.json`）。
> 判据扩宽与重跑时刻：2026-11-10 17:36:35 +08:00，同一条命令 = **261** 条（`scripts/check-action-evidence.py` 扩直接调用绑定 + 排除派发体，台账两条改判，见 §8.4）。
> 假绿规矩与 `skills.install` 定死时刻：2026-11-10 17:42:56 +08:00，同一条命令 = **262** 条（规矩写进 `strip_detached` 注释 / §8.4 B 组 / 自检 docstring 三处；`skills.install` 由「疑似」定为「确认缺回读（待修）」，台账与 §8.3.6 同步）。
> HEAD：`2101092664b66bc8830ef232792b1db206264158`（六个时刻一致，未提交；短号 `2101092`）。
> 采集期间 `core/src/gateway/methods.rs` 被并发会话改写（`cron.run` / `cron.update` 两臂位移数十行且逻辑已换，见 §8.2）；
> 本报告的行号取自 17:14 那次实时读取（`plans.*` 改判与 `poker.*` 链条复读过一遍），handler 文件与函数名稳定。
> 协议字面量：HEAD 上 522 条，工作区 **529** 条（7 条未提交新增、0 条删除），16:36 那次读到的 526 是当时的 4 条未提交新增。
> HEAD 与工作区两套数**并列**写在 §1.1（含「下次读数先看哪个」），每一档都带采集时刻 —— 不要把它当成一个会漂的绝对值来引用，也不要只抄其中一套。
> 上一版报告记的是 208 条；本报告读取的是工作区真实状态，不是 HEAD 快照。
> 纪律：全程未 commit、未改产品代码、未碰 4 条前端已知红、未调基线、未加 `#[ignore]`。本轮写入的仓库文件只有三类：审计报告本身、§8.3.6 记录的门禁落地（`scripts/check-action-evidence.py` 注册进 `scripts/gate-guard-manifest.json` 与 `scripts/verify.sh`，`scripts/gate-facts.json` 与六处文档的调度项计数 55 → 56 同步）、以及 §8.3.7 记录的已知红台账 `scripts/action-evidence-known-reds.json`。

### 0.1 本轮并发线清单（归因用，不是本报告的判定）

> 主树同时有多条线在写，`git status --porcelain` 从 219 涨到 251 与本报告的判定无关。
> 记在这里，是为了以后看到同一条命令的数字或同一处红时，能先分清是哪条线留下的。

| 并发线 | 落点 | 与本轮的关系 |
|---|---|---|
| `cron.run` / `cron.update` 改写线 | `core/src/gateway/methods.rs` 两臂位移、逻辑已换 | §8.2 双态记录，不重复判定 |
| `models.local` / `desktop.stop` / `poker.start` / `poker.action` 修复线 | `local_models.rs:1414`、`desktop.rs:295`、`native.rs:72` 与 `:94` | 本轮只写定位（§6.2、§9），不改代码 |
| 协议扩容线 | `core/src/gateway/protocol.rs` 新增 7 条未提交方法 | §1.1 / §2 的采集时刻标注 |
| `package_channel.ps1` 改动线 | `scripts/package_channel.ps1` | `check-change-ownership.py` 报红是并行作业的正常产物，本轮不处理（§10） |
| 前端 4 条已知红线 | `webui/` | 本轮不碰 |
| webui RPC 诚实性线 | `docs/audit/2026-11-10-webui-rpc-honesty-sweep.md:19` | `check-universal-claims.py` 报的那处红**归对方**，本轮不改其文档 |
| 本报告自身的门禁落地线 | `scripts/check-action-evidence.py`、`scripts/action-evidence-known-reds.json`、`scripts/verify.sh`、`scripts/gate-guard-manifest.json`、`scripts/gate-facts.json` + 六处文档 | 本轮写入 |


## 0. 口径（沿用上一轮，不另立）

**假成功 = 最终状态没达到，但返回了成功。**

- 返回 `ok: true` 本身不是罪证；写失败会传播错误、写成功才回 ok，不算假成功。
- **幂等不算假成功**：删不存在的资源回 ok，只要最终状态与要求一致，就是设计。
- **写参数或写返回值被丢弃后照样回 ok**，是重点反模式。
- 本轮的筛子只针对一种形态：**写盘/写库之后，成功路径上没有任何一次回读（re-read）或 affected-rows / 返回行数校验**。命中只代表「需要人工读」，不代表已定罪。

判定三分类：

| 分类 | 判据 |
|---|---|
| 确认假成功 | 能证明最终状态没达到（或动作根本没执行）却回 ok |
| 疑似 | 成功路径缺校验 / 写结果被丢弃 / 失败只靠旁路字段披露，但不能完全证明状态未达 |
| 判非假成功 | 写失败传播 / 幂等设计 / 静态误报（没有持久化写，例如只做进程操作、内存态、打开系统程序） |

## 1. 判据的可执行形式

### 1.1 全集枚举

`SUPPORTED_METHODS` 是方法声明的单一真源（`core/src/gateway/protocol.rs`）。上一轮背景里的「496 条」在当前工作区已不可复现；上一轮「237 条写类」的动词规则未落盘，无法复算，本轮改为下面这张固定动词表。

**采集时刻表**（`526` 不是绝对值，是某一刻的读数；引用时必须带时刻）：

| 采集时刻（+08:00） | HEAD | 工作区声明总数 | 未提交新增 | 写类（§1.1 动词表） | `git status --porcelain` |
|---|---|---:|---:|---:|---:|
| 2026-11-10 16:36:12 | `2101092` | 526 | 4 | 192 | 219 |
| 2026-11-10 17:15:05 | `2101092` | 529 | 7 | 192 | 232 |
| 2026-11-10 17:21:27 | `2101092` | 529 | 7 | 192 | 251 |

- 三个时刻的 HEAD 都是 `2101092664b66bc8830ef232792b1db206264158`，**526 → 529 不是提交造成的**，是并行协议扩容线在工作区加了 3 条未提交方法。
- 未提交新增的算法：`git show HEAD:core/src/gateway/protocol.rs` 与工作区同名文件各自解出 `SUPPORTED_METHODS`，做集合差 —— HEAD 522 条、工作区 529 条、**7 条新增、0 条删除**。16:36 那一行的「4」由 526 − 522 得出，集合本身无法回溯（当时没有落盘快照）。
- **分母 192 仍然成立**：工作区 529 条按 §1.1 动词表重算仍是 192，HEAD 522 条重算是 190。也就是说 16:36 之后的 3 条新增全部落在写类动词表之外，A+B+C+D 的 192 不受这次扩容影响。
- 收尾口径：本报告 §2 及以下的对账口径固定为 **526 / 192**（16:36 的枚举基数），新增 3 条未纳入判读；要引用当前树的规模，用 **529 / 192** 并注明 17:21 采集。

**HEAD 口径 vs 工作树口径（两个数都对，并列写，别只抄一个）**

| 口径 | 取法 | 声明总数 | 写类（§1.1 动词表） | 说明 |
|---|---|---:|---:|---|
| HEAD `2101092` | `git show HEAD:core/src/gateway/protocol.rs` | **522** | **190** | 已提交版本，任何人 clone 后都能复现 |
| 工作区（17:21:27 起） | 直接读工作区 `protocol.rs` | **529** | **192** | 比 HEAD 多 7 条未提交新增（0 删除），其中 2 条落在写类动词表内 |

- 差值是 7 = 2（写类）+ 5（非写类），不是统计口径变化：两套数用同一段枚举脚本、同一张 §1.1 动词表，只是输入文件不同（工作区 vs `git show HEAD:`）。
- **下次读数先看哪个**：判断产品现状 → 先看**工作区**（529 / 192），因为它含其它线正在写的未提交方法；要与别人对齐、或核对「clone 下来能看到什么」→ 看 **HEAD**（522 / 190）。两套数都要带口径名，单独写「522」或「529」而不说口径，就会被读成矛盾。
- 本报告的主判定（§2 及以下）用的是 526 / 192 那一档（16:36 采集），理由是该档之后的扩容没有进入判读范围；引用规模数字时按上表二选一并标注，不要混。


```python
# 枚举：从 protocol.rs 的 SUPPORTED_METHODS 数组取字符串字面量
import re, pathlib
proto = pathlib.Path(r"D:\Downloads\Marguerite\core\src\gateway\protocol.rs").read_text(encoding="utf-8")
i = proto.index("SUPPORTED_METHODS"); o = proto.index("[", i); c = proto.index("];", o)
methods = list(dict.fromkeys(re.findall(r'"([^"]+)"', proto[o:c])))   # 526（16:36 采集）/ 529（17:21 采集）
```

写类判定（动作词表固定，最后一段若是只读词则排除，例如 `config.get`、`config.plan.get`）：

```python
WRITE_VERBS = {"create","add","update","set","save","write","apply","run","execute","exec","configure",
"install","uninstall","import","upsert","move","rename","delete","remove","clear","reset","revert","rollback",
"restore","start","stop","enable","disable","revoke","grant","submit","cancel","retry","undo","discard",
"deploy","download","upload","publish","fix","scaffold","accept","approve","reject","resume","pause","launch",
"kill","spawn","patch","sync","merge","archive","migrate","activate","bind","register","unregister","edit",
"mark","ack","resolve","escalate","delegate","promote","link","attach","detach","toggle","switch","open","close",
"send","pair","unpair","export","record","refresh"}
READONLY_LAST = {"get","list","status","state","info","show","preview","path","drift","catalog","probe",
"validate","test","search","query","history","logs","stats","count","detail","exists","read","check","health","version","scan"}

def is_write_class(m):
    ss = re.split(r"[._\-]", m)
    return bool(ss) and ss[-1] not in READONLY_LAST and any(x in WRITE_VERBS for x in ss)
```

### 1.2 回读判据（完整可复跑脚本）

脚本本次从系统临时目录运行（仓库内只落本报告）；把下面整段存成任意 `.py` 即可复跑，输出 `declared / write_classes / mapped / hits / unmapped / no_write` 与逐条明细。

```python
# -*- coding: utf-8 -*-
"""RPC 写路径回读判据（只读静态扫描）。"""
import re, sys, json, pathlib, bisect
sys.stdout.reconfigure(encoding="utf-8")
ROOT = pathlib.Path(r"D:\Downloads\Marguerite")
CORE = ROOT/"core/src"
GW = CORE/"gateway"

def blank(text):
    """把注释/字符串/字符字面量替换为空格（保留换行与偏移）。"""
    out = list(text)
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c == '/' and i+1 < n and text[i+1] == '/':
            j = text.find('\n', i); j = n if j < 0 else j
            for k in range(i, j): out[k] = ' '
            i = j
        elif c == '/' and i+1 < n and text[i+1] == '*':
            j = text.find('*/', i+2); j = n if j < 0 else j+2
            for k in range(i, min(j, n)):
                if text[k] != '\n': out[k] = ' '
            i = j
        elif c == '"':
            j = i+1
            while j < n:
                if text[j] == '\\': j += 2; continue
                if text[j] == '"': j += 1; break
                j += 1
            for k in range(i, min(j, n)):
                if text[k] != '\n': out[k] = ' '
            i = j
        elif c == "'":
            if i+2 < n and (text[i+2] == "'" or (text[i+1] == '\\' and i+3 < n and text[i+3] == "'")):
                j = i+3 if text[i+2] == "'" else i+4
                for k in range(i, min(j, n)): out[k] = ' '
                i = j
            else:
                i += 1
        else:
            i += 1
    return ''.join(out)

class SrcFile:
    def __init__(self, path):
        self.path = path
        self.text = path.read_text(encoding="utf-8", errors="replace")
        self.blank = blank(self.text)
        self.nl = [i for i, ch in enumerate(self.text) if ch == '\n']
    def line(self, off): return bisect.bisect_right(self.nl, off) + 1
    def loc(self, off): return f"{self.path.relative_to(ROOT).as_posix()}:{self.line(off)}"

FILES = {p: SrcFile(p) for p in CORE.rglob("*.rs")}
FUNCS = {}
FN_RE = re.compile(r'\bfn\s+([A-Za-z_]\w*)\s*(?:<[^>{]*>)?\s*\(')
for p, sf in FILES.items():
    for m in FN_RE.finditer(sf.blank):
        brace = sf.blank.find('{', m.end())
        if brace < 0: continue
        depth = 0; end = -1
        for k in range(brace, len(sf.blank)):
            ch = sf.blank[k]
            if ch == '{': depth += 1
            elif ch == '}':
                depth -= 1
                if depth == 0: end = k+1; break
        if end > 0: FUNCS.setdefault(m.group(1), []).append((sf, m.start(), end))

def resolve(name, module_hint=None, caller=None):
    cs = FUNCS.get(name)
    if not cs: return None
    if module_hint:
        for sf, s, e in cs:
            if sf.path.stem == module_hint or sf.path.parent.name == module_hint: return (sf, s, e)
    if caller is not None:
        for sf, s, e in cs:
            if sf is caller: return (sf, s, e)
    # 只接受「显式模块路径」或「同文件」；不跨文件按唯一函数名猜测，避免把无关同名函数卷入闭包
    return None

ARM_RE = re.compile(r'(?m)^[ \t]*(?:"([^"]+)"\s*\|\s*)*"([^"]+)"\s*=>')
IF_RE = re.compile(r'(?m)^[ \t]*(?:if|else if)\s+method\s*==\s*"([^"]+)"\s*\{')
IFCHAIN_RE = re.compile(r'(?m)^[ \t]*if\s+matches!\(\s*method\s*,\s*((?:"[^"]+"\s*(?:\|\s*)?)+)\)\s*\{')
ARMS = {}

def body_bounds(sf, pos):
    b0 = pos
    while b0 < len(sf.blank) and sf.blank[b0] in ' \t\r\n': b0 += 1
    if b0 < len(sf.blank) and sf.blank[b0] == '{':
        depth = 0
        for k in range(b0, len(sf.blank)):
            if sf.blank[k] == '{': depth += 1
            elif sf.blank[k] == '}':
                depth -= 1
                if depth == 0: return b0, k+1
        return b0, len(sf.blank)
    depth = 0; k = b0
    while k < len(sf.blank):
        ch = sf.blank[k]
        if ch in '([{': depth += 1
        elif ch in ')]}':
            if depth == 0: return b0, k
            depth -= 1
        elif ch == ',' and depth == 0: return b0, k
        elif ch == '\n':
            nxt = sf.blank[k+1:k+200].lstrip()
            if nxt.startswith('"') and '=>' in nxt.split('\n')[0]: return b0, k
        k += 1
    return b0, min(len(sf.blank), b0+1200)

for p, sf in FILES.items():
    for m in ARM_RE.finditer(sf.text):
        line_start = sf.blank.rfind('\n', 0, m.start())+1
        line_end = sf.blank.find('\n', m.start())
        names = re.findall(r'"([^"]+)"', sf.text[line_start:line_end].split('=>')[0])
        arrow = sf.blank.find('=>', m.start())
        b0, b1 = body_bounds(sf, arrow+2)
        for nm in names: ARMS.setdefault(nm, []).append((sf, b0, b1, m.start()))
    for m in IF_RE.finditer(sf.text):
        b0, b1 = body_bounds(sf, m.end()-1)
        ARMS.setdefault(m.group(1), []).append((sf, b0, b1, m.start()))
    for m in IFCHAIN_RE.finditer(sf.text):
        b0, b1 = body_bounds(sf, m.end()-1)
        for nm in re.findall(r'"([^"]+)"', m.group(1)):
            ARMS.setdefault(nm, []).append((sf, b0, b1, m.start()))

CALL_RE = re.compile(r'([A-Za-z_]\w*(?:::[A-Za-z_]\w*)*)\s*\(')
KEYWORDS = {'if','match','for','while','loop','return','fn','Some','Ok','Err','json','vec','format','println',
'panic','assert','assert_eq','move','async','await','map','and_then','unwrap_or','unwrap_or_else',
'unwrap_or_default','to_string','clone','new','write','writeln'}

WRITE_PATTERNS = [
    (r'\.save\s*\(', 'store.save'), (r'\.save_all\s*\(', 'store.save_all'),
    (r'\.execute\s*\(', 'db.execute'), (r'\.execute_batch\s*\(', 'db.execute_batch'),
    (r'\.commit\s*\(', 'tx.commit'), (r'\bfs::write\b', 'fs::write'),
    (r'\bfs::remove_file\b', 'fs::remove_file'), (r'\bfs::remove_dir\b', 'fs::remove_dir'),
    (r'\bfs::create_dir', 'fs::create_dir'), (r'\bfs::rename\b', 'fs::rename'),
    (r'\bfs::copy\b', 'fs::copy'), (r'\.write_all\s*\(', 'write_all'),
    (r'\bFile::create\b', 'File::create'), (r'\bOpenOptions\b', 'OpenOptions'),
    (r'\.persist\s*\(', 'persist'), (r'\bserde_json::to_writer', 'serde_json::to_writer'),
    (r'\.write\s*\(', 'io.write'), (r'\.append\s*\(', 'file.append'),
    (r'std::fs::write', 'std::fs::write'),
    (r'\b(?:insert|update|delete|remove|save|persist|store|write|append|truncate|purge|upsert|create|commit|cancel|reset|clear|start|stop|apply|mark|record|install|uninstall|deploy|drop)_\w*\s*\(', 'writer:*'),
    (r'\.\w*(?:delete|remove|insert|update|upsert|save|persist|write|append|truncate|purge|create|commit|cancel|reset|clear|start|stop|apply|mark|record|install|uninstall|deploy|drop)\w*\s*\(', 'receiver.writer'),
]
WRITE_NAME_EXCLUDE = {'delete_keys','remove_session','update_clock','create_dir_all'}
READBACK_PATTERNS = [
    (r'\bfs::read\b', 'fs::read'), (r'\bread_to_string\b', 'read_to_string'),
    (r'\bstd::fs::read', 'std::fs::read'), (r'\bread_dir\b', 'read_dir'),
    (r'\.exists\s*\(', 'path.exists'), (r'\bquery_row\b', 'query_row'),
    (r'\bSELECT\b', 'SQL SELECT'), (r'\.rows_affected\s*\(', 'rows_affected'),
    (r'\baffected_rows?\b', 'affected_rows'), (r'\.changes\s*\(', 'sqlite changes'),
    (r'\bfetch_all\b', 'fetch_all'), (r'\bfetch_one\b', 'fetch_one'),
    (r'\.load\s*\(', 'store.load'), (r'\.reload\s*\(', 'reload'),
    (r'\breadback\b|\bread_back\b', 'readback'), (r'\bverify_\w+\s*\(', 'verify_*'),
    (r'\.all\s*\(', 'store.all'), (r'\.list\w*\s*\(', 'repo.list'), (r'\.get\s*\(', 'receiver.get'),
]
PARAM_RECEIVERS = {'params','p','v','value','args','input','body','req','request','obj','msg','payload',
'map','j','json','cfg','patch','data'}

def scan(sf, s, e, patterns):
    seg = sf.blank[s:e]; raw = sf.text[s:e]; out = []
    for pat, label in patterns:
        target = raw if label.startswith('SQL') else seg
        for m in re.finditer(pat, target):
            if label == 'receiver.get':
                pre = seg[max(0, m.start()-40):m.start()]
                recv = re.search(r'([A-Za-z_]\w*)\s*\.\s*$', pre)
                if recv and recv.group(1) in PARAM_RECEIVERS: continue
            if label in ('writer:*', 'receiver.writer'):
                name = m.group(0).lstrip('.').split('(')[0]
                if name in WRITE_NAME_EXCLUDE or name in KEYWORDS: continue
            out.append((s+m.start(), label))
    return out

def closure(roots, depth=2):
    seen = set(); out = []; q = [(r, 0) for r in roots]
    while q:
        (sf, s, e), d = q.pop(0)
        key = (str(sf.path), s)
        if key in seen: continue
        seen.add(key); out.append((sf, s, e, d))
        if d >= depth: continue
        for m in CALL_RE.finditer(sf.blank[s:e]):
            path = m.group(1); name = path.split('::')[-1]
            if name in KEYWORDS: continue
            r = resolve(name, path.split('::')[-2] if '::' in path else None, sf)
            if r and (str(r[0].path), r[1]) not in seen: q.append((r, d+1))
    return out

def analyze(method):
    arms = sorted(ARMS.get(method, []), key=lambda a: (a[0].path.name not in ('methods.rs','goal.rs','ops_dispatch.rs'), str(a[0].path)))
    roots = []; arm_locs = []
    for sf, b0, b1, poff in arms[:4]:
        arm_locs.append(sf.loc(poff)); roots.append((sf, b0, b1))
        for m in CALL_RE.finditer(sf.blank[b0:b1]):
            path = m.group(1); name = path.split('::')[-1]
            if name in KEYWORDS: continue
            r = resolve(name, path.split('::')[-2] if '::' in path else None, sf)
            if r: roots.append(r)
    bodies = closure(roots)
    write_sites = []; read_after = []
    for sf, s, e, d in bodies:
        ws = scan(sf, s, e, WRITE_PATTERNS)
        write_sites += [(sf, o, lab) for o, lab in ws]
        if ws:
            last = max(o for o, _ in ws)
            for o, lab in scan(sf, s, e, READBACK_PATTERNS):
                if o > last: read_after.append((sf.loc(o), lab))
    return {
        'method': method, 'arms': arm_locs,
        'closure_funcs': [f"{sf.path.relative_to(ROOT).as_posix()}:{sf.line(s)}" for sf, s, e, d in bodies],
        'writes': [(sf.loc(o), lab) for sf, o, lab in write_sites][:12],
        'read_after': read_after[:8],
        'n_writes': len(write_sites), 'n_read_after': len(read_after),
        'ok_literal': any('"ok": true' in sf.text[s:e] or '"ok":true' in sf.text[s:e] for sf, s, e, d in bodies),
        'mapped': bool(bodies),
    }

# 写类动词表见 §1.1；主程序
if __name__ == '__main__':
    declared = json.load(open(r"C:\Users\Administrator\AppData\Local\Temp\rpc_methods.json", encoding="utf-8"))
    wm = [m for m in declared if is_write_class(m)]
    res = [analyze(m) for m in wm]
    hits = [r for r in res if r['n_writes'] > 0 and r['n_read_after'] == 0]
    print("declared", len(declared), "write_classes", len(wm),
          "mapped", len([r for r in res if r['mapped']]), "hits", len(hits),
          "unmapped", len([r for r in res if not r['mapped']]),
          "no_write", len([r for r in res if r['mapped'] and r['n_writes'] == 0]))
```

> 复跑依赖 `rpc_methods.json`（§1.1 的 `methods` 列表落盘即可）。脚本只读 `core/src/**/*.rs`，不写仓库。
> 复算步骤：① 跑 §1.1 得 526；② 跑 §1.2 主体得 `write_classes 192 / hits 115 / unmapped 23 / no_write 30`；③ `mapped` 且 `n_writes>0` 但 `n_read_after==0` 的即 A 桶；④ `mapped` 且 `n_writes==0` 的即 C 桶；⑤ `unmapped` 的即 D 桶；⑥ 用朴素 grep 复核 `cron.run` 落点（见 §8）。

### 1.3 判据的已知边界（不隐藏）

1. **只覆盖 Rust 侧**：23 条写类方法没有 Rust dispatch 臂，由 Python 侧车注册，本报告 §5 单列并用同一口径人工复核。
2. **接收者方法不展开**：`store.cancel()`、`cfg.patch()` 这类方法不被静态展开，因此「写后回读」若发生在 store 方法内部，静态筛子看不到，会表现为命中；人工复核已按「跟进 1-2 层 store 实现」处理。
3. **回读存在但结果被丢弃**：本判据只问「有没有回读」，不问「回读结果是否被使用」；这类需人工读时单独标注（例如 `session.thinking.set` 的 `mirror_effort_to_db` 返回值被 `tracing::warn!` 吞掉）。
4. **`writer:*` 是宽匹配**：为不漏写，函数名含 save/write/delete/update 这类动作词的调用都计入写点，因此会有纯内存操作的误报，由人工复核排除。
5. **不判「动作是否真的发生」**：`run`/`start`/`launch`/`download` 这类动作的最终状态是外部副作用，静态回读看不到；本判据对这类只问「有没有回读/行数校验」，因此会漏掉「动作没执行但回 ok」的形态 —— `cron.run` 的 HEAD 版即此例，单列于 §8.2；补法见 §8.3（第二判据：外部动作取证）。
6. **B 桶不保证存在写点**：写点与读点在同一 dispatch 巨函数内匹配时可能跨臂串扰，`cron.run` 的旧实现没有任何写动作，却被归进「写后检出回读」。B 桶必须人工读，不能当安全区（§6 已全部读完，§8.2 给出原因与补法）。

## 2. 计数对账（写类层面）

| 项 | 数量（2026-11-10 16:36:12 采集，HEAD `2101092`） |
|---|---:|
| `SUPPORTED_METHODS` 声明总数 | 526（当时 4 条未提交新增；17:21 复测为 529 / 7 条未提交，见 §1.1 采集时刻表） |
| 写类（§1.1 动词表） | 192 |
| A. 命中：调用链内有写、写后无回读 | 115 |
| B. 静态过滤：写后检出回读（本轮已人工读，见 §6） | 24 |
| C. 未检出写：名字属写类，静态未见写动作 | 30 |
| D. 无 Rust handler：Python 侧车代理 | 23 |
| **合计 A+B+C+D** | **192** |

- 人工复核范围：A + B + C + D = **115 + 24 + 30 + 23 = 192** 条（B 桶于 16:36 补读完成）。
- `queue.move` 已有别处修复，按要求不碰：它在 A 桶内，复核时跳过并在判定表中单列 `skipped`，因此实际判定 **191** 条。
- 上一轮 496 / 237 与当前 526 / 192 的差额：声明总数差 30 条（方法增长）；写类规则上一轮未落盘，无法逐条归因，本轮不沿用 237。
- 分母复验（17:21）：工作区 529 条按同一张动词表重算仍是 **192**，HEAD 522 条重算 190 —— 16:36 之后新增的 3 条全部不是写类，A+B+C+D = 192 的闭合不受协议扩容影响。逐刻读数见 §1.1 采集时刻表。

## 3. A 桶：115 条命中（含判定与成功路径原文）

> handler 列为成功路径所在位置；「成功路径原文」逐字复制，行号用反引号包住，行间用 `↵` 连接，`\|` 为表格转义。
> 表格按复核批次顺序排列（1-29 / 30-58 / 59-87 / 88-115）。

| # | method | 判定 | handler | 成功路径原文（逐字） | 理由 |
|---:|---|---|---|---|---|
| 1 | `onboarding.router.configure` | 疑似 | core/src/gateway/onboarding.rs:666 | `655: match cfg.save() {` ↵ `666: let mut out = json!({ "ok": true, "saved": true, "restart_required": false });` ↵ `672: out` | defaultTier/tiers 未落盘仍回 ok，只靠 partial 披露；无回读 |
| 2 | `onboarding.ensemble.configure` | 判非假成功 | core/src/gateway/onboarding.rs:727 | `723: match cfg.save() {` ↵ `727: let mut out = json!({ "ok": true, "saved": true, "restart_required": false });` ↵ `733: out` | save 失败上抛；镜像字段确已写盘 |
| 3 | `onboarding.provider.configure` | 判非假成功 | core/src/gateway/llm_profile.rs:880 | `880: Ok(json!({` ↵ `881: "ok": true,` ↵ `882: "saved": true,` | 委托 configure_primary_provider，save 与激活错误均传播 |
| 4 | `onboarding.llmProfile.upsert` | 判非假成功 | core/src/gateway/llm_profile.rs:182 | `171: .save()` ↵ `172: .map_err(\|e\| RpcError::new("PROFILE_SAVE_FAILED", e.to_string()))?;` ↵ `182: Ok(json!({` | models.json 写失败即 Err |
| 5 | `onboarding.llmProfile.activate` | 判非假成功 | core/src/gateway/llm_profile.rs:333 | `297: selector` ↵ `299: .map_err(\|e\| RpcError::new("PROFILE_SAVE_FAILED", e.to_string()))?;` ↵ `333: Ok(json!({` | 激活写失败回滚原档案并 Err |
| 6 | `onboarding.llmProfile.active.remove` | 疑似 | core/src/gateway/llm_profile.rs:603 | `599: let slot_removed = Config::remove_env_key_slot(&previous_active);` ↵ `601: let key_removed = slot_removed \|\| global_removed;` ↵ `603: json!({ "ok": true, "removed": true, "keyRemoved": key_removed })` | 密钥删除失败仅由 keyRemoved=false 披露 |
| 7 | `sessions.delete` | 疑似 | core/src/gateway/sessions.rs:817 | `813: if !deleted.is_empty() {` ↵ `816: json!({` ↵ `817: "ok": errors.is_empty(),` | 台账/快照删失败只进单布尔 |
| 8 | `sessions.export` | 判非假成功 | core/src/gateway/sessions_portability.rs:395 | `394: json!({` ↵ `395: "ok": true,` ↵ `400: "sessions": sessions,` | 纯只读导出，无持久化写；查询错误均 Err |
| 9 | `sessions.import` | 判非假成功 | core/src/gateway/sessions_portability.rs:749 | `748: json!({` ↵ `749: "ok": true,` ↵ `754: "partial": skipped_count > 0 \|\| omitted_messages > 0,` | 事务插入逐条查错，全跳过回 ok:false |
| 10 | `sessions.timeline.revert` | 判非假成功 | core/src/gateway/session_timeline.rs:1033 | `1031: let ok = failures.is_empty();` ↵ `1032: json!({` ↵ `1033: "ok": ok,` | ok 由失败集合决定 |
| 11 | `miniapp.scaffold` | 判非假成功 | core/src/miniapp/scaffold.rs:372 | `356: if let Err(e) = std::fs::write(&full, content) {` ↵ `363: let data = json!({` ↵ `372: ok_with_data(data)` | 写文件失败立即 err；已存在则跳过（设计） |
| 12 | `miniapp.fix` | 判非假成功 | core/src/miniapp/diagnose.rs:598 | `598: let after = diagnose_root(&root, platform);` ↵ `599: let fixed = before.len().saturating_sub(after.len());` ↵ `618: ok_with_data(data)` | 修后重新诊断对账 |
| 13 | `registry.register` | 判非假成功 | core/src/platform/registry.rs:185 | `176: if let Err(e) = writer.write_value(RegRoot::CurrentUser, REG_SUBKEY, name, value) {` ↵ `184: json!({` ↵ `185: "ok": true,` | 逐值查错，任一失败即上抛 |
| 14 | `registry.unregister` | 判非假成功 | core/src/platform/registry.rs:238 | `237: match writer.delete_key(RegRoot::CurrentUser, REG_SUBKEY) {` ↵ `238: Ok(true) => json!({ "ok": true, "removed": true }),` ↵ `239: Ok(false) => json!({ "ok": true, "removed": false, "reason": "ABSENT" }),` | 键不存在回 removed:false，幂等设计 |
| 15 | `rules.save` | 判非假成功 | core/src/rules/mod.rs:370 | `238: std::fs::write(&path, body).map_err(\|e\| format!("写入规则失败：{e}"))?;` ↵ `239: parse_file(&path).map(\|(e, _)\| e)` ↵ `370: Ok(entry) => json!({ "ok": true, "rule": entry_json(&entry) }),` | 写后 parse_file 回读 |
| 16 | `rules.delete` | 判非假成功 | core/src/rules/mod.rs:382 | `381: if delete(id.trim()) {` ↵ `382: json!({ "ok": true, "deleted": id })` ↵ `384: err(format!("规则不存在：{id}"), "RULE_NOT_FOUND")` | 按 remove_file 结果判定 |
| 17 | `tools.patch.set` | 判非假成功 | core/src/gateway/workspace.rs:389 | `423: match crate::tools::patch::set_disabled(disabled) {` ↵ `424: Ok(patch) => patch_view(` ↵ `389: "ok": err.is_none(),` | 原子写失败上抛，ok 绑定写入成功 |
| 18 | `baota.credentials.set` | 判非假成功 | core/src/gateway/baota.rs:58 | `54: match crate::persistence::write_json_atomic(` ↵ `58: Ok(_) => json!({` ↵ `59: "ok": true,` | 原子写失败回 ok:false |
| 19 | `baota.credentials.clear` | 判非假成功 | core/src/gateway/baota.rs:141 | `140: match std::fs::remove_file(&path) {` ↵ `141: Ok(_) => json!({ "ok": true, "msg": "宝塔凭据已清除" }),` ↵ `145: Err(e) => json!({ "ok": false,` | 删除失败回 ok:false；NotFound 视为已清除 |
| 20 | `agents.delete` | 判非假成功 | core/src/agent/store.rs:690 | `687: guard.commit(&AgentStore::path(), \|s\| {` ↵ `688: s.agents.remove(idx);` ↵ `690: Ok(json!({ "deleted": true, "id": id }))` | commit 落盘失败回滚内存并 Err |
| 21 | `skills.install` | 判非假成功 | core/src/gateway/skills.rs:529 | `527: return match loader.download_and_register(identifier).await {` ↵ `528: Ok(s) => Ok(json!({` ↵ `529: "success": true,` | install_yaml 的写盘错误经 ? 上抛 |
| 22 | `skills.uninstall` | 判非假成功 | core/src/gateway/skills.rs:340 | `338: match loader.remove_skill(name) {` ↵ `339: Ok(path) => json!({` ↵ `340: "success": true,` | 删除失败上抛；技能不存在报错 |
| 23 | `skills.create` | 判非假成功 | core/src/gateway/skills.rs:505 | `503: match loader.install_yaml(&safe_name, &content) {` ↵ `504: Ok(_) => {` ↵ `505: json!({ "success": true,` | 落盘失败回 success:false |
| 24 | `skills.update` | 判非假成功 | core/src/gateway/skills.rs:448 | `446: match loader.install_yaml(&safe_name, &content) {` ↵ `447: Ok(_) => json!({` ↵ `448: "success": true,` | 同上，写盘错误传播 |
| 25 | `memory.layers.switches.set` | 判非假成功 | core/src/memory/layers.rs:318 | `315: if let Err(e) = cfg.save() {` ↵ `318: let mut out = switches_get(&Value::Null);` ↵ `319: out["ok"] = json!(true);` | save 失败回 ok:false，随后从盘回读 |
| 26 | `line.run` | 疑似 | core/src/gateway/line.rs:1105 | `1052: let ok = failures.is_empty() && stages.len() == spec.stages.len();` ↵ `1099: let persisted = persist_run(&line_dir(), &record);` ↵ `1105: Ok(out)` | 轮次落库结果被丢弃仍回 ok |
| 27 | `context.rollback` | 判非假成功 | core/src/context/session.rs:2405 | `2400: let ok = ledger()` ↵ `2403: .rollback(session);` ↵ `2405: "rolled_back": ok,` | 台账落盘失败 rollback 返回 false |
| 28 | `plans.run` | 判非假成功 | core/src/plan/mod.rs:3216 | `1208: self.save();` ↵ `3216: json!({ "run": run_view(&run) })` ↵ `2791: "persisted": persistence.persisted,` ↵ `2792: "persistencePending": persistence.pending,` ↵ `2793: "persistence_error": persistence.error,` | 响应经 `run_view` 拼装，三字段读自 `plan_persistence`；落盘未确认时 `persistencePending: true` 即披露，与 B 桶 4 条内存态回读同口径（改判见 §6.1） |
| 29 | `plans.cancel` | 判非假成功 | core/src/plan/mod.rs:3234 | `1231: self.save();` ↵ `3234: Some(run) => json!({ "run": run_view(&run) }),` ↵ `2791: "persisted": persistence.persisted,` ↵ `2792: "persistencePending": persistence.pending,` ↵ `2793: "persistence_error": persistence.error,` | 取消态经 `save()` 投递（`939: set_plan_persistence(&session, false, true, None)`），响应走 `run_view` 回读三字段（改判见 §6.1） |
| 30 | `plans.run.advance` | 判非假成功 | core/src/plan/mod.rs:3311 | `3311: Some(run) => json!({ "run": run_view(&run) }),` ↵ `1291: self.save();` ↵ `2791: "persisted": persistence.persisted,` ↵ `2792: "persistencePending": persistence.pending,` ↵ `2793: "persistence_error": persistence.error,` | 推进态经 `save()` 投递，响应走 `run_view` 回读三字段（改判见 §6.1） |
| 31 | `plans.parallel.run` | 判非假成功 | core/src/gateway/methods.rs:1758 | `1758: return Ok(json!({ "run": view["run"], "accepted": true }));` ↵ `1774: Ok(json!({ "run": res["run"], "simulated": true }))` | 后台受理语义显式 accepted/simulated |
| 32 | `plans.rollback` | 判非假成功 | core/src/plan/mod.rs:3624 | `3623: match s.rollback_run(run_id, session.as_deref(), reason) {` ↵ `3624: Some(report) => json!({` ↵ `3625: "run": run_view(&report.run),` ↵ `2791: "persisted": persistence.persisted,` | 回滚态经 `rollback_run` 内 `1886: self.save()` 投递，响应走 `run_view` 回读三字段（改判见 §6.1）；`planRevision` 由 `revision_view` 另路回读 |
| 33 | `goal.create` | 判非假成功 | core/src/gateway/goal.rs:142 | `165: self.commit(goal, true)` ↵ `142: Ok(projection(&goal, registry.is_armed()))` | commit 写入失败即回滚并返错 |
| 34 | `sandbox.policy.update` | 判非假成功 | core/src/sandbox/policy_store.rs:379 | `379: self.save_policy(policy)` ↵ `2217: Ok(p) => Ok(p),` | 原子写失败经 Err 传到 RPC |
| 35 | `sandbox.run_mode.preference.set` | 判非假成功 | core/src/sandbox/policy_store.rs:553 | `546: if let Err(e) = std::fs::write(&path, json!({ "runMode": mode }).to_string()) {` ↵ `553: json!({ "ok": true, "runMode": mode, "source": "config" })` | 写失败返回 ok:false |
| 36 | `sandbox.path.create-directory` | 判非假成功 | core/src/gateway/sandbox_paths.rs:228 | `222: std::fs::create_dir_all(&created).map_err(\|e\| {` ↵ `228: Ok(json!({ "path": created.to_string_lossy().to_string() }))` | 创建失败即 MKDIR_FAILED |
| 37 | `workspaces.open` | 判非假成功 | core/src/gateway/workspaces.rs:232 | `228: if let Err(error) = guard.save() {` ↵ `232: json!({ "workspace": view(&entry) })` | 保存失败回滚并回 ok:false |
| 38 | `workspace.file_changes.revert` | 疑似 | core/src/gateway/workspace.rs:273 | `248: let before = params.get("before").and_then(Value::as_str).unwrap_or("");` ↵ `273: Ok(()) => json!({ "ok": true, "reverted": true, "path": path, "kind": kind }),` | before 缺省空串也回 reverted:true |
| 39 | `workspace.file.write` | 判非假成功 | core/src/gateway/workspace.rs:88 | `87: match std::fs::write(&abs, content.as_bytes()) {` ↵ `88: Ok(()) => json!({ "ok": true, "path": abs.to_string_lossy(), "bytes": content.len() }),` | 写失败返回 ok:false |
| 40 | `workspace.file.rename` | 判非假成功 | core/src/gateway/workspace.rs:127 | `126: match std::fs::rename(&abs, &target) {` ↵ `127: Ok(()) => json!({` | rename 失败返回 ok:false |
| 41 | `workspace.file.delete` | 判非假成功 | core/src/gateway/workspace.rs:177 | `176: match outcome {` ↵ `177: Ok(()) => json!({ "ok": true, "path": abs.to_string_lossy(), "recursive": recursive }),` | 删除失败返回 ok:false |
| 42 | `collab.ssh.add` | 判非假成功 | core/src/gateway/collab.rs:123 | `120: if let Err(error) = collab_ssh_save(&entries) {` ↵ `123: json!({ "ok": true, "entries": entries })` | 原子写失败返回 ok:false |
| 43 | `collab.ssh.remove` | 判非假成功 | core/src/gateway/collab.rs:180 | `177: if let Err(error) = collab_ssh_save(&entries) {` ↵ `180: json!({ "ok": true, "entries": entries })` | 保存失败回 ok:false；不存在亦 ok:false |
| 44 | `artifacts.register` | 判非假成功 | core/src/gateway/artifacts.rs:119 | `118: match crate::tools::file_change::get_artifact(&id) {` ↵ `119: Some(a) => rpc_ok(json!({` | 登记后回读台账，取不到即报错 |
| 45 | `artifacts.edit_inline` | 判非假成功 | core/src/gateway/artifacts.rs:242 | `241: match crate::tools::file_change::get_artifact(id) {` ↵ `242: Some(a) => rpc_ok(artifact_value(&a)),` | 写失败回滚原文，写后回读台账 |
| 46 | `packs.execute` | 判非假成功 | core/src/gateway/packs.rs:480 | `438: } else if claimed_ok` ↵ `441: && files_out.is_empty()` ↵ `480: payload` | 逐文件 stat 非空校验，无产物判失败 |
| 47 | `desktop.launch` | 判非假成功 | core/src/gateway/desktop.rs:82 | `81: match AppRegistry::global().launch(kind, params) {` ↵ `82: Ok(h) => rpc_ok(json!({` | 先附着窗口并验 UIA 可读才发句柄 |
| 48 | `desktop.stop` | **确认假成功** | core/src/gateway/desktop.rs:309 | `301: let closed = if close_apps {` ↵ `309: rpc_ok(json!({` ↵ `312: "closed_apps": closed,` | 两个驱动的 quit 均为解绑/no-op，closed_apps:true 与事实相反 |
| 49 | `workspaces.update` | 判非假成功 | core/src/gateway/workspaces.rs:338 | `334: if let Err(error) = guard.save() {` ↵ `338: json!({ "ok": true, "workspace": view(&entry) })` | 保存失败回滚旧名并回 ok:false |
| 50 | `workspaces.remove` | 判非假成功 | core/src/gateway/workspaces.rs:374 | `373: match store().lock().unwrap_or_else(\|e\| e.into_inner()).remove(id) {` ↵ `374: Ok(removed) => json!({ "ok": removed }),` | ok 取真实 removed 布尔 |
| 51 | `workspaces.history.delete` | 判非假成功 | core/src/gateway/workspaces.rs:463 | `455: if !failed.is_empty() {` ↵ `463: json!({` ↵ `464: "ok": true,` | 逐会话删并有 failed 列表，有失败回 ok:false |
| 52 | `memory.import.start` | 判非假成功 | core/src/gateway/memory_import.rs:657 | `656: guard.jobs.insert(job_id, job);` ↵ `657: Ok(ret_job)` | 纯内存 job 台账，无持久化写 |
| 53 | `memory.import.cancel` | 判非假成功 | core/src/gateway/memory_import.rs:744 | `738: job.job_status = "cancelled".to_string();` ↵ `744: "status": job.job_status,` | 改内存态后回读该字段 |
| 54 | `memory.import.apply` | 疑似 | core/src/gateway/memory_import.rs:1067 | `1045: let (undo_snaps, targets_seen) = write_import_files(&preview.files, &absolute_paths)?;` ↵ `1056: index_status: "ok".to_string(),` ↵ `1067: Ok(json!({` | 写失败传播，但 indexStatus 恒 ok 且无索引动作 |
| 55 | `memory.import.undo` | 判非假成功 | core/src/gateway/memory_import.rs:1164 | `1157: if let Err(e) = guard.save_receipts() {` ↵ `1164: Ok(json!({` | 逐快照恢复，任一失败即 Err 并回滚 |
| 56 | `memory.import.discard` | 判非假成功 | core/src/gateway/memory_import.rs:1205 | `1184: job.job_status = "discarded".to_string();` ↵ `1205: json!({ "schemaVersion": SCHEMA_VERSION, "ok": true })` | 仅清理内存台账，无持久化写 |
| 57 | `kb.delete` | 疑似 | core/src/kb/gateway.rs:728 | `725: persist(&mut st);` ↵ `728: "ok": removed,` ↵ `732: "persisted": st.persisted,` | 落盘失败只置 persisted:false，ok 仍为 removed |
| 58 | `browser.open` | 疑似 | core/src/browser/gateway.rs:127 | `113: .unwrap_or_default();` ↵ `130: "url": if href.is_empty() { url.to_string() } else { href },` | 回读失败时用请求 url 冒充实际地址 |
| 59 | `browser.close` | 判非假成功 | core/src/browser/gateway.rs:304 | `303: if map.remove(session_id).is_some() {` ↵ `304: Ok(json!({ "ok": true, "closed": session_id }))` | 会话不在即 NOT_FOUND；进程操作非持久化 |
| 60 | `models.access.save` | 判非假成功 | core/src/gateway/models.rs:852 | `851: json!({` ↵ `852: "ok": true,` ↵ `853: "saved": true,` | 两次写盘均 err→fail() 回滚；槽位写失败亦 ok:false |
| 61 | `models.local.download` | **确认假成功** | core/src/gateway/local_models.rs:1137 | `1126: // 当前实现不管理下载进程：清除旧版永远悬挂的 downloading，保留已确认 ready。` ↵ `1127: if m.status != "ready" {` ↵ `1137: "ok": true,` | 从不发起下载，status 仍 not_installed，回 ok 加手动命令 |
| 62 | `models.local.deploy` | 判非假成功 | core/src/gateway/local_models.rs:1394 | `1393: json!({` ↵ `1394: "ok": true,` ↵ `1395: "deployed": true,` | 校验/建档/激活/reconcile 任一步失败即回滚并 ok:false |
| 63 | `models.local.start` | **确认假成功** | core/src/gateway/local_models.rs:1428 | `1413: /// \`models.local.start\` / \`models.local.stop\`：记录运行标记，不管理真实进程。` ↵ `1423: m.started = started;` ↵ `1428: "ok": true,` | 不启进程，只写台账标记却回 ok:true |
| 64 | `models.local.stop` | **确认假成功** | core/src/gateway/local_models.rs:1428 | `1423: m.started = started;` ↵ `1427: json!({` ↵ `1433: "note": "仅记录运行标记；未执行进程启动、停止或健康检查，真实进程仍由用户/服务管理。",` | 与 start 共用体，不真停进程；running_marked 仅台账 |
| 65 | `models.local.remove` | 判非假成功 | core/src/gateway/local_models.rs:1495 | `1494: json!({` ↵ `1495: "ok": true,` ↵ `1496: "removed": id,` | 删台账与删档案均传播错误，档案失败按快照回滚台账 |
| 66 | `models.local.finetune.cancel` | 判非假成功 | core/src/gateway/local_models.rs:1978 | `1978: json!({ "ok": true, "cancelled": id })` | kill_pid 用 tasklist/kill -0 复核退出，未退出回 ok:false |
| 67 | `models.local.ollama.deploy` | 判非假成功 | core/src/gateway/local_models.rs:1796 | `1795: Ok(json!({` ↵ `1796: "ok": true,` ↵ `1797: "deployed": true,` | 先在线校验 tag，save 与激活均 `?` 传播错误 |
| 68 | `mcp.servers.add` | 判非假成功 | core/src/gateway/mcp.rs:166 | `165: match cfg.save() {` ↵ `166: Ok(()) => mcp_servers_list(),` | 成功后回读磁盘配置再回 ok，即 re-read |
| 69 | `mcp.servers.update` | 判非假成功 | core/src/gateway/mcp.rs:166 | `165: match cfg.save() {` ↵ `166: Ok(()) => mcp_servers_list(),` | 与 add 共用 save_server，成功同样回读 |
| 70 | `mcp.servers.remove` | 判非假成功 | core/src/gateway/mcp.rs:205 | `204: match cfg.save() {` ↵ `205: Ok(()) => mcp_servers_list(),` | 先断言存在再 retain 加 save，失败 ok:false |
| 71 | `plugins.delete` | 判非假成功 | core/src/gateway/plugins_rpc.rs:224 | `223: json!({` ↵ `224: "ok": true,` ↵ `225: "name": outcome.name,` | 清单/注册表/DI 任一步失败均 Err 并带恢复 |
| 72 | `plugins.mcp.stop` | 判非假成功 | core/src/plugins/mcp_launch.rs:282 | `282: json!({ "ok": true, "name": name, "stopped": was_running })` | 句柄移除即 kill 加 drop；未运行回 stopped:false 属幂等 |
| 73 | `trust.revoke` | 判非假成功 | core/src/gateway/trust_rpc.rs:155 | `155: json!({ "removed": removed })` | 先删持久行，删失败回 TRUST_PERSIST_FAILED |
| 74 | `trust.revoke_all` | 判非假成功 | core/src/gateway/trust_rpc.rs:174 | `174: json!({ "removed": n })` | clear_persistent_entries 失败即回 TRUST_PERSIST_FAILED |
| 75 | `queue.start` | 判非假成功 | core/src/gateway/queue_rpc.rs:96 | `96: json!({ "ok": true, "item": item, "persisted": true })` | 先验 op 返回 true，再 persist 失败即 QUEUE_PERSIST_FAILED |
| 76 | `queue.pause` | 判非假成功 | core/src/gateway/queue_rpc.rs:96 | `96: json!({ "ok": true, "item": item, "persisted": true })` | 状态迁移为假即 ok:false |
| 77 | `queue.resume` | 判非假成功 | core/src/gateway/queue_rpc.rs:96 | `96: json!({ "ok": true, "item": item, "persisted": true })` | persist 的 execute 错误经 `?` 传播 |
| 78 | `queue.cancel` | 判非假成功 | core/src/gateway/queue_rpc.rs:96 | `96: json!({ "ok": true, "item": item, "persisted": true })` | 内存与库均写成功才回 ok |
| 79 | `queue.move` | skipped | — | — | 已有别处修复，按要求跳过，不进入判定分母 |
| 80 | `usage.budget.set` | 判非假成功 | core/src/usage/mod.rs:1654 | `1654: Ok(()) => json!({ "ok": true, "session": session, "thresholdTokens": threshold_tokens, "thresholdUsd": threshold_usd }),` | sqlite execute 错误经 Result 传播，失败 ok:false |
| 81 | `model.tier.set` | 判非假成功 | core/src/gateway/methods.rs:3039 | `3038: json!({` ↵ `3039: "ok": true,` ↵ `3040: "locked_tier": s.locked_tier.map(\|t\| t.as_str()),` | save 失败即 SESSION_STATE_SAVE_FAILED |
| 82 | `session.budget.set` | 判非假成功 | core/src/gateway/methods.rs:3081 | `3080: json!({` ↵ `3081: "ok": true,` ↵ `3082: "remaining_ratio": s.budget.remaining_ratio(),` | 同 SessionState::save，落盘失败显式 ok:false |
| 83 | `session.thinking.set` | 疑似 | core/src/gateway/sessions.rs:1169 | `1168: Ok(json!({` ↵ `1169: "ok": true,` ↵ `1170: "sessionKey": key,` | prefs 落盘有校验；sessions.db 镜像失败仅 warn 丢弃 |
| 84 | `session.thinking.clear` | 疑似 | core/src/gateway/sessions.rs:1129 | `1128: Ok(json!({` ↵ `1129: "ok": true,` ↵ `1130: "sessionKey": key,` | mirror_effort_to_db 返回值被丢弃 |
| 85 | `session.acceptance.set` | 判非假成功 | core/src/gateway/sessions.rs:1249 | `1248: Ok(json!({` ↵ `1249: "ok": true,` ↵ `1250: "sessionKey": session_key,` | write_store 的 write/rename 错误经 `?` 上抛 |
| 86 | `session.acceptance.clear` | 判非假成功 | core/src/gateway/sessions.rs:1267 | `1266: Ok(json!({` ↵ `1267: "ok": true,` ↵ `1268: "sessionKey": session_key,` | 无记录 removed:false 属幂等；有记录则写盘失败必回错 |
| 87 | `poker.create` | 判非假成功 | core/src/gateway/native.rs:45 | `44: let id = hub.create_room(name, sb, bb);` ↵ `45: json!({ "ok": true, "roomId": id })` | 纯进程内牌局，无持久化写，roomId 即真实结果 |
| 88 | `poker.start` | 判非假成功 | core/src/gateway/native.rs:72 | `ok_or_err(hub.start_room(room_id))` | 内存态；Err 转 ok:false（另有成功态序列化为 Null 的独立缺陷） |
| 89 | `workspaces.create` | 判非假成功 | core/src/gateway/workspaces.rs:310 | `json!({ "ok": true, "workspace": view(&entry) })` | upsert 失败走 save_failure，且回滚新建目录 |
| 90 | `collab.ssh.exec` | 判非假成功 | core/src/gateway/collab.rs:321 | `Ok(Ok(o)) => json!({` ↵ `"ok": o.status.success(),` | 无持久化；ok 取 ssh 真实退出码 |
| 91 | `graph.project.save` | 判非假成功 | core/src/gateway/kb.rs:188 | `Ok(()) => json!({ "ok": true, "nodes": graph.nodes.len(), "edges": graph.edges.len() }),` | 原子写 tmp 加 rename，Err 转 ok:false |
| 92 | `graph.project.delete` | 判非假成功 | core/src/gateway/kb.rs:200 | `Ok(()) => json!({ "ok": true }),` | NotFound 也 Ok，幂等设计 |
| 93 | `long_running.pause` | 判非假成功 | core/src/gateway/long_running.rs:51 | `Ok(()) => saved_task(&g, task_id),` ↵ `json!({ "ok": true, "task": view, "persisted": true })` | persist 失败转 ok:false 加 persisted:false |
| 94 | `long_running.resume` | 判非假成功 | core/src/gateway/long_running.rs:66 | `Ok(()) => saved_task(&g, task_id),` ↵ `json!({ "ok": true, "task": view, "persisted": true })` | 同 pause：无检查点或超次数即 Err |
| 95 | `market.install_url` | 判非假成功 | core/src/gateway/market_remote.rs:227 | `Ok(crate::gateway::market_install::install_by_url(params, &target).await)` | 仅路由，结果直传不改写 |
| 96 | `market.install` | 判非假成功 | core/src/gateway/market_install.rs:1653 | `match prepare_install(&name, version.as_deref(), target).await {` ↵ `Ok(outcome) => commit_with_global(outcome, target),` | rename 与注册失败回滚并返回 Err |
| 97 | `market.install.batch` | 判非假成功 | core/src/gateway/market_install.rs:1739 | `ok_all = ok_all && success;` ↵ `json!({ "ok": ok_all, "results": results, "total": results.len() })` | ok 由逐项真实 success 聚合 |
| 98 | `market.import` | 判非假成功 | core/src/gateway/market.rs:720 | `json!({ "ok": true, "name": m.name, "version": m.version, "redline_flagged": leak, "message": ... })` | tmp 写与 rename 失败均 return ok:false |
| 99 | `pages.add` | 判非假成功 | core/src/gateway/fleet.rs:173 | `Ok(id) => {` ↵ `json!({ "success": true, "id": id, "message": format!("已建知识页 [{id}]：{title}") })` | create 落盘失败回滚内存并 Err |
| 100 | `sandbox.run_context.set` | 疑似 | core/src/sandbox/policy_store.rs:535 | `let mode = if mode == "safe" { "safe" } else { "full" };` ↵ `json!({ "ok": true, "runMode": mode, "source": "config" })` | 非法 runMode 静默归一为 full 仍回 ok |
| 101 | `team.compositions.save` | 判非假成功 | core/src/gateway/team.rs:620 | `team_compositions_list()` | 写后重新 load 磁盘回读作为响应 |
| 102 | `team.compositions.remove` | 判非假成功 | core/src/gateway/team.rs:647 | `team_compositions_list()` | 写后回读；不存在亦幂等 |
| 103 | `team.run` | 判非假成功 | core/src/gateway/team.rs:791 | `json!({` ↵ `"ok": allowed,` | ok 取完成门禁 allowed，失败或超时 ok:false |
| 104 | `team.run.background` | 疑似 | core/src/gateway/team.rs:1116 | `json!({` ↵ `"ok": true,` | 台账 register 的 persist 失败仅 warn，仍称台账可见 |
| 105 | `orchestrate.run` | 判非假成功 | core/src/gateway/orchestrate.rs:378 | `let mut out = result?;` ↵ `Ok(out)` | 执行错误经 `?` 传播，不吞 |
| 106 | `cron.remove` | 判非假成功 | core/src/gateway/methods.rs:2844 | `let removed = store.cancel(id);` ↵ `json!({ "ok": removed, "id": id })` | ok 取 DELETE 的 affected-rows>0 |
| 107 | `sessions.patch` | 判非假成功 | core/src/gateway/sessions.rs:1477 | `json!({ "ok": true, "session": key, "title": title })` | 每一步写失败均 ok:false 并回滚 |
| 108 | `sessions.reset` | 疑似 | core/src/gateway/sessions.rs:1576 | `let ledger_cleared = crate::context::session::reset_session(key);` ↵ `json!({` ↵ `"ok": true,` | 台账落盘失败仅 tracing::warn，仍回 ok:true |
| 109 | `chat.clarify_submit` | 判非假成功 | core/src/gateway/clarify.rs:279 | `let summary = json!({` ↵ `"ok": true,` | 无一条可回填即 CLARIFY_NO_VALID_ANSWER |
| 110 | `providers.custom.upsert` | 判非假成功 | core/src/gateway/custom_providers.rs:886 | `"ok": !activation_required \|\| activated,` ↵ `"saved": true,` | 存储与档案写失败 Err；激活失败 ok:false |
| 111 | `providers.custom.remove` | 判非假成功 | core/src/gateway/custom_providers.rs:1007 | `Ok(json!({` ↵ `"ok": true,` | store/profiles/密钥删除失败均传播错误 |
| 112 | `providers.validate.cancel` | 判非假成功 | core/src/gateway/methods.rs:883 | `return Ok(serde_json::json!({` ↵ `"ok": true,` ↵ `"cancelled": crate::gateway::custom_providers::cancel_validate(request_id),` | 内存信号量；幂等且 cancelled 如实 |
| 113 | `update.config.set` | 判非假成功 | core/src/gateway/update.rs:242 | `if let Err(e) = save_config_at(root, &loaded.cfg) {` ↵ `config_view(` | 写失败转 WRITE_FAILED；成功走回读视图 |
| 114 | `assistant.scope.set` | 判非假成功 | core/src/gateway/assistant.rs:65 | `match scope::save_scope(&target) {` ↵ `Ok(state) => state.as_rpc_value(),` | write_atomic_text 失败转 success:false |
| 115 | `assistant.facts.delete` | 判非假成功 | core/src/gateway/assistant.rs:181 | `match crate::memory::writeback::forget_fact(id) {` ↵ `Ok(deleted) => json!({` ↵ `"success": true,` | 读加落盘失败 Err 转 success:false；deleted 如实 |

A 桶合计：**确认 4 + 疑似 13 + 判非 97 + skipped 1 = 115**（2026-11-10 改判：4 条 `plans.*` 由疑似转入判非，见 §6.1）。

## 4. C 桶：30 条未检出写（含判定与成功路径原文）

| # | method | 判定 | handler | 成功路径原文（逐字） | 理由 |
|---:|---|---|---|---|---|
| 1 | `config.plan.set` | 疑似 | core/src/gateway/config.rs:431 | `432: let mut out = config_patch_local(ctx, &json!({ "patches": { "plan": params } }));` ↵ `436: obj.insert("plan".to_string(), plan_json(&cfg));` ↵ `443: obj.insert("ok".to_string(), json!(false));` | 类型不符的 plan 键被 apply_* 静默丢弃，ok:true 只靠 changed:false 旁路披露 |
| 2 | `tools.ledger.resolve` | 判非假成功 | core/src/tools/reliability.rs:1141 | `1141: if updated == 0 {` ↵ `1142: return Err(format!("账本条目不存在: {key}"));` ↵ `1157: if deleted == 0 {` | 写后校验 affected rows，0 行即报错 |
| 3 | `mode.switch` | 疑似 | core/src/gateway/mode.rs:253 | `253: let mut cfg = Config::load().unwrap_or_else(\|_\| ctx.config.clone());` ↵ `254: cfg.bloom.parallel_enabled = target == crate::mode::ModeKind::Bloom;` ↵ `255: if let Err(e) = cfg.save() {` | kind 未落盘（只写 bloom 布尔），重启回默认 |
| 4 | `brain.set_circadian` | 判非假成功 | core/src/aris_brain.rs:534 | `536: guard.set_circadian(phase);` ↵ `537: json!({ "ok": true, "circadian": guard.circadian,` | 内存态即最终态并回读 snapshot，无持久化承诺 |
| 5 | `memory.save` | 疑似 | core/src/memory/experience.rs:333 | `333: db.execute(` ↵ `352: )?;` ↵ `372: return Ok(existing);` | UPDATE 分支丢弃 affected rows，0 行仍回 saved:true |
| 6 | `memory.delete` | 判非假成功 | core/src/memory/experience.rs:697 | `697: if changed == 0 {` ↵ `698: return Ok(None);` | 单条删除校验 affected rows，0 行报 NOT_FOUND |
| 7 | `selfevolve.approve` | 判非假成功 | core/src/gateway/selfevolve.rs:236 | `236: let snap = agent` ↵ `237: .approve(version, note)` ↵ `239: Ok(json!({ "snapshot": ..., "status": agent.status() }))` | append 错误传播，status() 读盘折叠回读真实阶段 |
| 8 | `selfevolve.reject` | 判非假成功 | core/src/gateway/selfevolve.rs:250 | `250: let snap = agent` ↵ `251: .reject(version, reason)` ↵ `253: Ok(json!({ "snapshot": ..., "status": agent.status() }))` | 状态机拒绝非法迁移并传播写错误 |
| 9 | `selfevolve.promote` | 判非假成功 | core/src/gateway/selfevolve.rs:268 | `268: let snap = match stage {` ↵ `272: .map_err(\|e\| RpcError::new("INVALID_STATE", ...))?;` ↵ `273: Ok(json!({ "snapshot": ..., "status": agent.status() }))` | 前置状态校验失败即 Err |
| 10 | `selfevolve.rollback` | 判非假成功 | core/src/gateway/selfevolve.rs:283 | `283: let snap = agent` ↵ `284: .rollback(reason)` ↵ `286: Ok(json!({ "snapshot": ..., "status": agent.status() }))` | 无 active 版本即 Err，append 失败传播 |
| 11 | `goal.edit` | 判非假成功 | core/src/gateway/goal.rs:150 | `150: let goal = registry` ↵ `151: .edit(objective(params)?)` ↵ `153: Ok(projection(&goal, registry.is_armed()))` | commit 内 persist 失败回滚内存并返回 Err |
| 12 | `goal.pause` | 判非假成功 | core/src/gateway/goal.rs:157 | `157: let goal = registry` ↵ `158: .pause()` ↵ `160: Ok(projection(&goal, registry.is_armed()))` | 非 active 即 GOAL_INVALID_STATE；落库失败回滚 |
| 13 | `goal.resume` | 判非假成功 | core/src/gateway/goal.rs:164 | `164: let goal = registry` ↵ `165: .resume()` ↵ `167: Ok(projection(&goal, registry.is_armed()))` | SQLite upsert 错误经 commit 传播 |
| 14 | `sandbox.snapshot.create` | 判非假成功 | core/src/gateway/sandbox.rs:195 | `195: match provider.snapshot(&handle, &options).await {` ↵ `196: Ok(info) => json!({"ok": true, "snapshot": info}),` ↵ `197: Err(e) => ... "SNAPSHOT_FAILED"` | tar/zstd/manifest 写失败全部 `?` 传播，返回真实 sha256 |
| 15 | `sandbox.snapshot.restore` | 判非假成功 | core/src/gateway/sandbox.rs:228 | `228: match provider.restore(&handle, &snapshot_path).await {` ↵ `235: let verified = report.archive_sha256_verified && report.mismatches.is_empty();` ↵ `237: json!({"ok": true, "verified": true, ...})` | 逐文件 sha256 加归档哈希校验，不过即 ok:false |
| 16 | `artifacts.open_in_system` | 判非假成功 | core/src/gateway/artifacts.rs:158 | `158: if crate::gateway::open_path::launch_checked(&canonical) {` ↵ `159: rpc_ok(json!({ ... }))` ↵ `161: rpc_err(1502, "系统默认程序打开失败")` | 以 ShellExecuteW 返回码 >32 判定真实拉起 |
| 17 | `media.edit.rollback` | 判非假成功 | core/src/tools/media_edit.rs:2350 | `2346: )?;` ↵ `2350: save_project(project_dir, &project)?;` ↵ `2309: "ok": true,` | 渲染与项目落盘错误全传播；版本不存在即报错 |
| 18 | `desktop.attach` | 判非假成功 | core/src/gateway/desktop.rs:110 | `110: match registry.attach(normalized_window(params).as_deref()) {` ↵ `111: Ok(h) => rpc_ok(json!({` ↵ `116: Err(e) => desktop_error(&e),` | attach 先解析窗口再验 UIA 快照可读 |
| 19 | `desktop.automation.set` | 疑似 | core/src/gateway/desktop.rs:324 | `324: Policy::set_enabled(enabled);` ↵ `325: rpc_ok(json!({ "enabled": Policy::is_enabled() }))` | 仅进程内 AtomicBool，不写配置，重启后 kill-switch 恢复开启 |
| 20 | `browser.control.set` | 判非假成功 | core/src/browser/control.rs:133 | `133: let mut g = lease().lock()...` ↵ `134: g.owner = owner;` ↵ `139: Ok(snapshot())` | 写后回读 snapshot；非法 owner 即 Err |
| 21 | `escalation.ack` | 判非假成功 | core/src/gateway/escalation_rpc.rs:21 | `21: match reg.resolve(id, decision) {` ↵ `22: EscalationAck::Resolved(ev, _) => json!({ "ok": true,` ↵ `28: EscalationAck::NotFound => json!({ "ok": false,` | 以 remove 的实际结果判定 |
| 22 | `config.patch` | 疑似 | core/src/gateway/config.rs:944 | `944: match cfg.save() {` ↵ `945: Ok(()) => {` ↵ `973: Err(e) => json!({ "ok": false, ... })` | 镜像失败只写 mirrored:false；未识别或类型不符键静默丢弃 |
| 23 | `config.patch.safe` | 疑似 | core/src/gateway/config.rs:944 | `944: match cfg.save() {` ↵ `962: let mut res = json!({ "ok": true, "restartRequired": ..., "changed": true });` ↵ `930:（changed=false 早退仍 ok:true）` | 与 config.patch 同一实现：未知键 ok:true 且只有 changed:false |
| 24 | `models.routing.set` | 判非假成功 | core/src/gateway/mode.rs:319 | `319: if let Err(e) = cfg.save() {` ↵ `326: crate::gateway::chat::publish_effective_config(cfg.clone());` ↵ `347: Ok(json!({ "ok": true, "mode": mode, }))` | 落盘失败即 CONFIG_SAVE_FAILED，成功有落盘读回单测 |
| 25 | `mode.swarm.set` | 判非假成功 | core/src/gateway/mode.rs:219 | `219: match crate::mode::swarm::save(&cfg) {` ↵ `220: Ok(()) => mode_swarm_get(),` ↵ `221: Err(e) => json!({ "ok": false, "error": e }),` | tmp 加 rename 原子写，成功由 get 重载磁盘回读 |
| 26 | `market.export` | 判非假成功 | core/src/gateway/market.rs:735 | `735: match std::fs::read_to_string(&path) {` ↵ `736: Ok(content) => json!({ "ok": true, "name": name, "content": content }),` | 纯读清单文件，无持久化写，静态误报 |
| 27 | `sandbox.terminal.spawn` | 判非假成功 | core/src/tools/terminal.rs:704 | `704: match TerminalSession::spawn_with(&cwd, options).await {` ↵ `705: Ok(session) => json!({ "ok": true, "terminal": session.view(),` ↵ `710: Err(e) => ... "TERMINAL_SPAWN_FAILED"` | PTY 真启动成功才回 ok |
| 28 | `sandbox.terminal.kill` | 判非假成功 | core/src/tools/terminal.rs:850 | `850: match session.kill().await {` ↵ `851: Ok(()) => { ... remove(id); json!({ "ok": true, "running": false })` ↵ `858: Err(e) => json!({ "ok": false,` | pty.kill 用 wait_stopped 验证进程真退出，未停即 Err |
| 29 | `terminal.backend.exec` | 判非假成功 | core/src/tools/terminal_backend.rs:98 | `98: match run_command(resolved.backend, &cfg, &cwd, &cmd) {` ↵ `99: Ok(res) => json!({ "ok": true, "stdout": ..., "exitCode": res.exit_code,` ↵ `108: Err(e) => json!({ "ok": false,` | 真执行并如实回传 stdout/stderr/exitCode |
| 30 | `sessions.resume` | 判非假成功 | core/src/gateway/assistant.rs:269 | `269: match fork::resume_session(&manager, &key, checkpoint) {` ↵ `270: Ok(result) => serde_json::to_value(&result)...` ↵ `277: Err(err) => session_error_value(&err),` | 只读重建（frames/checkpoint），无持久化写 |

C 桶合计：**确认 0 + 疑似 6 + 判非 24 = 30**。

> 口径变动说明（不隐藏）：C 桶上一遍复核曾把 13 条判为疑似。本轮逐条重读源码后，其中 9 条（`selfevolve.approve` / `selfevolve.reject` / `selfevolve.promote` / `selfevolve.rollback` / `goal.edit` / `goal.pause` / `goal.resume` / `sandbox.snapshot.create` / `models.routing.set`）在读到了「写失败传播」与「写后回读」的直接证据后改判为判非假成功；同时新增 2 条疑似（`config.plan.set`、`desktop.automation.set`）。净变化 13 − 9 + 2 = 6，与上表一致。

## 5. D 桶：23 条 Python 侧车（含判定与成功路径原文）

| # | method | 判定 | handler | 成功路径原文（逐字） | 理由 |
|---:|---|---|---|---|---|
| 1 | `exec.proposals.accept` | 判非假成功 | pyengine/src/opensquilla/skills/proposals_lib.py:466 | `466: shutil.move(str(src), str(dst))` ↵ `467: return {"status": "ok", "skill_path": str(dst), "name": name}` | move 失败抛异常，无静默成功 |
| 2 | `exec.proposals.reject` | 判非假成功 | pyengine/src/opensquilla/skills/proposals_lib.py:555 | `555: shutil.rmtree(target)` ↵ `556: return {"status": "ok", "proposal_id": proposal_id}` | rmtree 失败抛异常，回成功即已删 |
| 3 | `exec.proposals.settings.set` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_proposals.py:249 | `249: write_auto_propose_settings(rt.home, persisted)` ↵ `265: return {"status": "ok", "settings": _settings_payload(cfg, available=True)}` | 落盘 OSError 被捕获后回滚并 error |
| 4 | `exec.proposals.auto_enabled.disable` | 判非假成功 | pyengine/src/opensquilla/skills/proposals_lib.py:538 | `538: gates_path.write_text(json.dumps(gates, indent=2, ensure_ascii=False), encoding="utf-8")` ↵ `539: shutil.move(str(src), str(dst))` ↵ `540: return {"status": "ok", "proposal_id": proposal_id, "name": name}` | 两次写均抛错传播 |
| 5 | `sandbox.resume` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_sandbox.py:934 | `934: resumed = await runtime.ledger.clear_pause(session_key)` ↵ `935: return {"sessionKey": session_key, "resumed": resumed, "autonomousPaused": False}` | 纯内存态，与 is_paused 同源同对象 |
| 6 | `skills.deps.install` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_skills.py:738 | `738: report = diagnose_eligibility(skill, ctx_eligible)` ↵ `741: "success": r.success,` | 安装结果回读 diagnose，missing_still 同返 |
| 7 | `channels.admin.set` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_channels.py:765 | `765: _persist_config(candidate)` ↵ `814: "admin": sender_id in admins,` | 先落盘再应用，再回读 admins |
| 8 | `channels.pairing.revoke` | 疑似 | pyengine/src/opensquilla/gateway/rpc_channels.py:825 | `825: record = _pairing_store(ctx).set_pairing_status(` ↵ `860: return payload` | 主写有 rowcount 校验；admin 撤销失败仅 adminRemoved=false |
| 9 | `meta.drafts.discard` | 疑似 | pyengine/src/opensquilla/gateway/rpc_meta_runs.py:1107 | `1102: accepted = not discarded` ↵ `1107: "ok": True,` ↵ `1108: "discarded": discarded,` | ok 恒真，真实结果只在旁路字段 |
| 10 | `onboarding.audio.configure` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1652 | `1652: config_path = _persist(config_holder, res.config, restart_required=res.restart_required)` ↵ `1653: _apply_inplace(config_holder, res.config)` | persist_config 抛错传播 |
| 11 | `onboarding.capability.reset` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1731 | `1731: config_path = _persist(` ↵ `1737: _apply_inplace(ctx, res.config)` ↵ `1757: return {` | 落盘失败抛错；live 同步失败降级 restart |
| 12 | `onboarding.imageGeneration.configure` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1574 | `1574: config_path = _persist(ctx, res.config, restart_required=res.restart_required)` ↵ `1576: _sync_image_generation(res.config)` | 落盘失败抛错传播 |
| 13 | `onboarding.llmProfile.remove` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:734 | `734: config_path = _persist(ctx, res.config, restart_required=res.restart_required)` ↵ `735: _apply_inplace(ctx, res.config)` ↵ `738: return {` | 落盘失败抛错传播 |
| 14 | `onboarding.memory_embedding.configure` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1603 | `1603: config_path = _persist(ctx, res.config, restart_required=res.restart_required)` ↵ `1604: _apply_inplace(ctx, res.config)` ↵ `1605: return {` | 落盘失败抛错传播 |
| 15 | `onboarding.search.configure` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1532 | `1532: config_path = _persist(ctx, res.config, restart_required=res.restart_required)` ↵ `1533: _apply_inplace(ctx, res.config)` ↵ `1535: return {` | 落盘失败抛错传播 |
| 16 | `router.feedback.submit` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_router.py:201 | `201: await anyio.to_thread.run_sync(_write)` ↵ `215: return {"accepted": True, "recorded": rating}` | 写失败转 accepted:false，非成功信封 |
| 17 | `sessions.promptCacheKeepalive.set` | 判非假成功 | pyengine/src/opensquilla/gateway/prompt_cache_keepalive.py:91 | `91: self._leases[key] = _Lease(` ↵ `95: return self.status(key)` | 内存租借条目，返回 status 回读 |
| 18 | `onboarding.channel.upsert` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1814 | `1814: config_path = _persist(ctx, res.config, restart_required=True)` ↵ `1816: live = await _reconcile_channels_live()` ↵ `1818: return {` | 落盘失败抛错；live 失败转 restart 标志 |
| 19 | `onboarding.channel.remove` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1837 | `1837: config_path = _persist(ctx, res.config, restart_required=True)` ↵ `1839: live = await _reconcile_channels_live()` | 同上，磁盘态已达成 |
| 20 | `onboarding.channel.enable` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1857 | `1857: config_path = _persist(ctx, res.config, restart_required=True)` ↵ `1859: live = await _reconcile_channels_live()` ↵ `1860: return {` | 同上，磁盘态已达成 |
| 21 | `onboarding.channel.disable` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_onboarding.py:1871 | `1871: return await _toggle(ctx, params, True)` | 与 enable 共用 _toggle，落盘抛错 |
| 22 | `meta.run` | 判非假成功 | pyengine/src/opensquilla/gateway/rpc_meta_runs.py:1379 | `1379: launch_disposition = pending_meta_launch_put(` ↵ `1401: "ok": True,` | staging 异常全转 RpcHandlerError |
| 23 | `channels.pairing.approve` | 疑似 | pyengine/src/opensquilla/gateway/rpc_channels.py:663 | `663: record = store.set_pairing_status(` ↵ `703: payload["adminGranted"] = sender_id.strip() in admins` ↵ `717: return payload` | 主写有 rowcount 加回读；asAdmin 授予失败仅旁路字段 |

D 桶合计：**确认 0 + 疑似 3 + 判非 20 = 23**。

## 6. B 桶：24 条静态过滤（写后检出回读，已人工读）

> handler 列为复核位置；「写后回读原文」逐字复制，行号用反引号包住，行间用 `↵` 连接，`\|` 为表格转义。
> `methods.rs` 的 dispatch 行号取自 16:42 读取（该文件当时被并发改写，行号可能已偏移，函数名稳定）。
> 复核动作：先确认 dispatch 臂，再读 handler 函数体，最后只回答两件事 —— 静态命中的那个读取是不是「写点之后、对同一实体」的回读，以及回读结果有没有被用进响应。

| # | method | 判定 | handler | 写后回读原文（逐字） | 回读同一实体 / 结果被使用 | 理由 |
|---:|---|---|---|---|---|---|
| 1 | `sessions.create` | 判非假成功 | core/src/gateway/sessions.rs:687-771 | `714: match manager.get_session(&key) {` ↵ `741: if let Err(e) = manager.save_snapshot(&key, "idle", &[], 0) {` ↵ `746: if let Err(e) = manager.update_summary(&key, Some(&title)) {` | 否 / 否：714 的读取在 741 写盘之前，是幂等预检 | 两次落盘失败均回 ok:false；标题失败还删除新建行回滚 |
| 2 | `agents.create` | 判非假成功 | core/src/agent/store.rs:604-643 | `613: if guard.find(id).is_some() {` ↵ `641: guard.commit(&AgentStore::path(), \|s\| s.agents.push(new_record))?;` | 否 / 否：613 是写前存在性检查 | commit 落盘失败回滚内存并 `?` 上抛 |
| 3 | `agents.update` | 判非假成功 | core/src/agent/store.rs:647-673 | `654: let idx = guard` ↵ `657: .position(\|a\| a.id == id)` ↵ `662: let cloned = guard.commit(&AgentStore::path(), \|s\| {` | 否 / 否：654-657 是写前定位 | 提交失败回滚内存并 `?` 传播；返回值是闭包内克隆 |
| 4 | `chat.send` | 判非假成功 | core/src/gateway/chat.rs:454-1190 | `706: let turn_seq_before = user_turn_count(&session_key);` ↵ `733: match (turn_seq_before, user_turn_count(&session_key)) {` ↵ `734: (Some(before), Some(after)) if after == before + 1 => Some(after),` | 是 / 是：同一 session 落盘后重数，结果进 `turn_anchor` | 写后有行数式校验；本 RPC 只回 accepted，完成态由 Done / Error 事件裁定 |
| 5 | `chat.retry` | 判非假成功 | core/src/gateway/chat.rs:1207-1300 | `1220: .last_unanswered_user_message(&session_key)` ↵ `1231: let latest = latest_turn_attempt(&session_key);` ↵ `1299: send(ctx, &retry_params).await` | 否 / 是：两处读取都在 send 之前，只用于选目标与递增 attempt | 真正的写由 send 承担（send 内有第 4 行的写后计数校验） |
| 6 | `plans.create` | 判非假成功 | core/src/plan/mod.rs:2840-2868 | `2849: let candidate = store` ↵ `2850: .find_latest_by_fingerprint_in(&fingerprint, Some(&session))` ↵ `2860: let rev = store.create_revision_in(prompt, title, None, &session);` | 否 / 否：写前查历史修订，只进响应 `reuseCandidate` | 响应带 `persisted` / `persistencePending` / `persistence_error` 三字段（`revision_view`） |
| 7 | `plans.resume` | 判非假成功 | core/src/plan/mod.rs:3320-3356 | `3339: match s.resume_run_with(run_id, &completed) {` ↵ `1389: resumed_from_step: self` ↵ `1392: .find(\|r\| r.run_id == run_id)` | 是 / 是：`save()` 之后按同一 `run_id` 重查，填入 `resumedFromStepId` | 不可续跑 / 运行不存在均回错误码（`1537: if run.is_null() {`） |
| 8 | `plans.step.add` | 判非假成功 | core/src/plan/mod.rs:3070-3083 | `2987: let rev = s.find_revision(revision_id)?.clone();` ↵ `3065: let child = s.spawn_child(&rev.revision_id, title, steps)?;` | 否 / 否：写前取父修订，用于拷贝步骤 | 找不到修订回 error；`revision_view` 带三持久化字段 |
| 9 | `plans.step.remove` | 判非假成功 | core/src/plan/mod.rs:3086-3099 | `1100: self.revisions.push(rev.clone());` ↵ `1101: self.save();` ↵ `3066: Some(revision_view(&child))` | 是 / 是：返回的是刚 push 的同一条（内存态，非磁盘重读） | 步骤不存在走错误分支；删除已不存在的步骤属幂等 |
| 10 | `plans.step.update` | 判非假成功 | core/src/plan/mod.rs:3102-3115 | `3054: target["title"] = json!(t);` ↵ `3060: target["deps"] = json!(deps);` ↵ `3066: Some(revision_view(&child))` | 是 / 是：同上，改后的 steps 在内存克隆里 | `stepId` 不存在走 `None` 回错误，不回成功 |
| 11 | `memory.import.retry` | 判非假成功 | core/src/gateway/memory_import.rs:760-869 | `824: guard.previews.insert(preview_id.clone(), preview);` ↵ `825: let job = guard.jobs.get_mut(&job_id).unwrap();` ↵ `858: "files": guard.previews.get(&preview_id)` | 是 / 是：同一 id 回读并全部进响应 | 只有进程内 map 写（jobs / previews 不落盘），无持久化承诺 |
| 12 | `models.config_drift.resolve` | 判非假成功 | core/src/gateway/models.rs:166-231 | `193: if let Err(error) = yaml.save() {` ↵ `204: if let Err(error) = selector.save() {` ↵ `229: "drift": models_config_drift(),` | 是 / 是：写后重读 `config.yaml` 与 `models.json`，`drift` 原样回传 | 两次 save 失败均回 ok:false；`ok:true` 是硬编码但前置写失败已拦截 |
| 13 | `models.profiles.set_active` | 判非假成功 | core/src/gateway/models.rs:430-485 | `461: cfg.save().map_err(\|e\| format!("配置保存失败: {e}"))?;` ↵ `484: models_profiles_list()` | 是 / 是：`load()` 从磁盘重读 `models.json`，整表回传 | `use_active` / `cfg.save` 失败即 ok:false 并回滚原主档案 |
| 14 | `models.profiles.set_copilot` | 判非假成功 | core/src/gateway/models.rs:488-508 | `495: s.use_copilot(id.clone())?;` ↵ `504: models_profiles_list()` | 是 / 是：列表由磁盘重载 | `use_copilot` 内含 save，失败即 Err；空 id 关闭属幂等 |
| 15 | `models.profiles.add` | 判非假成功 | core/src/gateway/models.rs:579-674 | `656: s.add(profile)?;` ↵ `665: let mut out = models_profiles_list();` | 是 / 是：重读后列表应含刚插入 id | 重复 id / gate 阻断 / save 失败均 ok:false |
| 16 | `models.profiles.remove` | 判非假成功 | core/src/gateway/models.rs:677-705 | `687: if let Err(error) = selector.remove(id) {` ↵ `692: let mut out = models_profiles_set_active(&json!({ "id": next_active }));` | 是 / 是：删后重载注册表，再设主模型 | 删 active 后重设失败会把响应改写成错误，不当成功 |
| 17 | `models.profiles.set_capabilities` | 判非假成功 | core/src/gateway/models.rs:311-350 | `340: selector.registry_mut().upsert(profile);` ↵ `341: if let Err(e) = selector.save() {` ↵ `349: models_profiles_list()` | 是 / 是：从 `models.json` 重载，直接作响应 | save 失败回 ok:false；回读的档案带改后 capabilities |
| 18 | `plugins.mcp.start` | 判非假成功 | core/src/gateway/plugins_mcp_rpc.rs:93-144 → core/src/plugins/mcp_launch.rs:182-271 | `209: .spawn()` ↵ `237: let listed = proc.request("tools/list", json!({})).await?;` ↵ `260: procs().lock().await.insert(name.to_string(), proc);` | 否 / 是：`tools/list` 是子进程回包，不是台账或磁盘回读 | spawn / initialize / tools.list 任一失败即 Err；动作类外部取证见 §8.3.5 |
| 19 | `trust.grant` | 判非假成功 | core/src/gateway/trust_rpc.rs:64-121 | `98: let id = g.grant_scoped(level, tool, mode, session, args_fp, ttl_sec);` ↵ `102: if let Err(error) = g.persist() {` ↵ `120: json!({ "id": id, "entry": trust::trust_view(g.list().iter().find(\|e\| e.id == id).unwrap()) })` | 是（内存）/ 是：同 id 条目进响应，但读的是内存 store | persist 失败回 `TRUST_PERSIST_FAILED` 并撤回内存授权，不留半套状态 |
| 20 | `formation.run` | 判非假成功 | core/src/gateway/formation.rs:452-586 | `516: async { tokio::time::timeout(timeout, bridge::execute(&run_ctx, plan)).await },` ↵ `548: let run_ok = report.settled && report.verdict.code == "pass";` | 否 / 是：读执行报告，不是持久化回读 | ok 严格由 settled 且 verdict=pass 决定，不通过回 `FORMATION_RUN_NOT_PASSED` |
| 21 | `cron.create` | 判非假成功 | core/src/gateway/methods.rs:2822 → core/src/schedule/mod.rs:189-273 | `253: .execute(` ↵ `254: "INSERT INTO reminders` ↵ `269: .map_err(\|e\| ScheduleError::InvalidRule(format!("落库失败: {e}")))?;` | 否 / 是：`2829: let owner = match cron_owner(params, session) {` 是写前归属读取 | INSERT 失败回 `cron.invalid_rule` + ok:false；回显字段即被插入那条 |
| 22 | `cron.update` | 判非假成功 | core/src/gateway/methods.rs:2870-2948 | `2889: let Some(existing) = store.all().into_iter().find(\|r\| r.id == id) else {` ↵ `2916: if !store.cancel(id) {` ↵ `2922: match store.register_for_agent(` | 是（同 id）/ 是，但读取在写之前，属前置查询 | cancel 返回 false 回 `cron.cancel_failed`，register 错误回 ok:false |
| 23 | `cron.run` | 判非假成功（采集时刻工作区） | core/src/gateway/methods.rs:2984-3071 → core/src/schedule/runner.rs:84-150 | `3036: if crate::schedule::runner::publish_delivery(` ↵ `105: let persisted = match sessions.append_message_with_client_id(` ↵ `114: Ok(_) => true,` | 否 / 是：`2996: Ok(store) => match store.all().into_iter().find(\|r\| r.id == id) {` 是投递前查台账；成功判定吃 `publish_delivery` 的 bool | **HEAD 版本是确认假成功**，工作区已被另一线改为真投递、失败回 `cron.delivery_failed`；双态说明见 §8.2 |
| 24 | `update.syncContent` | 判非假成功 | core/src/gateway/update.rs:674-687 → core/src/gateway/update.rs:689-853 | `819: if let Err(error) = write_atomic(&target, &item.bytes, &stamp) {` ↵ `834: if let Err(error) = save_config_at(root, &cfg) {` ↵ `843: let (added, changed, unchanged) = diff_lists(&prepared);` | 否 / 是：`766: let previous_bytes = if local_path.is_file() {` 是写前读旧内容算 diff | 写失败回 ok:false 并回滚；缺口只是成功路径缺写后 stat（§8.3.5 标「部分」） |

B 桶合计：**确认 0 + 疑似 0 + 判非 24 = 24**。

三条与 B 桶有关的结论，必须一起读：

1. **静态「写后回读」在 B 桶里多数是误报**：24 条按性质拆开为 —— 写前读取 10 条（#1、#2、#3、#5、#6、#8、#21、#22、#23、#24）、非台账读取 2 条（#18 子进程回包、#20 执行报告）、内存态回读 4 条（#9、#10、#11、#19）、真·写后重载磁盘 8 条（#4、#7、#12、#13、#14、#15、#16、#17）。10 + 2 + 4 + 8 = 24。
2. **B 桶不保证「有写点」**：#23 的 HEAD 版本没有任何写动作，却被归进「写后检出回读」，原因见 §8.2。B 桶不是安全区。
3. **口径一致性缺口（已于 2026-11-10 改判，见 §6.1）**：A 桶的 `plans.run` / `plans.cancel` / `plans.run.advance` / `plans.rollback` 原判疑似，理由写的是「save 异步投递、落盘失败不回传」；但 `run_view` 同样带 `persisted` / `persistencePending` / `persistence_error` 三字段（`plan/mod.rs:2791-2793`），与 B 桶 #9、#10、#11、#19 判非用的是同一套依据。按同一口径已把 4 条改判判非，A 桶疑似 17 → 13、判非 93 → 97。

### 6.1 `plans.*` 四条改判执行记录（同口径，非为凑数）

改判条件只有一条：**响应体是否确实经 `run_view` 拼装**。逐条读源码的结果：

| method | 写点（save 调用） | 响应拼装 | 结论 |
|---|---|---|---|
| `plans.run` | `plan/mod.rs:1208` `self.save();`（`start_run` / `start_run_for` 内） | `:3216` `json!({ "run": run_view(&run) })` | 是 → 判非 |
| `plans.cancel` | `:1231` `self.save();`（`cancel_run` 内） | `:3234` `Some(run) => json!({ "run": run_view(&run) })` | 是 → 判非 |
| `plans.run.advance` | `:1291` `self.save();`（`advance_run` 内） | `:3311` `Some(run) => json!({ "run": run_view(&run) })` | 是 → 判非 |
| `plans.rollback` | `:1886` `self.save();`（`rollback_run` 内） | `:3624-3625` `Some(report) => json!({ "run": run_view(&report.run), ... })` | 是 → 判非 |

机制链（`plan/mod.rs`）：`save()` 在 `:939` 先 `set_plan_persistence(&session, false, true, None)`（`pending=true`），`:946` 投递给写线程，`:951` 投递失败时同步兜底写；写线程 `write_plan_snapshot` 在 `:400` 一带按结果置 `persisted` 与 `persistence_error`。`run_view` 在 `:2767` 读 `plan_persistence`，`:2791-2793` 把三字段原样带出。因此响应**不是**无条件 `ok: true`：写未确认时 `persistencePending: true` 明示在途，写失败时 `persisted: false` 与 `persistence_error` 带原因。这与 §6 里 4 条「内存态回读」判非的依据完全一致。

**没有发现需要单独拆出的真问题**：4 条的成功响应都经 `run_view`，无一条是「写参数/返回值被丢弃后照样回 ok」。原判疑似的理由（异步投递）不是「无回读」，而是「回读的是内存态持久化状态而非重读磁盘」——这一层已在 `persistencePending` 字段上显式披露，与 B 桶 4 条同性质。

### 6.2 真缺陷补记：`models.local.ollama.deploy`（归 `models.local` 修复线）

> 本节不属于 B 桶（B 桶是 24 条静态过滤），也不改变 §2 的 A/B/C/D 任何一格：它在 §3 第 67 行已按 A 桶判据判过。本节记的是**另一条轴**上的缺陷，两条判定互不覆盖，理由见末尾「与 §3 第 67 行的关系」。

**定位（逐环）**

| 环节 | 位置 | 事实 |
|---|---|---|
| handler | `core/src/gateway/local_models.rs:1681` | `pub async fn local_ollama_deploy(...)` |
| dispatch | `core/src/gateway/methods.rs:1365` | `if method == "models.local.ollama.deploy" {` |
| 写前校验 | `local_models.rs:1700` | `fetch_ollama_tags(&root).await` —— 在线读 `/api/tags`，只证明镜像存在 |
| 写入 | `local_models.rs:1776-1777` | `sel.registry_mut().upsert(p);` 紧接 `sel.save()`（`upsert_ollama_profile`，`:1744`） |
| 激活 | `local_models.rs:1783` | `activate_profile_by_id(ctx, &profile_id)?` |
| 成功返回 | `local_models.rs:1797` | `"deployed": true,` |

**缺的证据（三类，一类都不在）**

1. **写后回读**：`sel.save()` 之后就回成功，没有重新 `ModelSelector::load()` 并确认 `models.json` 里真的出现该 profile —— 写的是内存注册表 + 一次落盘，落盘结果没有被读回来对账。
2. **激活后复查**：`:1783` 的 `activate_profile_by_id` 只传播 `Err`，`activated: true` 的分支没有复查激活槽位/路由候选里真的指向该 profile。
3. **门禁静态侧**：本方法走的是 `EXEC_TOKENS`（`deploy` 不是进程动词也不是文件动词），而它唯一的外部动作是 HTTP 读（`fetch_ollama_tags`），token 表里没有 `reqwest` / `fetch_ollama_tags`，所以闸门输出 `TOKENS=NONE`。这一条是门禁自己的盲区，不是产品侧的额外缺陷。

**与 §3 第 67 行的关系（不冲突）**：§3 回答的是「是不是假成功」—— 不是，因为 `sel.save()` 与激活的错误都会 `?` 上抛，`ok:true` 只在两者都 Ok 时出现，按 §0 口径落在「疑似」而不是「确认假成功」。本节回答的是「作为动作类 RPC，成功路径有没有外部副作用取证」—— 没有。§8.3.6 第 4 点原先把本条写成「§7.3 已确认」，那是个错误的交叉引用（§7.3 只有 4 条，不含本条），已在本轮改正为指向本节。

**归属**：归 `models.local` 修复线，与 `models.local.start` / `models.local.stop`（`local_set_started`，`local_models.rs:1414`）同一条修复线一起改。

## 7. 最终对账

### 7.1 四条桶的分级合计（含 B 桶）

| 桶 | 范围 | 确认假成功 | 疑似 | 判非假成功 | skipped | 合计 |
|---|---|---:|---:|---:|---:|---:|
| A | 写后无回读命中 | 4 | 13 | 97 | 1 | 115 |
| B | 静态检出写后回读（本轮人工读完） | 0 | 0 | 24 | 0 | 24 |
| C | 未检出写 | 0 | 6 | 24 | 0 | 30 |
| D | Python 侧车 | 0 | 3 | 20 | 0 | 23 |
| **总计** | **A+B+C+D** | **4** | **22** | **165** | **1** | **192** |

### 7.2 用户要求的六项对账（已扩为含 B 桶的完整版）

| 项 | 数量 | 复算 |
|---|---:|---|
| 写类总数 | 192 | §1.1 动词表；= 115 + 24 + 30 + 23 |
| 静态筛出数（A+C+D） | 168 | 115 + 30 + 23 |
| B 桶补读数 | 24 | 静态「写后检出回读」，§6 逐条落判定 |
| 人工读过数 | 192 | 168 + 24，无未读项 |
| skipped | 1 | `queue.move`，不进判定分母 |
| 实判数 | 191 | 192 − 1 |
| 判非假成功数 | 165 | 97 + 24 + 24 + 20 |
| 疑似数 | 22 | 13 + 0 + 6 + 3 |
| 确认假成功数 | 4 | 3（本地模型）+ 1（`desktop.stop`）；B 桶 0 条 |

闭合校验：

- `115 + 24 + 30 + 23 = 192`（各桶之和 = 写类总数）
- `192 = 168 + 24`（写类 = 静态筛出 + B 桶）
- `4 + 22 + 165 + 1 = 192`（确认 + 疑似 + 判非 + skipped）
- `4 + 22 + 165 = 191`（实判分母）
- `191 + 1 = 192`（实判 + skipped；未读 0）

### 7.3 确认假成功 4 条（已逐条独立读源码核验）

| method | 位置 | 事实 | 证据 |
|---|---|---|---|
| `models.local.download` | core/src/gateway/local_models.rs:1104-1154 | 不发起下载，只把台账状态写回 `not_installed`，仍回 `ok:true` | 注释自认「当前实现不管理下载进程」；`action` 字段让人手动执行 `ollama pull` |
| `models.local.start` | core/src/gateway/local_models.rs:1414-1435 | 不启动进程，只写 `m.started = started` | 函数注释「记录运行标记，不管理真实进程」；`note` 自认「未执行进程启动、停止或健康检查」 |
| `models.local.stop` | core/src/gateway/local_models.rs:1414-1435 | 与 start 共用同一函数体，不停止进程 | `models.local.stop` 传 `started=false`，其余与 start 完全相同 |
| `desktop.stop` | core/src/gateway/desktop.rs:295-314 | `close_apps=true` 时回 `closed_apps:true`，但没有任何应用被关闭 | `stop_all` 调各驱动 `quit`；UIA 驱动 quit 只解绑窗口（uia_driver.rs:678-684），COM 驱动自述 best-effort no-op（com.rs:449-451） |

> `desktop.stop` 的判定边界：主效果（关掉自动化 kill-switch）是真实的，`closed_apps` 是入参 `close_apps` 的效果声明；该分支的「动作未执行却回 true」正是本报告口径里的写参数被丢弃后照样回 ok，因此计入确认。

### 7.4 只保留结论、本轮不动手的两条

| 观察 | 位置 | 事实 | 为什么既不判假成功、本轮也不动 |
|---|---|---|---|
| `sessions.list` 截断不报总数字段 | core/src/gateway/sessions.rs:119-289 | 响应只有 `sessions` / `keys` / `ok` / `degraded` / `error` 五个键；`:280` `items.truncate(limit)`（默认 50，上限 200）截断后不回传总数、`hasMore` 或游标 | 它没有声称「这就是全部」，缺的是分页元数据，不是「没做到却回 ok」。调用方无法区分「只有 50 条」与「900 条里的前 50 条」——这是披露缺口，记结论，按裁决不动 |
| `authenticodeSigned` 只看环境变量不验二进制 | scripts/package_channel.ps1:491-496 | `:496` `$codeSigned = -not [string]::IsNullOrWhiteSpace($certThumbprint)`，只判证书指纹变量/参数非空；全脚本无 `Get-AuthenticodeSignature` 一类实签校验，`:660` 与 `:744` 直接把它写进 `build-manifest.json` | 产物清单里的 `authenticodeSigned: true` 实际含义是「配置了证书指纹」而非「二进制已签名」，属产物元数据口径问题，不是 RPC 写路径。按裁决只保留结论，不动 |

## 8. 判据边界与第二判据（外部动作取证）

### 8.1 第一条判据证明了什么、没证明什么

1. 本判据的判定维度是「写后有没有回读或行数校验」，它证明的是**写入动作被确认**，不是**外部动作真的发生**。
2. 动作类方法的最终状态是外部副作用（进程在跑、端口在听、文件落盘、消息真的送达）。写点通常只是运行态登记或调度表更新；回读读得回记录，**不代表动作发生**。
3. 因此凡是 `run` / `start` / `launch` / `exec` / `download` / `stop` 这类以外部副作用为最终状态的方法，本判据只能给「写后无回读」这一层信号，**既不能证明也不能否证动作发生**。`models.local.start` 之所以仍被抓到，是代码注释与 `note` 字段自认没做，属文本证据，不是静态判据的功劳。

### 8.2 `cron.run` 双态：判据漏掉的已知案例

**HEAD 版本（`2101092`）是确认假成功**，原文（`git show HEAD:core/src/gateway/methods.rs`，第 2842-2872 行）：

```rust
        "cron.run" => {
            // 手动触发提醒：返回到期提醒（不改变 fired 状态，仅查询）
            let session = params
                .get("session")
                .and_then(Value::as_str)
                .unwrap_or("default");
            let owner = match cron_owner(params, session) {
                Ok(owner) => owner,
                Err((code, message)) => {
                    return json!({ "ok": false, "error": { "code": code, "message": message } })
                }
            };
            match crate::schedule::ScheduleStore::open_default() {
                Ok(mut store) => {
                    let due = store.due_scoped(session, owner.as_deref(), now_ms_i64());
                    let items: Vec<Value> = due
                        .iter()
                        .map(|r| {
                            json!({
                                "id": r.id, "session": r.session, "message": r.message,
                                "agentId": r.agent_id, "agent_id": r.agent_id
                            })
                        })
                        .collect();
                    json!({ "ok": true, "triggered": items })
                }
                Err(e) => {
                    json!({ "ok": false, "error": { "code": "cron.db_error", "message": e } })
                }
            }
        }
```

它忽略入参 `id`、不触发任何东西、`triggered` 是「此刻已到期」的列表；没有到期项时回 `ok:true, triggered: []`。这就是「最终状态没达到却报成功」。

**采集时刻的工作区（16:42）已被另一线改写**：`methods.rs:2984` 起改为 `publish_delivery(...)` 真投递，`runner.rs:105` 用 `append_message_with_client_id` 的返回值算 `persisted`，`114: Ok(_) => true,`，失败回 `cron.delivery_failed`。因此 §6 #23 按**工作区**判为判非；HEAD 版本仍是确认假成功，两者是同一方法的两个版本，不重复计数，也不把这条算进「已修」。

**判据为什么会漏**：

1. 它只问「写后有没有回读」，而 HEAD 版 `cron.run` 连写点都没有（纯查询），却被分进了 B 桶。原因是静态判据在同一个 dispatch 巨函数内做写点/读点匹配时发生了跨臂串扰：写点来自相邻臂，读点来自本臂。这是推断（本轮没有重跑脚本做单臂隔离实验），但结论可验证：`cron.run` 的旧函数体内不存在任何写调用。
2. 所以 **B 桶不保证「有写点」，也不保证回读同一实体**。B 桶是人工读队列，不是安全区。

**下一个用这套判据的人怎么补**（按顺序）：

1. 把写点匹配限定在「所选 dispatch 臂对应的那个函数体」内，禁止跨臂取值；`if method == "..."` 与 `matches!` 形态同样按臂切分。
2. 动作类方法强制走 §8.3 的第二判据，不再只看回读。
3. 对「成功后状态应改变」的方法，补一条 `ok:true` 时状态必须变化的断言（`cron.run` 的最小断言：调用后 `cron.runs` 应多一条 `runId`）。
4. 把「成功返回值不可为 Null」纳入判据（§9 的反向缺陷）。

### 8.3 第二判据：外部动作取证（可照跑）

#### 8.3.1 适用范围（末段动词判定）

```python
ACTION_VERBS = {"run","start","launch","exec","execute","download","upload","stop","kill",
                "spawn","deploy","install","serve","open","send","pair","attach","record","synccontent"}
def is_action_class(m):
    return m.split(".")[-1].rsplit("_", 1)[-1].lower() in ACTION_VERBS
```

本轮写类里命中动作类 14 条：`models.local.start`、`models.local.stop`、`models.local.download`、`desktop.stop`、`desktop.launch`、`plugins.mcp.start`、`cron.run`、`formation.run`、`update.syncContent`、`sandbox.terminal.spawn`、`sandbox.terminal.kill`、`terminal.backend.exec`、`collab.ssh.exec`、`poker.start`。

#### 8.3.2 静态形式：成功路径必须出现取证，或返回取证字段

复用 §1.2 的 `SrcFile` / `blank`，对动作类方法的 handler 函数体扫下面这张 token 表；一个都扫不到 → 直接进人工读，禁止判非。

```python
EVIDENCE_TOKENS = [
    "exit_code", "ExitCode", "status.success()", "try_wait", "wait_stopped",
    "tasklist", "Get-Process", "kill -0", "TcpStream", "connect(",
    "metadata(", "is_file(", ".len()", "/health", "publish_delivery",
    "spawn(", "spawn_with(", "tools/list", "settled",
]
def has_action_evidence(fn_body):
    return [t for t in EVIDENCE_TOKENS if t in fn_body]
```

注意：token 命中只是「有取证代码」的下限，不证明取证结果被用进成功判定；仍要读一眼 `ok` 是否由该取证决定（`models.local.start` 连 token 都没有，`formation.run` 则把 `settled && verdict=="pass"` 直接写进 `run_ok`）。

#### 8.3.3 运行时取证：每类动作验什么、命令是什么

逐段粘进 PowerShell 5.1（仓库默认 shell）。`$id` / `$path` / `$port` 由 RPC 回包或调用方给出；命令返回 `NOT_DONE` 即「没做到」，返回 `UNKNOWN` 即「无法判定」，不得计通过。

| 动作类别 | 最终状态 | 取证命令 | 通过判据 |
|---|---|---|---|
| 进程启动 | 目标进程在跑 | `$p = Get-Process -Id $id -ErrorAction SilentlyContinue; if ($null -eq $p) { "NOT_DONE" } else { "OK $($p.ProcessName) $($p.StartTime)" }` | 进程存在且 `StartTime` 不早于调用时刻 |
| 进程停止 | 目标进程不在 | `if (Get-Process -Id $id -ErrorAction SilentlyContinue) { "NOT_DONE" } else { "OK" }` | 连续两次采样（间隔 1s）均为空 |
| 命令执行 | 退出码 0 | `$p = Start-Process -FilePath $exe -ArgumentList $args -PassThru -Wait; $p.ExitCode` | `ExitCode -eq 0`，或 RPC 回包 `exitCode` 与调用方声明一致 |
| 服务监听 | 端口在听 | `Get-NetTCPConnection -LocalPort $port -State Listen -ErrorAction SilentlyContinue` | 至少一条 Listen；空即 `NOT_DONE` |
| TCP 可连 | 握手成功 | `$ok = Test-NetConnection 127.0.0.1 -Port $port -InformationLevel Quiet; if ($ok) { "OK" } else { "NOT_DONE" }` | `True` |
| HTTP 健康 | 200 且就绪 | `try { $r = Invoke-WebRequest "http://127.0.0.1:$port/health" -TimeoutSec 5 -UseBasicParsing; if ($r.StatusCode -eq 200) { "OK" } else { "NOT_DONE" } } catch { "UNKNOWN" }` | 状态 200；连接被拒算 `NOT_DONE`，超时算 `UNKNOWN` |
| 文件产物 | 文件存在且非空 | `$f = Get-Item -LiteralPath $path -ErrorAction SilentlyContinue; if ($f -and $f.Length -gt 0) { "OK $($f.Length)" } else { "NOT_DONE" }` | 存在、`Length -gt 0`；下载类再加 `Get-FileHash -Algorithm SHA256` 与清单比对 |
| 句柄 / 会话 | 句柄可复用 | `Get-Process -Id $pid`，再用后续 RPC（`desktop.windows` / `terminal.list`）按 handle 反查 | 二次查询能查到同一 handle |
| 数据库行 | 目标行存在 / 计数变化 | 优先用 RPC 回读（`cron.runs`、`sessions.history`）；确有 sqlite 直连需求时 `python -c "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute(sys.argv[2]).fetchone())" "$db" "select count(*) from reminders where id='x'"` | 行存在或计数按预期 +1；`changed()` 不作为唯一证据 |

动作与具体方法的对应（可直接照跑）：

| method | 取证对象 | 命令 / 断言 |
|---|---|---|
| `models.local.start` / `.stop` | `ollama` 进程 | `Get-Process ollama -ErrorAction SilentlyContinue`；无 ollama 时 `ollama ps` 输出含目标 tag |
| `models.local.download` | 权重文件 | `Get-ChildItem "$env:USERPROFILE\.ollama\models" -Recurse -File` 的 `Length` 汇总，或 `ollama list` 含 tag |
| `plugins.mcp.start` | 子进程 + 工具清单 | RPC 回包 `tools` 非空；`Get-CimInstance Win32_Process -Filter "Name='node.exe'"` 能对上回包 pid |
| `cron.run` | 投递落库 | 调用后 `cron.runs` 多一条同一 `runId`；`persisted=true` |
| `formation.run` | 执行报告 | `verdict.code == "pass"` 且 `settled == true`；不通过时 `ok` 必须为 false |
| `update.syncContent` | 每个写入路径 | 对 `added` / `changed` 每项 `Get-Item -LiteralPath $p`，`Length` 与清单 `size` 一致，`Get-FileHash` 与清单 `sha256` 一致 |
| `desktop.stop` | 被控应用进程 | 按 `close_apps=true` 时回包里的 pid 逐个 `Get-Process -Id $pid`，任一存活即 `closed_apps` 为假 |
| `desktop.launch` | 启动的应用 | `desktop.attach` 按窗口标题命中 + `desktop.a11y` 能读到节点 |
| `sandbox.terminal.spawn` / `.kill` | 会话 pid | `Get-Process -Id $pid`；kill 后为空 |
| `terminal.backend.exec` | 退出码 | RPC 回包 `exitCode` 与 `Start-Process -Wait` 的 `ExitCode` 一致 |
| `collab.ssh.exec` | 远端退出码 | 回包 `exitCode` 由 `status.success()` 决定；非 0 不得回 ok |
| `poker.start` | 牌局状态 | 见 §9：成功态不得为 Null |

#### 8.3.4 失败时算「没做到」还是「无法判定」

| 观察 | 归类 | 对 RPC 已回 `ok:true` 的处置 |
|---|---|---|
| 进程不在、端口不监听、文件不存在、0 字节、`ExitCode -ne 0`、目标行不存在 | **没做到** | 确认假成功 |
| 连接被拒（目标明确不提供服务） | **没做到** | 确认假成功 |
| 超时但进程仍在启动窗口内（启动类，窗口由调用方声明） | **无法判定** | 记为未验证，不得计通过；重试一次仍超时则按没做到 |
| 权限拒绝、命令不存在、接口不提供二次查询 | **无法判定** | 记为未验证，不得计通过 |
| 幂等语义下目标本就不存在（停止一个没在跑的东西，且请求允许） | **判非假成功** | 不算缺陷，与 §0 幂等规则一致 |
| 取证通过 | **判非假成功** | 动作真实发生 |

`无法判定` 与 `[SKIP]` 同义：既不算通过，也不算确认缺陷，必须单列，不能混进判非的分母里当安全。

#### 8.3.5 本轮按此表核对 14 条动作类的现状（下表 13 行，`sandbox.terminal.spawn` 与 `.kill` 合并一行）

| method | 代码层取证 | 结论 |
|---|---|---|
| `models.local.download` | 无（不发起下载，只写 `not_installed`） | 确认假成功（§7.3） |
| `models.local.start` | 无（只写 `m.started`） | 确认假成功（§7.3） |
| `models.local.stop` | 无（与 start 同体） | 确认假成功（§7.3） |
| `desktop.stop` | 无（`quit` 解绑 / no-op） | 确认假成功（§7.3） |
| `plugins.mcp.start` | 有：`spawn()` + initialize 往返 + `tools/list` + 句柄入表 | 判非（§6 #18） |
| `cron.run` | 工作区有：`publish_delivery` 的 bool 决定 ok；HEAD 无 | 判非（工作区）；HEAD 确认假成功（§8.2） |
| `formation.run` | 有：`report.settled && verdict=="pass"` | 判非（§6 #20） |
| `update.syncContent` | 部分：写失败有 Err 与回滚，成功路径缺产物 stat | 判非（§6 #24）；建议补 stat，属加强项不改判 |
| `sandbox.terminal.spawn` / `.kill` | 有：终止确认走 `wait_stopped`（`core/src/terminal/pty.rs:404-417`） | 判非（C 桶） |
| `terminal.backend.exec` | 有：真执行并回 `103: "exitCode": res.exit_code,`；但 `ok:true` 不随退出码变化 | 判非（C 桶）；`ok` 语义是「已执行」，成败看 `exitCode`，前端只看 `ok` 会误判 |
| `collab.ssh.exec` | 有：`status.success()` 决定成败 | 判非（C 桶） |
| `desktop.launch` | 有（弱）：`driver.launch(args)?` 的 Err 传播（找不到窗口即失败），句柄入表 | 判非（A 桶）；未在成功路径内复查进程，建议按 8.3.3 补一次 `Get-Process` |
| `poker.start` | 无，且成功态返回 Null | 见 §9（反向缺陷，不计入假成功） |

#### 8.3.6 已落地（2026-11-10）：脚本、注册，以及「它会红」的证据

**1. 脚本**：`scripts/check-action-evidence.py`（新增，已 `git add` 进索引，未提交）。实现 8.3.1 动词表、8.3.2 静态 token 表、8.3.3 九类采样、8.3.4 判定规则：

- 扫描面取 `core/src/gateway/protocol.rs` 的 `SUPPORTED_METHODS`（单一真源），按末段动词筛动作类；`update.syncContent` 这类 camelCase 走 lower() 后的 `synccontent`。
- 绑定解析覆盖三种 dispatch 形态：`"m" => handler(...)`、`if method == "m" {`、`if matches!(method, "a" | "b") {`；handler 体在**保留字符串字面量、去掉注释**的正文里扫 token（`tools/list`、`/health` 这类 token 必须留在字面量里才扫得到）。
- 薄封装要跟进去（最多 2 层），否则 `collab.ssh.exec` 这种「本体没有 token、取证在 `exec_ssh_entry` 里」的会被误判红。
- 绑定既认路径调用 `a::b(...)`，也认**直接调用** `<fn>(...)`：直接调用只在「名字全仓唯一」或「dispatch 文件内有定义」时才绑（同名 `start` / `stop` 几十处，猜错就是把无关函数体的 token 当取证）。排除 `接收者.方法(...)` 形态 —— 那是方法调用，不是 handler。
- 扫 token 前先把 `tokio::spawn(...)` / `thread::spawn(...)` 的参数体抹空：派发出去的工作在 RPC 返回之后才跑，把它算成「成功路径的取证」会造出假绿（§8.4 B-2 记录了这条假绿从产生到被拦下的全过程）。
- token 表按动词分组：进程类动作（`start` / `stop` / `launch` / `kill` / `spawn` / `open` / `attach` / `serve` / `pair`）**只认进程侧证据**，文件类动作（`download` / `upload` / `synccontent` / `record` / `export`）认产物侧证据。这条是自检逼出来的：用一张全局 token 表时 `models.local.start` 会借 `is_file(` 被判绿，那就是把「文件存在」当成「进程起来了」。
- 退出码：`0` 全部有取证 / `1` 至少一条零取证 / `2` 无法判定。`2` 与 `[SKIP]` 同义，绝不冒充通过。
- `--probe` 落地 8.3.3 的九类采样（进程存活 / 进程已停 / 退出码 / 端口监听 / TCP 可连 / HTTP 健康 / 文件产物 / 句柄二次查询 / 数据库行），输出 `OK` / `NOT_DONE` / `UNKNOWN` 与 0 / 1 / 2 退出码；**超时、权限拒绝、命令不存在、无二次查询接口一律 UNKNOWN**。它需要真实进程与端口，因此只用于人工复核，不进 `verify.sh`（8.3.3 第 4 点：硬接进 CI 就是假绿）。

**2. 注册**：`scripts/gate-guard-manifest.json` 增加第 7 条具名守卫（`check-action-evidence.py` / dispatch `check_action_evidence` / owner `rpc-write-path`）；`scripts/verify.sh` 在 `--governance` / `--fast` / `--core` / `--all` 四档同时挂 `check_action_evidence`，且先跑 `--self-test`，自检不过直接判红（判据坏了不能静默）。`scripts/check-gate-coverage.py` 实测：47 个 checkers、具名守卫 14/14 可达、exit 0。

**3. 先证明它会红（自检 17 条，exit 0）**：

| 夹具 | 期望 | 实测 |
|---|---|---|
| `models.local.start` 原始实现（只写 `m.started` + 落盘 + 回 `ok:true`，抄自 `local_models.rs:1414-1435`） | 判红 | exit 1 |
| 同一方法换成真进程启停取证（`spawn()` + `try_wait()` + `status.success()`） | 判绿 | exit 0 |
| 从正例里摘掉三个 token（`spawn()`→`start_nothing()`、`try_wait()`→`no_wait()`、`.success()`→`.is_ok()`） | 由绿翻红 | exit 1 |
| handler 定位不到（`local_models::nowhere_to_be_found`） | 无法判定 | exit 2 |
| 直接调用形态（`return local_set_started(ctx, &params)`，名字全仓唯一） | 可绑定并判绿 | exit 0 |
| 同名多定义、且 dispatch 文件外也有定义 | 拒绝猜，退回扫臂本身 → 判红 | exit 1 |
| 取证只出现在 `tokio::spawn(...)` 的参数体里 | 判红（派发出去的工作不算成功路径） | exit 1 |
| `SUPPORTED_METHODS` 为空 | 无法判定 | exit 2 |
| 只剩只读方法（`models.local.list`） | 无法判定 | exit 2 |
| 产物取证：非空 / 0 字节 / 不存在 | `OK` / `NOT_DONE` / `NOT_DONE` | 0 / 1 / 1 |
| 句柄取证：不给二次查询命令 | 无法判定 | exit 2 |

结论：判据不是「文件存在」，而是喂进原始实现必须红、喂进真取证必须绿、把取证摘掉必须由绿翻回红。绑定规则放宽的三条（直接调用 / 同名拒绝猜 / spawn 参数体）也各自有夹具 —— 放宽判据本身同样要被判据管住。

**4. 真实仓库实测（2026-11-10，本轮采集）**：`SUPPORTED_METHODS` 字面量 **529** 条（HEAD 522 + 7 条未提交新增；§1.1 的 526 是同一棵树上 16:36 的读数 = HEAD 522 + 4 条，逐刻对照见 §1.1 采集时刻表。§2 的 192 分母按 529 重算仍是 192），其中动作类 **33** 条：`evidence=13` / `no_evidence=18` / `unknown=2`，`RESULT FAIL`、exit 1。

零取证的 18 条（**红 = 必须人工读，不是自动判非**，见 8.3.2）：`skills.install`、`plans.run`、`plans.parallel.run`、`workspaces.open`、`desktop.launch`、`desktop.attach`、`desktop.stop`、`memory.import.start`、`browser.open`、`models.local.start`、`models.local.stop`、`models.local.ollama.deploy`、`plugins.mcp.start`、`plugins.mcp.stop`、`queue.start`、`poker.start`、`market.install`、`sandbox.terminal.kill`。

这两类红要分开看，不能混成一句话：

- **已被本报告确认为真缺陷的**：`models.local.start` / `models.local.stop`（§7.3）、`desktop.stop`（§7.3）、`poker.start`（§9 反向缺陷）、`models.local.ollama.deploy`（§6.2 —— 它在 §3 第 67 行按 A 桶判据判的是判非假成功，本节说的是另一条轴：动作类 RPC 的写后取证缺口；两条判定不冲突，理由写在 §6.2 末段）。
- **判据够得着、但写后没有回读的**：`skills.install`。写点与读点逐行对过，结论是**确认无回读**（不是疑似）：

| 环节 | 位置 | 做了什么 |
|---|---|---|
| 写点 | `core/src/skills/loader.rs:935` | `std::fs::write(&dest, content)?`，`dest = skills_dir.join("{name}.yaml")`（`:934`） |
| 之后怎么用 | `loader.rs:940-953` | 用**同一个** `dest` 直接构造 `Skill { source: Local { path: dest } }`（`:949`），没有再碰磁盘 |
| 返回值 | `gateway/skills.rs:527-534` | 拿到 `Ok(skill)` 就回 `success: true` |
| 回读 | 无 | 全程没有 `is_file` / `metadata` / `.len()` / 重新读盘；`SKILL_SCANNER.scan(content)`（`:919`）扫的是**内存里的 content**，不是落盘文件 |

  登记为待修（`missing-readback`，归 skills 模块修复线，本轮不动 `skills.rs` / `loader.rs`）。**最小修法**：写完 `std::fs::metadata(&dest)`（或 `fs::read`）校验 `len() == content.len()` 且非零，不符就 `bail`。现状是「写失败」靠 `?` 传播、「写成功但没落全」没有任何兜底，而返回的 `Skill` 已经把 `dest` 当成既成事实。
- **静态扫描判红但人工读过有取证的**（4 条）：`plugins.mcp.start` / `plugins.mcp.stop`（取证在 `mcp_launch.rs:182-271`，但 handler 名 `start` / `stop` 在全仓同名，脚本拒绝猜）、`sandbox.terminal.kill`（`wait_stopped` 在 `pty.rs:404-417`，要经 `TerminalSession::kill` → `pty.kill()` 三层，且是方法调用，不是路径调用）、`desktop.launch`（§8.3.5 记的弱取证 `driver.launch(args)?` 的 Err 传播）。这是静态下限的已知代价：**宁可多要人读一次，也不把「没读到」洗成「没问题」**。逐条尺子短在哪见 §8.4 B-3 / B-4。
- **口径噪音**：`plans.run` 的最终状态是计划存储里的状态迁移，不是外部进程/端口/产物，`run` 在 8.3.1 的动词表里但不在 8.3.3 的动作分类里，按第一条判据已改判判非（§6.1）。`plans.parallel.run` 同族，但它多一层问题：真让它转绿的 token 是 `tokio::spawn` 背景体里的 `.len()`，属假绿（§8.4 B-2），现记「既有问题」，不再记「静态不足」。

无法判定的 2 条：`skills.deps.install`、`meta.run` —— `methods.rs` 里没有它们的 Rust dispatch 绑定（走 Python 侧车），记「无法判定」，不计通过也不计缺陷。

**5. 闸门后果**：`bash scripts/verify.sh --governance` 现为 `PASS=7 FAILED=1`，唯一红的就是本守卫（`rc=1`）；`--all` 同理。这是真实红，不是基线调整：`models.local.start` 还在「只写标记就回 ok」，守卫就不该绿。放开它的唯一途径是让 handler 拿到真进程证据，不是给守卫加 skip。

**6. 计数同步（55 → 56）**：`--all` 多挂一项，`python scripts/check-readme-claims.py` 实测 **56**；`scripts/gate-facts.json` 的 `value` 与 `history` 同改，六处文档断言（`README.md`、`README.zh-Hans.md`、`AGENTS.md`、`docs/agents/02-build-and-test.md`、`docs/agents/08-kickoff-contract.md`、`docs/agents/skills/marguerite-kickoff-contract/SKILL.md`）一起改到 56，`python scripts/check-gate-facts.py` exit 0。同时修掉一处夹具缺陷：`check-gate-facts.py --self-test` 原先把对齐夹具的数字**写死 55**，脚本一加检查「对齐」用例就假红；现改为从 `verify.sh` 自身重算（`n = len(load_dispatch_names())`），漂移用例用 `n + 1`。

**7. 黑盒复验形态不变**：`methods.rs:3985` 已是 `dispatch_sync(&c, "cron.run", &json!({ "id": reminder.id })).expect("cron.run");`，再查 `cron.runs` 断言新增 `runId`；动作类各自照此写一条。

#### 8.3.7 已知红台账：红不消失，但要能分清老账与今天新破的

> 天天 18 条红，结果是所有红一起被无视。台账只做归类，不做豁免。

**载体**：`scripts/action-evidence-known-reds.json`（`version` / `entries[]`，每条 `method` / `verb` / `handler` / `where` / `attribution` / `owner` / `why`）。`attribution` 四值：`true-defect`（真缺陷，已定罪假成功）/ `missing-readback`（确认写后无回读，待修；未定罪假成功）/ `static-gap`（静态不足，门禁自己够不着）/ `pre-existing`（既有问题，口径已说明、本轮不处理）。缺省路径是 `<root>/scripts/action-evidence-known-reds.json`，可用 `--known-reds FILE` 覆盖（自检与演示靠它，不碰仓库台账）。

**三条语义（每条都有夹具，见下）**

1. **不算 PASS、不改 exit**：台账命中的红照样计入 `no_evidence`，`RESULT FAIL reason=no_evidence`、exit 1 不变。台账不是 `skip`，也不是基线。
2. **新红置顶**：不在台账里的红单独打 `[NEW-RED]`，且整块打印在所有逐条明细之前（`[PINNED]` 段）。
3. **修好自己消失**：台账里已经不再红的条目不再出现在 `[KNOWN-RED]` 里，改以 `[FIXED]` 报出并要求人工删除 —— 不删就一直报，无法退化成永久豁免。

**实际输出形态**

```
[PINNED] 本次没有新破的红（scripts/action-evidence-known-reds.json 覆盖全部 18 条）
[KNOWN-RED] 已在台账、本次仍红 18 条（不算 PASS，exit 1 不变）
  [KNOWN-RED] models.local.start 真缺陷，待 models.local 修复线 — 只写 m.started 与落盘，不启动任何进程却回 ok:true（§7.3）
  ...
[FIXED] 台账里已不再红的条目 0 条（必须从 scripts/action-evidence-known-reds.json 删除）
```

**归因分布（18 条，2026-11-10 17:35:32 重新判定、`skills.install` 于 17:42:56 逐行定死后）**：真缺陷 **5**（`models.local.start`、`models.local.stop`、`models.local.ollama.deploy`、`desktop.stop`、`poker.start`）/ 确认缺回读待修 **1**（`skills.install`）/ 静态不足 **4**（`plugins.mcp.start`、`plugins.mcp.stop`、`sandbox.terminal.kill`、`desktop.launch`）/ 既有问题 **8**（`plans.run`、`plans.parallel.run`、`workspaces.open`、`desktop.attach`、`memory.import.start`、`browser.open`、`queue.start`、`market.install`）。

> 与上一版的差别只有两条，原因都在判据侧，不在产品侧：`skills.install` 与 `plans.parallel.run` 原先记「静态不足」，因为绑定正则只认 `a::b(...)` 路径调用、把「直接调用」的臂当成内联体。绑定扩到直接调用形态后（§8.4 B-1）两者 handler 都能解析，于是重新判定：`skills.install` 逐行核过写点与读点，**确认无回读**，记「待修」并给最小修法（§8.3.6）；`plans.parallel.run` 判「既有问题」并把假绿来源记进 §8.4 B-2（让它转绿的 token 在 `tokio::spawn` 的背景体里）。**「静态不足」只留下 4 条真的够不着的**，不再拿这四个字兜住可修的部分。

**自检从 10 条加到 17 条**（`python scripts/check-action-evidence.py --self-test` → `SELFTEST PASS cases=17 mismatched=0`）。14 条那版专打台账（空台账 + 红 → `[NEW-RED]` 且 exit 1；台账命中 → 只有 `[KNOWN-RED]`、不出现 `[NEW-RED]`、exit 1 不变；台账命中但方法已修好 → `[FIXED]` 且 exit 0；台账 JSON 读不懂 → exit 2，台账坏了就是判据坏了）；本轮新增 3 条专打绑定放宽本身：直接调用（唯一名）必须能绑上并判绿、同名多定义必须拒绝猜并判红、取证只在 `tokio::spawn` 参数体里必须判红。

**在真实树上验证「它咬得住」（不是只在夹具里）**：用一份演示台账（从仓库台账里摘掉 `models.local.start`、塞入一条不存在的方法 `models.local.ghost`）跑 `--known-reds`，实测同时出现 `[NEW-RED] models.local.start` 与 `[FIXED] models.local.ghost`，`SUMMARY` 的 `known_red=17 new_red=1 fixed=1`，exit 1。演示台账写在临时目录，仓库台账未被改动。

**当前真实运行**：`known_red=18 new_red=0 fixed=0`，exit 1 —— 即台账与现场完全一致，没有漏记也没有过期条目。

### 8.4 门禁自己的盲区（与产品缺陷分账）

> 这一节只讲**尺子**，不讲产品。§8.3.7 的 18 条红并不都是产品问题：真正要在产品侧动手的只有 6 条。
> 把「尺子短」写成「产品好」是洗白，把「18 条」整体当成待修清单是虚报 —— 两种读法都要拦住。

**分账表（18 = 6 + 4 + 8）**

| 该谁动手 | 条数 | 方法 |
|---|---:|---|
| 产品侧 | **6** | 真缺陷 5：`models.local.start`、`models.local.stop`、`models.local.ollama.deploy`、`desktop.stop`、`poker.start`；确认缺回读 1（待修）：`skills.install`（落盘后无回读，§8.3.6） |
| 先人读再定 | **4** | `workspaces.open`（写 `workspaces.json` 后从内存 entry 回 view）、`market.install`（`prepare_install` → `commit_with_global` 链静态没命中 token）、`desktop.attach`（句柄入表后没有二次查询接口）、`desktop.launch`（只有 `driver.launch(args)?` 的 Err 传播，建议补进程侧查询，**不列为缺陷**） |
| 不需要动产品 | **8** | `plugins.mcp.start` / `plugins.mcp.stop`（`mcp_launch.rs:182-271` 有 spawn + `tools/list`）、`sandbox.terminal.kill`（`pty.rs:404-417` 有 `wait_stopped`）、`plans.run` / `plans.parallel.run`（计划存储口径，§6.1）、`browser.open`（JS `evaluate` 回读）、`queue.start`（明确回 `ok:false` + `QUEUE_NO_EXECUTOR`）、`memory.import.start`（只写进程内 job 台账） |

**规矩（B 组的总纲，从 B-2 那次假绿里来，以后反复用）**

> **回读必须是本次调用路径上同步发生的；异步派发体（`tokio::spawn` / `thread::spawn` / `spawn_blocking`）里的证据不算本次调用的证据。**

- 为什么：调用方拿到 `ok` / `accepted` 的那一刻，派发出去的代码可能还没开始跑、可能失败、可能永远不会跑。把它的 token 计进成功路径，就是在给「派发出去就返回」的架构发免死金牌 —— 而这恰好是本门禁要抓的形态。
- 落到门禁：`strip_detached()` 按括号配对把 `tokio::spawn(...)` / `thread::spawn(...)` / `spawn_blocking(...)` 的参数体抹空，之后才扫 token（脚本里 `strip_detached` 的 docstring 写了同一句话与代价）。
- 抹空后哪条退回红：`plans.parallel.run`。它臂里只有 `tokio::spawn(run_plan_steps_parallel(...))`，`:2087` 的 `steps.len()` 在派发体里，不能算回读；成功路径上只剩计划存储快照读，不在 token 表内（B-5），于是 `evidence` 从 14 退回 13、`known_red` 从 17 退回 18 —— **这条退回红就是规矩生效的证据**（见下方重跑记录第二行 → 第三行）。
- 覆盖不到的：`futures::future::lazy` 一类惰性包装，以及「存进结构体、别处再跑」的任务，需 AST / 类型信息（B-2 / B-4）。宁可留盲区，也不把「另起一个任务」当成「这次调用验证过」。

**盲区清单（每条：尺子短在哪 / 影响到哪几条 / 能不能补 / 补的代价）**

| 编号 | 尺子短在哪 | 影响到哪几条 | 能不能补 | 补的代价 |
|---|---|---|---|---|
| B-1 | 绑定只认路径调用 `a::b(...)`，不认 `<fn>(...)` 直接调用，于是臂被当成内联体、只扫了臂本身 | `skills.install`、`plans.parallel.run` | **已补**：`BARE_HANDLER_RE`（排除 `接收者.` 前缀）+ 两条准入（名字全仓唯一 / dispatch 文件内有定义），同名歧义仍拒绝猜 | 已完成；代价是残留歧义交给人工读，不引入猜测 |
| B-2 | token 扫描把 `tokio::spawn` / `thread::spawn` 的**参数体**当成成功路径 —— 派发出去的工作在 RPC 返回之后才跑 | `plans.parallel.run`（扩正则后一度假绿：`evidence` 13 → 14，`known_red` 18 → 17），同一形态的 fire-and-forget 动作理论上也可能命中（本轮只实测到这一条） | **已补**：`strip_detached()` 按括号配对抹空参数体（含 `tokio::task::spawn_blocking`） | 已完成；仍不是 AST，`futures::future::lazy` 一类惰性包装覆盖不到 |
| B-3 | 同名 handler 无法唯一定位（`start` / `stop` 全仓几十处），脚本按「拒绝猜」处理，臂内无 token 就判红 | `plugins.mcp.start`、`plugins.mcp.stop` | 正则补不了，**需 AST 或 `use` 语句解析**才能判 | 引入 `syn` 或 rust-analyzer 级解析：依赖、构建时间、解析失败回退路径都要重做；对一个「只做下限」的门禁是数量级成本，换来的只是 2 条已人工确认有取证的红变绿 |
| B-4 | 方法调用不跟进（`session.kill()`、`self.install_yaml(...)`），只跟进带 `::` 的路径调用；token 在接收者类型的方法里 | `sandbox.terminal.kill`（真取证在 `pty.rs:404-417`）、`skills.install`（真实链是 `download_and_register` → `install_yaml`）、`browser.open`（`evaluate` 是方法调用） | 只加深度无效（不是深度问题），**需类型解析 / AST** | 同 B-3；另需接收者类型推断，正则做不到 |
| B-5 | token 表不含「内存态 / 计划存储回读」（`plans_checklist` 读回 run 快照、写 `workspaces.json` 后回 view） | `plans.run`、`plans.parallel.run`、`workspaces.open` | **明确不补**：加 token 就是放宽判据 —— 那是自己给自己发免死金牌 | 零成本也不做；维持人工判 + 台账记 `pre-existing` |
| B-6 | Python 侧车方法在 `methods.rs` 里没有 Rust dispatch 绑定 | `skills.deps.install`、`meta.run`（记 `UNKNOWN`，不在 18 条内） | 可另写 Python 侧静态扫描 | 独立一套判据与自检（pyengine 无 `SUPPORTED_METHODS` 式单一真源），成本与 Rust 侧相当 |

**这一节不做的事**：不把盲区当豁免。被盲区覆盖的 12 条红（18 − 6 条产品侧）继续照常红、照常计入 `no_evidence`、照常 exit 1；它们的「不需要动产品」结论来自人工读数（逐条写进台账 `why`），不是从「尺子看不见」推出来的。反过来，B-1 / B-2 已经补掉的盲区不再留在「静态不足」口径下 —— 补完之后判出来的结论（`skills.install` 确认缺回读待修、`plans.parallel.run` 既有问题）按新结论记账。

**重跑记录（改判据 → 全量重跑 → 逐条核对）**

| 阶段 | 动作类 | `evidence` | `no_evidence` | `unknown` | `known_red` / `new_red` / `fixed` |
|---|---:|---:|---:|---:|---|
| 改前（本轮起点） | 33 | 13 | 18 | 2 | 18 / 0 / 0 |
| 只接线 `unique`（B-1 第一版） | 33 | 14 | 17 | 2 | **17 / 0 / 1** |
| 加 `strip_detached`（B-2）后 | 33 | 13 | 18 | 2 | 18 / 0 / 0 |

- 中间那一行是**必须记录的假绿**：`plans.parallel.run` 转绿，`[FIXED]` 报出 1 条。逐条核对后确认命中的 `.len()` 在 `run_plan_steps_parallel`（`runner.rs:2027` 的函数体，`:2087` 的 `steps.len()`），而它是被 `tokio::spawn` 派发出去的背景体 —— RPC 早已回 `accepted:true`，这段代码跑不跑、跑成什么样都不在本次调用里验证。判为假绿，不采信，并据此补 B-2。
- `token 表未动一行`：`EVIDENCE_TOKENS` / `PROCESS_TOKENS` / `FILE_TOKENS` / `EXEC_TOKENS` 与本轮起点逐字相同。**没有任何一条红是靠放宽 token 转绿的**；变化全部来自绑定与路径可达性，且可复核（`git diff scripts/check-action-evidence.py` 里没有 token 列表的改动）。
- 两组 `13 / 18` 数字相同，但**绑定结果不同**：`skills.install` 的 handler 从 `<inline>` 变 `skills_install`（`methods.rs:3838` → `skills.rs:512`），`plans.parallel.run` 从 `<inline>` 变 `plans_parallel_run_dispatch`（`methods.rs:1674`）。数字相同不代表什么都没变 —— 归因从「静态不足 6」变成「确认缺回读 1 + 静态不足 4 + 既有问题 8」就是这次重跑的产物。

## 9. 反向缺陷：`poker.start` / `poker.action` 成功态返回 Null，被 dispatch 当「未实现」

这是假失败的镜像：状态已经变了，客户端却收到「未实现」。不属于「假成功」（不是状态没达到），但同属「返回值与实际不符」，且会诱发重试，后果比假成功更吵。

**链条（逐环逐字）**：

1. `core/src/gateway/native.rs:66-73`（`poker_start`，`ok_or_err` 在 `:72`）：

```rust
pub(crate) fn poker_start(params: &Value) -> Value {
    let room_id = param_str(params, "roomId", "room_id", "");
    let mut hub = match crate::poker::global_hub().lock() {
        Ok(h) => h,
        Err(_) => return json!({ "ok": false, "error": "大厅锁获取失败" }),
    };
    ok_or_err(hub.start_room(room_id))
}
```

2. `core/src/poker.rs:911`：`pub fn start_room(&mut self, room_id: &str) -> Result<(), String> {` —— 成功值是 `()`。
3. `core/src/gateway/_helpers.rs:13-17`：`ok_or_err` 走 `:15: Ok(v) => serde_json::to_value(v)...`，`()` 序列化为 `Value::Null`。
4. `core/src/gateway/methods.rs:1374-1377`（异步路径）：

```rust
    let res = dispatch_rust(ctx, method, &params);
    if !res.is_null() {
        return Ok(res);
    }
```

5. `core/src/gateway/methods.rs:1383`：Null 落入「Rust 未实现」分支 → 先尝试 Python 侧车代打（`:1385-1393` 的第二段 `dispatch_rust` + `py_call_timeout`）；无侧车则 `:1383` / `:1393` 的 `return Err(py_unavailable(method));`。
6. `core/src/gateway/methods.rs:3819` 与 `:3831`（同步路径）：`if v.is_null() { ... Err(RpcError::not_implemented(method)) }`。
7. dispatch 入口：`core/src/gateway/methods.rs:3388` `"poker.start" => native::poker_start(params),`；`:3389` `"poker.action" => native::poker_do_action(params),`。

**`poker.action` 同一条链（同一修法，别只改 start）**：

| 环节 | 位置 | 事实 |
|---|---|---|
| dispatch | `methods.rs:3389` | `"poker.action" => native::poker_do_action(params),` |
| handler | `native.rs:76-95`（`ok_or_err` 在 `:94`） | `ok_or_err(hub.act(room_id, seat, kind, amount))` |
| 库方法 | `poker.rs:918` | `pub fn act(...) -> Result<(), String>` —— 成功值是 `()` |
| 序列化 | `_helpers.rs:13-17` | `to_value(())` → `Value::Null` |
| 判 null | `methods.rs:1375-1376` | `if !res.is_null() { return Ok(res); }` —— Null 不进 return |
| 兜底 | `methods.rs:1383` / `:1393` / `:3819` / `:3831` | `py_unavailable(method)` 或 `RpcError::not_implemented(method)` |

**影响面**：`poker.start`（`start_room` 返回 `Result<(), String>`）与 `poker.action`（`act` 返回 `Result<(), String>`）两条。上一轮把 `poker.join` 一并列进这条缺陷，本轮读签名后**纠正**：`poker.rs:894 join_room` 返回 `Result<Seat, String>`，成功态序列化为座位号，不受影响。

**为什么算缺陷而不是风格问题**：牌局已在 hub 里开好（`start_room` 无 `?` 失败即写内存态），客户端收到 `not_implemented` / `PY_UNAVAILABLE`，按常规重试策略会再调一次 → 重复开局；同时前端会把「牌局已开」显示成「功能不可用」。

**修法（本轮不实施）**：`ok_or_err` 不能把 `()` 直传。局部改法是 `poker_start` / `poker_action` 成功态显式返回 `json!({ "ok": true })`；全局改法是让 dispatch 区分「未实现」与「成功但无载荷」（例如让 handler 返回 `Option<Value>`）。建议局部改 + 一条会红的回归：`dispatch_sync(&c, "poker.start", &json!({ "roomId": "r1" }))` 必须是对象且含 `ok`，不得为 `Value::Null`。补判据时把「成功返回值不可为 Null」列为第 7 条（§8.2 第 4 点）。

**归属**：这一节只写定位，不动代码。`poker.start` / `poker.action` 已并入正在跑的 `models.local` / `desktop.stop` 同一条修复线，修法与上面第 2、3、4、5、6 环一一对应；`native.rs:72` 与 `native.rs:94` 两处 `ok_or_err(...)` 就是该线的落点。

## 10. 与上一轮 7 条的冲突检查

- 已知 7 条假成功中，`cron.run` 在 HEAD 上是确认假成功，本轮静态判据把它分进 B 桶；工作区版本已被另一线改写为真投递。两种情况都在 §8.2 写明，不构成结论冲突，也不重复计数。
- `queue.move` 在 A 桶内，但已有别处修复，按要求跳过，不进入判定分母（§7.1 单列 skipped）。
- 本轮新增 4 条确认假成功（§7.3），其中 3 条本地模型此前只被记录为「体内有 `.save()`」，本轮补齐了成功路径原文与事实证据；`desktop.stop` 为本轮新发现，与上一轮 7 条无重叠。
- B 桶 24 条本轮全部读完，确认 0 条新增；`poker.start` 的反向缺陷单列 §9，不并入假成功计数。
- 其余不在本轮清单内的已知项，按「已确认」保留，不重复审计。
- **`plans.*` 4 条改判**（§6.1）：由疑似转判非，A 桶疑似 17 → 13、判非 93 → 97，总数 26 → 22 / 161 → 165，192 与五条闭合校验同步改到仍然闭合。改判只依据「响应是否经 `run_view` 拼装」，不涉及任何新证据；原判疑似的理由（异步投递）与 B 桶 4 条判非的理由同性质。
- **§8.3 第二判据落地**（§8.3.6）改变的是「未来新代码能不能悄悄回填」，不改变本轮任何一条判定：新门禁对 18 条零取证方法报红，其中 5 条是本报告已确认的真缺陷（`models.local.start` / `models.local.stop` / `models.local.ollama.deploy` / `desktop.stop` / `poker.start`），其余 13 条是「必须人工读」，没有一条被转成判非，也没有一条被算进确认假成功。
- **`sessions.list` 截断不报总数字段**、**`authenticodeSigned` 只看环境变量不验二进制**：按裁决只保留结论（§7.4），本轮不动。
- **`poker.start` / `poker.action`**：按裁决不在本轮修，只在 §9 写实定位（文件、行号、`ok_or_err(...)` → dispatch 判 null 的完整链条），供 `models.local` / `desktop.stop` 那条修复线直接照改。
- **已知红台账**（§8.3.7）：新增 `scripts/action-evidence-known-reds.json`，18 条红逐条记归因与负责线；台账命中的红照旧 `no_evidence`、exit 1 不变，不在台账里的红以 `[NEW-RED]` 置顶，已修好的以 `[FIXED]` 要求删除。台账是归类，不是豁免 —— 不改动任何既有判定，也不改变 `--all` 仍然红的事实。
- **`SUPPORTED_METHODS` 的数字**（§1.1）：HEAD 是 522，工作区是 529（7 条未提交新增、0 条删除），16:36 读到的 526 是当时的 4 条未提交新增。两套口径并列写在 §1.1（含「下次读数先看哪个」），每一档都带采集时刻；分母 192 按 529 重算仍是 192，因此本轮 A+B+C+D 的闭合不受协议扩容影响。
- **判据扩宽与重跑**（§8.4）：绑定扩到「直接调用」形态、并把 `tokio::spawn` 参数体从成功路径里排除。三个数（动作类 33 / `evidence` 13 / `no_evidence` 18）与 `known_red 18 / new_red 0 / fixed 0` 与扩宽前相同，但归因变了：`skills.install` 由「静态不足」改判「确认缺回读（待修）」、`plans.parallel.run` 改判「既有问题」。中途 `plans.parallel.run` 一度转绿（`evidence` 14 / `fixed` 1），核对确认 token 在派发出去的背景体里，判为假绿并补判据退回红。token 表一行未改。
- **门禁盲区分账**（§8.4）：18 条红按「产品侧 6 / 先人读再定 4 / 不需要动产品 8」拆开，避免把尺子短板读成产品缺陷清单；每条盲区给「尺子短在哪 / 影响哪几条 / 能不能补 / 补的代价」，其中同名 handler 与方法调用两类明确写「需 AST 或类型解析才能判」及代价，不补的两类（计划存储回读 token、Python 侧车）说明了不补的理由。
- **`models.local.ollama.deploy`** 记入 §6.2：定位到 `local_models.rs:1681`（handler）、`methods.rs:1365`（dispatch）、`:1776-1777`（写入）、`:1783`（激活）、`:1797`（成功返回），缺的证据是写后回读、激活后复查、以及门禁 token 表对 HTTP 读的盲区；归 `models.local` 修复线。它与 §3 第 67 行的「判非假成功」是两条不同的轴，§6.2 末段写了为什么两条判定不冲突。
- **`check-change-ownership.py` 报 `package_channel.ps1` 被并发会话改动**：这是并行作业的正常产物，本轮不处理；并发线清单见 §0.1，供以后归因。
