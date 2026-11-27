# 在线评测骨架：terminal20

> 结论先说：**本地 runner 已跑 20/20（reference 夹具自检），不是模型 pass@1。**
> promptfoo / Inspect 的接入文件已落盘；本轮没有可用的模型凭据，因此没有伪造
> 「模型 20 条全过」的在线分数。

## 为什么先做 20 条

Terminal-Bench 官方题集依赖容器镜像与网络，直接全量接入会把「评测环境」本身
变成变量。这里先抽出 20 条同形态的 CLI 任务（自然语言 → 临时目录执行 →
机器判定），把以下链路跑通：

1. 题面、setup、参考解、check 四段分离；
2. agent 只能看到 `TASK_INSTRUCTION` / `TASK_DIR`，**不能改 check**；
3. 判定只看文件系统/退出码，不看模型自述；
4. 结果落 JSON，后续可直接做 pass@k / 成本 / 时延对比。

这些题目**不是 Terminal-Bench 官方题**，不能对外宣称「Terminal-Bench 分数」。
官方题集接入时应保留同一 runner 接口，只替换 `terminal20.jsonl` 的加载器。

## 已跑结果

```text
python bench/eval/generate_terminal20.py
python bench/eval/run_terminal20.py
```

本机实测（2026-11-22，Git Bash，Windows）：

```json
{
  "mode": "reference",
  "cases": 20,
  "passed": 20,
  "failed": 0,
  "passRate": 1.0,
  "elapsedSec": 2.64,
  "note": "reference 模式只验证夹具可执行，不是模型分数"
}
```

`bench/eval/terminal20-result.json` 是完整逐题回执。

## 接入真实 agent

```powershell
$env:AGENT_CMD = "marguerite ..."   # 你的 CLI 调用模板，须在 TASK_DIR 内执行
python bench/eval/run_terminal20.py --mode agent --agent-cmd $env:AGENT_CMD
```

`AGENT_CMD` 通过环境变量拿到题面，例如：

```bash
python -c "import os; print(os.environ['TASK_INSTRUCTION'])"
```

runner 在 agent 退出后执行 check；agent 退出码非 0 或 check 非 0 都记失败。

## promptfoo

`promptfooconfig.yaml` 有 20 条 test，provider 是
`promptfoo_provider.py`：它真实执行 `$AGENT_CMD` 并跑题目 check，输出
`RESULT: PASS|FAIL`。没有 `AGENT_CMD` 时明确 FAIL，不会把空配置当通过。

```powershell
$env:AGENT_CMD = "marguerite ..."
npx promptfoo@latest eval -c bench/eval/promptfooconfig.yaml
```

**已跑的夹具烟测**（2026-11-22）：用 `reference_agent.py` 代替模型，
promptfoo 20/20 passed / 0 failed / 0 errors（5s，concurrency=1）。
这证明 provider、临时目录、check 断言串起来了，**不是模型分数**；
换 `AGENT_CMD` 为真实 CLI 后才是在线评测。

promptfoo 的 `exec:` provider 会把 provider 配置和 payload 作为两个 JSON 参数
追加在命令后，provider 读最后一个参数；配置文件里的路径是相对 provider
`basePath`（`bench/eval`）解析的。

## Inspect AI

`inspect_terminal20.py` 复用同一 `terminal20.jsonl`，把题面映射为 `Sample`，
评分器执行题目自带 check。**本机未安装 `inspect_ai`，此适配器未运行**；
安装后需把题目文件放进 sandbox，并按 Inspect 当前版本的 `basic_agent` API
校正 import（适配器里已标注这是骨架，不是已验收结果）。

## 边界

- 20 条覆盖文件、文本、JSON、shell 退出码；不覆盖编译、网络、GUI、长任务。
- 参考解只用于验证夹具，不能当模型能力证据。
- 没有模型凭据时，在线分数必须写「未运行」，不能写 0/20 或 20/20。
