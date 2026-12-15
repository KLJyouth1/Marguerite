# 06 · 电脑操控、SOP 沉淀与部署交付

> 只读深度研究 · 2026-12-06 · 主题：Computer Use + 部署与工程实践
> 约束遵守：本次**未修改仓库内任何既有文件**、**未执行 cargo/npm/pytest/verify.sh**；唯一产物为本文件。
> 证据规则：每条关键结论附 URL；**正文被拦截/404/未取得的来源就地标注**；不给未经实测的毫秒数、价格与准确率。

---

## 1. 结论摘要

1. **Windows 上「不打扰主桌面」有四条可执行路径**，代价递增：
   结构化优先（UIA/COM，不碰光标）→ Win32 隐藏桌面（`CreateDesktopW`，真实键鼠但不可见）
   → 独立会话（RDP / Windows Server 多会话）→ 虚拟机（Windows Sandbox / Hyper-V）。
   关键约束来自微软官方：**非交互 window station 完全无法显示 UI 或接收输入**，
   所以「另起一个会话」必须走真实登录会话或 VM，不能靠自建 window station 糊弄
   （<https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations>）。

2. **「鼠标集群」在 Windows 上不是多光标注入，而是「单个硬件光标 + 覆盖层绘制多个逻辑指针」**。
   微软 Win32 只有一个系统光标语义，`SetCursorPos`/`SendInput` 注入的都是**同一个**光标
   （<https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput>）。
   多指针只能「看起来像」；真并发注入会互相抢焦点与光标。

3. **后台点击的正确解法是 UIA pattern，不是伪造窗口消息**。
   `SendInput` 与 `PostMessage` **都受 UIPI 约束**：
   `SendInput` 只允许注入到「同等或更低完整性级别」的进程，且返回 0 时
   `GetLastError` **不会**告诉你这是 UIPI 拦截（极易被误判为「输入被系统拒绝」）；
   `PostMessage` 被拦截时 `GetLastError` 返回 5（access denied），
   且 `>= WM_USER` 的消息跨进程必须自定义 marshalling
   （<https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew>）。

4. **DPI 必须在进程最早点声明，且要区分「清单文件」与「API 调用」两条路**。
   `SetProcessDpiAwarenessContext` 是唯一能设成 **Per Monitor v2** 的 API，
   一旦进程默认值已定（清单或先前 API 调用）再调用即 `ERROR_ACCESS_DENIED`，
   官方明确建议走清单文件而不是 API 调用
   （<https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext>）。
   归一化坐标（0–1000）↔ 物理像素的换算必须显式携带缩放因子与虚拟屏幕原点。

5. **精度天花板要认清**：像素 grounding 在 Windows 长尾 UI 上整体准确率仍在 50–70% 区间。
   本次抓到的 UI-I2E-Bench 官方榜单（<https://microsoft.github.io/FIVE-UI-Evol>）：
   UI-TARS-1.5-7B 整体 **67.8**，UI-TARS-72B **66.7**，**OmniParser-V2 仅 55.5**，OmniParser(v1) **45.1**。
   对企业 Windows 应用（Office/ERP/自研 WinForms/WPF），**UIA 结构化路径应默认优先，像素只作兜底**。

6. **SOP 沉淀应复用 Marguerite 已有的 SKILL.md 技能体系，而不是新造录制格式**。
   仓库已有 `list_skills` / `use_skill` / `create_skill` 三件套与技能扫描守卫
   （`core/src/tools/skill_tools.rs`）。Anthropic 把 Agent Skills 定为「跨平台可移植的开放标准」，
   做法是 **SKILL.md + YAML frontmatter(name/description) + 渐进式披露**
   （<https://www.anthropic.com/research/equipping-agents-for-the-real-world-with-agent-skills>）。
   关键差别：RPA 录制器产出的是**流程挖掘资产**（PDD），必须再有人工抽象与验证环节才变成可复用自动化
   （<https://cloud.uipath.com/autobgvtjohf/docs_/process-mining/automation-cloud/latest/user-guide/starting-a-task-mining-project-from-process-mining>）。

7. **部署交付的可复制单元是「引擎 + 网关 + 技能目录 + 部署清单」，订阅不是**。
   Palantir 把 **Forward Deployed Engineering** 作为平台方法论公开陈述
   （<https://palantir.com/docs/foundry/architecture-center>）；
   LangGraph Platform（2025-10 更名 LangSmith Deployment）给出四档交付：
   Self-Hosted Lite（免费，上限 100 万节点）、Cloud SaaS、BYOC（仅 AWS）、Self-Hosted Enterprise
   （<https://www.blog.langchain.com/langgraph-platform-announce/>）。
   **留得下的是编排与运行时，不是 SOW**。

8. **Marguerite 的地基比本报告假设的更好，但「契约」还没接线**：
   `core/src/desktop_automation/background.rs` 已把「UIA / HiddenDesktop / Foreground」三轨
   判定为纯函数且声明「background=true 绝不回退前台」；
   `pointer.rs` 已用 `windows` crate 直连 `SetCursorPos`/`SendInput`（零子进程）；
   `mouse_cluster.rs` + `overlay.rs` 已实现多逻辑指针与覆盖层绘制。
   **但本次代码核对发现三处诚实性缺口（详见 §7.2）：判定函数无生产调用方、HiddenDesktop 轨无实现、
   `has_uia_pattern` 无填充器**。缺的不是能力，是**接线与强制**。

---

## 2. 不干扰主桌面的隔离方案（Windows 可执行性）

### 2.1 方案对照表

| # | 方案 | 机制 | 是否占用户桌面 | 键鼠可用 | 关键限制 | 来源 |
|---|---|---|---|---|---|---|
| L0 | **结构化优先（UIA / COM）** | UIA pattern：Invoke / SetValue / Toggle / SelectionItem | **完全不占** | 不需要键鼠 | 需目标控件暴露 pattern；跨用户 `Run as` 启动的进程无法通信 | [uiauto-uiautomationoverview](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview) |
| L1 | **Win32 隐藏桌面** | `CreateDesktopW` 在当前 window station 内建新桌面，线程附着其上 | **不占**（除非 `SwitchDesktop`） | 可（同一 window station 内仍能收键鼠） | 任务栏/现代 XAML 应用支持有限；桌面堆上限 48 MB；`SwitchDesktop` 需 `DESKTOP_SWITCHDESKTOP`，对不可见 window station / 安全桌面会失败 | [createdesktopw](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createdesktopw) · [switchdesktop](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-switchdesktop) |
| L2 | **Windows 虚拟桌面（Win+Ctrl+D）** | Explorer 层面的用户级桌面分组 | 不占（但需切过去） | 需目标窗口在该桌面启动 | 纯用户态分组，**不是安全边界**；程序化切换接口无公开文档 | 见 §9「待验证」 |
| L3 | **独立 RDP 会话** | 每次 RDS 登录产生独立会话，各自持有 `WinSta0` | 不占 | 可 | 每个会话一个交互 window station；**非交互 window station 不能收输入** | [window-stations](https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations) |
| L4 | **虚拟机 / Windows Sandbox** | Hypervisor 内核级隔离的一次性 VM | 不占 | 可 | 启动数秒级、内存占用低于完整 VM；**默认开启网络**，可由 .wsb 关闭；**仅 Pro/Enterprise/Education**（Home 不支持）；**当前不允许同时运行多个实例** | [windows-sandbox](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/) |
| L5 | **容器化 GUI** | Docker/WSL + X server | 不占 | 可 | Windows 容器不提供交互式 GUI 桌面栈；Windows 侧需额外 X server（VcXsrv 等），非官方路径 | 见 §9「待验证」 |
| L6 | **无头 / 虚拟显示器** | 间接显示驱动造一个虚拟显示器 | 不占 | 可 | 需内核驱动 + 测试签名模式，部署门槛与安全评审成本高 | 本次未取得官方正文 → §9 |

