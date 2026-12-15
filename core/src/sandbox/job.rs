//! Rust `security::exec` 子进程的 Windows Job Object 绑定。
//!
//! # 作用与边界（诚实）
//!
//! - **作用**：把 exec 派生的子进程及其后代纳入同一作业对象；超时 / 取消时用
//!   `TerminateJobObject` 一次性终止整棵树。比 `taskkill /T` 可靠：不受 PID 复用、
//!   父进程先退出导致孙进程被重新挂载的影响。
//! - **边界**：Job Object **不是安全隔离边界**。它不限制文件系统、网络、注册表访问，
//!   因此能力报告里 `rustExecIsolated` 仍必须是 `false`（不能因为套了 Job 就说已隔离）。
//! - **受限令牌 / AppContainer 为什么没在这里做**：两者都必须在**创建进程那一刻**
//!   提供令牌或 `STARTUPINFOEX` 属性列表（`PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES`）。
//!   `std::process::Command` 与 `tokio::process::Command` 都没有这个入口，
//!   只能改用 `CreateProcessAsUserW` 自行重建 spawn 路径（命令行 quoting、环境块、
//!   stdio 管道、异步等待），属于独立工作量；见设计文档「未实现」栏。
//!
//! 绑定失败不阻断执行（记 warn 并退回原有 `taskkill /T` 路径），避免因作业对象
//! 权限差异让正常命令无法执行。

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };

    /// 一个 exec 专用作业对象；`drop` 时关闭句柄。
    pub struct ExecJob {
        job: HANDLE,
        bound: AtomicBool,
    }

    // SAFETY: HANDLE 是进程级内核句柄，可在任意线程关闭；本结构只在单次 exec 的
    // 所有权内移动（跨 await 存放），无并发读写竞争（bound 是原子）。
    unsafe impl Send for ExecJob {}
    // SAFETY: 共享引用只用于 `is_bound`（原子读）与 `AssignProcessToJobObject` /
    // `TerminateJobObject`（内核句柄操作本身线程安全）；句柄只在 Drop 中关闭一次，
    // 而借用方（ProcessTreeGuard）的生命周期受编译器约束短于本结构。取消路径的
    // 守卫要跨 await 持有 `&ExecJob`，缺了 Sync 会让整个执行 future 不再是 Send。
    unsafe impl Sync for ExecJob {}

    impl ExecJob {
        /// 创建匿名作业对象。失败返回 `None`（调用方退回 taskkill 路径）。
        pub fn new() -> Option<Self> {
            // SAFETY: 安全属性 None（默认）、名称为 null PCWSTR（匿名 Job）。
            match unsafe { CreateJobObjectW(None, PCWSTR::null()) } {
                Ok(job) => Some(Self {
                    job,
                    bound: AtomicBool::new(false),
                }),
                Err(error) => {
                    tracing::warn!(%error, "创建 Rust exec 作业对象失败，超时清理退回 taskkill");
                    None
                }
            }
        }

        /// 把刚 spawn 的子进程加入作业对象。`raw_process_handle` 来自
        /// `tokio::process::Child::raw_handle()`。
        pub fn assign(&self, raw_process_handle: isize) -> bool {
            let process = HANDLE(raw_process_handle as *mut core::ffi::c_void);
            // SAFETY: 进程句柄来自刚 spawn 的子进程，调用期间仍有效。
            match unsafe { AssignProcessToJobObject(self.job, process) } {
                Ok(()) => {
                    self.bound.store(true, Ordering::Relaxed);
                    true
                }
                Err(error) => {
                    tracing::warn!(%error, "把 Rust exec 子进程加入作业对象失败");
                    false
                }
            }
        }

        /// 进程是否确实进了作业（没进去就不能用 `terminate` 代替 taskkill）。
        pub fn is_bound(&self) -> bool {
            self.bound.load(Ordering::Relaxed)
        }

        /// 终止作业内全部进程。返回是否确认成功。
        pub fn terminate(&self) -> bool {
            // SAFETY: `self.job` 是自有有效句柄，调用期间不会被关闭。
            match unsafe { TerminateJobObject(self.job, 1) } {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(%error, "TerminateJobObject 失败");
                    false
                }
            }
        }
    }

    impl Drop for ExecJob {
        fn drop(&mut self) {
            // SAFETY: 仅关闭一次自有句柄。**未**设置 KILL_ON_JOB_CLOSE，所以正常结束
            // （exec 返回成功）不会误杀用户有意留在后台的进程——与改造前行为一致。
            unsafe {
                let _ = CloseHandle(self.job);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// 非 Windows 占位：Unix 已用 `process_group(0)` + 进程组信号杀树。
    pub struct ExecJob;

    impl ExecJob {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn assign(&self, _raw_process_handle: isize) -> bool {
            false
        }
        pub fn is_bound(&self) -> bool {
            false
        }
        pub fn terminate(&self) -> bool {
            false
        }
    }
}

pub use imp::ExecJob;

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// 作业对象必须能真的杀掉「不在自己进程树里也能被定位」的后代：
    /// 这里验证最基本的 assign + terminate 链路有效，而不是只看返回值漂亮。
    #[test]
    fn job_object_terminates_assigned_child() {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;

        let job = ExecJob::new().expect("CreateJobObjectW 应成功");
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 >NUL"])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .spawn()
            .expect("spawn cmd");
        assert!(job.assign(child.as_raw_handle() as isize), "assign 应成功");
        assert!(job.is_bound());
        assert!(job.terminate(), "TerminateJobObject 应成功");
        let status = child.wait().expect("wait");
        assert!(
            !status.success(),
            "被终止的子进程不应以成功码退出: {status:?}"
        );
    }
}
