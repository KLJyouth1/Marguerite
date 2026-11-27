---
name: rag-knowledge-base
description: "Build and evaluate a local retrieval-augmented knowledge base with source tracking, chunking, retrieval, citations, and honest fallback. Use for RAG知识库搭建、本地知识库、文档问答和检索增强生成."
when_to_use: "build a local RAG knowledge base"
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

# Local RAG Knowledge Base

Build from real sources and measurable retrieval behavior. Do not claim a
vector index, embeddings, or answer quality that was not actually produced.

## Minimal path

1. Define source scope, update cadence, document types, query examples, and the
   local index/output directory.
2. **Do not upload** source documents to an external embedding or LLM service
   by default. Use existing approved local tools; if external processing is
   explicitly selected, disclose the exact data destination.
3. Extract text with source IDs, titles, paths/URLs, revisions, and permissions.
   Reject encrypted/unsupported files honestly and avoid executing embedded
   content.
4. Chunk by document structure with stable IDs and source offsets. Choose an
   available retrieval backend; when embeddings are unavailable, use explicit
   lexical/BM25/FTS retrieval rather than calling it semantic search.
5. Retrieve first, then answer only from returned context with per-claim source
   references. State when evidence is insufficient.
6. Evaluate with labeled queries: recall of the correct source, citation
   correctness, no-answer behavior, and rebuild reproducibility. Record actual
   counts instead of invented quality scores.

For tenant isolation, ACL enforcement, audit, and deletion requirements, use
`enterprise-rag-knowledge-base` rather than this single-user baseline.