### 2.2 官方原文中的硬约束（逐条引用）

- **非交互 window station 无用**：
  > "The *interactive window station* is the only window station that can display a user interface or receive user input. It is assigned to the logon session of the interactive user, and contains the keyboard, mouse, and display device. It is always named "WinSta0". All other window stations are noninteractive, which means they cannot display a user interface or receive user input."
  > — <https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations>

  **含义**：想在「自己的桌面」跑一个带 UI 的 agent 宿主，**不能**自建非交互 window station；
  要么用同一 window station 内的 Win32 桌面（L1），要么用真实登录会话 / VM（L3/L4）。

- **隐藏桌面的规模上限**：
  > "The number of desktops that can be created is limited by the size of the system desktop heap, which is 48 MB. Desktop objects use the heap to store resources. You can increase the number of desktops that can be created by reducing the default heap reserved for each desktop in the interactive window station. This value is specified in the "SharedSection" substring of the following registry value: HKEY_LOCAL_MACHINE\SYSTEM\Cur…"
  > — <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createdesktopw>

  **含义**：「每个 agent 一个桌面」可行，但桌面上限是**系统堆**而非无限，需预留与监控。

- **沙箱的安全默认值不默认安全**：
  > "Windows Sandbox enables network connection by default. It can be disabled using the Windows Sandbox configuration file. Enabling networking can expose untrusted applications to the internal network."
  > — <https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/>

  **含义**：内网部署必须显式发 .wsb 关网络，否则「沙箱」等于「内网可达的第三方代码执行器」。

- **切换桌面的失败模式**：
  > "SwitchDesktop also fails when called from a process that is associated with a secured desktop such as the WinLogon and ScreenSaver desktops. … Such calls typically fail with an "access denied" error."
  > — <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-switchdesktop>

  **含义**：锁屏 / UAC 安全桌面期间，隐藏桌面轨必须 **fail-closed**（设计稿 §3.3 已规定「用户锁屏/切换用户 → 桌面句柄失效，立即 fail-closed 并清理」）。

### 2.3 业界产品的实际做法（方案选型旁证）

- **字节豆包**：Windows 版「豆包虚拟桌面」上线，官方口径是「任务在独立虚拟桌面执行，不打乱手头工作。过程实时可见，随时暂停或接手」，并提供「本地电脑 / 云电脑」双模式切换。
  来源：产品表述 <https://doubaomi.com.cn/>；功能上线时序与「基于 GUI 能力、在虚拟环境中进行、与用户正常使用互不干扰」的报道 <https://m.toutiao.com/article/7676363491787227657>
  ⚠️ 产品页为第三方分发站，非字节官方技术文档；**未找到可核验的官方技术来源**说明其底层是 Win32 桌面、RDP 会话还是 VM。

- **Microsoft 自己的做法（OmniTool）**：OmniParser 官方 README 写明
  "We introduce OmniTool: **Control a Windows 11 VM** with OmniParser + your vision model of choice"，
  即微软官方把「不干扰主桌面」的答案定为 **跑在一个 Windows 11 VM 里**，而不是在用户桌面里做隐藏桌面。
  来源：<https://github.com/microsoft/OmniParser>

- **第三方「独立桌面」方案**：某公开的 Windows computer-use 技能包同时提供两种引擎：
  「影子会话引擎」（独立 Windows 会话 + 虚拟光标）与「stealth 隐藏桌面引擎」（当前会话内创建隐藏 Win32 桌面、免密码），
  并明确写了两条限制：**默认影子会话不支持按住拖动、不提供 HWND 窗口枚举**；
  还提示「快捷键调用成功不代表应用执行成功，保存后要检查磁盘文件」。
  来源：<https://www.alixixi.com/wz/643112.html>
  ⚠️ 二手技术站点；其「独立会话」依赖第三方签名 SDK/运行时，非纯 Win32 官方 API，可复现性存疑。

### 2.4 给 Windows 10/11 的可执行结论

- **默认推荐组合（Marguerite 现状即可承接）**：
  `background=true` 时 **UIA 轨优先** → 需要像素时进 **HiddenDesktop 轨** →
  两者都不成立就**显式拒绝**（`BACKGROUND_NOT_SUPPORTED`），**绝不静默回退前台**。
  这正是仓库 `core/src/desktop_automation/background.rs` 声明的契约（**但当前未接线，见 §7.2**）。
- **强隔离需求（跑不可信代码、装软件、需联网）**：上 **Windows Sandbox**（Pro/Enterprise/Education）或 Hyper-V VM；
  代价是每次启动数秒、需自行在沙箱内装依赖、**单实例限制**、**默认联网需显式关闭**。
- **需要 agent 在真实登录会话里跑、且与用户同时在线**：RDP 会话是唯一正解，
  但 **Windows 10/11 客户端默认只允许 1 个交互 RDP 会话**（本条为二手来源，见 §9 待验证），
  多会话需 Windows Server / RDS 授权。

---

## 3. 输入注入与鼠标集群

### 3.1 三条注入路径的语义差异

| 路径 | 是否动硬件光标 | 是否需要目标前台 | 完整性级别约束 | 可靠性风险 |
|---|---|---|---|---|
| `SendInput` | **是**（`SetCursorPos` + 移动） | 是（作用于当前前台窗口） | **UIPI：只能注入到同等或更低完整性级别的进程** | 会被用户真实鼠标抢；返回 0 时原因不可辨（UIPI vs 安全桌面） |
| `PostMessage` | 否 | 否 | **UIPI（Vista 起）**：只能发给同级或更低完整性级别进程的线程队列 | `>= WM_USER` 跨进程需自定义 marshalling；控件常不处理伪造消息；`HWND_BROADCAST` 不投递到子窗口 |
| **UIA pattern** | 否 | 否 | 同进程/同用户域 | 依赖控件暴露 pattern；部分控件无 Invoke/SetValue |

**官方原文（关键三条）**：

