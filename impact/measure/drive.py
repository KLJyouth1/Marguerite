"""impact 引擎实测驱动：热查询 / 无变更刷新 / 改后首查 三组对照 + 进程内存采样。

只读写 impact/ 内文件；索引语料为真实仓库。污染判定：无变更组要求 parsed_files==0，
改后组要求 parsed_files==1（仅 probe.rs），违反者剔除并计数（并发会话施工干扰）。
"""

import ctypes
import json
import math
import os
import statistics
import subprocess
import sys
import time
from ctypes import wintypes

ROOT = r"D:\Downloads\Marguerite"
EXE = os.path.join(ROOT, "impact", "target", "release", "marguerite-impact.exe")
CACHE = os.path.join(ROOT, "impact", "measure", "cache.json")
TINY_CACHE = os.path.join(ROOT, "impact", "measure", "tiny-cache.json")
PROBE = os.path.join(ROOT, "impact", "measure", "probe.rs")
OUT = os.path.join(ROOT, "impact", "measure", "results.json")
TARGET_FILE = "core/src/codeintel/search.rs"
TARGET_NAME = "search"

HOT_N = 200
NOCHANGE_N = 120
CHANGED_N = 60


class PROCESS_MEMORY_COUNTERS_EX(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("PageFaultCount", wintypes.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
        ("PrivateUsage", ctypes.c_size_t),
    ]


_kernel32 = ctypes.windll.kernel32
_kernel32.OpenProcess.restype = wintypes.HANDLE
_kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
_kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
_psapi = ctypes.windll.psapi
_psapi.GetProcessMemoryInfo.argtypes = [
    wintypes.HANDLE,
    ctypes.POINTER(PROCESS_MEMORY_COUNTERS_EX),
    wintypes.DWORD,
]


def rss(pid):
    handle = _kernel32.OpenProcess(0x0410, False, pid)
    if not handle:
        return None
    try:
        counters = PROCESS_MEMORY_COUNTERS_EX()
        counters.cb = ctypes.sizeof(counters)
        if _psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb):
            return {
                "working_set": int(counters.WorkingSetSize),
                "private": int(counters.PrivateUsage),
                "peak_working_set": int(counters.PeakWorkingSetSize),
            }
        return None
    finally:
        _kernel32.CloseHandle(handle)


