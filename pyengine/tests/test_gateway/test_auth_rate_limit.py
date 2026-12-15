from __future__ import annotations

from opensquilla.gateway.token_store import AuthFailureLimiter


def test_failure_limiter_allows_five_then_applies_bounded_backoff() -> None:
    now = 1_000.0
    limiter = AuthFailureLimiter(clock=lambda: now)

    delays = [
        limiter.record_failure("192.168.1.7", "laptop")
        for _ in range(12)
    ]

    assert delays[:5] == [0.0] * 5
    assert delays[5:] == [1.0, 2.0, 4.0, 8.0, 16.0, 30.0, 30.0]


def test_failure_limiter_tracks_peer_and_public_id_independently() -> None:
    limiter = AuthFailureLimiter(clock=lambda: 1_000.0)

    for index in range(5):
        assert limiter.record_failure(f"192.168.1.{index}", "shared") == 0.0

    assert limiter.record_failure("192.168.1.99", "shared") == 1.0
    assert limiter.record_failure("192.168.1.99", "different") == 0.0


def test_failure_window_expires() -> None:
    now = [1_000.0]
    limiter = AuthFailureLimiter(clock=lambda: now[0])
    for _ in range(6):
        limiter.record_failure("192.168.1.7", "laptop")

    now[0] += 61.0

    assert limiter.record_failure("192.168.1.7", "laptop") == 0.0


def test_failure_limiter_caps_tracked_keys_under_random_key_flood() -> None:
    """随机 key 洪泛不得把限流表撑成无界字典。"""
    limiter = AuthFailureLimiter(clock=lambda: 1_000.0)

    for index in range(5_000):
        limiter.record_failure(f"10.0.{index // 256}.{index % 256}", f"public-{index}")

    tracked = len(limiter._failures)
    assert tracked <= 4_096, f"limiter tracked {tracked} keys without bound"


def test_failure_limiter_normalizes_hostile_keys_and_exposes_entry_count() -> None:
    """超长/非法字符 key 必须被规范化成有界长度，且条目数可观测。"""
    limiter = AuthFailureLimiter(clock=lambda: 1_000.0)

    hostile = ("x" * 100_000, "bad key\nwith newline", "\x00\x01control")
    for value in hostile:
        limiter.record_failure(value, value)

    assert limiter.entry_count() == len(limiter._failures)
    # 三个不同的恶意值 × (peer, token) 两个作用域 = 六条互不合并的记录。
    assert limiter.entry_count() == 6
    assert all(len(key) <= 256 for key in limiter._failures), list(limiter._failures)