> "This function fails when it is blocked by UIPI. Note that neither GetLastError nor the return value will indicate the failure was caused by UIPI blocking."
> "This function is subject to UIPI. Applications are permitted to inject input only into applications that are at an equal or lesser integrity level."
> "The SendInput function inserts the events in the INPUT structures serially into the keyboard or mouse input stream. These events are not interspersed with other keyboard or mouse input events inserted either by the user (with the keyboard or mouse) or by calls to keybd_event, mouse_event, or other calls to SendInput."
> — <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput>

> "Starting with Windows Vista, message posting is subject to UIPI. The thread of a process can post messages only to message queues of threads in processes of lesser or equal integrity level. … When a message is blocked by UIPI the last error, retrieved by GetLastError, is set to 5 (access denied)."
> "The system only does marshalling for system messages (those in the range 0 to (WM_USER-1)). To send other messages (those >= WM_USER) to another process, you must do custom marshalling."
> — <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew>

> "Microsoft UI Automation is an accessibility framework for Windows. It provides programmatic access to most UI elements on the desktop. … UI Automation providers are components that implement UI Automation support on controls and offer some support for Microsoft Active Accessibility client applications, through a built-in bridging service."
> — <https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview>

**推论（对 Marguerite 的直接影响）**：
后台点击的正确实现是 **UIA Invoke / ValuePattern**，而不是 `PostMessage(WM_LBUTTONDOWN)`。
`PostMessage` 只应作为「已知控件、已知消息语义」的窄路径（如 `WM_SETTEXT`/`BM_CLICK`），
且必须能接受「消息投递成功 ≠ 业务生效」。

### 3.2 坐标换算与 DPI 缩放

- 进程默认 DPI 感知**必须在创建任何 UI 之前**确定；官方建议用**清单文件**而非 API：
  > "It is recommended that you set the process-default DPI awareness via application manifest, not an API call. Setting the process-default DPI awareness via API call can lead to unexpected application behavior. … Once API awareness is set for an app, any future calls to this API will fail."
  > — <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext>
  最低版本：Windows 10 1703（桌面应用）。
- 虚拟屏幕坐标原点可能为负（多屏左右排列），必须用
  `SM_XVIRTUALSCREEN / SM_YVIRTUALSCREEN / SM_CXVIRTUALSCREEN / SM_CYVIRTUALSCREEN` 取边界，
  不能假设 `(0,0)` 是左边界。仓库 `core/src/desktop_automation/pointer.rs` 的 `bounds()` 已这么做。
- **归一化坐标（0–1000）→ 物理像素**的正确式子：
  `px = vx_origin + round(nx/1000 * vw)`，其中 `vx_origin/vw` 取自虚拟屏幕指标；
  若截图分辨率与虚拟屏幕分辨率不同（缩放/降采样），还需再乘一次「截图 → 物理」的比例。
  仓库 `core/src/tools/computer_use_pilot.rs` 已有 DPI/降采样反推逻辑，
  但**需补单测钉住「跨屏负原点」这一分支**（现有测试是否覆盖本次未核验，见 §9）。
- **反面教材（可直接引用的官方警告）**：
  > "Currently, PyAutoGUI only works on the primary monitor. PyAutoGUI isn't reliable for the screen of a second monitor (the mouse functions may or may not work on multi-monitor setups depending on your operating system and version)."
  > — <https://github.com/asweigart/pyautogui>
  同一 README 还写明：「All keyboard presses done by PyAutoGUI are sent to the window that currently has focus」——
  这正是**前台劫持**的根因，也是「像素方案不天然不打扰用户」的机制解释。

### 3.3 鼠标集群的真实边界

- **Windows 只有一个系统光标**。`SetCursorPos` / `SendInput` 注入的都是那一个。
  仓库 `core/src/desktop_automation/pointer.rs` 的模块头已把这句话写死：
  「Windows 只有**一个**硬件光标。多个逻辑指针的『同时可见』只能靠覆盖层绘制」。
- 因此「多指针并行」的真实语义是三层：
  1. **逻辑层**：多个 worker 各有 id/颜色/owner（`mouse_cluster.rs` 的 `PointerWorker` / `OwnerKind`），
     产出 `Frame`（坐标快照）与 `ClusterEvent`（开始/移动/点击/结束）——这部分已是**纯数据**；
  2. **可视化层**：置顶自绘小窗逐 agent 画胶囊（`overlay.rs` 的 `Bubble` / `breath` / `flash_on`），
     模块头写明「Windows 只有**一个**硬件光标，多光标必须由置顶小窗逐 agent 绘制」；
  3. **执行层**：真实注入只能**一次一个 worker**。
- **安全默认已有**：`mouse_cluster.rs` 默认 **dry-run**（只产帧与事件，不动鼠标），
  `live=true` 才注入，且**点击**需调用方显式开启。
- **仍缺的一条硬约束（建议补）**：
  **「同一物理桌面同一时刻只允许一个注入者」**——现在 `live=true` 允许多 worker 并发注入，
  结果是互相抢光标与焦点，用户看到的是「两个光标打架」。
  应加**注入仲裁器**：帧层可多人并行，注入层必须独占，且独占权要能被 overlay 点击 /
  全局热键抢占终止（overlay 已实现「点气泡停该 worker」「长按 600ms / Ctrl+Shift+X 全停」「Esc 立即退出」）。
  设计稿 §3.2 已写明同一原则：「同一时刻只允许一个 cursor 持有输入租约；租约带 TTL 与撤销」。

### 3.4 坐标注入失败的可观测化（必须做）

`SendInput` 返回 0 时，**无法**区分 UIPI 拦截、UAC 安全桌面、目标进程已退出。
建议 Marguerite 在注入侧补一条**前置判定**并把结论写进回执：
目标窗口完整性级别与自身比对 → 不等则直接以明确 code（如 `INTEGRITY_LEVEL_BLOCKED`）拒绝，
而不是让调用方看到一句「SendInput 返回 0（输入被系统拒绝，可能处于安全桌面）」的猜测性文案。
这与仓库既有门禁 `check_action_evidence`（回读不能证明进程真起来）是同一条纪律。

---

## 4. 主流 computer use 方案对比表

> 说明：**延迟**一栏给的是**延迟构成**（往返次数），不是编造的毫秒数。
> 本次会话**未**在本机实测各家端到端延迟，故不给未经测量的绝对数字；
> 仅在有官方/仓库原文处引用原文数字（如 UI-I2E-Bench 准确率、ScreenSpot-Pro 数字）。

