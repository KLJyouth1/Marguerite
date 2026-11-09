# 知识库语料目录（供 `kb.ingest_file` 摄取）

这里放**准备进知识库**的文档。目录即来源分类，路径即溯源依据 ——
`kb/store.json` 的 `sources[]` 记录的是文件路径与 mtime/字节数，所以文件放在哪、
叫什么名字，决定了以后能不能查清"这条知识从哪来"。

## 目录约定

```
docs/knowledge/
├── README.md            本文件（不摄取）
├── external/            外部资料：只放提炼稿，不放原文抓取
│   └── trae/            TRAE 官方文档提炼（见下）
└── internal/            （预留）项目自身经验的成篇沉淀
```

## external/trae —— 实际读到的范围（诚实边界）

| 文件 | 依据的原始页面 | 状态 |
|---|---|---|
| `01-rules.md` | `https://docs.trae.ai/docs/rules` | 全文读到 |
| `02-agent-and-context.md` | `https://docs.trae.ai/ide/agent`、`https://docs.trae.ai/ide/set-up-trae` | 全文读到 |
| `03-product-shape.md` | `https://docs.trae.ai/`（含重磅更新页）、同上快速开始页 | 全文读到 |

**没读到的**（2026-11-08 实测，这些路径返回的是首页回退内容，不是正文）：

- `https://docs.trae.ai/docs/mcp`、`/docs/skills`、`/docs/context`、`/docs/mcp-overview`
- `https://docs.trae.ai/llms.txt`（不存在）
- `https://docs.trae.ai/sitemap.xml`（返回首页，不是站点地图）

所以本目录**不代表 Trae 文档全集**，只覆盖规则、智能体、上下文管理、产品形态四块。
MCP / Skills / Commands / Memory 的细节目前只有快速开始页里的一段概述，
要补得先拿到它们的真实 URL（站内导航被前端渲染，抓不到 href）。

## 写作约定

1. **事实与推断分开**。事实段落必须能在来源里逐句对上；推断一律标「推断」。
2. **不搬运营销文案**。凡是"重磅""无缝"这类词，进知识库只会污染检索结果。
3. **必须写"对我们的差距"**。只抄结论不改自己的，等于把知识库当剪贴板。
4. 单篇控制在 3KB 上下。太长会被切成十几个分片，召回时反而稀释相关性。
