# Memory Recall — 真实存储 + 本地 ONNX 向量通道评测

生成时间（UTC）：2026-11-15T01:13:59.524662+00:00

## 1. 环境与写入路径

- Embedding provider：`LocalEmbeddingProvider`（provider_id=`local`，model=`BAAI/bge-small-zh-v1.5`，dim=512）
- ONNX 目录：`D:\Downloads\Marguerite\pyengine\src\opensquilla\squilla_router\models\v4.2_phase3_inference\bge_onnx`
- 存储：`LongTermMemoryStore`（`sqlite_vec` 可用=True，FTS5 可用=True）
- DB 路径：`D:\temp\recall_eval\store\memory.db`
- 检索模式探针：`hybrid`（hybrid 表示向量 + FTS 两路都生效）
- 写入 API：`LongTermMemoryStore.index_file(path: str, content: str, source: MemorySource = MemorySource.memory, mtime: float | None = None, chunk_tokens: int = 400, chunk_overlap: int = 50) -> int`（async）。这是 `MemorySyncManager.sync()` 内部使用的同一写入入口，FTS5 与 sqlite-vec 索引都在该事务里落盘。
- 写入后回读校验：files=33，chunks=33，list_paths=33，逐条正文与写入内容一致：是。
- 分词环境：`jieba` 未安装，FTS5 侧使用 `_segment_for_fts` 的 CJK 双字回退分词（`jieba_unavailable_fallback`），索引与查询两侧一致。

## 2. 语料（33 条，一次性独立 SQLite 库）

| 类别 | 条数 | 说明 |
| --- | --- | --- |
| 清晰事实 | 12 | F01–F12，主题互不相同 |
| 近似重复 | 9 | N01–N09，3 个主题 × 3 种改述 |
| 干扰项 | 12 | D01–D12，菜谱/旅行/乐理/园艺等无关主题 |

每条语料写入独立文件 `memory/eval-<id>.md`，一条语料即一个 chunk。

## 3. 指标

| 指标 | 值 |
| --- | --- |
| hit@3 | 20/20 = 100.0% |
| hit@1 | 18/20 = 90.0% |
| 误召回（top-3 含干扰项 D*） | 2/20 条查询 |
| 平均返回结果数 | 3 |
| 检索延迟 P50 / P95 | 9.615 ms / 10.366 ms |
| 检索延迟 min / max | 8.982 ms / 10.659 ms |
| 注入块字符 min / median / max | 263 / 293.5 / 329 |
| 达到 800 上限被截断 | 0 条 |
| 注入块为空 | 0 条 |

误召回明细：

- `Q08` 「机器上没有排版库，导出 PDF 时会用什么替代方案？」期望 `F01`，top-3 = ['F01', 'F02', 'D03']，干扰项 ['D03']
- `Q12` 「主干分支可以强制推送吗？」期望 `F12`，top-3 = ['F12', 'D08', 'D06']，干扰项 ['D08', 'D06']

## 4. 逐条查询结果