| 方案 | 机制 | 定位精度 | 延迟构成 | 许可 | 适用场景 | 来源 |
|---|---|---|---|---|---|---|
| **Anthropic Computer Use** | API 能力：模型读截图 → 输出动作（click / move / type / scroll / key）；**客户端负责执行与 agent loop** | 取决于所配视觉模型；官方定位为通用桌面 | 每步 1 次模型往返 + 1 次截图 + 1 次执行 | 商业 API（beta 能力，需 beta header） | 「给我大脑，你自己造身体」：需要自建执行器/沙箱的复杂桌面任务 | 官方文档 <https://docs.claude.com/en/docs/agents-and-tools/tool-use/computer-use-tool>（**本会话被重定向到 "App unavailable in region"**）；镜像页记录 beta header 为 `computer-use-2025-01-24`（Claude 4 / Sonnet 3.7）与 `computer-use-2024-10-22`（3.5 Sonnet，已弃用）——<https://claudecn.com/en/docs/computer-use/>（二手镜像，待官方复核） |
| **OpenAI computer use** | Responses API 侧的 computer 工具；同样是「模型出动作、调用方执行」 | 同上 | 同上 | 商业 API | 与 OpenAI 生态（Shell Tool、托管容器）组合 | 官方文档 <https://platform.openai.com/docs/guides/tools-computer-use>（Cloudflare "Sorry, you have been blocked"）与 <https://developers.openai.com/api/docs/guides/tools-computer-use>（403 Forbidden）**本会话均被拦截，未能核验正文**；`openai-python` README 可核验 Responses API 已是主形态，并提供 K8s/Azure/GCP 的**工作负载身份认证**（短时令牌，非长期 API key）——<https://github.com/openai/openai-python>；但其 `api.md`（本次抓取长度 164273）中**未出现** `computer_use` 字段 |
| **豆包「虚拟桌面」** | 产品化封装：基于 GUI 能力在**独立虚拟桌面**执行，宣称不打断用户当前工作；提供本地/云电脑双模式 | 未公开 | 未公开 | 商业产品 | 中文办公场景（文档 / 报表 / PPT） | 产品表述 <https://doubaomi.com.cn/>；上线时序与「与用户正常使用互不干扰」的报道 <https://m.toutiao.com/article/7676363491787227657>（二手） |
| **UI-TARS / Agent TARS** | VLM 直接输出 GUI 动作与坐标；UI-TARS Desktop 提供 **local 与 remote computer/browser operator** | UI-I2E-Bench 整体：**UI-TARS-1.5-7B 67.8 / UI-TARS-72B 66.7 / UI-TARS-7B 62.2 / UI-TARS-2B 57.3** | 每步 1 次 VLM 往返（可本地 Ollama / HF Endpoint） | GitHub 开源仓库（License 以仓库 LICENSE 为准） | 自托管 GUI agent、需要自定义操作原语时 | 仓库 <https://github.com/bytedance/UI-TARS-desktop>；榜单 <https://microsoft.github.io/FIVE-UI-Evol> |
| **OmniParser（+ OmniTool）** | 纯视觉：把截图解析成结构化元素（图标检测 + 图标 caption）→ 交给任意 VLM 产出动作 | UI-I2E-Bench：**OmniParser-V2 55.5 / OmniParser(v1) 45.1**；官方称 v2 在 ScreenSpot-Pro 达 **39.5%** | 需额外跑检测 + caption 模型，再 1 次 VLM 往返 → **延迟最高** | **MIT**（README 标注 License: MIT；并注明 2026/7 重训的 YOLOv9-E 检测器与 caption 模型均已 MIT 授权） | 把任意 LLM 变成 computer-use agent；**OmniTool 官方即以「控制一台 Windows 11 VM」为形态** | <https://github.com/microsoft/OmniParser>；榜单 <https://microsoft.github.io/FIVE-UI-Evol> |
| **browser-use** | 纯 Python agent：**持久 REPL + browser-harness + 原生 CDP**（已弃用 Playwright 依赖），模型直接写 Python 单元格 | DOM 语义级（远高于像素） | 每步 1 次模型往返 + 1 次 CDP 调用（无截图往返） | **MIT**（官方 README 自述） | 浏览器域自动化主力；也可当「浏览器版 SOP 执行器」 | <https://github.com/browser-use/browser-use> |
| **Playwright / CDP** | 确定性自动化引擎；`BrowserType.connect` 可附着既有浏览器实例 | 最高（选择器 / DOM） | 最低（无模型往返） | Apache-2.0（Playwright） | **能上选择器就绝不用像素**：所有「网页类 SOP」的首选 | <https://playwright.dev/docs/api/class-browsertype> |
| **pyautogui** | 纯坐标键鼠注入（跨平台） | 无定位能力（只有坐标） | 最低（无模型往返） | BSD | 脚本化点击、作为其他方案的执行层 | <https://github.com/asweigart/pyautogui>（**明确警告只在主显示器工作、二屏不可靠、按键发给当前焦点窗口**） |
| **Windows UIA 库（pywinauto 等）** | 读控件树 + 发语义动作（uia / win32 双 backend） | **高**（控件级，且可拿到稳定定位符） | 低（本地 COM 调用，无模型往返） | pywinauto：**BSD 3-clause** | Windows 桌面自动化的「正确解」；把控件路径固化为可复用 SOP | <https://pywinauto.readthedocs.io/en/latest/>；UIA 官方 <https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview> |

### 4.1 一句话选型

- **有 API / 有 DOM / 有控件树** → 优先 **Playwright/CDP**（浏览器）或 **UIA**（桌面），永远优先于像素。
- **只有像素** → **UI-TARS 系**（延迟与精度平衡）或 **OmniParser**（要接自有 LLM 时），
  （边界：该量级来自外部基准的公开数字，本轮未在本机复现；不覆盖本仓当前实现的实际成功率。）

  但要把 **55–67% 的量级**写进产品预期，不要承诺「100% 成功」。
- **要一个「别人家的完整身体」** → OpenAI Operator / 豆包虚拟桌面（产品化，但不可自托管到同等深度）。
- **要一个「可自建的大脑 + 自己的身体」** → Anthropic Computer Use / OpenAI computer use API：
  **它们只给动作语义，屏幕、执行器、沙箱、循环全归你**——这正是 Marguerite 该占的位置。

---

## 5. SOP 自动沉淀机制

### 5.1 参考范式（三条路线）

| 路线 | 代表 | 核心做法 | 可借鉴点 | 来源 |
|---|---|---|---|---|
| **RPA / 流程挖掘** | UiPath Task Mining、Power Automate Desktop | 录制器采集桌面数据（含截图）与每次点击/击键，产出 **PDD（流程文档）**，再由人抽象成自动化 | **「录制 ≠ 可复用」**：录制产出的是**观察资产**，抽象与验证是独立环节 | <https://cloud.uipath.com/autobgvtjohf/docs_/process-mining/automation-cloud/latest/user-guide/starting-a-task-mining-project-from-process-mining> |
| **Agent 记忆 / 技能沉淀** | Anthropic Agent Skills | 目录 = `SKILL.md`（YAML frontmatter：`name`/`description`）+ 指令/脚本/资源；**渐进式披露**：启动只预载 name+description，用到才加载全文 | 沉淀物应是**「可被检索的指令包」**，而不是一段聊天记录 | <https://www.anthropic.com/research/equipping-agents-for-the-real-world-with-agent-skills> |
| **确定性重放** | Playwright trace / 桌面录制器 | 固定选择器 / 控件路径 → 回放 | 产出物要**可断言、可重放**，不能只是一段坐标序列 | <https://playwright.dev/docs/api/class-browsertype> |

### 5.2 建议的五阶段流水线（Marguerite 版）

