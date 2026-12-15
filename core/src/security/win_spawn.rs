//! Windows 子进程 spawn 重写（Step 1：只求**行为等价**，不打开任何隔离）。
//!
//! # 为什么必须自己写一遍 spawn
//!
//! 受限令牌 / AppContainer 都必须在**创建进程那一刻**提供令牌或 `STARTUPINFOEX`
//! 属性列表（见 [`crate::sandbox::job`] 的模块注释）。`std::process::Command` 与
//! `tokio::process::Command` 都没有这个入口，所以 Step 2 只能走
//! `CreateProcessAsUserW` 自建 spawn 路径。Step 1 先把这条路径建起来并证明
//! 「与 std 逐字节一致」，Step 2 才在同一个位置加令牌。
//!
//! # 与 std 的等价点（缺一不可）
//!
//! - **命令行字符串**：MSVC 引号规则（含空格/制表符/引号才加引号；引号前反斜杠翻倍；
//!   结尾反斜杠翻倍；空参数写成 `""`）。与 std 的 `append_arg` 同一套规则，金丝雀
//!   用 `[Environment]::CommandLine` 让子进程自己回报命令行，逐字节比对。
//! - **环境块**：UTF-16、双 `\0` 结尾、`CREATE_UNICODE_ENVIRONMENT`；
//!   `env_clear` 语义由调用方用 `explicit_env` 显式告知（std 不暴露 env_clear 状态）。
//! - **stdio**：`CreatePipe` ×2（读端 `PIPE_NONINHERITABLE`）+ `NUL` 作 stdin，
//!   `STARTF_USESTDHANDLES`；父进程创建完立刻关掉写端，否则读端永远等不到 EOF。
//! - **异步等待**：`WaitForSingleObject(INFINITE)` 放进 `spawn_blocking`，不阻塞 runtime。
//! - **进程树**：`CREATE_SUSPENDED` 创建 → 先 `AssignProcessToJobObject` → 再
//!   `ResumeThread`。顺序反过来就存在「子进程 already 跑了、孙进程跑到作业外」的窗口。
//!
//! # 边界（诚实）
//!
//! 本模块**不**提供任何隔离：不限制文件、网络、注册表；它只是把 spawn 从
//! `tokio::process` 换成 Win32 调用。开关默认关闭（`MARGUERITE_RUST_EXEC_SPAWN`
//! 未设置时走 std 路径），因此任何不一致都能用「关开关」立刻退回。
//!
//! **句柄继承**：用 `STARTUPINFOEX` + `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 只把
//! NUL 与 stdout/stderr 三个写端交给子进程，父进程其它可继承句柄不再泄漏
//! （与 std 的行为一致；`spawn_unrestricted_for_test` 保留旧行为用于对照取证）。

#![cfg(windows)]

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HANDLE_FLAGS, LUID};
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::Security::{
    AdjustTokenPrivileges, CreateRestrictedToken, CreateWellKnownSid, DuplicateTokenEx,
    GetTokenInformation, LookupPrivilegeValueW, SecurityImpersonation, SetTokenInformation,
    TokenGroups, TokenPrimary, TokenUser, WinAuthenticatedUserSid, WinBuiltinUsersSid, WinWorldSid,
    DISABLE_MAX_PRIVILEGE, LUID_AND_ATTRIBUTES, PSID, SE_PRIVILEGE_ENABLED, SID_AND_ATTRIBUTES,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_ALL_ACCESS, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_GROUPS,
    TOKEN_PRIVILEGES, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_CREATION_DISPOSITION, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CreateProcessAsUserW, CreateProcessW, CreateProcessWithTokenW, DeleteProcThreadAttributeList,
    GetCurrentProcess, GetExitCodeProcess, InitializeProcThreadAttributeList, OpenProcessToken,
    ResumeThread, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_NO_WINDOW, CREATE_PROCESS_LOGON_FLAGS, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW,
};

/// `SE_GROUP_LOGON_ID` 的标志位（0xC0000000）。windows crate 把它放在未启用的
/// feature 里，这里直接写常量，避免为一条属性扩大 crate feature 面。
const SE_GROUP_LOGON_ID_FLAG: u32 = 0xC000_0000;

/// 用 `CreateProcessW` 创建的子进程。
///
/// 句柄所有权：`process` 在 drop 时关闭；`stdout` / `stderr` 是管道读端的
/// `tokio::fs::File`（阻塞读被 tokio 丢进阻塞线程池，与 std 路径的读取模型一致）。
pub(crate) struct WinChild {
    process: OwnedHandle,
    pid: u32,
    stdout: Option<tokio::fs::File>,
    stderr: Option<tokio::fs::File>,
}

impl WinChild {
    pub(crate) fn pid(&self) -> u32 {
        self.pid
    }

    pub(crate) fn take_stdout(&mut self) -> Option<tokio::fs::File> {
        self.stdout.take()
    }

    pub(crate) fn take_stderr(&mut self) -> Option<tokio::fs::File> {
        self.stderr.take()
    }

    /// 等待进程退出并返回退出码。
    ///
    /// 每次调用都 `DuplicateHandle` 一份进程句柄交给阻塞线程：`timeout(...)` 超时后
    /// 外层 future 被 drop，阻塞等待线程仍在跑；若它借用 `self.process` 会造成悬垂，
    /// 所以这里用独立句柄，进程句柄由 `WinChild` 自己管到 drop 为止。
    pub(crate) async fn wait(&self) -> io::Result<i32> {
        let process = self.process.try_clone()?;
        tokio::task::spawn_blocking(move || {
            let handle = HANDLE(process.as_raw_handle());
            // SAFETY: 句柄由本闭包独占（OwnedHandle），调用期间有效。
            unsafe {
                WaitForSingleObject(handle, INFINITE);
            }
            let mut code: u32 = 0;
            // SAFETY: 同上；`code` 是栈上有效指针。
            unsafe {
                GetExitCodeProcess(handle, &mut code)?;
            }
            Ok(code as i32)
        })
        .await
        .map_err(|error| io::Error::other(format!("wait task failed: {error}")))?
    }
}

impl Drop for WinChild {
    fn drop(&mut self) {
        // 对齐 tokio 的 `kill_on_drop(true)`：drop 时直接终止直接子进程。
        // 孙进程由 `ProcessTreeGuard` / Job Object 负责（与 std 路径同一套收尾）。
        //
        // 正常路径下进程已经退出，这次调用只会返回失败，无副作用。
        unsafe {
            let _ = TerminateProcess(HANDLE(self.process.as_raw_handle()), 1);
        }
    }
}

/// 创建子进程（挂起 → 入 Job → 恢复）。
///
/// - `command`：只读取 program / args / cwd / 显式 env，不消费它；
/// - `explicit_env`：`true` = 只把 `command` 里显式设置的变量交给子进程（`env_clear`
///   语义）；`false` = 继承父进程环境再叠加显式变量（std 的默认语义）；
/// - `job`：进程创建后、恢复线程前加入的作业对象（Step 2 起同时承担令牌/围栏职责）。
///
/// 句柄继承已收紧：`STARTUPINFOEX` + `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 只放
/// NUL + stdout/stderr 三个写端，父进程其它可继承句柄不再漏给子进程（与 std 一致）。
pub(crate) fn spawn(
    command: &tokio::process::Command,
    explicit_env: bool,
    job: Option<&crate::sandbox::job::ExecJob>,
) -> io::Result<WinChild> {
    spawn_impl(command, explicit_env, job, true, None)
}

/// Step 2：在**受限令牌**下创建进程（开关 `MARGUERITE_RUST_EXEC_TOKEN=restricted`）。
///
/// 令牌口径：`CreateRestrictedToken(DISABLE_MAX_PRIVILEGE)` + 限制 SID
/// （用户 / Everyone / Users / Authenticated Users / 登录 SID），并把同一组 SID
/// 写进令牌默认 DACL（缺这一步子进程初始化会 `0xC0000142`）。效果（逐项实测见
/// exec.rs 的 `restricted_token_probe_matrix`）：
/// - 进程能起、能写用户目录、能写 HKCU；
/// - 写 `C:\Windows`、写 HKLM 被拒（管理员组不在限制 SID 里）；
/// - 所有特权被剥离（只剩 `SeChangeNotifyPrivilege`）；
/// - **文件读、网络不受影响**（限制 SID 里含 Everyone/Users，读系统文件实测成功）。
pub(crate) fn spawn_restricted(
    command: &tokio::process::Command,
    explicit_env: bool,
    job: Option<&crate::sandbox::job::ExecJob>,
) -> io::Result<WinChild> {
    let token = RestrictedToken::new()?;
    spawn_impl(command, explicit_env, job, true, Some(&token))
}

/// 受限令牌（`drop` 关闭句柄）。
struct RestrictedToken {
    handle: OwnedHandle,
}

