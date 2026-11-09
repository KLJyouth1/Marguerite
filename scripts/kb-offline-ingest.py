#!/usr/bin/env python3
"""离线批量摄取知识库 —— 仅在网关 RPC 路径不可用/过慢时使用。

为什么存在：`kb.ingest_file` 在 **debug 构建** 下会随语料增长退化（单篇 10s+，
实测把网关 WS 主循环堵住 14s，最终 245 篇跑不完），但 release 构建不是这样。
批量导入一份几千篇的语料时，用本脚本一次性写盘比逐篇走 RPC 快两个数量级。

**必须与 Rust 侧保持字节兼容**，否则 `KnowledgeBase::load_from` 会读出不一致的
索引（例如分片边界不同导致同义词检索命中率变化）：

- 分片：`chunk_text(text, 400, 80)`（`core/src/kb/store.rs`）
- 去噪：丢 <20 字符的段落、lorem ipsum、标点占比 >0.5 的段落
  （`core/src/kb/denoiser.rs::noise_reason` 的前三条；近重复判定不复刻，
  因为它是 O(n²) 的，且对成篇导入意义不大）
- 哈希：`sha256(title + "\\n" + text)`
- 结构：`{version, next_id, documents[{doc_id,title,chunks,hash}], stats, sources[{path,doc_id,mtime_ms,size}]}`

用法：
    python scripts/kb-offline-ingest.py --manifest docs/knowledge/MANIFEST-2026-11-08.txt \
        --root D:/Downloads/Marguerite

前提：网关**必须先停**，否则它下次 `persist()` 会覆盖本脚本的写入。
"""
import argparse
import datetime
import hashlib
import json
import os
import re
import sys

SIZE = 400
OVERLAP = 80
STORE_REL = ("Marguerite", "kb", "store.json")


def store_path() -> str:
    base = os.environ.get("LOCALAPPDATA") or os.path.expanduser("~")
    return os.path.join(base, *STORE_REL)


def noise_reason(text: str):
    t = text.strip()
    if len(t) < 20:
        return "too_short"
    if "lorem ipsum" in t.lower():
        return "boilerplate"
    alnum = sum(1 for c in t if c.isalnum())
    punct = sum(1 for c in t if c in r"""!"#$%&'()*+,-./:;<=>?@[\]^_`{|}~""")
    if alnum == 0 or (punct / alnum) > 0.5:
        return "punctuation_spam"
    return None


def chunk_text(text: str, size: int = SIZE, overlap: int = OVERLAP):
    approx_words = max(size // 6, 8)
    overlap_words = max(overlap // 6, 2)
    out = []
    for p in text.split("\n\n"):
        if not p.strip():
            continue
        if len(p) <= size:
            out.append(p)
            continue
        words = p.split()
        if len(words) <= 1:
            start = 0
            while start < len(p):
                end = min(start + size, len(p))
                out.append(p[start:end])
                if end == len(p):
                    break
                start = max(end - overlap, 0)
        else:
            start = 0
            while start < len(words):
                end = min(start + approx_words, len(words))
                out.append(" ".join(words[start:end]))
                if end == len(words):
                    break
                start = max(end - overlap_words, 0)
    return out or [text]


def document_hash(title: str, text: str) -> str:
    h = hashlib.sha256()
    h.update(title.encode("utf-8"))
    h.update(b"\n")
    h.update(text.encode("utf-8"))
    return h.hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--root", required=True)
    ap.add_argument("--dry", action="store_true")
    args = ap.parse_args()

    sp = store_path()
    if not os.path.exists(sp):
        print(f"找不到知识库文件：{sp}", file=sys.stderr)
        return 2
    store = json.load(open(sp, encoding="utf-8"))
    store.setdefault("sources", [])
    store.setdefault("stats", {})
    known = {s["path"] for s in store["sources"]}

    entries = [
        line.strip()
        for line in open(args.manifest, encoding="utf-8")
        if line.strip() and not line.strip().startswith("#")
    ]

    added = skipped = dropped_paras = 0
    for rel in entries:
        abs_path = os.path.join(args.root, rel)
        if not os.path.isfile(abs_path):
            print(f"  ✗ 缺文件 {rel}")
            continue
        key = os.path.abspath(abs_path)
        if key in known or any(os.path.normcase(s["path"]) == os.path.normcase(key) for s in store["sources"]):
            skipped += 1
            continue
        raw = open(abs_path, encoding="utf-8", errors="ignore").read()
        kept = []
        for para in raw.split("\n\n"):
            para = para.strip()
            if not para:
                continue
            if noise_reason(para):
                dropped_paras += 1
                continue
            kept.append(para)
        if not kept:
            skipped += 1
            continue
        text = "\n\n".join(kept)
        chunks = chunk_text(text)
        doc_id = f"doc_{store['next_id']}"
        store["next_id"] += 1
        store["documents"].append(
            {
                "doc_id": doc_id,
                "title": rel,
                "chunks": chunks,
                "hash": document_hash(rel, text),
            }
        )
        st = os.stat(abs_path)
        store["sources"].append(
            {
                "path": key,
                "doc_id": doc_id,
                "mtime_ms": int(st.st_mtime * 1000),
                "size": st.st_size,
            }
        )
        known.add(key)
        added += 1

    store["stats"]["denoised_dropped"] = store["stats"].get("denoised_dropped", 0) + dropped_paras
    store["stats"]["last_ingest_at"] = datetime.datetime.now(datetime.timezone.utc).isoformat()

    chunks_total = sum(len(d["chunks"]) for d in store["documents"])
    print(
        f"写入 {added} 篇（跳过已存在/判噪 {skipped}），丢弃段落 {dropped_paras}；"
        f"合计 {len(store['documents'])} 篇 / {chunks_total} 分片"
    )
    if args.dry:
        print("[dry] 未落盘")
        return 0

    tmp = sp + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(store, f, ensure_ascii=False)
    os.replace(tmp, sp)
    print(f"已写入 {sp}（{os.path.getsize(sp)/1024/1024:.2f} MB）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
