# KB 11k 分片检索延迟评估

## 结论

在本机 11,000 分片、release 构建下，`KnowledgeBase::retrieve` 的 p50 为 **315.8ms**，
最大 338.7ms（同日复跑另一轮为 p50 350.0ms / max 361.5ms），**低于 1 秒阈值**。
因此本轮**不引入 sqlite-vec / LanceDB / RAGFlow**：现有 BM25 还有约 3 倍余量，
先优化分词缓存比换向量库更划算。

debug 构建的同一基准是 p50 **1215.5ms**、max 1263.2ms，超过 1 秒；这个数字只能说明
「debug 下不要做实时检索」，不能作为上向量库的依据。

## 实测

命令：

```powershell
cargo test --release -p marguerite-core --lib benchmark_11k_shard_retrieval_latency -- --ignored --nocapture --test-threads=1
```

数据（2026-11-22，Windows，release）：

```text
KB_11K query="知识库 分片 延迟 检索" chunks=11000 hits=5 elapsed_ms=317.6
KB_11K query="索引 代数 召回 证据" chunks=11000 hits=5 elapsed_ms=315.8
KB_11K query="内存 预算 路径 评估" chunks=11000 hits=5 elapsed_ms=310.6
KB_11K query="向量 数据库 规模 查询" chunks=11000 hits=5 elapsed_ms=338.7
KB_11K query="用户 数据 不写入 任何" chunks=11000 hits=5 elapsed_ms=310.1
KB_11K_SUMMARY chunks=11000 p50_ms=315.8 max_ms=338.7
test result: ok. 1 passed
```

同日另一轮 release 复跑：`p50_ms=350.0 max_ms=361.5`。两轮都低于 1s。

debug 数据（同一基准，`cargo test` 默认 debug）：

```text
p50=1215.5ms  max=1263.2ms  chunks=11000  hits=5
```

## 测量边界

1. **这是内存知识库路径**：`KnowledgeBase::retrieve` 每次查询都对全部 chunk 重新
   `tokenize`，再算 BM25；它对应的是进程内索引，不是 SQLite FTS/向量库。
2. 11,000 分片由 1,100 篇 × 10 段合成，文本长度接近真实文档；没有把用户数据写盘。
3. 单机、单线程、顺序 5 次查询；没有并发、冷启动、磁盘 IO 的测量。
4. 线性外推只能作参考：约 22k 分片 ≈ 700ms，33k 分片 ≈ 1.05s；超过 30k 分片才需要
   重新评估，而不是现在。

## 决策

- **现在不接向量库**：约 316–350ms 对对话注入可接受；引入 sqlite-vec/LanceDB 会增加索引
  一致性、增量更新、迁移和依赖体积，收益不足以覆盖成本。
- **先做低风险优化**（有规模证据再做）：
  1. 缓存每篇文档的 token 列表/词频，查询时只算 query 侧；
  2. 对 11k 分片做倒排表（token → chunk ids），把全量扫描变成候选集；
  3. 若仍超过 1s，再评估 sqlite-vec（单文件、与现有 SQLite 兼容）优先于 LanceDB。
- **RAGFlow 不进入本轮**：它是完整服务栈，不是单机 KB 的延迟补丁；在 350ms 且没有
  多租户/解析/重排需求前引入，只会增加运维面。

## 复现注意

- 基准是 `#[ignore]`，不会拖慢日常 `cargo test`；必须显式 `--ignored`。
- 只用 release 数字做容量决策；debug 数字要标注构建类型。
- 该测试只记录、不设通过阈值；阈值应由产品 SLO 决定，不能反过来替数据预设结论。