impl RestrictedToken {
    fn new() -> io::Result<Self> {
        let mut raw = HANDLE::default();
        // SAFETY: `raw` 是栈上有效输出；进程句柄是伪句柄，无需关闭。
        unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY | TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_PRIVILEGES,
                &mut raw,
            )
        }
        .map_err(|error| io::Error::other(format!("OpenProcessToken failed: {error}")))?;
        // SAFETY: 句柄由本结构独占并负责关闭。
        let process_token = unsafe { OwnedHandle::from_raw_handle(raw.0 as _) };
        let token_handle = HANDLE(process_token.as_raw_handle());

        // 尽力启用创建进程所需的配额特权（失败不阻断：受限令牌派生自本进程，
        // CreateProcessAsUserW 明确不要求 SE_ASSIGNPRIMARYTOKEN）。
        enable_privilege(token_handle, "SeIncreaseQuotaPrivilege");
        enable_privilege(token_handle, "SeAssignPrimaryTokenPrivilege");

        // 取当前用户 SID（TOKEN_USER 的 SID 指针指向 buffer 内部）。
        let mut needed = 0u32;
        // SAFETY: 首次调用只查询所需大小，返回“缓冲区不足”是预期行为。
        let _ = unsafe { GetTokenInformation(token_handle, TokenUser, None, 0, &mut needed) };
        if needed == 0 {
            return Err(io::Error::other(
                "GetTokenInformation(TokenUser) 未返回大小",
            ));
        }
        let mut buffer = vec![0u8; needed as usize];
        // SAFETY: buffer 按 API 返回的大小分配。
        unsafe {
            GetTokenInformation(
                token_handle,
                TokenUser,
                Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
                needed,
                &mut needed,
            )
        }
        .map_err(|error| io::Error::other(format!("GetTokenInformation failed: {error}")))?;
        // SAFETY: buffer 长度足够容纳 TOKEN_USER，SID 指针在 buffer 生命周期内有效。
        let user_sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };

        // 取登录 SID（`TokenGroups` 中带 `SE_GROUP_LOGON_ID` 属性的那一项）。
        // 窗口站 `winsta0` / 桌面的 DACL 按登录 SID 授权；限制 SID 里没有它时，
        // 子进程连不上交互桌面。
        let mut groups_size = 0u32;
        // SAFETY: 首次调用只查询所需大小。
        let _ =
            unsafe { GetTokenInformation(token_handle, TokenGroups, None, 0, &mut groups_size) };
        if groups_size == 0 {
            return Err(io::Error::other(
                "GetTokenInformation(TokenGroups) 未返回大小",
            ));
        }
        let mut groups_buffer = vec![0u8; groups_size as usize];
        // SAFETY: buffer 按 API 返回的大小分配。
        unsafe {
            GetTokenInformation(
                token_handle,
                TokenGroups,
                Some(groups_buffer.as_mut_ptr() as *mut core::ffi::c_void),
                groups_size,
                &mut groups_size,
            )
        }
        .map_err(|error| {
            io::Error::other(format!("GetTokenInformation(TokenGroups) failed: {error}"))
        })?;
        // SAFETY: buffer 长度足够；Groups 指针在 buffer 生命周期内有效。
        let logon_sid = unsafe {
            let groups = &*(groups_buffer.as_ptr().cast::<TOKEN_GROUPS>());
            let logon_mask = SE_GROUP_LOGON_ID_FLAG;
            std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize)
                .iter()
                .find(|group| group.Attributes & logon_mask == logon_mask)
                .map(|group| group.Sid)
        };

        // 限制 SID：用户本人 + 登录 SID + Everyone / Users / Authenticated Users。
        // 只留用户 SID 会导致连 `cmd.exe` 都打不开（System32 的 ACL 授给 Users 组），
        // 所以必须保留这三条通用 SID；管理员组**不在**其中 → 管理员专属写被拒。
        let mut everyone = [0u8; 68];
        let mut users = [0u8; 68];
        let mut authenticated = [0u8; 68];
        for (kind, buffer) in [
            (WinWorldSid, &mut everyone),
            (WinBuiltinUsersSid, &mut users),
            (WinAuthenticatedUserSid, &mut authenticated),
        ] {
            let mut size = buffer.len() as u32;
            // SAFETY: buffer 长度按 SECURITY_MAX_SID_SIZE 固定分配。
            unsafe {
                CreateWellKnownSid(kind, None, Some(PSID(buffer.as_mut_ptr() as _)), &mut size)
            }
            .map_err(|error| io::Error::other(format!("CreateWellKnownSid failed: {error}")))?;
        }
        let mut restrict: Vec<SID_AND_ATTRIBUTES> = vec![
            SID_AND_ATTRIBUTES {
                Sid: user_sid,
                Attributes: 0,
            },
            SID_AND_ATTRIBUTES {
                Sid: PSID(everyone.as_mut_ptr() as _),
                Attributes: 0,
            },
            SID_AND_ATTRIBUTES {
                Sid: PSID(users.as_mut_ptr() as _),
                Attributes: 0,
            },
            SID_AND_ATTRIBUTES {
                Sid: PSID(authenticated.as_mut_ptr() as _),
                Attributes: 0,
            },
        ];
        if let Some(logon_sid) = logon_sid {
            restrict.push(SID_AND_ATTRIBUTES {
                Sid: logon_sid,
                Attributes: 0,
            });
        }
        let mut restricted = HANDLE::default();
        // SAFETY: 令牌句柄、SID 数组均在调用期内有效；新令牌句柄由本结构接管。
        unsafe {
            CreateRestrictedToken(
                token_handle,
                DISABLE_MAX_PRIVILEGE,
                None,
                None,
                Some(&restrict),
                &mut restricted,
            )
        }
        .map_err(|error| io::Error::other(format!("CreateRestrictedToken failed: {error}")))?;

        // `CreateRestrictedToken` 返回的句柄没有 `TOKEN_ADJUST_DEFAULT`，直接写默认 DACL
        // 会被拒（实测 ERROR_ACCESS_DENIED）。复制一份 TOKEN_ALL_ACCESS 句柄再写。
        let mut all_access = HANDLE::default();
        unsafe {
            DuplicateTokenEx(
                restricted,
                TOKEN_ALL_ACCESS,
                None,
                SecurityImpersonation,
                TokenPrimary,
                &mut all_access,
            )
        }
        .map_err(|error| io::Error::other(format!("DuplicateTokenEx failed: {error}")))?;
        // SAFETY: 原句柄不再使用，所有权转交 all_access。
        unsafe {
            let _ = CloseHandle(restricted);
        }
        set_default_dacl(all_access, &restrict)?;
        // SAFETY: 新令牌句柄所有权转交 OwnedHandle。
        Ok(Self {
            handle: unsafe { OwnedHandle::from_raw_handle(all_access.0 as _) },
        })
    }
}

/// 把限制 SID 写进受限令牌的默认 DACL（每个 SID 授 GENERIC_ALL）。
///
/// **这不是可选项**：受限令牌的每次访问检查都要「普通 SID 与限制 SID 两组都放行」。
/// 子进程初始化阶段会用令牌默认 DACL 创建对象再打开；默认 DACL 若只授给用户 SID
/// （`CreateRestrictedToken` 从主令牌继承，而主令牌的默认 DACL 不含限制 SID），
/// 限制 SID 这一组就查不过 → 初始化失败 → 子进程以 `0xC0000142`
/// （STATUS_DLL_INIT_FAILED）退出。实测对照：
/// 同一令牌、同一命令行，`everyone` 失败 / `everyone`+默认DACL 成功。
fn set_default_dacl(token: HANDLE, sids: &[SID_AND_ATTRIBUTES]) -> io::Result<()> {
    use windows::Win32::Security::{
        AddAccessAllowedAce, GetLengthSid, InitializeAcl, TokenDefaultDacl, ACL, ACL_REVISION,
        TOKEN_DEFAULT_DACL,
    };

    // ACL 头部 8 字节 + 每个 ACE 8 字节 + SID（4 字节对齐）。
    let acl_size: u32 = 8 + sids
        .iter()
        .map(|entry| 8 + ((unsafe { GetLengthSid(entry.Sid) } + 3) & !3))
        .sum::<u32>();
    let mut buffer = vec![0u8; acl_size as usize];
    let acl = buffer.as_mut_ptr().cast::<ACL>();
    // SAFETY: buffer 按 ACL 结构要求分配，SID 在调用期内有效。
    unsafe {
        InitializeAcl(acl, acl_size, ACL_REVISION)
            .map_err(|error| io::Error::other(format!("InitializeAcl failed: {error}")))?;
        for entry in sids {
            AddAccessAllowedAce(acl, ACL_REVISION, 0x1000_0000, entry.Sid).map_err(|error| {
                io::Error::other(format!("AddAccessAllowedAce failed: {error}"))
            })?;
        }
    }
    let info = TOKEN_DEFAULT_DACL { DefaultDacl: acl };
    // SAFETY: 令牌句柄有效；`info` 与 ACL 在调用期内有效（内核对 DACL 做拷贝）。
    unsafe {
        SetTokenInformation(
            token,
            TokenDefaultDacl,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<TOKEN_DEFAULT_DACL>() as u32,
        )
    }
    .map_err(|error| {
        io::Error::other(format!(
            "SetTokenInformation(TokenDefaultDacl) failed: {error}"
        ))
    })
}

/// 尽力启用一个令牌特权；失败静默（调用方据此决定是否回退）。
fn enable_privilege(token: HANDLE, name: &str) {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut luid = LUID::default();
    // SAFETY: 名称缓冲区以 NUL 结尾且在调用期内有效。
    if unsafe { LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(wide.as_ptr()), &mut luid) }.is_err() {
        return;
    }
    let state = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    // SAFETY: 句柄有效，TOKEN_PRIVILEGES 在调用期内有效。
    unsafe {
        let _ = AdjustTokenPrivileges(token, false, Some(&state), 0, None, None);
    }
}

