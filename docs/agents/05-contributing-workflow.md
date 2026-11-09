<!-- 本文件原为 AGENTS.md §5，2026-10-29 由 scripts/split-agents-md.mjs 逐字节搬运；
     内容未删改，请勿在此加"摘要"，细节就该留在分册里。 -->
## 5. 贡献 workflow

1. 改动前先读 `docs/cli-reference.md`（CLI 契约）与 `docs/mcp.md` / `docs/development.md`，确保理解现状。
2. 改动 CLI 路由 / 子命令 → 同步更新 `argv.rs` 的 `SUBCOMMANDS`、`program.rs` 的路由注册与测试断言，并补 `docs/cli-reference.md` 对应小节。
3. 改动后运行 `bash scripts/verify.sh --clean --all`（发版加 `--release`），保证全绿、§2 的基线不回退；必要时更新本文件 §2 与 `README.md` 的基线数字。
4. **文档与代码冲突时以代码为权威，回改文档**——不要为了文档去虚构 CLI 动词（如 `mcp connect` 未实现就不应写进手册）；也不要为“凑齐文档示例”去新增未经验证的实现。
5. 改动 CLI 路由 / 文档示例后，运行 `python3 scripts/check-doc-cli-drift.py`，确保手册不再漂离代码（详见 §6）。

### 5.1 改动归属标记（可校验契约，2026-11-09）

汇报里「每个文件必须标：本路修复 / 他人改动未动 / 已读无问题」过去只是自由文本，忘标或标错都没人拦。现在它是可执行契约：

- **载体**：`scripts/change-ownership.json`（`python scripts/check-change-ownership.py`，已接入 `verify.sh --all`，并在 `scripts/gate-guard-manifest.json` 登记为具名守卫）。
- **字段**：`schema`（固定 1）、`base_ref`（git 可解析的提交，通常 `HEAD`）、`scope`（本轮声明允许改动的路径前缀）、`files[]`（`path` / `ownership` / `evidence`）。
- **Δ 判据**：`本路修复` ⇒ 相对 `base_ref` 必须有改动且必须有 `evidence`；`已读无问题` ⇒ 必须**没有**改动；`他人改动未动` ⇒ 必须有他人改动。路径必须存在、不得重复、必须落在 `scope` 内。
- **不纳入版本控制（2026-11-09 补）**：清单断言的是「相对 `base_ref` 的**未提交**改动」，一旦提交，这些改动就进了 `base_ref`，清单自己必然变成假的。所以它在 `.gitignore` 里。干净 clone 没有它是正常状态——工作区无改动时检查直接 `[PASS]`；**有改动却没有清单**才 exit 2。这也是内测包干净机验证不会被它卡死的前提。
- **诚实边界**：本仓工作区长期有 1000+ 个并发会话的未提交改动，git 无法判定「某处改动是谁做的」，所以该检查保证的是**标注与现实一致**（拦撒谎、拦错标），**不保证穷尽**（故意漏标仍需人工评审兜底）。
- 新增一轮改动 → 更新 `scripts/change-ownership.json` 的 `files`，不要新建自由文本表格当契约。


