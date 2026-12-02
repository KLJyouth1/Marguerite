//! 深度研究 pipeline（E 期 research/）。
//!
//! 能力对齐 nexustar-api `research_pipeline.py`：查询分解 → 检索 → 提取 → 综合 → 报告。
//! 本地检索复用 `kb::KnowledgeBase`（BM25），LLM 调用走可注入的 `ResearchLlm` trait，
//! 离线可测（mock 实现），且上游失败时优雅降级，绝不阻断主流程。

pub mod pipeline;

use std::sync::{Arc, Mutex};

use crate::kb::KnowledgeBase;

/// 深度研究能力门面：把 BM25 知识库与可注入的 LLM 研究能力封装为
/// 编排器可直接持有 / 注入 / 调用的「一等能力」。
///
/// 设计要点（对齐治理「离线安全、可注入、优雅降级」约束）：
/// - 知识库与 LLM 均以内部可变性（`Mutex`）包裹，编排器与工具共享同一 `Arc`，
///   运行时可增量入库文档（`add_document`）与替换 LLM（`set_llm`），仅需 `&self`；
/// - 默认 LLM 为 [`MockResearchLlm`]（离线安全，绝不联网）；生产侧在具备真实
///   LLM 配置时注入 [`LlmResearch`]；
/// - `research` 调用仅短暂持有 llm 锁取出 `Arc`（立即释放），再持 kb 锁跨 `.await`，
///   避免同时持两把锁跨 await，把死锁面压到最低。
pub struct ResearchCapability {
    kb: Mutex<KnowledgeBase>,
    llm: Mutex<Arc<dyn ResearchLlm>>,
}

impl ResearchCapability {
    /// 构造研究能力（KB + LLM 均显式注入）。
    pub fn new(kb: KnowledgeBase, llm: Arc<dyn ResearchLlm>) -> Self {
        Self {
            kb: Mutex::new(kb),
            llm: Mutex::new(llm),
        }
    }

    /// 离线默认构造：空 KB + Mock LLM（不触发任何网络 / LLM 调用）。
    pub fn offline_default() -> Self {
        Self::new(KnowledgeBase::default(), Arc::new(MockResearchLlm))
    }

    /// 显式「未配置」构造：生产侧模型 API key 为空时由编排器使用。
    /// 使用 `NotConfiguredResearchLlm`（其 `not_configured_reason()` 返回
    /// 「模型 API Key 为空…」），使 pipeline 走 `[未配置]` 分支而非 Mock 的
    /// `[离线占位]` 分支——两者终态都是 `not_configured`，但原因文案必须如实。
    /// 绝不把 Mock 跑出的结果冒充真实研究结论。
    pub fn not_configured() -> Self {
        Self::new(KnowledgeBase::default(), Arc::new(NotConfiguredResearchLlm))
    }

    /// 注入（替换）研究用 LLM（生产侧注入真实 `LlmResearch`）。
    pub fn set_llm(&self, llm: Arc<dyn ResearchLlm>) {
        *self.llm.lock().unwrap() = llm;
    }

    /// 增量入库一篇文档（供检索与综合使用）。
    pub fn add_document(&self, title: &str, content: &str) {
        self.kb.lock().unwrap().add_document(title, content);
    }

    /// 已索引文档数（可观测性）。
    pub fn document_count(&self) -> usize {
        self.kb.lock().unwrap().document_count()
    }

    /// 执行深度研究 pipeline，返回结构化的研究产物。
    pub async fn research(&self, query: &str, pipeline_id: Option<&str>) -> ResearchPipeline {
        // 与 `/knowledge` 页面同源：页面里持久化的文档必须参与检索，
        // 否则默认空库会让研究永远 0 来源（能力存在、数据不在）。
        let page = crate::kb::gateway::knowledge_snapshot();
        self.research_with_page(query, &page, pipeline_id).await
    }

    /// 以给定的「页面库」为底执行研究（单测注入点），并并入本能力自己的增量文档。
    ///
    /// 页面库是持久化权威源；`add_document` 写入的是本次会话的补充材料。
    /// 两边都为空时 pipeline 仍如实返回无来源，不伪造。
    async fn research_with_page(
        &self,
        query: &str,
        page: &KnowledgeBase,
        pipeline_id: Option<&str>,
    ) -> ResearchPipeline {
        // 仅短暂持有两把锁取出所需数据（KB 克隆出 owned 副本、Arc 克隆），
        // 立即释放锁后再跨 .await 调用 run_pipeline——避免持有 MutexGuard 跨 await
        // （std::sync::MutexGuard 非 Send，会导致工具 future 非 Send）。
        let llm = self.llm.lock().unwrap().clone();
        let mut kb = page.clone();
        {
            let own = self.kb.lock().unwrap();
            for doc in own.documents() {
                kb.add_document(&doc.title, &doc.chunks.join("\n"));
            }
        }
        run_pipeline(query, &kb, &*llm, pipeline_id).await
    }
}

pub use pipeline::{
    decompose_query, run_pipeline, search_and_extract, synthesize_report, LlmResearch,
    MockResearchLlm, NotConfiguredResearchLlm, ResearchLlm, ResearchPipeline, ResearchStep, Source,
    StepStatus, StepType,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// 已配置的离线桩：MockResearchLlm 会被判成 not_configured，无法验证检索链路。
    struct StubLlm;

    #[async_trait::async_trait]
    impl ResearchLlm for StubLlm {
        async fn decompose(&self, query: &str) -> Result<Vec<String>, String> {
            Ok(vec![query.to_string()])
        }

        async fn synthesize(
            &self,
            _query: &str,
            sources: &[Source],
            _sub_questions: &[String],
        ) -> Result<String, String> {
            Ok(format!("找到 {} 个来源", sources.len()))
        }
    }

    /// `/knowledge` 页面库里有一条文档时，研究必须引用到它（同源）。
    #[tokio::test]
    async fn research_uses_page_knowledge_base_documents() {
        let mut page = KnowledgeBase::new();
        page.add_document(
            "Rust 异步运行时",
            "Tokio 是 Rust 生态的异步运行时，负责任务调度与 I/O 驱动。",
        );
        let cap = ResearchCapability::new(KnowledgeBase::new(), Arc::new(StubLlm));
        let p = cap
            .research_with_page("Rust 异步运行时", &page, Some("ptr-test"))
            .await;
        let sources: Vec<&Source> = p.steps.iter().flat_map(|s| s.sources.iter()).collect();
        assert!(
            !sources.is_empty(),
            "页面库有文档时研究必须引用到它，status={}",
            p.status
        );
        assert!(
            sources.iter().any(|s| s.title.contains("Rust")),
            "steps={:?}",
            p.steps
        );
    }

    /// 页面库为空时仍要诚实报无来源（degraded），不许伪造。
    #[tokio::test]
    async fn research_stays_honest_when_page_kb_is_empty() {
        let cap = ResearchCapability::new(KnowledgeBase::new(), Arc::new(StubLlm));
        let p = cap
            .research_with_page("不存在的主题", &KnowledgeBase::new(), None)
            .await;
        assert!(
            p.steps.iter().all(|s| s.sources.is_empty()),
            "空库不得产出伪造来源：{:?}",
            p.steps
        );
        assert_eq!(p.status, "degraded", "空库必须如实降级：{}", p.status);
    }
}