/// **仅测试用**：复刻收紧句柄之前的 `bInheritHandles=TRUE`（没有属性列表）。
/// 唯一用途是让「改前漏句柄 / 改后不漏」的对照用例有真实读数；生产路径禁止调用。
#[cfg(test)]
pub(crate) fn spawn_unrestricted_for_test(
    command: &tokio::process::Command,
    explicit_env: bool,
    job: Option<&crate::sandbox::job::ExecJob>,
) -> io::Result<WinChild> {
    spawn_impl(command, explicit_env, job, false, None)
}

fn spawn_impl(
    command: &tokio::process::Command,
    explicit_env: bool,
    job: Option<&crate::sandbox::job::ExecJob>,
    restrict_handles: bool,
    token: Option<&RestrictedToken>,
) -> io::Result<WinChild> {
    let std_cmd = command.as_std();
    let program = std_cmd.get_program();
    let args: Vec<OsString> = std_cmd.get_args().map(|a| a.to_os_string()).collect();
    let envs: Vec<(OsString, Option<OsString>)> = std_cmd
        .get_envs()
        .map(|(key, value)| (key.to_os_string(), value.map(|v| v.to_os_string())))
        .collect();
    let cwd = std_cmd.get_current_dir();

    let mut cmdline = Vec::<u16>::new();
    // std 对**程序名**强制加引号（`append_arg(..., force_quotes=true)`），参数不强制。
    // 不一致会直接体现在子进程的 `GetCommandLineW` 上，所以这里必须照抄。
    append_arg(&mut cmdline, program, true);
    for arg in &args {
        cmdline.push(b' ' as u16);
        append_arg(&mut cmdline, arg, false);
    }
    // CreateProcessW 会就地写入命令行缓冲区，必须可写且以 NUL 结尾。
    cmdline.push(0);
    let cwd_wide = cwd.map(|p| {
        let mut wide: Vec<u16> = p.as_os_str().encode_wide().collect();
        wide.push(0);
        wide
    });
    // 与 std 的 CreateProcessW 语义逐字节对齐：父环境完全未改动（无 env_clear、
    // 无显式 env 调用）时 std 传 lpEnvironment=NULL，子进程**原样继承**父进程环境块；
    // 这里也传 NULL。若用环境缓存重建块，父块与缓存不一致（如合成环境里同名变量
    // 大小写重复）时，两条 spawner 的子进程环境就会分叉（实测门禁机上 COMSPEC
    // 两侧取值不同，security::exec 两个等价性测试红）。受限令牌路径仍需显式块，
    // 不走继承。
    let env_block = if token.is_some() || explicit_env || !envs.is_empty() {
        build_env_block(&envs, explicit_env)
    } else {
        None
    };

    // 管道：读端不继承，写端继承给子进程。
    let (mut out_read, out_write) = make_pipe()?;
    let (mut err_read, err_write) = make_pipe()?;
    // NUL 作为 stdin：与 std 路径的 `Stdio::null()` 等价（子进程读立即 EOF）。
    let nul = open_nul()?;

    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESTDHANDLES,
        hStdInput: HANDLE(nul.as_raw_handle()),
        hStdOutput: HANDLE(out_write.as_raw_handle()),
        hStdError: HANDLE(err_write.as_raw_handle()),
        ..Default::default()
    };
    // 属性列表只允许这 3 个句柄被继承（与 std 的 HANDLE_LIST 一致）。
    let inherited: [HANDLE; 3] = [startup.hStdInput, startup.hStdOutput, startup.hStdError];

    let mut startup_ex = STARTUPINFOEXW::default();
    // 受限令牌显式指定桌面：令牌的登录 SID 已经放进限制 SID 与默认 DACL，
    // 这里把桌面对齐到交互桌面，避免依赖「继承父进程桌面」的隐式行为。
    // 普通路径保持 lpDesktop=NULL，不引入行为差异。
    let desktop = token.map(|_| {
        let mut wide: Vec<u16> = "winsta0\\default".encode_utf16().collect();
        wide.push(0);
        wide
    });
    // 属性列表缓冲区必须活到 CreateProcessW 返回。
    let mut attribute_buffer: Vec<u8> = Vec::new();
    let mut attribute_list = LPPROC_THREAD_ATTRIBUTE_LIST(std::ptr::null_mut());
    let mut creation_flags = CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT;
    if restrict_handles {
        startup_ex.StartupInfo = startup;
        // 用 EX 结构时 cb 必须是 STARTUPINFOEXW 的大小。
        startup_ex.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        if let Some(desktop) = &desktop {
            startup_ex.StartupInfo.lpDesktop = PWSTR(desktop.as_ptr() as *mut u16);
        }
        let mut attribute_size = 0usize;
        // 第一次调用只取所需大小（预期返回 ERROR_INSUFFICIENT_BUFFER，失败是正常的）。
        unsafe {
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut attribute_size);
        }
        if attribute_size == 0 {
            return Err(io::Error::other(
                "InitializeProcThreadAttributeList 未返回所需大小",
            ));
        }
        attribute_buffer = vec![0u8; attribute_size];
        attribute_list =
            LPPROC_THREAD_ATTRIBUTE_LIST(attribute_buffer.as_mut_ptr() as *mut core::ffi::c_void);
        // SAFETY: 缓冲区按 API 要求的大小分配，属性列表只在本函数内使用。
        unsafe {
            InitializeProcThreadAttributeList(Some(attribute_list), 1, None, &mut attribute_size)
                .map_err(|error| {
                io::Error::other(format!("InitializeProcThreadAttributeList failed: {error}"))
            })?;
            UpdateProcThreadAttribute(
                attribute_list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                Some(inherited.as_ptr() as *const core::ffi::c_void),
                std::mem::size_of_val(&inherited),
                None,
                None,
            )
            .map_err(|error| {
                io::Error::other(format!(
                    "UpdateProcThreadAttribute(HANDLE_LIST) failed: {error}"
                ))
            })?;
        }
        startup_ex.lpAttributeList = attribute_list;
        creation_flags |= EXTENDED_STARTUPINFO_PRESENT;
    }
    let startup_ptr: *const STARTUPINFOW = if restrict_handles {
        &startup_ex.StartupInfo
    } else {
        &startup
    };

    let mut info = PROCESS_INFORMATION::default();
    let env_ptr = env_block
        .as_ref()
        .map(|block| block.as_ptr() as *const core::ffi::c_void);
    let cwd_ptr = cwd_wide
        .as_ref()
        .map(|w| PCWSTR(w.as_ptr()))
        .unwrap_or(PCWSTR::null());
    // SAFETY: 所有指针都指向调用期内有效的缓冲区；句柄列表由属性列表限定。
    let created: io::Result<()> = unsafe {
        match token {
            None => CreateProcessW(
                PCWSTR::null(),
                Some(PWSTR(cmdline.as_mut_ptr())),
                None,
                None,
                true,
                creation_flags,
                env_ptr,
                cwd_ptr,
                startup_ptr,
                &mut info,
            )
            .map_err(|error| io::Error::other(format!("CreateProcessW failed: {error}"))),
            Some(token) => {
                let token_handle = HANDLE(token.handle.as_raw_handle());
                let mut as_user_cmdline = cmdline.clone();
                let mut as_user_info = PROCESS_INFORMATION::default();
                // 受限令牌派生自本进程主令牌，AsUser 不要求 SE_ASSIGNPRIMARYTOKEN。
                match CreateProcessAsUserW(
                    Some(token_handle),
                    PCWSTR::null(),
                    Some(PWSTR(as_user_cmdline.as_mut_ptr())),
                    None,
                    None,
                    true,
                    creation_flags,
                    env_ptr,
                    cwd_ptr,
                    startup_ptr,
                    &mut as_user_info,
                ) {
                    Ok(()) => {
                        info = as_user_info;
                        Ok(())
                    }
                    Err(as_user_error) => {
                        // 回退：CreateProcessWithTokenW（需要 SE_IMPERSONATE，本机为 Enabled）。
                        let mut fallback_cmdline = cmdline.clone();
                        let mut fallback_info = PROCESS_INFORMATION::default();
                        match CreateProcessWithTokenW(
                            token_handle,
                            CREATE_PROCESS_LOGON_FLAGS(0),
                            PCWSTR::null(),
                            Some(PWSTR(fallback_cmdline.as_mut_ptr())),
                            creation_flags,
                            env_ptr,
                            cwd_ptr,
                            startup_ptr,
                            &mut fallback_info,
                        ) {
                            Ok(()) => {
                                info = fallback_info;
                                Ok(())
                            }
                            Err(fallback_error) => Err(io::Error::other(format!(
                                "受令牌创建进程失败: CreateProcessAsUserW={as_user_error}; \
                                 CreateProcessWithTokenW={fallback_error}"
                            ))),
                        }
                    }
                }
            }
        }
    };
    if restrict_handles {
        // 属性列表在 CreateProcess 返回后即可释放（成功/失败都要释放）。
        // SAFETY: 句柄列表只在上面的调用中使用，此处不再有消费者。
        unsafe {
            DeleteProcThreadAttributeList(attribute_list);
        }
    }
    created?;
    drop(attribute_buffer);

    // 父进程不能再持有写端：否则子进程退出后读端等不到 EOF，输出读取永远挂住。
    drop(out_write);
    drop(err_write);
    drop(nul);

    let thread = unsafe { OwnedHandle::from_raw_handle(info.hThread.0 as _) };
    let process = unsafe { OwnedHandle::from_raw_handle(info.hProcess.0 as _) };

    // 关键顺序：先进作业，再恢复线程。进作业失败不阻断执行（与 job.rs 的降级一致），
    // 超时会退回 taskkill /T。
    if let Some(job) = job {
        let _ = job.assign(info.hProcess.0 as isize);
    }
    // SAFETY: 线程句柄有效且处于挂起态；恢复后即可关闭线程句柄（进程句柄保留）。
    unsafe {
        ResumeThread(HANDLE(thread.as_raw_handle()));
    }
    drop(thread);

    Ok(WinChild {
        process,
        pid: info.dwProcessId,
        stdout: Some(take_file(&mut out_read)),
        stderr: Some(take_file(&mut err_read)),
    })
}

