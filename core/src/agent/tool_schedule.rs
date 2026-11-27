//! 工具批次调度：把「模型一次返回的一批工具调用」排成**并行只读批**与**串行写批**。
//!
//! # 为什么需要
//!
//! 流式主回路此前把同一批调用逐个 `execute_sequential(vec![call])`：
//! 模型一次要求读 6 个文件，就要串行等 6 次完整 IO。而 `ToolCycle::execute_parallel`
//! 早就存在，却没有一个**判定依据**说明「哪些能一起跑」——于是没人敢接。
//!
//! # 判定依据（不是拍脑袋的常量）
//!
//! 1. **副作用等级**来自 [`crate::tools::reliability::classify_tool`] 的既有白名单：
//!    - 只读（`read_file` / `grep` / `web_fetch` …）：并发重放安全，可并行；
//!    - 幂等写（`write_file` / `make_dir`）：**也不并行**。原因有二：
//!      a) 并发写的完成顺序不确定，而模型是按调用顺序读结果的；
//!      b) 写入会触发工具缓存整表失效（`ToolCache::invalidate`），并发写会让
//!      「读到的缓存」与「实际文件」出现跨调用的时序歧义。
//!    - 非幂等写（`shell_exec` / `git` / 网络提交 …）：串行，且是**屏障**。
//! 2. **先后依赖**：任何一次写都结束当前只读批。写在前的调用先完成，写在后的只读
//!    调用在下一批才发——读一定能看到前面写的终态。这比解析参数猜依赖更可靠：
//!    工具参数是自由 JSON，路径别名/相对路径/通配符无法穷举，猜错会读到旧内容。
//! 3. **独占工具**：即便被归为只读，只要它会驱动本机/浏览器/远程会话，就独占执行
//!    （它们改的是进程外状态，参数里看不出冲突）。
//! 4. **并发上限**沿用既有并发闸门 [`crate::agent::budget_policy::subagent_max_concurrent`]
//!    （env 可覆盖，硬上限 [`HARD_MAX_PARALLEL`]），不新造一个魔数。
//!
//! 因此：存在写调用时，本模块产出的批一定串行；写冲突在调度层**不可能发生**，
//! 而不是靠运行期加锁去补救。

use std::collections::HashMap;

/// 并行只读批的硬上限（防一次开出过多本地 IO / 网络请求）。
pub const HARD_MAX_PARALLEL: usize = 8;

/// 一次批执行计划。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolBatch {
    /// 本批在入参切片中的下标（按调用顺序；执行结果也必须按此顺序回填）。
    pub indices: Vec<usize>,
    /// 是否可并发执行（仅当 `indices.len() > 1` 且全为独立只读调用）。
    pub parallel: bool,
    /// 计划依据（稳定字符串，写进日志/事件，便于解释「为什么没并行」）。
    pub reason: &'static str,
}

/// 当前并行上限：复用子代理并发闸门（env `MARGUERITE_SUBAGENT_MAX_CONCURRENT`）。
pub fn max_parallel_reads() -> usize {
    crate::agent::budget_policy::subagent_max_concurrent().clamp(1, HARD_MAX_PARALLEL)
}

/// 按默认上限排批。
pub fn plan(calls: &[(String, HashMap<String, String>)]) -> Vec<ToolBatch> {
    plan_with_limit(calls, max_parallel_reads())
}

/// 按显式上限排批（测试用；生产走 [`plan`]）。
pub fn plan_with_limit(
    calls: &[(String, HashMap<String, String>)],
    max_parallel: usize,
) -> Vec<ToolBatch> {
    let limit = max_parallel.clamp(MIN_PARALLEL, HARD_MAX_PARALLEL);
    let mut batches: Vec<ToolBatch> = Vec::new();
    let mut current: Vec<usize> = Vec::new();

    for (index, (name, _args)) in calls.iter().enumerate() {
        let semantics = crate::tools::reliability::classify_tool(name);
        // 只读 + 非独占 才有资格进入并行批；其余一律「单独一批」。
        if semantics.is_read_only() && !is_exclusive(name) {
            current.push(index);
            if current.len() >= limit {
                push_read_batch(&mut batches, std::mem::take(&mut current));
            }
        } else {
            push_read_batch(&mut batches, std::mem::take(&mut current));
            batches.push(ToolBatch {
                indices: vec![index],
                parallel: false,
                reason: serial_reason(name),
            });
        }
    }
    push_read_batch(&mut batches, current);
    batches
}