> 每一步都产出**磁盘上的结构化产物**，而不是内存里的临时状态——这样才能版本化、审计、复现。

**① 录制（Capture）**
- 输入：agent 成功完成一次任务的全过程。
- 数据源（Marguerite 已有）：
  - `core/src/desktop_automation/recorder.rs`：每次写动作落
    `.marguerite/audit-snapshots/<session>/<ts>.json`，含**动作 + 动作前后目标节点状态摘要 + 像素证据**
    （`before`/`after` 是 `NodeState` 摘要，`pixel_evidence` 是显式载荷，三者不再为 `null`）；
  - `core/src/tools/computer_use_loop.rs`：`StepReport`（动作、重试次数、拟人延迟、是否成功）；
  - `core/src/desktop_automation/mouse_cluster.rs`：`Frame` + `ClusterEvent`。
- 产物：`capture/<session>.jsonl`（每行一步：动作、目标定位符、before/after、耗时、重试、像素证据）。

**② 抽象（Abstract）**
- 把**像素坐标**换成**语义定位符**，优先级：
  `UIA 控件路径(AutomationId + ControlType + 祖先链) > UI 文本/名称 > ARIA/CSS 选择器 > 图像模板 > 纯坐标`。
- 抹掉**一次性噪声**：窗口句柄、PID、绝对坐标、随机会话 ID、动画等待时间。
- 合并**重复**：连续同类型动作折叠为「批量动作 + 逐项断言」。

**③ 参数化（Parameterize）**
- 把随任务变化的字面量提取为**具名参数**（账号、表名、日期、金额区间）。
- 每个参数带：类型、来源（用户输入 / 配置文件 / 前一步输出）、默认值、敏感标记。
- 产出：`sop/<name>.md`（人读）+ `sop/<name>.yaml`（机读）+ `sop/<name>/`（附件脚本资源）。
  **格式直接对齐仓库现有技能体系**：`core/src/skills/loader.rs` + `core/src/tools/skill_tools.rs` 已支持
  `SKILL.md`+YAML+资源目录，因此沉淀物应直接落进技能目录，**复用** `create_skill` 的写入路径与
  `SkillInstallScanner` 的安全扫描（`core/src/security/skill_scan.rs`）。

**④ 验证（Verify）**
- 每步必须带**可判定断言**，否则不允许进 SOP：
  - UIA 步：节点状态摘要变化（如 `Button[Name="导出"].IsEnabled: true→false`）；
  - 像素步：`pixel_evidence` 的 `frame_hash` 变化 + 变化区域落在预期 ROI；
  - 文件步：落盘路径存在且非空（与仓库 `scripts/assert-deliverables.sh` 同范式）。
- 验证必须**独立于执行**：回读不能证明进程真起来——这与仓库既有门禁
  （`check_action_evidence` 要求动作类 RPC 带外部副作用证据）**是同一条纪律**，
  SOP 验证应复用同一套证据语义。

**⑤ 版本化（Version）**
- SOP 本身进版本库，格式带 `sop_version` + `engine_version` + `app_versions`（如 `Excel 16.0`）。
- 失效检测：步骤定位符在目标应用版本上找不到 → 标记 `stale` 而非直接失败；
  目标应用升级后触发**回归回放**。
- 沉淀闭环：`stale` 的 SOP 自动生成「重建任务」回到 ①。

### 5.3 与现有仓库的接口挂点（最小改动）

| 阶段 | 复用 / 新增 | 位置 |
|---|---|---|
| 录制 | **复用** `Recorder::record_step_with_pixel`（已含 before/after + 像素证据） | `core/src/desktop_automation/recorder.rs` |
| 录制 | **复用** `StepReport` / `Frame` / `ClusterEvent` | `computer_use_loop.rs` / `mouse_cluster.rs` |
| 抽象 | **新增** `core/src/desktop_automation/sop/`：`capture.rs` / `abstract.rs` / `template.rs` / `verify.rs` | 新目录 |
| 参数化 | **复用** `skills/loader.rs` + `tools/skill_tools.rs::create_skill` 的 YAML 写入与扫描 | `core/src/skills/`、`core/src/tools/skill_tools.rs` |
| 验证 | **复用** `a11y_tree` 的 `NodeState` 摘要 + `pixel_evidence` 的 `frame_hash` | `core/src/desktop_automation/` |
| 版本化 | **新增** `sop.yaml` 的 `sop_version/engine_version/app_versions` 字段与 stale 检测 | 同上 |

---

## 6. 部署与交付（ADP / FDE / 私有化 / 三入口一致）

### 6.1 ADP / FDE：前沿实践的可核验事实

- **Palantir 把 Forward Deployed Engineering 写进了公开架构文档**：
  > "Palantir's platforms and offerings are continuously developed through the methodology of **Forward Deployed Engineering**. This is the human equivalent of backpropagation, in which teams of engineers get as close as possible to a problem while working in concert with core engineering teams to relentlessly synthesize feedback and ship new features."
  > — <https://palantir.com/docs/foundry/architecture-center>

  同一文档给出 Palantir 的平台分层：**AIP（生成式 AI）/ Foundry（数据操作）/ Apollo（持续交付）**，
  以及作为核心的 **Ontology**（把企业的数据、逻辑、动作与安全策略统一成「对象」，人和 agent 共用）。
  **对 Marguerite 的启示**：护城河不是「我们也有个 agent」，而是
  **「我们有一层把客户的业务对象 / 动作 / 权限抽象出来的本体」**——
  这正对应仓库已有的 `core/src/governance/wish.rs`、`desktop_automation/a11y_tree.rs`（UI 本体）、
  `agent/tool_catalog.rs`（动作本体）。

- **LangGraph Platform → LangSmith Deployment 的四档交付模型（2025-10 更名）**：
  > "Self-Hosted Lite: Access a free (up to 1 million nodes executed), limited version … Cloud SaaS: Fully managed … **Bring Your Own Cloud (BYOC)**: Run LangGraph Platform in your VPC with our managed service … Currently only for AWS. **Self-Hosted Enterprise**: Deploy LangGraph applications entirely on your own infrastructure."
  > — <https://www.blog.langchain.com/langgraph-platform-announce/>

  **启示**：交付形态要能被客户按**数据主权**分级选择；
  「自托管 Lite 免费档 + BYOC + 完全自建」是业界通行三段式，Marguerite 已天然具备完全自建能力。

- **Anthropic Agent Skills 被明确作为「跨平台可移植的开放标准」发布**：
  > "We've published Agent Skills as an open standard for cross-platform portability. … A skill is a directory containing a SKILL.md file that contains organized folders of instructions, scripts, and resources … the first level of progressive disclosure: it provides just enough information for Claude to know when each skill should be used."
  > — <https://www.anthropic.com/research/equipping-agents-for-the-real-world-with-agent-skills>

  **启示**：**SOP / 技能目录格式应当是开放、可移植的**（纯文件 + YAML），
  不要做成只在本仓生效的私有格式——这是「交付物能被客户带走」的前提。