| ID | 类型 | 查询 | 期望 | top-3（id/score） | 命中 | 延迟 ms | 块字符 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Q01 | exact | weasyprint 没装时 PDF 导出怎么回退？ | F01 | F01/0.742<br>F02/0.588<br>F06/0.372 | hit@1 | 10.3 | 329 |
| Q02 | exact | 构建环境缺少 xelatex 会怎样？ | F02 | F02/0.712<br>F01/0.360<br>F03/0.356 | hit@1 | 9.5 | 313 |
| Q03 | exact | skill budget 的上限是多少 token？ | F05 | F05/0.684<br>N03/0.372<br>F03/0.363 | hit@1 | 9.0 | 298 |
| Q04 | exact | office 插件的 manifest 需要声明哪些字段？ | F06 | F06/0.759<br>F10/0.589<br>F11/0.560 | hit@1 | 10.3 | 319 |
| Q05 | exact | cron 渠道会注入私有记忆吗？ | F07 | F07/0.769<br>N05/0.552<br>N04/0.539 | hit@1 | 9.4 | 274 |
| Q06 | exact | SQLite 的 busy_timeout 设置成多少毫秒？ | F09 | F09/0.765<br>F11/0.638<br>N03/0.365 | hit@1 | 9.8 | 302 |
| Q07 | exact | embedding_cache 表按哪些字段去重？ | F10 | F10/0.760<br>F06/0.609<br>N06/0.374 | hit@1 | 10.1 | 313 |
| Q08 | paraphrase | 机器上没有排版库，导出 PDF 时会用什么替代方案？ | F01 | F01/0.696<br>F02/0.642<br>D03/0.494 | hit@1 | 10.7 | 295 |
| Q09 | paraphrase | LaTeX 模板编译不过，还有什么办法生成 PDF？ | F02 | F02/0.748<br>F01/0.590<br>F10/0.397 | hit@1 | 9.5 | 325 |
| Q10 | paraphrase | 子代理跑完之后父会话怎么被通知？ | F04 | N07/0.732<br>F04/0.721<br>N09/0.701 | hit@3 | 9.7 | 280 |
| Q11 | paraphrase | 长时间运行的工具调用默认等多久就超时？ | F11 | F11/0.759<br>N08/0.658<br>F08/0.580 | hit@1 | 9.6 | 284 |
| Q12 | paraphrase | 主干分支可以强制推送吗？ | F12 | F12/0.603<br>D08/0.549<br>D06/0.504 | hit@1 | 9.6 | 277 |
| Q13 | paraphrase | 技能提示词装不下的时候会怎么处理？ | F05 | F05/0.665<br>F06/0.376<br>F10/0.365 | hit@1 | 9.0 | 316 |
| Q14 | paraphrase | 记忆库并发写的时候最多等多久锁？ | F09 | F09/0.646<br>N06/0.580<br>N04/0.567 | hit@1 | 9.2 | 272 |
| Q15 | paraphrase | office 插件少写一个字段还能不能加载？ | F06 | F06/0.752<br>F10/0.624<br>N01/0.376 | hit@1 | 9.3 | 317 |
| Q16 | discrimination | path lease 由哪个组件统一发放？ | N03 | N03/0.753<br>N01/0.642<br>N02/0.627 | hit@1 | 9.2 | 288 |
| Q17 | discrimination | path lease 过期后继续写入会记录什么？ | N02 | N02/0.798<br>F03/0.712<br>N01/0.692 | hit@1 | 9.7 | 278 |
| Q18 | discrimination | wake 消息里携带哪个标识字段？ | N09 | N09/0.731<br>N07/0.633<br>F04/0.620 | hit@1 | 10.1 | 280 |
| Q19 | paraphrase | 重复出现的文本向量会复用缓存吗？ | F10 | F10/0.680<br>N06/0.589<br>N01/0.361 | hit@1 | 9.6 | 292 |
| Q20 | paraphrase | 记忆条目保留多久之后会被清理？ | F08 | N04/0.758<br>N05/0.722<br>F08/0.715 | hit@3 | 10.1 | 263 |

## 5. 负向查询（必须不召回）

| ID | 查询 | 长度门槛（<6 字符） | 真实检索命中数 | top-3 | recall_memory 注入 | system_prompt 未变 |
| --- | --- | --- | --- | --- | --- | --- |
| NEG-a | hi there | 通过 | 0 | （空） | 否 | 是 |
| NEG-b | 继续 | 跳过（长度 < 6） | 1 | ['N02'] | 否 | 是 |
| NEG-c | rename the branch and push it | 通过 | 3 | ['F12', 'N03', 'F10'] | 是 | 否 |

说明：`继续` 只有 2 个字符，低于 `MIN_QUERY_CHARS = 6` 的长度门槛，`recall_memory` 在检索之前就返回；表格中的「真实检索命中数」是绕过该门槛、直接调用 `MemoryRetriever.search` 得到的实测结果，两者分别记录。实测 `继续` 并非零命中（命中 1 条），它之所以没有注入，原因是长度门槛，而不是零命中。

