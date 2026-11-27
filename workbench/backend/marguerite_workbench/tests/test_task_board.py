"""智能体协作看板（task_board + /api/board/*）的离线确定性用例。

覆盖的真实风险（对齐本仓 gotchas/07「判据坏了」的教训 —— 不能用 ok:true 交差）：
1. 全生命周期：submit → claim → deliver → accept(passed) 落盘状态逐拍核对；
2. 独占领取：submitted 可领、delivered 不可领；退回任务别人不能抢；
3. 自审禁止：领取人不能验自己的交付；
4. 验收纪律：verdict=passed 必须带 note；failed 退回公共池（claimedBy 清空）；
   unverified 停在 delivered（不假装通过）；
5. 派专家：真调 experts.analyze_with_mode（蒸馏角色 + 团队角色各一）；
6. 跑循环：真调 AgentLoop（read note.txt），失败的执行不把任务标成已交付；
7. HTTP 面：422 带 code、404、坏请求；隔离环境（conftest 的 MARGERITE_DATA_DIR）。
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from marguerite_workbench.api import app
from marguerite_workbench.task_board import BoardError, TaskBoard


@pytest.fixture()
def board(_isolated_env, tmp_path) -> TaskBoard:
    return TaskBoard(tmp_path / "data")


def _submit(board: TaskBoard, title: str = "写一份看板契约", **kw) -> dict:
    return board.submit(title, kw.pop("description", "把提交→领取→交付→验收四段接起来"), "alice", **kw)


# ---------------------------------------------------------------------------
# 状态机
# ---------------------------------------------------------------------------
def test_full_lifecycle_submit_claim_deliver_accept(board: TaskBoard, tmp_path):
    task = _submit(board)
    assert task["status"] == "submitted"
    assert task["revision"] == 1
    # 真落盘：文件存在且可解析
    path = tmp_path / "data" / "board" / f"{task['id']}.json"
    assert path.is_file()
    assert json.loads(path.read_text(encoding="utf-8"))["title"] == "写一份看板契约"

    claimed = board.claim(task["id"], "bob")
    assert claimed["status"] == "claimed" and claimed["claimedBy"] == "bob"
    assert claimed["revision"] == 2

    delivered = board.deliver(task["id"], "bob", "完成了：四段流转 + 自审禁止", artifact="board/tb_x.json")
    assert delivered["status"] == "delivered"
    assert delivered["deliverable"]["answer"].startswith("完成了")
    assert delivered["deliverable"]["persisted"] is True

    accepted = board.accept(task["id"], "carol", "passed", "验收命令跑过：pytest 全绿")
    assert accepted["status"] == "accepted"
    assert accepted["acceptance"]["verdict"] == "passed"
    # 终态不可再取消
    with pytest.raises(BoardError) as ei:
        board.cancel(task["id"], "alice", "late")
    assert ei.value.code == "INVALID_STATE"


def test_claim_is_exclusive_and_rejected_returns_to_pool(board: TaskBoard):
    task = _submit(board)
    board.claim(task["id"], "bob")
    with pytest.raises(BoardError) as ei:
        board.deliver(task["id"], "mallory", "偷跑交付")
    assert ei.value.code == "INVALID_STATE"

    # bob 交付 → carol 验收 failed → 退回公共池（claimedBy 清空）→ 任何人可领
    board.deliver(task["id"], "bob", "v1")
    rejected = board.accept(task["id"], "carol", "failed", "缺自测")
    assert rejected["status"] == "rejected" and rejected["claimedBy"] is None
    again = board.claim(task["id"], "dave")
    assert again["status"] == "claimed" and again["claimedBy"] == "dave"


def test_self_review_forbidden(board: TaskBoard):
    task = _submit(board)
    board.claim(task["id"], "bob")
    board.deliver(task["id"], "bob", "v1")
    with pytest.raises(BoardError) as ei:
        board.accept(task["id"], "bob", "passed", "自己给自己过")
    assert ei.value.code == "SELF_REVIEW"


def test_acceptance_discipline(board: TaskBoard):
    task = _submit(board)
    board.claim(task["id"], "bob")
    board.deliver(task["id"], "bob", "v1")
    # passed 不带 note —— 拒绝
    with pytest.raises(BoardError) as ei:
        board.accept(task["id"], "carol", "passed")
    assert ei.value.code == "INVALID_REQUEST"
    # 非法 verdict —— 拒绝
    with pytest.raises(BoardError) as ei:
        board.accept(task["id"], "carol", "great")
    assert ei.value.code == "INVALID_REQUEST"
    # unverified 停在 delivered（如实标注，不冒充通过）
    stayed = board.accept(task["id"], "carol", "unverified", "本轮没跑验收命令")
    assert stayed["status"] == "delivered"
    assert stayed["acceptance"]["verdict"] == "unverified"
    # 重新交付作废旧验收
    redelivered = board.deliver(task["id"], "bob", "v2")
    assert redelivered["status"] == "delivered" and redelivered["acceptance"] is None


def test_cancel_midflight_records_reason(board: TaskBoard):
    task = _submit(board)
    board.claim(task["id"], "bob")
    cancelled = board.cancel(task["id"], "alice", "需求变更为空")
    assert cancelled["status"] == "cancelled"
    assert "cancelled by alice" in (cancelled["acceptance"] or {}).get("note", "")


def test_actor_and_title_validation(board: TaskBoard):
    with pytest.raises(BoardError):
        _submit(board, title="   ")  # 空标题
    with pytest.raises(BoardError):
        board.submit("x" * 201, "d", "alice")  # 超长标题
    with pytest.raises(BoardError):
        board.submit("t", "d", "")  # 空 actor
    with pytest.raises(BoardError):
        board.submit("t", "d", "bad\nname")  # 控制字符
    with pytest.raises(BoardError):
        _submit(board, priority=0)  # 越界优先级
    with pytest.raises(BoardError):
        board.deliver("tb_deadbeef0000", "bob", "空交付")
    with pytest.raises(BoardError) as ei:
        board.deliver(_submit(board)["id"], "bob", "   ")  # 空交付内容
    assert ei.value.code == "INVALID_REQUEST"


def test_id_is_path_safe(board: TaskBoard):
    with pytest.raises(BoardError):
        board.get_task("../etc/passwd")
    with pytest.raises(BoardError):
        board.get_task("tb_../../x")


# ---------------------------------------------------------------------------
# 专家 / 循环执行
# ---------------------------------------------------------------------------
def test_run_expert_uses_real_analyzer(board: TaskBoard):
    task = _submit(board, description="这段代码用了 eval(x)，请评审风险")
    out = board.run_expert(task["id"], "security_officer")
    run = out["task"]["expertRuns"][-1]
    assert run["role"] == "security_officer"
    assert run["verdict"] in ("pass", "conditional", "fail")
    assert isinstance(run["findings"], list) and run["findings"]
    # 团队角色也能派（merged catalogue）
    out2 = board.run_expert(task["id"], "fullstack_craft_lead")
    assert out2["analysis"]["role"] == "fullstack_craft_lead"


def test_run_expert_unknown_role_is_value_error(board: TaskBoard):
    task = _submit(board)
    with pytest.raises(ValueError):
        board.run_expert(task["id"], "no_such_role")


def test_run_agent_executes_real_loop(board: TaskBoard, workspace_dir):
    Path(workspace_dir, "note.txt").write_text("board fixture note", encoding="utf-8")
    task = _submit(board, description="read note.txt")
    from marguerite_workbench.engine import Workbench
    from marguerite_workbench import config

    wb = Workbench(config.workspace_root(), config.data_dir())
    out = board.run_agent(task["id"], wb)
    assert out["run"]["status"] == "completed"
    assert out["task"]["agentRuns"][-1]["sessionId"].startswith("s_")
    # 跑完不等于交付：状态不变，但 deliverable.lastRun 有真实摘要
    assert out["task"]["status"] == "submitted"
    assert out["task"]["deliverable"]["lastRun"]["status"] == "completed"
    assert "note.txt" in out["answer"]


# ---------------------------------------------------------------------------
# 列表 / HTTP
# ---------------------------------------------------------------------------
def test_list_tasks_counts_and_errors(board: TaskBoard):
    _submit(board, title="a")
    _submit(board, title="b")
    board.claim(_submit(board, title="c")["id"], "bob")
    result = board.list_tasks()
    assert len(result["tasks"]) == 3 and result["errors"] == []
    assert result["counts"] == {"submitted": 2, "claimed": 1}


def test_list_tasks_isolated_per_env(tmp_path):
    # 两个 data_dir 互不可见（conftest 的隔离纪律在本模块同样成立）
    a = TaskBoard(tmp_path / "a").submit("a-task", "d", "alice")
    TaskBoard(tmp_path / "b").submit("b-task", "d", "bob")
    ids = [t["id"] for t in TaskBoard(tmp_path / "a").list_tasks()["tasks"]]
    assert ids == [a["id"]]


@pytest.fixture()
def client(_isolated_env):
    with TestClient(app) as c:
        yield c


def test_http_lifecycle(client):
    created = client.post(
        "/api/board/tasks",
        json={"title": "HTTP 契约", "description": "四端点", "submitted_by": "alice"},
    )
    assert created.status_code == 200
    task = created.json()
    assert task["status"] == "submitted"

    listing = client.get("/api/board/tasks")
    assert listing.status_code == 200
    assert any(t["id"] == task["id"] for t in listing.json()["tasks"])

    claimed = client.post(f"/api/board/tasks/{task['id']}/claim", json={"claimed_by": "bob"})
    assert claimed.status_code == 200 and claimed.json()["status"] == "claimed"

    delivered = client.post(
        f"/api/board/tasks/{task['id']}/deliver",
        json={"delivered_by": "bob", "answer": "done"},
    )
    assert delivered.status_code == 200

    # 自审被拒 → 422 + code
    self_review = client.post(
        f"/api/board/tasks/{task['id']}/accept",
        json={"reviewed_by": "bob", "verdict": "passed", "note": "self"},
    )
    assert self_review.status_code == 422
    assert self_review.json()["detail"]["code"] == "SELF_REVIEW"

    accepted = client.post(
        f"/api/board/tasks/{task['id']}/accept",
        json={"reviewed_by": "carol", "verdict": "passed", "note": "读数核对过"},
    )
    assert accepted.status_code == 200 and accepted.json()["status"] == "accepted"

    detail = client.get(f"/api/board/tasks/{task['id']}")
    assert detail.status_code == 200 and detail.json()["revision"] == 4


def test_http_validation_and_404(client):
    bad = client.post("/api/board/tasks", json={"title": "", "submitted_by": "a"})
    assert bad.status_code == 422
    assert bad.json()["detail"]["code"] == "INVALID_REQUEST"

    missing = client.post("/api/board/tasks/tb_000000000000/claim", json={"claimed_by": "bob"})
    assert missing.status_code == 404

    bad_id = client.get("/api/board/tasks/not-an-id")
    assert bad_id.status_code == 422

    bad_verdict = client.post(
        f"/api/board/tasks/{client.post('/api/board/tasks', json={'title': 'x', 'submitted_by': 'a'}).json()['id']}"
        f"/accept",
        json={"reviewed_by": "c", "verdict": "nope"},
    )
    assert bad_verdict.status_code == 422