class Serve:
    def __init__(self, refresh_ms, cache=CACHE, root=ROOT):
        self.proc = subprocess.Popen(
            [EXE, "--serve", "--root", root, "--cache", cache,
             "--refresh-ms", str(refresh_ms)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, encoding="utf-8", bufsize=1,
        )
        line = self.proc.stdout.readline()
        self.ready = json.loads(line)
        if self.ready.get("type") != "ready":
            raise RuntimeError(f"unexpected ready: {self.ready}")
        self.pid = self.ready["pid"]

    def query(self, file=TARGET_FILE, name=TARGET_NAME, depth=2):
        payload = json.dumps({"file": file, "name": name, "depth": depth})
        start = time.perf_counter()
        self.proc.stdin.write(payload + "\n")
        self.proc.stdin.flush()
        line = self.proc.stdout.readline()
        roundtrip_us = (time.perf_counter() - start) * 1e6
        return roundtrip_us, json.loads(line)

    def close(self):
        self.proc.stdin.close()
        try:
            self.proc.wait(timeout=30)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
        err = self.proc.stderr.read()
        if err.strip():
            print(f"[serve stderr] {err.strip()}", file=sys.stderr)


def percentiles(samples):
    ordered = sorted(samples)
    n = len(ordered)

    def rank(q):
        return ordered[min(n - 1, max(0, math.ceil(q * n) - 1))]

    return {
        "n": n,
        "p50": round(rank(0.50), 1),
        "p95": round(rank(0.95), 1),
        "p99": round(rank(0.99), 1),
        "min": round(ordered[0], 1),
        "max": round(ordered[-1], 1),
        "mean": round(statistics.fmean(ordered), 1),
    }


def write_probe(trial):
    with open(PROBE, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(
            f"// impact measure probe trial {trial}\n"
            f"pub fn measure_probe() -> usize {{ {trial} }}\n"
        )


def run_phase(name, refresh_ms, count, mutate, expect_parsed, rss_every):
    serve = Serve(refresh_ms)
    print(f"[{name}] ready: cache_load_ms={serve.ready['cache_load_ms']} "
          f"fingerprint={serve.ready['graph_fingerprint'][:16]}...", flush=True)
    server_us, roundtrip_us, contaminated, errors, rss_samples = [], [], [], [], []
    report_bytes = []
    attempt = 0
    max_attempts = count * 4
    while len(server_us) < count and attempt < max_attempts:
        if mutate:
            write_probe(attempt)
        elapsed, resp = serve.query()
        attempt += 1
        if not resp.get("ok"):
            errors.append({"attempt": attempt, "error": resp.get("error"),
                           "query_us": resp.get("query_us")})
            print(f"[{name}] attempt {attempt}: refresh/query error (并发文件 churn?): "
                  f"{str(resp.get('error'))[:80]}", flush=True)
            time.sleep(0.05)
            continue
        stats = resp["report"]["stats"]
        ok = (
            resp["refreshed"] == (refresh_ms == 0)
            and stats["parsed_files"] == expect_parsed
            and stats["removed_files"] == 0
        )
        if not ok:
            contaminated.append({"attempt": attempt, "refreshed": resp["refreshed"],
                                 "parsed": stats["parsed_files"],
                                 "removed": stats["removed_files"]})
            time.sleep(0.05)
            continue
        server_us.append(resp["query_us"])
        roundtrip_us.append(elapsed)
        report_bytes.append(len(json.dumps(resp["report"], ensure_ascii=False).encode("utf-8")))
        i = len(server_us) - 1
        if i % rss_every == 0 or i == count - 1:
            sample = rss(serve.pid)
            if sample:
                rss_samples.append({"sample": i, **sample})
        if (i + 1) % 20 == 0:
            print(f"[{name}] {i + 1}/{count} last_query_us={resp['query_us']} "
                  f"(attempts={attempt})", flush=True)
    result = {
        "ready": serve.ready,
        "attempts": attempt,
        "server_us": percentiles(server_us) if server_us else None,
        "roundtrip_us": percentiles(roundtrip_us) if roundtrip_us else None,
        "server_us_raw": server_us,
        "roundtrip_us_raw": [round(v, 1) for v in roundtrip_us],
        "report_bytes": percentiles([float(v) for v in report_bytes]) if report_bytes else None,
        "contaminated": contaminated,
        "errors": errors,
        "rss": rss_samples,
    }
    serve.close()
    return result


def save(results):
    with open(OUT, "w", encoding="utf-8") as handle:
        json.dump(results, handle, ensure_ascii=False, indent=1)


def main():
    results = {"target": {"file": TARGET_FILE, "name": TARGET_NAME, "depth": 2}}

    tiny = Serve(3_600_000, cache=TINY_CACHE, root=os.path.join(ROOT, "impact", "measure"))
    for _ in range(3):
        tiny.query(file="probe.rs", name="measure_probe")
    results["baseline_rss"] = rss(tiny.pid)
    results["tiny_ready"] = tiny.ready
    tiny.close()
    print(f"[baseline] tiny-index rss={results['baseline_rss']}", flush=True)

    results["hot"] = run_phase("hot", 3_600_000, HOT_N, False, 0, 40)
    save(results)
    results["nochange_refresh"] = run_phase("nochange", 0, NOCHANGE_N, False, 0, 20)
    save(results)
    results["changed_refresh"] = run_phase("changed", 0, CHANGED_N, True, 1, 10)
    save(results)
    for phase in ("hot", "nochange_refresh", "changed_refresh"):
        data = results[phase]
        print(f"\n== {phase} ==", flush=True)
        print(f"  server_us:    {data['server_us']}", flush=True)
        print(f"  roundtrip_us: {data['roundtrip_us']}", flush=True)
        print(f"  contaminated: {len(data['contaminated'])}", flush=True)
        if data["rss"]:
            last = data["rss"][-1]
            print(f"  rss last: working_set={last['working_set'] / 1048576:.2f} MiB "
                  f"private={last['private'] / 1048576:.2f} MiB", flush=True)
    print(f"\nresults -> {OUT}", flush=True)


if __name__ == "__main__":
    main()