说明：`rename the branch and push it` 与全部语料无关，但混合检索仍返回 3 条（`F12` 分支保护、`N03` path lease、`F10` embedding_cache），`recall_memory` 因此注入了 322 字符的块，`system_prompt` 不再是 `BASE PROMPT`。另记录一个原样观察：当 `system_prompt` 为 `str` 时，该步骤把结果写成 `(base, block)`，基串与块之间没有分隔符，实测值为 `BASE PROMPT## Relevant Memory\n\n...`；此处仅记录现象，未做任何修改。

## 6. 原始数据

完整逐条数据（含打分、延迟、注入字符数、负向查询结果）见 `2026-11-15-memory-recall-real-store.json`。

## After the 0.58 injection floor

生成时间（UTC）：2026-11-15T01:19:47.953157+00:00

生产变更：`recall_memory.DEFAULT_MIN_SCORE = 0.58`，`MemoryConfig.auto_recall_min_score = 0.58`；该步骤现在把 `min_score` 传入 `MemorySearchOpts`，并在渲染前再次过滤。语料、20 条查询、期望标签、top_k=3、max_chars=800 均未改动。
新库：`D:\temp\recall_eval\store3\memory.db`，回读 files=33 / chunks=33（Vector=ONNX，hybrid）。

### Before / after 指标

| 指标 | Before（floor 0.35） | After（floor 0.58） |
| --- | --- | --- |
| hit@1 | 18/20 | 18/20 |
| hit@3 | 20/20 | 20/20 |
| 误召回查询数 | 2/20 | 2/20 |
| 平均返回结果数 | 3 | 2.4 |
| P50 / P95 延迟 | 9.615 / 10.366 ms | 10.333 / 11.752 ms |
| 注入字符 min / median / max | 263 / 293.5 / 329 | 192 / 274.0 / 319 |
| 800 上限截断 | 0 | 0 |
| 注入块为空 | 0 | 0 |

误召回明细（After）：
- `Q08` 期望 `F01`，top-3 = ['F01', 'F02', 'D03']，干扰项 ['D03']
- `Q12` 期望 `F12`，top-3 = ['F12', 'D08', 'D06']，干扰项 ['D08', 'D06']

说明：After 的 2 条误召回只存在于 retriever 路径，且原因已实测：这两条结果都带 `lexical_guarantee=true` 元数据，而 `MemoryRetriever.search` 的过滤条件是 `score >= min_score OR relaxed_keyword_match OR lexical_guarantee`，词法保底通道绕过了 0.58 下限。`recall_memory` 在渲染前会按 `score >= 0.58` 再过滤一次，因此注入块中不含它们（Q08 step hits=2、Q12 step hits=1；step 路径 20/20 次注入，共 40 条）。

### 逐条 before / after