/// 把管道读端转成 tokio 文件（阻塞 `ReadFile` 由 tokio 的阻塞线程池执行）。
fn take_file(owned: &mut OwnedHandle) -> tokio::fs::File {
    // 用 `dup` 语义避免把 `OwnedHandle` 移走：这里 read 端只此一份，直接复制句柄。
    let duplicated = owned.try_clone().expect("复制管道读端句柄");
    let std_file = std::fs::File::from(duplicated);
    tokio::fs::File::from_std(std_file)
}

/// 创建匿名管道：读端不可继承，写端可继承。
fn make_pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let mut read = HANDLE::default();
    let mut write = HANDLE::default();
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: true.into(),
    };
    // SAFETY: 两个输出指针都是栈上有效变量；安全属性只在调用期内使用。
    unsafe {
        CreatePipe(&mut read, &mut write, Some(&attributes as *const _), 0)
            .map_err(|error| io::Error::other(format!("CreatePipe failed: {error}")))?;
    }
    // SAFETY: `read` 是刚创建的有效句柄，调用后仍由本函数持有。
    unsafe {
        windows::Win32::Foundation::SetHandleInformation(read, 1, HANDLE_FLAGS(0))
            .map_err(|error| io::Error::other(format!("SetHandleInformation failed: {error}")))?;
    }
    // SAFETY: 句柄所有权转交 OwnedHandle，之后由 drop 关闭。
    Ok(unsafe {
        (
            OwnedHandle::from_raw_handle(read.0 as _),
            OwnedHandle::from_raw_handle(write.0 as _),
        )
    })
}

/// 打开 `NUL` 设备（与 `Stdio::null()` 等价）。
fn open_nul() -> io::Result<OwnedHandle> {
    let mut path: Vec<u16> = OsStr::new("NUL").encode_wide().collect();
    path.push(0);
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: true.into(),
    };
    // GENERIC_READ | GENERIC_WRITE；share 全开；OPEN_EXISTING。
    // SAFETY: 路径缓冲区以 NUL 结尾且在调用期内有效。
    let handle = unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            0x8000_0000 | 0x4000_0000,
            FILE_SHARE_MODE(0x1 | 0x2),
            Some(&attributes as *const _),
            FILE_CREATION_DISPOSITION(3),
            FILE_FLAGS_AND_ATTRIBUTES(0x80), // FILE_ATTRIBUTE_NORMAL
            None,
        )
        .map_err(|error| io::Error::other(format!("打开 NUL 失败: {error}")))?
    };
    // SAFETY: 句柄所有权转交 OwnedHandle。
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0 as _) })
}

