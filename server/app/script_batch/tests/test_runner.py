"""脚本批处理执行器的测试（纯标准库 pytest）。"""

import threading
import time

from app.script_batch import BatchRunner, BatchStep


def _tools():
    seen = {"writes": []}

    def file_read(args):
        return "x" * 500  # 长输出：报告里只应出现截断摘要

    def file_write(args):
        seen["writes"].append(args["path"])
        return {"ok": True, "path": args["path"]}

    def boom(args):
        raise RuntimeError("炸了")

    return seen, {"file-read": file_read, "file-write": file_write, "boom": boom}


def test_reads_run_and_only_summary_enters_report():
    seen, tools = _tools()
    runner = BatchRunner(tools, authorize=lambda step: True)
    report = runner.run([BatchStep(tool="file-read", args={"path": "a.txt"}, step_id="r1")])
    assert report.ok is True
    assert report.steps_called == 1
    assert report.steps_failed == 0
    text = report.to_text()
    assert "x" * 500 not in text  # 全文不进报告
    assert "…" in text  # 截断标记在
    assert text.startswith("[工具数据")


def test_unregistered_tool_and_denied_call_are_rejected_not_executed():
    seen, tools = _tools()
    runner = BatchRunner(tools, authorize=lambda step: step.tool == "file-read")
    report = runner.run([
        BatchStep(tool="file-read", args={"path": "a.txt"}, step_id="r1"),
        BatchStep(tool="file-write", args={"path": "b.txt"}, step_id="w1"),
        BatchStep(tool="no-such-tool", args={}, step_id="u1"),
    ])
    assert report.steps_called == 3
    assert report.steps_failed == 2
    assert seen["writes"] == []  # 被拒的写没执行
    assert report.denied == ["w1"]
    assert report.ok is False


def test_default_authorize_denies_everything():
    _, tools = _tools()
    runner = BatchRunner(tools)  # 不给鉴权回调 = 全部拒绝
    report = runner.run([BatchStep(tool="file-read", args={}, step_id="r1")])
    assert report.ok is False
    assert report.denied == ["r1"]


def test_writes_are_serial_and_reads_run_in_parallel():
    order = []
    lock = threading.Lock()
    # 并行性用 Barrier 事件证明而非墙钟：两个读都到齐才放行（串行执行会在
    # 超时处失败）。写按顺序 c→d 由 order 断言钉死。不测耗时（墙钟断言门禁）。
    read_barrier = threading.Barrier(2)

    def slow_read(args):
        read_barrier.wait(timeout=5)
        with lock:
            order.append(("read", args["path"]))
        return "ok"

    def write(args):
        with lock:
            order.append(("write", args["path"]))
        return {"ok": True}

    runner = BatchRunner(
        {"file-read": slow_read, "file-write": write},
        authorize=lambda step: True,
    )
    report = runner.run([
        BatchStep(tool="file-read", args={"path": "a"}, step_id="r1"),
        BatchStep(tool="file-read", args={"path": "b"}, step_id="r2"),
        BatchStep(tool="file-write", args={"path": "c"}, step_id="w1"),
        BatchStep(tool="file-write", args={"path": "d"}, step_id="w2"),
    ])
    assert report.ok is True
    # 写按顺序 c→d；读各执行了一次且并行（Barrier 已隐式证明）。
    assert [o for o in order if o[0] == "write"] == [("write", "c"), ("write", "d")]
    assert len([o for o in order if o[0] == "read"]) == 2
    assert report.changed_files == ["c", "d"]


def test_tool_exception_is_a_failed_step_not_a_crash():
    _, tools = _tools()
    runner = BatchRunner(tools, authorize=lambda step: True)
    report = runner.run([
        BatchStep(tool="boom", args={}, step_id="b1"),
        BatchStep(tool="file-read", args={"path": "a"}, step_id="r1"),
    ])
    assert report.steps_called == 2
    assert report.steps_failed == 1
    assert report.step_results[1].ok is True  # 失败不中断后续步骤


def test_script_text_is_never_executed():
    # 步骤是数据：tool 名不在注册表里就拒绝，绝不 eval 文本。
    runner = BatchRunner({}, authorize=lambda step: True)
    evil = BatchStep(tool="__import__('os').system('echo pwned')", args={}, step_id="e1")
    report = runner.run([evil])
    assert report.steps_failed == 1
    assert report.ok is False