| ID | 查询 | 期望 | Before top-3（id/score） | After top-3（id/score） | 变化 |
| --- | --- | --- | --- | --- | --- |
| Q01 | weasyprint 没装时 PDF 导出怎么回退？ | F01 | F01<br>F02<br>F06（0.742, 0.588, 0.372） | F01<br>F02（0.742, 0.588） | 组成变化 |
| Q02 | 构建环境缺少 xelatex 会怎样？ | F02 | F02<br>F01<br>F03（0.712, 0.360, 0.356） | F02（0.712） | 组成变化 |
| Q03 | skill budget 的上限是多少 token？ | F05 | F05<br>N03<br>F03（0.684, 0.372, 0.363） | F05（0.684） | 组成变化 |
| Q04 | office 插件的 manifest 需要声明哪些字段？ | F06 | F06<br>F10<br>F11（0.759, 0.589, 0.560） | F06<br>F10<br>F11（0.759, 0.589, 0.560） | 不变 |
| Q05 | cron 渠道会注入私有记忆吗？ | F07 | F07<br>N05<br>N04（0.769, 0.552, 0.539） | F07<br>N06<br>F09（0.769, 0.537, 0.531） | 组成变化 |
| Q06 | SQLite 的 busy_timeout 设置成多少毫秒？ | F09 | F09<br>F11<br>N03（0.765, 0.638, 0.365） | F09<br>F11（0.765, 0.638） | 组成变化 |
| Q07 | embedding_cache 表按哪些字段去重？ | F10 | F10<br>F06<br>N06（0.760, 0.609, 0.374） | F10<br>F06（0.760, 0.609） | 组成变化 |
| Q08 | 机器上没有排版库，导出 PDF 时会用什么替代方案？ | F01 | F01<br>F02<br>D03（0.696, 0.642, 0.494） | F01<br>F02<br>D03（0.696, 0.642, 0.494） | 不变 |
| Q09 | LaTeX 模板编译不过，还有什么办法生成 PDF？ | F02 | F02<br>F01<br>F10（0.748, 0.590, 0.397） | F02<br>F01（0.748, 0.590） | 组成变化 |
| Q10 | 子代理跑完之后父会话怎么被通知？ | F04 | N07<br>F04<br>N09（0.732, 0.721, 0.701） | N07<br>F04<br>N09（0.732, 0.721, 0.701） | 不变 |
| Q11 | 长时间运行的工具调用默认等多久就超时？ | F11 | F11<br>N08<br>F08（0.759, 0.658, 0.580） | F11<br>N08<br>N04（0.759, 0.658, 0.573） | 组成变化 |
| Q12 | 主干分支可以强制推送吗？ | F12 | F12<br>D08<br>D06（0.603, 0.549, 0.504） | F12<br>D08<br>D06（0.603, 0.549, 0.504） | 不变 |
| Q13 | 技能提示词装不下的时候会怎么处理？ | F05 | F05<br>F06<br>F10（0.665, 0.376, 0.365） | F05（0.665） | 组成变化 |
| Q14 | 记忆库并发写的时候最多等多久锁？ | F09 | F09<br>N06<br>N04（0.646, 0.580, 0.567） | F09<br>N06<br>N04（0.646, 0.580, 0.567） | 不变 |
| Q15 | office 插件少写一个字段还能不能加载？ | F06 | F06<br>F10<br>N01（0.752, 0.624, 0.376） | F06<br>F10（0.752, 0.624） | 组成变化 |
| Q16 | path lease 由哪个组件统一发放？ | N03 | N03<br>N01<br>N02（0.753, 0.642, 0.627） | N03<br>N01<br>N02（0.753, 0.642, 0.627） | 不变 |
| Q17 | path lease 过期后继续写入会记录什么？ | N02 | N02<br>F03<br>N01（0.798, 0.712, 0.692） | N02<br>F03<br>N01（0.798, 0.712, 0.692） | 不变 |
| Q18 | wake 消息里携带哪个标识字段？ | N09 | N09<br>N07<br>F04（0.731, 0.633, 0.620） | N09<br>N07<br>F04（0.731, 0.633, 0.620） | 不变 |
| Q19 | 重复出现的文本向量会复用缓存吗？ | F10 | F10<br>N06<br>N01（0.680, 0.589, 0.361） | F10<br>N06（0.680, 0.589） | 组成变化 |
| Q20 | 记忆条目保留多久之后会被清理？ | F08 | N04<br>N05<br>F08（0.758, 0.722, 0.715） | N04<br>N05<br>F08（0.758, 0.722, 0.715） | 不变 |

### 负向 / 无关查询（step 路径）

| 查询 | retriever 命中 | step 注入 | step hits | prompt 未变 |
| --- | --- | --- | --- | --- |
| hi there | 0 [] | 否 | — | 是 |
| 继续 | 1 ['N02'] | 否 | — | 是 |
| rename the branch and push it | 1 ['F12'] | 是 | 1 | 否 |
| 你知道吗 | 0 [] | 否 | — | 是 |
| 帮我把这个提交一下 | 0 [] | 否 | — | 是 |
| tomorrow weather in tokyo | 0 [] | 否 | — | 是 |

真实正例丢失：hit@3 丢失 = 无；hit@1 降级 = 无。

说明：`继续` 仍低于 `MIN_QUERY_CHARS = 6`，在检索前即返回；其 retriever 命中与 step 结果分别记录。