/// 构造环境块（UTF-16，双 NUL 结尾）。
///
/// `explicit=true`：只包含 `command` 显式设置的变量（std 的 `env_clear + envs`）。
/// `explicit=false`：父进程环境 + 显式覆盖（std 的默认语义）；名字按不区分大小写去重。
fn build_env_block(envs: &[(OsString, Option<OsString>)], explicit: bool) -> Option<Vec<u16>> {
    use std::collections::BTreeMap;

    // 键用大写做去重键，保留原始大小写用于落块。
    let mut merged: BTreeMap<String, (OsString, OsString)> = BTreeMap::new();
    if !explicit {
        for (key, value) in std::env::vars_os() {
            let id = key.to_string_lossy().to_ascii_uppercase();
            merged.insert(id, (key, value));
        }
    }
    for (key, value) in envs {
        let id = key.to_string_lossy().to_ascii_uppercase();
        match value {
            Some(value) => {
                merged.insert(id, (key.clone(), value.clone()));
            }
            None => {
                merged.remove(&id);
            }
        }
    }
    // 空环境块也必须给出（std 在 env_clear 且无显式变量时传一个双 NUL 块）。
    let mut block: Vec<u16> = Vec::new();
    for (_, (key, value)) in merged {
        block.extend(key.encode_wide());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    Some(block)
}

/// MSVC 参数转义：与 std 在 Windows 上的 `append_arg` 同一套规则。
///
/// `force_quotes`：std 对程序名（argv[0]）恒加引号，对普通参数只在必要时加。
fn append_arg(line: &mut Vec<u16>, arg: &OsStr, force_quotes: bool) {
    const SPACE: u16 = b' ' as u16;
    const TAB: u16 = b'\t' as u16;
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;

    let wide: Vec<u16> = arg.encode_wide().collect();
    // 引号本身**不**触发外层引号（std 只对空串/空格/制表符/程序名加引号），
    // 但引号字符永远要写成 `\"`，且它前面的反斜杠要翻倍。
    let needs_quotes =
        force_quotes || wide.is_empty() || wide.iter().any(|&c| c == SPACE || c == TAB);
    if needs_quotes {
        line.push(QUOTE);
    }
    let mut backslashes = 0usize;
    for &c in &wide {
        if c == BACKSLASH {
            backslashes += 1;
            line.push(c);
        } else if c == QUOTE {
            // 引号前的反斜杠必须翻倍（2n），再写 `\"`。
            for _ in 0..backslashes {
                line.push(BACKSLASH);
            }
            line.push(BACKSLASH);
            line.push(QUOTE);
            backslashes = 0;
        } else {
            backslashes = 0;
            line.push(c);
        }
    }
    // 结尾反斜杠也要翻倍，避免把收尾引号转义掉（只在确实加了外层引号时）。
    if needs_quotes {
        for _ in 0..backslashes {
            line.push(BACKSLASH);
        }
        line.push(QUOTE);
    }
}

/// 关闭句柄（供 Drop 之外的显式路径使用）。
#[allow(dead_code)]
fn close(handle: HANDLE) {
    // SAFETY: 调用方保证句柄未被其他所有者持有。
    unsafe {
        let _ = CloseHandle(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn argv_line(args: &[&str]) -> String {
        let mut line = Vec::new();
        for (index, arg) in args.iter().enumerate() {
            if index > 0 {
                line.push(b' ' as u16);
            }
            append_arg(&mut line, OsStr::new(arg), index == 0);
        }
        String::from_utf16_lossy(&line)
    }

    /// 引号规则必须与 std 一致；这几条覆盖了最容易出错的形态。
    #[test]
    fn quoting_matches_msvc_rules() {
        // 程序名恒加引号（std 的 force_quotes）。
        assert_eq!(
            argv_line(&["powershell", "-NoProfile"]),
            "\"powershell\" -NoProfile"
        );
        assert_eq!(argv_line(&["plain"]), "\"plain\"");
        assert_eq!(argv_line(&["a b"]), "\"a b\"");
        assert_eq!(argv_line(&[""]), "\"\"");
        assert_eq!(argv_line(&["a\"b"]), "\"a\\\"b\"");
        // 普通参数里的引号不触发外层引号，只写成 `\"`（与 std 一致）。
        assert_eq!(argv_line(&["prog", "a\"b"]), "\"prog\" a\\\"b");
        // 结尾反斜杠：2n 个反斜杠 + 收尾引号
        assert_eq!(
            argv_line(&[r"C:\dir with space\"]),
            "\"C:\\dir with space\\\\\""
        );
        assert_eq!(argv_line(&["中文 参数"]), "\"中文 参数\"");
    }

    /// 挂起创建 → 进 Job → 恢复：spawn 返回时子进程必须已经在作业里。
    #[tokio::test]
    async fn spawn_binds_job_before_returning() {
        let dir = std::env::temp_dir();
        let mut command = tokio::process::Command::new("cmd");
        command.args(["/C", "echo win-spawn-ok"]).current_dir(&dir);
        let job = crate::sandbox::job::ExecJob::new().expect("创建 job");
        let mut child = spawn(&command, false, Some(&job)).expect("CreateProcessW 应成功");
        assert!(job.is_bound(), "spawn 返回时子进程必须已加入作业对象");
        let mut stdout = child.take_stdout().expect("stdout 存在");
        let mut text = String::new();
        use tokio::io::AsyncReadExt;
        stdout.read_to_string(&mut text).await.expect("读 stdout");
        let code = child.wait().await.expect("等待退出");
        assert_eq!(code, 0, "stdout={text}");
        assert!(text.contains("win-spawn-ok"), "stdout={text:?}");
        assert!(job.terminate(), "作业内进程应可被终止");
    }

    /// 句柄继承收紧的**对照取证**：父进程开一个可继承文件句柄，子进程拿句柄号去写。
    ///
    /// - 收紧前（`bInheritHandles=TRUE`，无属性列表）→ 子进程能写 → `INHERITED`
    /// - 收紧后（`HANDLE_LIST` 只含 3 个标准句柄）→ 无效句柄 → `BLOCKED`
    #[tokio::test]
    async fn handle_inheritance_is_restricted() {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows::Win32::Security::SECURITY_ATTRIBUTES;
        use windows::Win32::Storage::FileSystem::{
            CreateFileW, FILE_CREATION_DISPOSITION, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE,
        };

        let dir = std::env::temp_dir().join(format!("marguerite-handle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let probe = dir.join("probe.txt");
        let mut path: Vec<u16> = probe.as_os_str().encode_wide().collect();
        path.push(0);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: true.into(),
        };
        // GENERIC_READ | GENERIC_WRITE，share 全开，CREATE_ALWAYS。
        let raw = unsafe {
            CreateFileW(
                PCWSTR(path.as_ptr()),
                0x8000_0000 | 0x4000_0000,
                FILE_SHARE_MODE(0x1 | 0x2 | 0x4),
                Some(&attributes as *const _),
                FILE_CREATION_DISPOSITION(2),
                FILE_FLAGS_AND_ATTRIBUTES(0x80),
                None,
            )
        }
        .expect("创建可继承文件句柄");
        let handle = unsafe { OwnedHandle::from_raw_handle(raw.0 as _) };
        let handle_value = handle.as_raw_handle() as usize;

        let script = dir.join("write-handle.ps1");
        std::fs::write(
            &script,
            r#"param([int]$Handle)
try {
  $safe = New-Object Microsoft.Win32.SafeHandles.SafeFileHandle([IntPtr]$Handle, $false)
  $stream = New-Object System.IO.FileStream($safe, [System.IO.FileAccess]::Write)
  $bytes = [Text.Encoding]::ASCII.GetBytes('PING')
  $stream.Write($bytes, 0, $bytes.Length)
  $stream.Flush()
  'INHERITED'
} catch { 'BLOCKED' }
"#,
        )
        .unwrap();

        let before = run_handle_probe(&script, handle_value, false).await;
        let after = run_handle_probe(&script, handle_value, true).await;
        println!("HANDLE_PROBE before(no-list)={before:?} after(list)={after:?}");
        assert!(
            before.contains("INHERITED"),
            "夹具失效：收紧前本应能写入继承句柄，实际={before:?}"
        );
        assert!(
            after.contains("BLOCKED"),
            "收紧后子进程仍拿到父进程句柄: {after:?}"
        );
        drop(handle);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 用指定 spawn 方式跑句柄探针脚本，返回子进程 stdout。
    async fn run_handle_probe(script: &Path, handle: usize, restrict: bool) -> String {
        let mut command = tokio::process::Command::new("powershell");
        command
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .arg(handle.to_string())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = if restrict {
            spawn(&command, false, None)
        } else {
            spawn_unrestricted_for_test(&command, false, None)
        }
        .expect("spawn 句柄探针");
        let mut out = String::new();
        use tokio::io::AsyncReadExt;
        let mut stdout = child.take_stdout().expect("stdout");
        stdout.read_to_string(&mut out).await.expect("读 stdout");
        let _ = child.wait().await;
        out
    }

    // ===== AppContainer 取证（Step 3）：一条基础正控 + 一条手动对称性取证 =====

    /// AppContainer 取证共用同一个 profile 名，并行跑时会互相删 profile（后者报 `0x80070002`）。
    /// 这把进程内锁只串行化取证用例，不涉及生产路径。
    static AC_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn ac_serial() -> std::sync::MutexGuard<'static, ()> {
        AC_SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// AppContainer 专用文件名（与安装/卸载测试共用同一名字）。
    fn ac_name() -> Vec<u16> {
        let mut wide: Vec<u16> = "marguerite.rustexec".encode_utf16().collect();
        wide.push(0);
        wide
    }

    /// AppContainer profile 守卫：`install` 装上，`Drop` 卸掉。
    ///
    /// 正控默认跑，因此异常路径（断言失败/panic）也必须清掉 profile，否则会在机器上留包目录。
    struct AppContainerProfileGuard;

    impl AppContainerProfileGuard {
        fn install() -> Self {
            use windows::Win32::Security::Isolation::CreateAppContainerProfile;
            let name = ac_name();
            // 已存在时返回 ERROR_ALREADY_EXISTS，对取证没有影响。
            let _ = unsafe {
                CreateAppContainerProfile(
                    PCWSTR(name.as_ptr()),
                    PCWSTR(name.as_ptr()),
                    PCWSTR(name.as_ptr()),
                    None,
                )
            };
            Self
        }
    }

    impl Drop for AppContainerProfileGuard {
        fn drop(&mut self) {
            ac_delete_profile();
        }
    }

    /// 派生 AppContainer SID（要求 profile 已装）。
    fn ac_derive_sid() -> PSID {
        use windows::Win32::Security::Isolation::DeriveAppContainerSidFromAppContainerName;
        let name = ac_name();
        unsafe { DeriveAppContainerSidFromAppContainerName(PCWSTR(name.as_ptr())) }
            .expect("DeriveAppContainerSidFromAppContainerName")
    }

    fn ac_delete_profile() {
        use windows::Win32::Security::Isolation::DeleteAppContainerProfile;
        let name = ac_name();
        let _ = unsafe { DeleteAppContainerProfile(PCWSTR(name.as_ptr())) };
    }

    /// 用 `CreateAppContainerToken` 生成**真正的 AppContainer 主令牌**。
    ///
    /// 对照组：`DuplicateTokenEx(当前进程令牌) + SECURITY_CAPABILITIES 属性` 得到的令牌
    /// `TokenIsAppContainer=1`，但**组里没有包 SID**（实测），因此任何按包 SID 的授权都不生效。
    /// `CreateAppContainerToken(base, caps, &mut token)`：**真实签名是 3 个参数、返回 BOOL**。
    ///
    /// 之前按 2 参数（caps, out）声明，等于把 capabilities 指针当基座令牌传进去，
    /// 实测返回 0 且输出句柄是 0——这是「TokenIsAppContainer=1 但 groups 里没有包 SID」的根因。
    /// windows crate 0.62 没有该绑定；实测导出在 kernelbase.dll（userenv.dll 只有
    /// CreateAppContainerProfile），用 raw-dylib 直接链接，不需要额外 import lib。
    fn ac_create_appcontainer_token(
        base: HANDLE,
        caps: windows::Win32::Security::SECURITY_CAPABILITIES,
    ) -> HANDLE {
        #[link(name = "kernelbase", kind = "raw-dylib")]
        extern "system" {
            fn CreateAppContainerToken(
                token: HANDLE,
                capabilities: *const windows::Win32::Security::SECURITY_CAPABILITIES,
                out_token: *mut HANDLE,
            ) -> i32;
        }
        let mut token = HANDLE::default();
        let ok = unsafe { CreateAppContainerToken(base, &caps, &mut token) };
        assert!(
            ok != 0,
            "CreateAppContainerToken failed: win32={:?}",
            unsafe { windows::Win32::Foundation::GetLastError() }
        );
        assert!(!token.is_invalid(), "CreateAppContainerToken 返回空句柄");
        token
    }

    /// 起一次 AppContainer 子进程，返回 `code=N` 或 `err=...`。
    ///
    /// 固定项：`cmd /C <tail>`、绝对 application 名、cwd=NULL、`CREATE_SUSPENDED|CREATE_UNICODE_ENVIRONMENT`。
    /// `caps = None` 时必须传入**已是 AppContainer 的令牌**；此时不要再塞
    /// SECURITY_CAPABILITIES 属性，否则会覆盖令牌的包上下文。
    fn ac_spawn_once(
        label: &str,
        token: Option<HANDLE>,
        caps: Option<windows::Win32::Security::SECURITY_CAPABILITIES>,
        tail: &str,
    ) -> String {
        ac_spawn_inner(label, token, caps, tail, None)
    }

    /// 与 [`ac_spawn_once`] 相同，但允许在 `ResumeThread` 之前对子进程做一次检查
    /// （取证用：父进程直接读子进程令牌，不依赖子进程里能不能跑 `whoami`）。
    ///
    /// `caps = None` 用于**令牌自身已经是 AppContainer** 的情况：此时再塞
    /// `SECURITY_CAPABILITIES` 属性会覆盖令牌的包上下文（实测包 SID 授权全部失效）。
    fn ac_spawn_inner(
        label: &str,
        token: Option<HANDLE>,
        caps: Option<windows::Win32::Security::SECURITY_CAPABILITIES>,
        tail: &str,
        on_started: Option<&dyn Fn(HANDLE)>,
    ) -> String {
        use windows::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES;

        let mut attribute_buffer: Vec<u8> = Vec::new();
        let mut attribute_list = LPPROC_THREAD_ATTRIBUTE_LIST::default();
        if let Some(caps) = caps.as_ref() {
            let mut size = 0usize;
            unsafe {
                let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
            }
            attribute_buffer = vec![0u8; size];
            attribute_list = LPPROC_THREAD_ATTRIBUTE_LIST(
                attribute_buffer.as_mut_ptr() as *mut core::ffi::c_void
            );
            unsafe {
                InitializeProcThreadAttributeList(Some(attribute_list), 1, None, &mut size)
                    .expect("InitializeProcThreadAttributeList");
                UpdateProcThreadAttribute(
                    attribute_list,
                    0,
                    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                    Some(caps as *const _ as *const core::ffi::c_void),
                    std::mem::size_of::<windows::Win32::Security::SECURITY_CAPABILITIES>(),
                    None,
                    None,
                )
                .expect("UpdateProcThreadAttribute(SECURITY_CAPABILITIES)");
            }
        }

        let mut line: Vec<u16> = format!(r"C:\Windows\System32\cmd.exe /C {tail}")
            .encode_utf16()
            .collect();
        line.push(0);
        let application: Vec<u16> = "C:\\Windows\\System32\\cmd.exe\0".encode_utf16().collect();
        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        startup.lpAttributeList = attribute_list;

        let mut info = PROCESS_INFORMATION::default();
        // AppContainer 令牌下把 lpEnvironment 传 NULL 时，CreateProcessAsUserW
        // 在本机返回 ERROR_ENVVAR_NOT_FOUND (0x800700CB)。生产受限令牌路径一直
        // 显式构造环境块；取证路径也必须保持一致，否则会把“环境块缺失”误判成
        // AppContainer 本身不可用。
        let env_block = build_env_block(&[], false);
        let env_ptr = env_block
            .as_ref()
            .map(|block| block.as_ptr() as *const core::ffi::c_void);
        let result = unsafe {
            CreateProcessAsUserW(
                token,
                PCWSTR(application.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                env_ptr,
                PCWSTR::null(),
                &startup.StartupInfo,
                &mut info,
            )
        };
        let outcome = match result {
            Ok(()) => {
                if let Some(callback) = on_started {
                    callback(info.hProcess);
                }
                unsafe {
                    ResumeThread(info.hThread);
                    WaitForSingleObject(info.hProcess, INFINITE);
                }
                let mut code = 0u32;
                unsafe {
                    GetExitCodeProcess(info.hProcess, &mut code).expect("GetExitCodeProcess");
                    let _ = CloseHandle(info.hThread);
                    let _ = CloseHandle(info.hProcess);
                }
                format!("code={}", code as i32)
            }
            Err(error) => format!("err={error}"),
        };
        if !attribute_buffer.is_empty() {
            unsafe {
                DeleteProcThreadAttributeList(attribute_list);
            }
        }
        println!("DIAG {label}: {outcome}");
        outcome
    }

    /// 一次带 stdio 通道的 AppContainer 取证结果。
    #[derive(Debug)]
    struct AcCapture {
        code: Option<i32>,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
        note: String,
    }

    /// 用**生产同一份管道代码**（`make_pipe` / `open_nul`）起 AppContainer 子进程并取回输出。
    ///
    /// 单变量：`give_std_handles`
    /// - `false` = 复刻修复前的取证写法（无 `STARTF_USESTDHANDLES`、`bInheritHandles=false`）；
    /// - `true` = 把 NUL + stdout/stderr 三个写端通过 `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`
    ///   交给子进程（`bInheritHandles=true`），父进程立刻关写端后读满两根读端。
    ///
    /// 除这一点外，其余与 [`ac_spawn_inner`] 完全一致（同一个 profile、同一套能力属性）。
    fn ac_spawn_capture(
        label: &str,
        token: Option<HANDLE>,
        caps: Option<windows::Win32::Security::SECURITY_CAPABILITIES>,
        tail: &str,
        give_std_handles: bool,
        cwd: Option<&std::path::Path>,
    ) -> AcCapture {
        use std::io::Read;
        use windows::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES;
        let caps_ref = caps.as_ref();

        let (out_read, out_write) = make_pipe().expect("stdout 管道");
        let (err_read, err_write) = make_pipe().expect("stderr 管道");
        let nul = open_nul().expect("stdin NUL");
        let std_handles: [HANDLE; 3] = [
            HANDLE(nul.as_raw_handle()),
            HANDLE(out_write.as_raw_handle()),
            HANDLE(err_write.as_raw_handle()),
        ];

        let attribute_count = u32::from(give_std_handles) + u32::from(caps_ref.is_some());
        let mut attribute_buffer: Vec<u8> = Vec::new();
        let mut attribute_list = LPPROC_THREAD_ATTRIBUTE_LIST::default();
        if attribute_count > 0 {
            let mut size = 0usize;
            unsafe {
                let _ = InitializeProcThreadAttributeList(None, attribute_count, None, &mut size);
            }
            assert!(size > 0, "InitializeProcThreadAttributeList 未返回大小");
            attribute_buffer = vec![0u8; size];
            attribute_list = LPPROC_THREAD_ATTRIBUTE_LIST(
                attribute_buffer.as_mut_ptr() as *mut core::ffi::c_void
            );
            unsafe {
                InitializeProcThreadAttributeList(
                    Some(attribute_list),
                    attribute_count,
                    None,
                    &mut size,
                )
                .expect("InitializeProcThreadAttributeList");
                // HANDLE_LIST 必须排在 SECURITY_CAPABILITIES 之前。
                if give_std_handles {
                    UpdateProcThreadAttribute(
                        attribute_list,
                        0,
                        PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                        Some(std_handles.as_ptr() as *const core::ffi::c_void),
                        std::mem::size_of_val(&std_handles),
                        None,
                        None,
                    )
                    .expect("UpdateProcThreadAttribute(HANDLE_LIST)");
                }
                if let Some(caps) = caps_ref {
                    UpdateProcThreadAttribute(
                        attribute_list,
                        0,
                        PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                        Some(caps as *const _ as *const core::ffi::c_void),
                        std::mem::size_of_val(caps),
                        None,
                        None,
                    )
                    .expect("UpdateProcThreadAttribute(SECURITY_CAPABILITIES)");
                }
            }
        }

        let mut line: Vec<u16> = format!(r"C:\Windows\System32\cmd.exe /C {tail}")
            .encode_utf16()
            .collect();
        line.push(0);
        let application: Vec<u16> = "C:\\Windows\\System32\\cmd.exe\0".encode_utf16().collect();

        let mut startup = STARTUPINFOEXW::default();
        startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        startup.lpAttributeList = attribute_list;
        if give_std_handles {
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = std_handles[0];
            startup.StartupInfo.hStdOutput = std_handles[1];
            startup.StartupInfo.hStdError = std_handles[2];
        }

        let mut info = PROCESS_INFORMATION::default();
        // `lpCurrentDirectory = None` 时子进程继承父进程 cwd；取证时母进程 cwd 是工作区，
        // 低权 AppContainer 读不到它，cmd 会报 `The current directory is invalid.`。
        // 所以取证一律显式指定一个低箱可读的 cwd，别让 cwd 混进读数。
        let cwd_wide: Option<Vec<u16>> = cwd.map(|path| {
            let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
            wide.push(0);
            wide
        });
        // 同 ac_spawn_inner：AppContainer + NULL 环境块会返回 0x800700CB。
        let env_block = build_env_block(&[], false);
        let env_ptr = env_block
            .as_ref()
            .map(|block| block.as_ptr() as *const core::ffi::c_void);
        let created = unsafe {
            CreateProcessAsUserW(
                token,
                PCWSTR(application.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                give_std_handles,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                env_ptr,
                cwd_wide
                    .as_ref()
                    .map_or(PCWSTR::null(), |wide| PCWSTR(wide.as_ptr())),
                &startup.StartupInfo,
                &mut info,
            )
        };
        let created_ok = created.is_ok();
        let note = match &created {
            Ok(()) => String::new(),
            Err(error) => format!("err={error}"),
        };
        if attribute_count > 0 {
            unsafe {
                DeleteProcThreadAttributeList(attribute_list);
            }
        }
        drop(attribute_buffer);

        // 父进程必须先放掉写端，否则读端永远等不到 EOF。
        drop(nul);
        drop(out_write);
        drop(err_write);

        if !created_ok {
            let capture = AcCapture {
                code: None,
                stdout: Vec::new(),
                stderr: Vec::new(),
                note,
            };
            println!(
                "DIAG {label}: code=None stdHandles={give_std_handles} stdout=0B stderr=0B note={}",
                capture.note
            );
            return capture;
        }

        unsafe {
            ResumeThread(info.hThread);
            WaitForSingleObject(info.hProcess, INFINITE);
        }
        let mut code = 0u32;
        unsafe {
            GetExitCodeProcess(info.hProcess, &mut code).expect("GetExitCodeProcess");
            let _ = CloseHandle(info.hThread);
            let _ = CloseHandle(info.hProcess);
        }

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut out_file = std::fs::File::from(out_read);
        let mut err_file = std::fs::File::from(err_read);
        let _ = out_file.read_to_end(&mut stdout);
        let _ = err_file.read_to_end(&mut stderr);

        println!(
            "DIAG {label}: code={} stdHandles={give_std_handles} stdout={}B stderr={}B stdout_text={:?} stderr_text={:?}",
            code as i32,
            stdout.len(),
            stderr.len(),
            String::from_utf8_lossy(&stdout),
            String::from_utf8_lossy(&stderr),
        );
        AcCapture {
            code: Some(code as i32),
            stdout,
            stderr,
            note,
        }
    }

    /// **低箱 stdio 缺陷的改前/改后读数**：同一条必然失败的只读命令，唯一变量是
    /// 「子进程有没有拿到 std 句柄」。
    ///
    /// - 改前（无 std 句柄）：非 0 退出，但 stderr 长度为 0 —— 用户只看到「失败」，
    ///   看不到失败原因；
    /// - 改后（NUL + stdout/stderr 三个写端经 `HANDLE_LIST` 继承）：非 0 退出，
    ///   stderr 有文本，stdout 也通了。
    ///
    /// 不放开网络、不放开文件读权限：整条用例只多继承了三个管道句柄。
    #[test]
    fn appcontainer_child_stdio_is_captured() {
        let _serial = ac_serial();
        let _profile = AppContainerProfileGuard::install();
        let sid = ac_derive_sid();
        // 用真正的 AppContainer 主令牌，而不是「普通令牌 + SECURITY_CAPABILITIES 属性」。
        // 后者在 CreateProcessAsUserW 上会返回 ERROR_ENVVAR_NOT_FOUND (0x800700CB)；
        // 前者已被 appcontainer_token_identity_readback 证明可用。
        let primary = ac_low_token(sid);
        // `type` 读一个不存在的文件：只读操作，必然失败且错误走 stderr。
        let tail = r"echo AC-STDOUT & type C:\Windows\System32\marguerite-no-such-file.txt";

        let before = ac_spawn_capture(
            "stdio/before-no-std-handles",
            Some(primary),
            None,
            tail,
            false,
            None,
        );
        let after = ac_spawn_capture(
            "stdio/after-std-handles",
            Some(primary),
            None,
            tail,
            true,
            None,
        );
        unsafe {
            let _ = CloseHandle(primary);
        }

        assert_eq!(before.code, Some(1), "改前读数异常：{}", before.note);
        assert_eq!(
            before.stderr.len(),
            0,
            "改前竟然拿到了 stderr（缺陷不成立？）：{:?}",
            String::from_utf8_lossy(&before.stderr)
        );
        assert_eq!(before.stdout.len(), 0, "改前不该有 stdout");

        assert_eq!(after.code, Some(1), "改后读数异常：{:?}", after.note);
        assert!(
            !after.stderr.is_empty(),
            "改后仍拿不到 stderr：stdout={:?}",
            String::from_utf8_lossy(&after.stdout)
        );
        assert!(
            String::from_utf8_lossy(&after.stdout).contains("AC-STDOUT"),
            "改后 stdout 没通：{:?}",
            String::from_utf8_lossy(&after.stdout)
        );
    }

    /// 把 PSID 转成 `S-1-...` 字符串（`ConvertSidToStringSidW` 在未启用的 crate feature 里，
    /// 这里按 SID 二进制布局自己拼，只用于取证）。
    fn ac_sid_string(sid: PSID) -> String {
        unsafe {
            let raw = sid.0 as *const u8;
            let revision = *raw;
            let count = *raw.add(1) as usize;
            let mut authority: u64 = 0;
            for index in 0..6 {
                authority = (authority << 8) | *raw.add(2 + index) as u64;
            }
            let mut text = format!("S-{revision}-{authority}");
            for index in 0..count {
                let value = std::ptr::read_unaligned(raw.add(8 + index * 4) as *const u32);
                text.push_str(&format!("-{value}"));
            }
            text
        }
    }

    /// 低权 AppContainer 令牌：**先** `CreateRestrictedToken(LUA_TOKEN | DISABLE_MAX_PRIVILEGE)`
    /// 得到非管理员基座，**再** `CreateAppContainerToken(base, caps)`（包 SID 进 `TokenGroups`），
    /// 最后把完整性级别设成 Low。
    ///
    /// 实测约束：`LUA_TOKEN` 不能与受限 SID 列表同时用，包 SID 也不能进受限列表
    /// （都是 `E_INVALIDARG`），所以非管理员化只靠 `LUA_TOKEN`（管理员组变 deny-only）。
    fn ac_low_token(package_sid: PSID) -> HANDLE {
        use windows::Win32::Security::{
            TokenIntegrityLevel, WinLowLabelSid, LUA_TOKEN, SECURITY_CAPABILITIES,
            TOKEN_MANDATORY_LABEL,
        };
        let mut process_token = HANDLE::default();
        unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY | TOKEN_DUPLICATE,
                &mut process_token,
            )
        }
        .expect("OpenProcessToken");
        let mut restricted = HANDLE::default();
        unsafe {
            CreateRestrictedToken(
                process_token,
                DISABLE_MAX_PRIVILEGE | LUA_TOKEN,
                None,
                None,
                None,
                &mut restricted,
            )
        }
        .expect("CreateRestrictedToken");
        unsafe {
            let _ = CloseHandle(process_token);
        }

        let caps = SECURITY_CAPABILITIES {
            AppContainerSid: package_sid,
            ..Default::default()
        };
        let primary = ac_create_appcontainer_token(restricted, caps);
        unsafe {
            let _ = CloseHandle(restricted);
        }

        // 完整性级别 Low：TOKEN_MANDATORY_LABEL 后面紧跟 SID。
        let mut buffer = vec![0u8; std::mem::size_of::<TOKEN_MANDATORY_LABEL>() + 16];
        let sid_ptr = unsafe {
            buffer
                .as_mut_ptr()
                .add(std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as usize)
        };
        let mut sid_size = 16u32;
        unsafe {
            CreateWellKnownSid(
                WinLowLabelSid,
                None,
                Some(PSID(sid_ptr as *mut core::ffi::c_void)),
                &mut sid_size,
            )
        }
        .expect("CreateWellKnownSid(WinLowLabelSid)");
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: PSID(sid_ptr as *mut core::ffi::c_void),
                Attributes: 0x20, // SE_GROUP_INTEGRITY
            },
        };
        unsafe {
            std::ptr::write(buffer.as_mut_ptr().cast::<TOKEN_MANDATORY_LABEL>(), label);
            SetTokenInformation(
                primary,
                TokenIntegrityLevel,
                buffer.as_ptr() as *const core::ffi::c_void,
                buffer.len() as u32,
            )
        }
        .expect("SetTokenInformation(TokenIntegrityLevel)");
        primary
    }

    /// **正控（默认跑）**：低权 AppContainer 令牌确实带包身份。
    ///
    /// 用 `GetTokenInformation` 直读父/子令牌的 `TokenIsAppContainer` 与 `TokenAppContainerSid`，
    /// 断言 SID 非空且与 `DeriveAppContainerSidFromAppContainerName` 逐字节相等。
    /// 不写持久状态（profile 由 guard 删除）；不碰任何目录 ACL。
    #[test]
    fn appcontainer_token_identity_readback() {
        use windows::Win32::Security::{
            GetLengthSid, GetTokenInformation, TokenAppContainerSid, TokenCapabilities,
            TokenIsAppContainer, TokenIsLessPrivilegedAppContainer, TOKEN_APPCONTAINER_INFORMATION,
            TOKEN_GROUPS, TOKEN_INFORMATION_CLASS,
        };

        let _serial = ac_serial();
        let _profile = AppContainerProfileGuard::install();
        let sid = ac_derive_sid();
        let derived = ac_sid_string(sid);
        let low = ac_low_token(sid);
        println!("IDENTITY derived-sid={derived}");

        let flag = |token: HANDLE, class: TOKEN_INFORMATION_CLASS| -> String {
            let mut needed = 0u32;
            // 先查所需大小；不支持的信息类会在这里返回 `E_INVALIDARG`。
            let _ = unsafe { GetTokenInformation(token, class, None, 0, &mut needed) };
            if needed == 0 {
                return "unsupported(size=0)".to_string();
            }
            let mut value: u32 = 0;
            let mut ret = 0u32;
            let ok = unsafe {
                GetTokenInformation(
                    token,
                    class,
                    Some(&mut value as *mut _ as *mut core::ffi::c_void),
                    std::mem::size_of::<u32>() as u32,
                    &mut ret,
                )
            };
            match ok {
                Ok(()) => format!("raw=0x{value:08x} size={ret}"),
                Err(error) => format!("error={error}"),
            }
        };
        let sid_of = |token: HANDLE| -> String {
            let mut needed = 0u32;
            let _ =
                unsafe { GetTokenInformation(token, TokenAppContainerSid, None, 0, &mut needed) };
            if needed == 0 {
                return "unsupported(size=0)".to_string();
            }
            let mut buffer = vec![0u8; needed as usize];
            let ok = unsafe {
                GetTokenInformation(
                    token,
                    TokenAppContainerSid,
                    Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
                    needed,
                    &mut needed,
                )
            };
            let info = unsafe { &*(buffer.as_ptr() as *const TOKEN_APPCONTAINER_INFORMATION) };
            match ok {
                Ok(()) if info.TokenAppContainer.0.is_null() => "empty(null)".to_string(),
                Ok(()) => {
                    let text = ac_sid_string(info.TokenAppContainer);
                    let len = unsafe { GetLengthSid(info.TokenAppContainer) };
                    let bytes = unsafe {
                        std::slice::from_raw_parts(
                            info.TokenAppContainer.0 as *const u8,
                            len as usize,
                        )
                    };
                    let derived_bytes =
                        unsafe { std::slice::from_raw_parts(sid.0 as *const u8, len as usize) };
                    format!(
                        "{text} byte_equal_derived={} len={len}",
                        bytes == derived_bytes
                    )
                }
                Err(error) => format!("error={error}"),
            }
        };
        let caps = |token: HANDLE| -> String {
            let mut needed = 0u32;
            let _ = unsafe { GetTokenInformation(token, TokenCapabilities, None, 0, &mut needed) };
            if needed == 0 {
                return "size=0".to_string();
            }
            let mut buffer = vec![0u8; needed as usize];
            let ok = unsafe {
                GetTokenInformation(
                    token,
                    TokenCapabilities,
                    Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
                    needed,
                    &mut needed,
                )
            };
            match ok {
                Ok(()) => {
                    let groups = unsafe { &*(buffer.as_ptr() as *const TOKEN_GROUPS) };
                    format!("count={}", groups.GroupCount)
                }
                Err(error) => format!("error={error}"),
            }
        };

        let describe = |token: HANDLE| {
            format!(
                "isAppContainer={} appContainerSid={} isLPAC={} caps={}",
                flag(token, TokenIsAppContainer),
                sid_of(token),
                flag(token, TokenIsLessPrivilegedAppContainer),
                caps(token),
            )
        };
        let token_summary = describe(low);
        println!("IDENTITY token {token_summary}");
        assert!(
            token_summary.contains("isAppContainer=raw=0x00000001"),
            "父令牌不是 AppContainer：{token_summary}"
        );
        assert!(
            token_summary.contains("byte_equal_derived=true"),
            "父令牌包 SID 缺失或与派生 SID 不一致：{token_summary}"
        );

        let on_started = |process: HANDLE| {
            let mut token = HANDLE::default();
            unsafe {
                OpenProcessToken(process, TOKEN_QUERY, &mut token).expect("子进程令牌");
            }
            let summary = describe(token);
            println!("IDENTITY child {summary}");
            assert!(
                summary.contains("isAppContainer=raw=0x00000001"),
                "子令牌不是 AppContainer：{summary}"
            );
            assert!(
                summary.contains("byte_equal_derived=true"),
                "子令牌包 SID 缺失或与派生 SID 不一致：{summary}"
            );
            unsafe {
                let _ = CloseHandle(token);
            }
        };
        let outcome = ac_spawn_inner(
            "identity/child",
            Some(low),
            None,
            "echo AC",
            Some(&on_started),
        );
        println!("IDENTITY child-outcome={outcome}");
        unsafe {
            let _ = CloseHandle(low);
        }
    }

    /// **正控（默认跑）**：受限令牌能起进程、能写临时目录、写系统目录被拒。
    ///
    /// 走生产同款 `RestrictedToken`（`CreateRestrictedToken(DISABLE_MAX_PRIVILEGE)` + 限制 SID），
    /// 不写持久状态：临时文件在 `%TEMP%` 下自建自删，系统目录只做一次**预期失败**的写尝试。
    #[test]
    fn restricted_token_write_scope() {
        let _serial = ac_serial();
        let token = RestrictedToken::new().expect("受限令牌");
        let handle = HANDLE(token.handle.as_raw_handle());

        let echo = ac_spawn_capture(
            "restricted/echo",
            Some(handle),
            None,
            "echo RESTRICTED-OK",
            true,
            None,
        );
        assert_eq!(echo.code, Some(0), "受限令牌起进程失败: {echo:?}");
        assert!(String::from_utf8_lossy(&echo.stdout).contains("RESTRICTED-OK"));

        let temp_dir = std::env::temp_dir().join("marguerite-restricted-probe");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).expect("建临时目录");
        let temp_file = temp_dir.join("out.txt");
        let write_temp = format!(r#"echo ok> "{}""#, temp_file.display());
        let temp = ac_spawn_capture(
            "restricted/temp",
            Some(handle),
            None,
            &write_temp,
            true,
            Some(&temp_dir),
        );
        assert_eq!(temp.code, Some(0), "写临时目录失败: {temp:?}");
        assert!(temp_file.exists(), "临时目录写入后文件不存在");

        let system_file = r"C:\Windows\marguerite-restricted-probe.txt";
        let write_system = format!(r"echo ok> {system_file}");
        let system = ac_spawn_capture(
            "restricted/system",
            Some(handle),
            None,
            &write_system,
            true,
            None,
        );
        assert_ne!(system.code, Some(0), "写系统目录不应成功: {system:?}");
        assert!(
            !std::path::Path::new(system_file).exists(),
            "系统目录不应留下文件"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    /// **正控（默认跑）**：AppContainer 令牌能把子进程起起来。
    ///
    /// 这是 AppContainer 路线唯一的基础正控，断言只有一条：子进程退出码为 0。
    /// 它不写持久系统状态（profile 由 `AppContainerProfileGuard` 在 Drop 里删除），
    /// 也不改本进程的令牌属性，因此可以进默认回归。
    ///
    /// 历史上这条正控曾长期报 `0x80070003`，根因是 `lpApplicationName` 用了 raw string
    /// （`r"...cmd.exe\0"` 里的 `\0` 是字面两字符，不是 NUL），与 AppContainer 无关。
    #[test]
    fn appcontainer_spawn_is_positive_control() {
        let _serial = ac_serial();
        let _profile = AppContainerProfileGuard::install();
        let sid = ac_derive_sid();
        // 同上：真正的 AppContainer 主令牌；不要再塞 SECURITY_CAPABILITIES 属性。
        let primary = ac_low_token(sid);
        let outcome = ac_spawn_once(
            "appcontainer/positive-control",
            Some(primary),
            None,
            "echo AC",
        );
        unsafe {
            let _ = CloseHandle(primary);
        }
        assert_eq!(
            outcome, "code=0",
            "AppContainer 起进程失败（{outcome}）：先确认系统未禁用 AppContainer，再查组装是否回归"
        );
    }

    /// 读子进程令牌里的特权列表（父进程侧读取，不依赖子进程能跑什么工具）。
    fn token_privileges(process: HANDLE) -> Vec<String> {
        use windows::Win32::Security::{LookupPrivilegeNameW, TokenPrivileges, TOKEN_PRIVILEGES};

        let mut token = HANDLE::default();
        unsafe {
            if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_err() {
                return vec!["<open-token-failed>".into()];
            }
        }
        let mut needed = 0u32;
        unsafe {
            let _ = GetTokenInformation(token, TokenPrivileges, None, 0, &mut needed);
        }
        if needed == 0 {
            unsafe {
                let _ = CloseHandle(token);
            }
            return vec!["<no-size>".into()];
        }
        let mut buffer = vec![0u8; needed as usize];
        let queried = unsafe {
            GetTokenInformation(
                token,
                TokenPrivileges,
                Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
                needed,
                &mut needed,
            )
        };
        if queried.is_err() {
            unsafe {
                let _ = CloseHandle(token);
            }
            return vec!["<query-failed>".into()];
        }
        let mut names = Vec::new();
        unsafe {
            let privileges = &*(buffer.as_ptr().cast::<TOKEN_PRIVILEGES>());
            let entries = std::slice::from_raw_parts(
                privileges.Privileges.as_ptr(),
                privileges.PrivilegeCount as usize,
            );
            for entry in entries {
                let mut name = vec![0u16; 256];
                let mut length = name.len() as u32;
                if LookupPrivilegeNameW(
                    None,
                    &entry.Luid,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                )
                .is_ok()
                {
                    names.push(String::from_utf16_lossy(&name[..length as usize]));
                }
            }
            let _ = CloseHandle(token);
        }
        names
    }

    /// **「超集」证据**：`TOKEN=restricted` 与 `NET=appcontainer` 同时成立时，Step 2 的三条拦截读数仍然成立。
    ///
    /// 只在 AppContainer 子进程里跑，不依赖管理员：断言的是「被拒」，不是「能写」。
    #[test]
    fn appcontainer_plus_restricted_keeps_step2_denials() {
        use windows::Win32::Security::SECURITY_CAPABILITIES;

        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let probe_file = format!(r"{system_root}\marguerite-ac-probe.txt");
        let _ = std::fs::remove_file(&probe_file);

        let _serial = ac_serial();
        let _profile = AppContainerProfileGuard::install();
        let sid = ac_derive_sid();
        let caps = SECURITY_CAPABILITIES {
            AppContainerSid: sid,
            ..Default::default()
        };
        let restricted = RestrictedToken::new().expect("受限令牌");
        // 把受限令牌再包成真正的 AppContainer 主令牌；不要走「普通令牌 + 属性」路径。
        let token = ac_create_appcontainer_token(HANDLE(restricted.handle.as_raw_handle()), caps);

        let privileges: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
        let start = ac_spawn_inner(
            "ac+restricted/start",
            Some(token),
            None,
            "echo AC",
            Some(&|process| {
                *privileges.borrow_mut() = token_privileges(process);
            }),
        );
        let write_windows = ac_spawn_once(
            "ac+restricted/write-windows",
            Some(token),
            None,
            r"echo x>%SystemRoot%\marguerite-ac-probe.txt",
        );
        let reg_hklm = ac_spawn_once(
            "ac+restricted/reg-hklm",
            Some(token),
            None,
            r"%SystemRoot%\System32\reg.exe add HKLM\Software\MargueriteAcProbe /v P /d 1 /f >nul",
        );
        unsafe {
            let _ = CloseHandle(token);
        }
        let observed = privileges.borrow().clone();
        println!("DIAG ac+restricted/privileges: {observed:?}");

        // 清理：万一断言没拦住，副作用也不许留在系统里。
        let _ = std::fs::remove_file(&probe_file);
        let reg_exe = format!(r"{system_root}\System32\reg.exe");
        let _ = std::process::Command::new(&reg_exe)
            .args(["delete", r"HKLM\Software\MargueriteAcProbe", "/f"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();

        assert_eq!(start, "code=0", "叠加受限令牌后进程起不来：{start}");
        assert_ne!(
            write_windows, "code=0",
            "叠加后仍能写 %SystemRoot%：{write_windows}"
        );
        assert!(
            !std::path::Path::new(&probe_file).exists(),
            "探针文件真的被写出来了：{probe_file}"
        );
        assert_ne!(reg_hklm, "code=0", "叠加后仍能写 HKLM：{reg_hklm}");
        assert!(
            observed
                .iter()
                .any(|name| name == "SeChangeNotifyPrivilege"),
            "叠加后连 SeChangeNotifyPrivilege 都没了：{observed:?}"
        );
        assert_eq!(observed.len(), 1, "叠加后仍持有额外特权：{observed:?}");
    }
}