- **OpenAI 侧的托管化方向（二手，仅作趋势参照）**：Responses API 增加 Shell Tool 与
  `container_auto`（自动开托管 Debian 12 环境）+ 服务端 compaction，长会话不再靠截断。
  来源（二手报道，引 VentureBeat）：<https://theagenttimes.com/agents/article/openai-gives-responses-api-a-full-computer-environment-expan-7242655b>
  ⚠️ **官方文档本会话被拦截，未能核验**；另 `openai-python` README 可核验
  Responses API 已是主形态，且提供 K8s/Azure/GCP 的**工作负载身份认证**（短时令牌，非长期 API key）
  ——<https://github.com/openai/openai-python>。这条对**内网/私有化部署**很关键：
  **不要依赖长期密钥，应支持 workload identity**。

### 6.2 私有化部署与数据主权的可执行清单

| 维度 | 业界做法 | Marguerite 现状 / 建议 |
|---|---|---|
| 凭据 | 短时令牌 + workload identity（K8s/Azure/GCP） | 模型侧需支持 OIDC / token file，而非只存 API key |
| 出网 | BYOC / 完全自建 / 断网沙箱 | 网关只监听回环（现状符合）；**Windows Sandbox 默认开网络，必须显式关** |
| 资产归属 | 编排、运行时、本体留在客户仓库 | 技能目录 / SOP 是客户资产 → **必须是纯文件 + 开放格式** |
| 可观测 | 运行在客户自己的运行时 | 审计快照目录已支持 `MARGUERITE_CONFIG_DIR` 覆盖（`recorder.rs`），天然适配隔离网关 |
| 模型可换 | 不与单一厂商绑定 | 仓库已有多 provider 抽象；**不要让 SOP 里出现某家专有 API 名** |

### 6.3 CLI / GUI / Web 三入口一致性

仓库现状（本次已核对）：
- 三个入口（CLI / ratatui TUI / Tauri 壳 + Vue 控制台）**共享同一个网关方法表**
  `core/src/gateway/methods.rs`；
- 电脑操控相关 RPC 已注册：`computer_use.action`（**async-only**）、
  `desktop.a11y` / `desktop.action` / `desktop.windows`（async，阻塞 UIA/COM，走 `spawn_blocking`）、
  `desktop.attach` / `desktop.snapshots`（sync）、`mouse.cluster`（只读帧，载荷同时发布为 `agent.cluster_frame`）；
- `core/src/mode/capability_profile.rs` 把 `ComputerUse` 列为 **9 个工具组之一**
  （代表工具 `computer_use` / `system_control` / `window_manage` / `clipboard`），
  并用 `projection_agrees_with_runtime_denies_tool` 用例钉住「画像 vs 运行时门控」一致。

**一致性建议（三条，按优先级）**：

1. **能力声明单一真源**：三入口展示的「本模式能做什么」必须来自
   `ModeCapabilityProfile` + `tool_catalog`，不得各写一份文案；
   仓库已有 `check_capability_claims` 门禁（见 AGENTS.md §8），新入口必须接进去。
2. **异步语义显式化**：`computer_use.action` 是 async-only（要 await 真实屏幕感知/键鼠执行）。
   任何新入口若走同步路径，必须显式报「该方法仅异步可达」，**不能静默降级**。
3. **同一动作参数语义**：`desktop.action`（结构化）与 `computer_use.action`（像素）
   的参数名 / 坐标系 / 归一化约定必须共用同一份常量定义，
   否则三入口会出现「同一坐标两套解释」——这是最常见的跨入口缺陷源。

### 6.4 离线 / 内网运行

- 屏幕感知的 grounding 模型要能本地跑：UI-TARS Desktop 支持 **Ollama 本地部署** 与
  HuggingFace Inference Endpoint（<https://github.com/bytedance/UI-TARS-desktop>）；
  OmniParser 的检测 + caption 权重在 HuggingFace 可下（<https://github.com/microsoft/OmniParser>），
  README 标注 V2 的检测器与 caption 模型已 MIT 授权。
- 内网场景下，**先做「无模型的结构化路径」**（UIA + 选择器 + 断言），
  把「需要 VLM 的像素路径」作为可选增强；这样离线环境也能跑通大部分企业 Windows 场景。

---

## 7. 对 Marguerite 的落地建议（模块 + 接口 + 风险回退 + 优先级）

### 7.1 先对齐已有设计稿，不另起炉灶

仓库已有权威设计稿 `docs/design/2026-12-05-background-desktop-and-canvas-agents.md`，
已定义 **L0 元素级 / L1 隐藏桌面 / L2 虚拟机** 三层、RPC（`desktop.session.open`、`desktop.cursor.attach`）、
失败码（`HIDDEN_DESKTOP_UNAVAILABLE`、`APP_REQUIRES_INTERACTIVE_DESKTOP`、`CAPTURE_UNSUPPORTED`）、
以及 P0–P4 分期与验收（`GetCursorPos` 前后不变、`GetForegroundWindow` 前后一致）。

**本报告不重复设计，只补三件事**：
(a) 把「契约接线」补齐（当前 `decide()` 是**未接线的判定**）；
(b) 补 **SOP 沉淀闭环**（设计稿未覆盖）；
(c) 补 **部署 / 交付层**（设计稿未覆盖）。

### 7.2 现状三个诚实性缺口（本次代码核对结论）

| # | 缺口 | 证据（代码坐标） | 影响 | 优先级 |
|---|---|---|---|---|
| **G1** | `background.rs` 的 `decide()` **未接入生产路径** | `ActionProfile` 全仓只出现在 `core/src/desktop_automation/background.rs` 内（定义 + 单测）；无任何生产代码构造它并调用 `decide()` | 「background=true 绝不回退前台」目前是**设计而非强制**；真实调用仍可能走前台像素注入 | **P0** |
| **G2** | `ExecutionLane::HiddenDesktop` **无实现** | Rust 源码中无 `CreateDesktopW` / `SetThreadDesktop` 调用；仅设计稿 P2 提及「L1 `CreateDesktopW` POC」 | `decide()` 判 `Allow(HiddenDesktop)` 后，上层**别无选择**只能退回前台 —— 这正是 G1 的后果 | **P0/P1** |
| **G3** | `has_uia_pattern` **无人填充** | 该字段仅在 `background.rs` 的单测里被设为 `true`（line ~99） | 「UIA 优先」无法被自动选择，只能靠调用方自觉 | **P0** |

三者是**一条因果链**：没有画像填充器 → 判定不触发 → 即使触发，HiddenDesktop 轨不存在 → 行为退回前台。
因此 P0 的正确做法**不是**先做 L1，而是先做「**接线**」。

### 7.3 模块与关键接口

**新增 / 改造模块**：

