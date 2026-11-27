---
name: enterprise-rag-knowledge-base
description: "Design and audit multi-tenant enterprise RAG with ACL-aware ingestion and retrieval, source provenance, deletion, audit logs, and evaluation. Use for 企业级RAG知识库、权限隔离知识库和生产RAG治理."
when_to_use: "multi-tenant enterprise RAG design"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: ""
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: high
    capabilities: [filesystem-read, filesystem-write, network-read]
---

# Enterprise RAG Knowledge Base

Treat authorization as part of retrieval correctness, not a UI filter.

1. Model tenants, principals, groups, source ownership, classification, and
   retention before choosing storage. **Access control** metadata must survive
   ingestion, chunking, indexing, caching, and export.
2. Enforce tenant and document ACL filters before retrieval and again before
   returning context. Never retrieve globally and rely on the LLM to hide
   unauthorized passages.
3. Keep source revision, checksum, authorizer, parser, and embedding-model
   provenance. Separate indexes/keys per trust domain when metadata filtering
   cannot provide sufficient isolation.
4. Make update and deletion propagate to chunks, vector/lexical indexes,
   caches, generated answers, backups, and audit records. Verify deletion with
   a subsequent search.
5. Protect credentials and content in transit and at rest using approved
   platform facilities. Log security events without storing raw secrets or
   unauthorized document content.
6. Test cross-tenant adversarial queries, revoked users/groups, stale caches,
   source removal, citation correctness, and no-answer behavior. A relevance
   benchmark cannot substitute for isolation tests.

Do not claim enterprise readiness from a prototype or local single-user index.
Reuse `rag-knowledge-base` for the baseline pipeline and add these controls as
real, tested implementation components.
