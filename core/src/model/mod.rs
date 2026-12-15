//! 模型模块：LLM 调用封装、模型路由与双模型协作
//!
//! 提供统一的 LLM API 调用接口、基于任务类型的模型路由能力，
//! 以及规划/执行双模型协作。

pub mod access;
pub mod bloom_failover;
pub mod byok;
pub mod cap;
pub mod capability_contract;
pub mod capability_matrix;
pub mod context_budget_prompt;
pub mod context_probe;
pub mod deepseek_recipe;
/// DSML 工具调用解码：模型把调用写进正文时，主链路必须能还原成 `ToolCall`。
pub mod dsml;
pub mod dual;
pub mod ensemble;
pub mod ensemble_deep;
pub mod error_taxonomy;
pub mod failover;
pub mod failure_policy;
pub mod fleet;
pub mod llm;
pub mod media_capability;
pub mod model_id_guard;
pub mod omni;
pub mod omni_execution;
pub mod pairing;
pub mod persona;
pub mod prefetch;
pub mod preflight;
pub mod prompt_cache_audit;
pub mod prompt_contract;
pub mod prompt_layout;
pub mod provider_protocol;
pub mod registry;
pub mod router;
pub mod routing_contract;
pub mod selector;
pub mod thinking;
pub mod tier;
pub mod tokenizer;
/// 权重表（检索桶 / Omni 打分的可声明权重）：`omni.rs` 与 `memory` 侧按同一张表取数。
pub mod weights;
pub mod wire;

pub use bloom_failover::{
    CandidateCredential, ExecutionResult, FailoverDecision, FailoverError, FailoverPolicy,
    SkipReason,
};
pub use byok::{chmod_0600, decrypt_api_key, encrypt_api_key, is_encrypted, resolve_api_key};
pub use cap::{
    role_requirements_for, score_role_match, CapabilityState, ModelOffering, OfferingCapabilities,
    ResolvedRoleRoute, RoleCapRouter, RoleRequirements,
};
pub use dual::{DualModelCoordinator, ExecutionReport, Plan, PlanStep, StepStatus};
pub use ensemble::{BloomOrchestrator, BloomResult, ChatBackend};
pub use ensemble_deep::{run_deep, DeepReasoning, DeepResult};
pub use error_taxonomy::{
    code_of, context_of, mixed_failover_context_of, mixed_failover_of, provider_code_from_body,
    provider_error_of, semantic_class_of, user_message_of, MixedFailoverError, ProviderError,
    ProviderErrorClass, FAILOVER_MIXED,
};
pub use fleet::{
    FleetConfig, FleetDecision, FleetDecisionSource, FleetRouter, ReasoningLevel, RoleBinding,
    RoleId, RoleKind,
};
pub use llm::{
    AnthropicAuth, LLMChunk, LLMClient, LLMConfig, LLMProvider, LLMResponse, StreamReceiver,
    TokenUsage,
};
pub use omni::{
    OmniCandidateScore, OmniDecision, OmniScorer, OmniWeights, OmniWeightsError, OmniWeightsSource,
};
pub use persona::{Moli, PersonaAspect, SourceArchetype};
pub use prefetch::{prefetch_counters, PrefetchDedup, PrefetchStats, DEFAULT_PREFETCH_TTL};
pub use registry::{ModelProfile, ModelRegistry, ProfileKind};
pub use router::{Complexity, IntentType, ModelRouter, ModelRoutingRule};
pub use selector::{models_path, profile_from_flags, ModelSelector};