1. `core/src/desktop_automation/profile.rs`（新，P0）
   - `ActionProfileBuilder::from_action(action: &str, target: &TargetRef, probe: &dyn PatternProbe) -> ActionProfile`
   - `trait PatternProbe { fn supports(&self, node: &UiNode, pattern: UiPattern) -> bool; }`
   - 每个字段必须带**来源标注**（`Provenance::{Parsed, Probed, Declared}`），禁止「调用方口述 has_uia_pattern」。
   - `requires_foreground` 由**动作语义表**推导（全局热键 / 独占全屏 / 安装器 / 驱动安装）。

2. `core/src/desktop_automation/execution.rs`（新，P0）
   - `trait ExecutionLaneImpl { fn lane(&self) -> ExecutionLane; fn execute(&self, action: &UiAction) -> Result<ActionReceipt, DesktopError>; }`
   - `struct Lanes { uia: UiaLane, pixel: PixelLane, hidden: Option<HiddenDesktopLane> }`
   - **关键不变量**：`hidden` 为 `None` 时，`background=true + requires_pixel` 必须返回
     `HIDDEN_DESKTOP_UNAVAILABLE`（对齐设计稿 §3.3），**不得**落到 `pixel` 轨。
   - 建议加一条**结构化守卫**：`pixel` 轨在 `background=true` 下必须被物理禁用（编译期或运行期断言），
     而不仅靠调用顺序。

3. `core/src/desktop_automation/integrity.rs`（新，P0，小）
   - `check_target_integrity(hwnd) -> Result<(), IntegrityError>`：用 `GetWindowInformation` 的
     `WINDOWINFOEX` 取目标完整性级别并与自身比对；不等 → `INTEGRITY_LEVEL_BLOCKED`。
   - 目的：把 `SendInput` 返回 0 从「猜测」变成「可归因」。

4. `core/src/desktop_automation/hidden_desktop.rs`（新，P1）
   - `HiddenDesktopSession`：`CreateDesktopW("marguerite-<id>")` + 专用线程 `SetThreadDesktop` + 消息泵；
     子进程用 `STARTUPINFO.lpDesktop`。
   - 截图：`PrintWindow(hwnd, PW_RENDERFULLCONTENT)`；全黑 → `CAPTURE_UNSUPPORTED`。
   - 生命周期：session 结束销毁；崩溃恢复按 `sessionId` 清理孤儿桌面 / 进程。
   - 桌面堆 48 MB 上限 → 限制并发 session 数并回收。

5. `core/src/desktop_automation/lease.rs`（新，P1）
   - `InjectionLease`：**机器级唯一注入者**（呼应 §3.3：真实注入一次只能一个 worker）。
   - `LeaseManager`：元素级租约（同窗口同控件写操作串行、只读快照可并行）+ 跨桌面并行。
   - TTL + 撤销 + 超时先 `ReleaseCapture` 再 `TerminateProcess`（**仅限本 session 创建的子进程**）。

6. `core/src/desktop_automation/sop/`（新，P1–P2）
   - `capture.rs` / `abstract.rs` / `template.rs` / `verify.rs`（见 §5.3）。

**RPC 接口（沿用设计稿命名并扩展）**：
- `desktop.session.open` / `desktop.session.close`（参数 `lane: uia | hidden | vm`）
- `desktop.cursor.attach` / `desktop.cursor.detach`
- `desktop.capture`（窗口级）
- **新增** `sop.capture` / `sop.abstract` / `sop.template` / `sop.verify` / `sop.list` / `sop.replay`
- **新增** `desktop.integrity.check`（诊断用）

**三入口暴露**：
- CLI：`marguerite desktop session open --lane hidden`、`marguerite sop capture <session>`
- Web（Studio）：`desktop.cursor` 复用 `mouse_cluster` 的 `OwnerKind`（main / expert / team / sub / swarm）显示归属
- TUI：复用现有鼠标集群 ASCII 渲染（`render_ascii`）

### 7.4 风险与回退

| 风险 | 触发信号 | 缓解 | 回退 |
|---|---|---|---|
| 隐藏桌面不支持目标应用（硬件 overlay / 反作弊 / 驱动安装） | `CAPTURE_UNSUPPORTED`、`APP_REQUIRES_INTERACTIVE_DESKTOP` | 设计稿已规定 → 建议 L2 | 自动升级到 L2 VM；仍失败则**显式拒绝**并回报用户 |
| UIPI 拦截 | `SendInput` 返回 0 | 注入前完整性级别判定（G3→integrity.rs） | 明确 code `INTEGRITY_LEVEL_BLOCKED`，不做重试风暴 |
| 注入抢用户光标 | `GetCursorPos` 在后台动作前后变化 | 机器级注入租约 + 断言（对齐设计稿 §2.3） | 关闭该轨（feature flag），只保留 L0 |
| 多 Agent 交叉输入 | 租约冲突 | 元素级租约 + TTL | fail-closed，返回与画布同构的 `REVISION_CONFLICT` 语义 |
| 桌面堆耗尽（48 MB） | `CreateDesktopW` 失败 | 限制并发 session 数 + 及时回收 | `HIDDEN_DESKTOP_UNAVAILABLE` → 建议 L2 |
| 沙箱默认联网 | 内网暴露 | 启动前校验 .wsb（强制关网络） | 拒绝启动并回报 |
| SOP 沉淀出错误流程 | 回放失败 | 每步断言 + 人工批准入库 | SOP 标 `stale`，不进自动执行 |
| 三入口语义漂移 | 同方法返回不同 | 单一真源 + 契约对账用例 | 以网关方法表为准，回滚前端 |
| 像素路径退化 | 定位命中率下降 | UIA 优先调度 + 内部标注集 | 临时关像素轨（纯结构化可用时） |

### 7.5 优先级

| 优先级 | 内容 | 依赖 |
|---|---|---|
| **P0**（1 个迭代，零新依赖） | G1 接线（生产路径构造 `ActionProfile` 并调 `decide()`）+ G3 画像填充器 + `integrity.rs` + `background=true` 的光标/焦点不变断言 | 无 |
| **P1** | `hidden_desktop.rs`（L1 轨）+ `lease.rs`（注入租约）+ `sop.capture`/`sop.abstract`（**先只产出、不自动入库**） | P0 完成 |
| **P2** | `sop.template`/`sop.verify`/`sop.list` + 三入口 UI 暴露 + stale 检出 + 回归回放 | P1 完成 |
| **P3** | L2（Windows Sandbox / Hyper-V）适配 + VM 编排 + 部署清单（ADP 雏形） | P1 完成 |
| **P4** | FDE 式交付包（引擎 + 网关 + 技能目录 + 部署清单 + 离线包）、SOP 跨环境迁移 | P2 完成 |

---

## 8. 验收指标建议

> 原则：全部是**从系统里读出来的数字**，不是「用户感觉变快了」这类代理量。
> 本报告**不提供当前基线数值** —— 本次为只读研究，未运行任何测试 / 基准（按只读约束）。

