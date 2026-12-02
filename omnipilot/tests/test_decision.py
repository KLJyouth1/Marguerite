"""决策契约与引擎的离线单测（无 GPU / 无网络）。"""

from omnipilot.decision.engine import DecisionEngine, HeuristicBackend, LetterLogitBackend
from omnipilot.decision.schema import (
    LETTERS,
    DecisionKind,
    DecisionRequest,
    DecisionResponse,
    build_prompt,
    gold_letter,
    is_correct,
    render_options,
    value_for_letter,
)
from omnipilot.runtime.llm import OllamaClient, OllamaLogprobsError


def _choice() -> DecisionRequest:
    return DecisionRequest.choice("裁剪视频用哪个域？", ["media", "code", "system"])


# --------------------------------------------------------------------- 契约
def test_render_and_prompt_same_order() -> None:
    request = _choice()
    rendered = render_options(request)
    assert rendered.splitlines()[0].startswith("A. media")
    assert rendered.splitlines()[2].startswith("C. system")
    prompt = build_prompt(request)
    assert "A, B, C" in prompt and render_options(request) in prompt


def test_gold_letter_matches_render_order() -> None:
    request = _choice()
    assert gold_letter(request, "media") == "A"
    assert gold_letter(request, "system") == "C"
    assert value_for_letter(request, "B") == "code"


def test_noul_fixed_option_order() -> None:
    request = DecisionRequest.noul("有依据吗？")
    assert request.options == ("true", "false")
    assert gold_letter(request, "true") == "A"


def test_score_grading_uses_argmax_grade() -> None:
    request = DecisionRequest.score("支持程度？", ["矛盾/不支持", "中立", "蕴含/支持"])
    assert gold_letter(request, "中立") == "B"
    assert value_for_letter(request, "C") == "蕴含/支持"


def test_is_correct_rejects_untrusted_response() -> None:
    request = _choice()
    assert not is_correct(request, None, "media")
    untrusted = DecisionResponse(
        kind=DecisionKind.CHOICE, letter="A", value="media", letter_ok=False
    )
    assert not is_correct(request, untrusted, "media")
    trusted = DecisionResponse(
        kind=DecisionKind.CHOICE, letter="A", value="media", letter_ok=True
    )
    assert is_correct(request, trusted, "media")


# --------------------------------------------------------------------- 引擎
def _letter_transport(token: str, logprob: float = -0.1):
    def transport(url: str, payload: dict) -> dict:
        return {
            "message": {"content": token},
            "logprobs": [
                {"token": token, "logprob": logprob},
                {"token": " junk", "logprob": -5.0},
            ],
        }

    return transport


def test_engine_missing_backend_returns_none() -> None:
    engine = DecisionEngine(backend=None)
    assert engine.available is False
    assert engine.decide(_choice()) is None


def test_letter_backend_parses_probabilities() -> None:
    client = OllamaClient(transport=_letter_transport("A", -0.05))
    backend = LetterLogitBackend(client, model="qwen2.5-1.5b")
    response = backend.decide(_choice())
    assert response is not None and response.letter_ok
    assert response.letter == "A" and response.value == "media"
    # top_logprobs 只含 A：概率图不完整必须显式暴露，不得编造。
    assert response.probabilities["media"] > 0.5
    assert set(response.diagnostics["missing_letters"]) == {"B", "C"}


def test_letter_backend_flags_reasoning_first_token() -> None:
    client = OllamaClient(transport=_letter_transport("We"))
    backend = LetterLogitBackend(client, model="qwen3:4b")
    response = backend.decide(_choice())
    assert response is not None and not response.letter_ok
    assert response.letter is None
    assert response.diagnostics.get("reasoning_prefix") == "we"


def test_letter_backend_flags_candidate_text_first_token() -> None:
    # 未按字母约定训练的模型：首 token 是候选原文（media），必须诚实暴露。
    client = OllamaClient(transport=_letter_transport("media"))
    backend = LetterLogitBackend(client, model="omnipilot-1.5b-v2")
    response = backend.decide(_choice())
    assert response is not None and not response.letter_ok
    engine = DecisionEngine(backend)
    assert engine.decide(_choice()) is None  # 不可信 -> 安全回退


def test_letter_backend_missing_logprobs_is_honest() -> None:
    def transport(url: str, payload: dict) -> dict:
        return {"message": {"content": ""}, "logprobs": []}

    backend = LetterLogitBackend(OllamaClient(transport=transport), model="m")
    response = backend.decide(_choice())
    assert response is not None and not response.letter_ok


def test_client_rejects_num_predict_one() -> None:
    client = OllamaClient(transport=_letter_transport("A"))
    try:
        client.chat_logprobs("m", "p", num_predict=1)
    except OllamaLogprobsError:
        return
    raise AssertionError("num_predict=1 必须报错（Ollama 会丢 logprobs）")


def test_heuristic_backend_baseline() -> None:
    backend = HeuristicBackend({"media": "视频 剪辑", "code": "代码 文件"})
    response = backend.decide(DecisionRequest.choice("帮我剪辑视频", ["media", "code"]))
    assert response is not None and response.value == "media"
    assert response.probabilities["media"] == 1.0


def test_letters_capacity_matches_max_candidates() -> None:
    request = DecisionRequest.choice("八选一", list("abcdefgh"))
    assert len(request.options) == len(LETTERS)