fn push_read_batch(batches: &mut Vec<ToolBatch>, indices: Vec<usize>) {
    if indices.is_empty() {
        return;
    }
    // 单条只读调用也走串行路径：`execute_parallel` 会额外 spawn 一个任务，
    // 对单调用只有开销没有收益（且会让 checkpoint 的 next_index 语义变复杂）。
    let parallel = indices.len() > 1;
    batches.push(ToolBatch {
        indices,
        parallel,
        reason: if parallel {
            "independent_reads"
        } else {
            "single_read"
        },
    });
}

fn serial_reason(name: &str) -> &'static str {
    let semantics = crate::tools::reliability::classify_tool(name);
    if semantics.is_read_only() {
        "exclusive_tool"
    } else if semantics.is_idempotent() {
        "idempotent_write_serial"
    } else {
        "write_barrier"
    }
}

/// 独占工具：会驱动本机、远程会话或浏览器；参数无法证明它们互不干扰。
///
/// 与副作用白名单**正交**：一个工具可以先被归为只读，但仍因独占而不并行。
fn is_exclusive(name: &str) -> bool {
    matches!(
        name,
        "shell_exec"
            | "code_exec"
            | "terminal"
            | "terminal_backend"
            | "system_control"
            | "computer_use"
            | "computer_use_loop"
            | "computer_use_pilot"
            | "browser"
            | "browser_act"
            | "browser_actions"
            | "ssh"
            | "office_automation"
            | "blender"
    )
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 并行度的下界：至少 1 个，再按硬上限钳制。
const MIN_PARALLEL: usize = 1;

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str) -> (String, HashMap<String, String>) {
        (name.to_string(), HashMap::new())
    }

    #[test]
    fn independent_reads_run_in_one_batch() {
        let calls = vec![
            call("read_file"),
            call("grep"),
            call("web_fetch"),
            call("list_dir"),
        ];
        let batches = plan_with_limit(&calls, 8);
        assert_eq!(batches.len(), 1);
        assert!(batches[0].parallel);
        assert_eq!(batches[0].indices, vec![0, 1, 2, 3]);
        assert_eq!(batches[0].reason, "independent_reads");
    }

    #[test]
    fn write_is_a_barrier_between_read_batches() {
        let calls = vec![
            call("read_file"),
            call("grep"),
            call("write_file"),
            call("read_file"),
            call("diff"),
        ];
        let batches = plan_with_limit(&calls, 8);
        // 读批 → 写（屏障）→ 读批
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].indices, vec![0, 1]);
        assert!(batches[0].parallel);
        assert_eq!(batches[1].indices, vec![2]);
        assert!(!batches[1].parallel);
        assert_eq!(batches[1].reason, "idempotent_write_serial");
        assert_eq!(batches[2].indices, vec![3, 4]);
        assert!(batches[2].parallel);
    }

    #[test]
    fn non_idempotent_write_never_shares_a_batch() {
        let calls = vec![call("read_file"), call("shell_exec"), call("read_file")];
        let batches = plan_with_limit(&calls, 8);
        assert_eq!(batches.len(), 3);
        assert!(!batches[1].parallel);
        assert_eq!(batches[1].reason, "write_barrier");
        // 三个批依次覆盖全部下标，无重复无遗漏。
        let flat: Vec<usize> = batches.iter().flat_map(|b| b.indices.clone()).collect();
        assert_eq!(flat, vec![0, 1, 2]);
    }

    #[test]
    fn concurrency_cap_splits_reads_and_last_batch_may_be_single() {
        let calls: Vec<_> = (0..10).map(|_| call("read_file")).collect();
        let batches = plan_with_limit(&calls, 3);
        let sizes: Vec<usize> = batches.iter().map(|b| b.indices.len()).collect();
        assert_eq!(sizes, vec![3, 3, 3, 1]);
        assert!(batches[0].parallel);
        assert!(!batches[3].parallel);
        assert_eq!(batches[3].reason, "single_read");
    }

    #[test]
    fn empty_batch_plans_to_nothing() {
        assert!(plan_with_limit(&[], 4).is_empty());
    }

    #[test]
    fn unknown_tool_defaults_to_serial_write() {
        // 保守默认：未登记的工具按非幂等写处理 → 绝不并行（与 reliability 同一口径）。
        let calls = vec![call("some_future_tool"), call("read_file")];
        let batches = plan_with_limit(&calls, 8);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].indices, vec![0]);
        assert!(!batches[0].parallel);
        assert_eq!(batches[0].reason, "write_barrier");
    }
}