| 指标 | 定义 | 数据来源 | 目标 |
|---|---|---|---|
| **桌面打扰率** | `background=true` 动作中，**物理光标坐标发生变化**的动作占比 | 执行前后 `GetCursorPos` 对比 | **= 0** |
| **焦点打扰率** | `background=true` 动作中 `GetForegroundWindow` 变化的比例 | 执行前后对比 | **= 0** |
| **UIA 轨占比** | 有可用 pattern 的目标中实际走 UIA 轨的比例 | `ActionReceipt.lane` 分布 | ↑ |
| 边界 | 下列指标为建议验收值，本轮未实测；HiddenDesktop 轨当前无实现，指标在接线前无法取数 | | |

| **隐藏桌面轨真实可用率** | `Allow(HiddenDesktop)` 中真正在 HiddenDesktop 轨完成的比例 | 审计事件 `lane` 字段 | **= 100%**（否则说明静默回退） |
| **静默回退次数** | `background=true` 时落到 Foreground 轨的次数 | 同上 | **= 0** |
| **注入失败可归因率** | `SendInput` 返回 0 的事件中能归因到明确 code（UIPI / 安全桌面 / 目标已退出）的比例 | 错误码分布 | ↑（不可归因 = 猜测） |
| **定位准确率** | 像素 grounding 在**自有任务集**上的 top-1 命中率 | 内部标注集 + 审计回执 | ↑（先建内部集，对标 ScreenSpot-Pro 量级） |
| **SOP 沉淀率** | 成功任务中自动产出**可回放** SOP 的比例 | `sop.capture` 计数 | ↑ |
| **SOP 回放通过率** | SOP 在同版本应用上重放通过率 | `sop.verify` | ↑；低于阈值自动标 stale |
| **stale 提前量** | 应用升级后 SOP 被判 stale 的时间，早于首次失败的时间 | 版本比对日志 | ↑ |
| 边界 | 「三入口」指 CLI / TUI / Web；不覆盖桌面壳与 Python 侧车的独立接口，本轮未跑契约对账 | | |

| **三入口一致率** | 同一 RPC 在 CLI / TUI / Web 的返回 schema 与错误码一致比例 | 契约对账用例 | **= 100%** |
| **离线性** | 断网环境下可完成任务占比 | 离线回归集 | ↑ |
| **交付可携带率** | 新环境导入技能目录后可直接使用的 SOP 占比 | 导入校验 | ↑ |

**建议再补两条「负向」指标**（防止指标被做坏）：
- **越权注入率**：完整性级别高于自身的目标被尝试注入的次数 → **= 0**；
- **断言缺失率**：进入 SOP 库但步骤缺断言的比例 → **= 0**。

---

## 9. 未覆盖与待验证

| 项 | 状态 | 原因 / 下一步 |
|---|---|---|
| Anthropic computer use 官方文档正文与 beta header 版本 | **未核验** | <https://docs.claude.com/en/docs/agents-and-tools/tool-use/computer-use-tool> 本会话被重定向到 "App unavailable in region"；镜像页 <https://claudecn.com/en/docs/computer-use/> 给出 `computer-use-2025-01-24` / `computer-use-2024-10-22`，需在非受限网络复核 |
| OpenAI computer use 官方 API 形态 | **未核验** | <https://platform.openai.com/docs/guides/tools-computer-use> 被 Cloudflare 拦截；<https://developers.openai.com/api/docs/guides/tools-computer-use> 返回 403；`openai-python` 的 `api.md`（本次抓取 164273 字节）内**未出现** `computer_use` 串 |
| Windows 10/11 Pro 客户端单 RDP 会话限制 | **二手来源** | 仅见 <https://umatechnology.org/how-to-allow-multiple-rdp-sessions-in-windows-10>（并自述可能违反许可条款）；官方 RDS 多会话文档 URL 本会话 404，需以 Microsoft 许可文档复核 |
| 豆包虚拟桌面的底层实现（Win32 桌面 / RDP / VM） | **未找到可核验来源** | 只有产品页与二手报道，无官方技术文档 |
| Windows 虚拟桌面（Win+Ctrl+D）的程序化切换接口 | **未找到可核验来源** | 官方文档未取得；社区实现（`IVirtualDesktopManager` COM）属未文档化接口，**不建议作为生产依赖** |
| Windows 侧容器化 GUI 的可行路径 | **未找到可核验来源** | 本会话未取得权威文档 |
| 间接显示驱动 / 无头显示器（IddSampleDriver） | **未核验** | 仅见二手说明 <https://laptopjudge.com/iddsampledriver-headless-display>；官方样例仓库地址本次未确认 |
| 隐藏桌面对现代 XAML / 任务栏应用的支持边界 | **未核验** | 需在 Win10 22H2 / Win11 实测；第三方方案亦提示该限制（<https://www.alixixi.com/wz/643112.html>） |
| 多指针真实并发注入的争抢率 | **未实测** | 需在 L1 落地后测量 |
| 各家端到端延迟、价格与配额 | **未核验，故本报告不给数字** | 本次未实测、未核价 |
| macOS / Linux 隔离方案 | **未覆盖** | 本报告聚焦 Windows 10/11 |
| 画布 DAG 的 SOP 化 | **未覆盖** | `docs/design/2026-12-05-background-desktop-and-canvas-agents.md` 覆盖画布侧；本报告 §5 只谈 GUI 自动化 SOP |
| 仓库 `pilot.rs` 的 DPI 反推是否已覆盖跨屏负原点 | **未核验** | 本次只读片段未确认其测试用例覆盖面 |
| Marguerite 各指标当前基线 | **未测** | 按只读约束未运行任何测试 / 基准 |

### 附：本次实际抓取并用于本报告的来源清单

1. <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput>
2. <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew>
3. <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createdesktopw>
4. <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-switchdesktop>
5. <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext>
6. <https://learn.microsoft.com/en-us/windows/win32/winstation/window-stations>
7. <https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview>
8. <https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/>
9. <https://github.com/asweigart/pyautogui>
10. <https://pywinauto.readthedocs.io/en/latest/>
11. <https://github.com/browser-use/browser-use>
12. <https://playwright.dev/docs/api/class-browsertype>
13. <https://github.com/bytedance/UI-TARS-desktop>
14. <https://github.com/microsoft/OmniParser>
15. <https://microsoft.github.io/FIVE-UI-Evol>
16. <https://www.anthropic.com/research/equipping-agents-for-the-real-world-with-agent-skills>
17. <https://palantir.com/docs/foundry/architecture-center>
18. <https://www.blog.langchain.com/langgraph-platform-announce/>
19. <https://github.com/openai/openai-python>
20. <https://cloud.uipath.com/autobgvtjohf/docs_/process-mining/automation-cloud/latest/user-guide/starting-a-task-mining-project-from-process-mining>
21. <https://m.toutiao.com/article/7676363491787227657>
22. <https://www.alixixi.com/wz/643112.html>

（未取得正文但已在正文标注的来源：Anthropic computer use 官方文档（地区限制）、OpenAI computer use 官方文档（Cloudflare / 403）、
Microsoft RDS 多会话文档（404）、Windows Sandbox 中文页（仅经搜索结果摘要获得，未直接抓取）、
UiPath Task Mining 英文入口（本次抓取到的是官方中文页）。）
