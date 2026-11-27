"""统一内容索引：把提示词案例 / 插件 / 工程代码 / 媒体 / 画布节点收进同一份可检索索引。

为什么在侧车而不是 Rust 网关
----------------------------
Rust 网关对未显式实现的 `/api/*` 会原样转给本侧车（`core/src/gateway/sidecar_proxy.rs`），
所以新面放这里既能被工作台同源调用，又不用整包编译 `core/**`。索引是**旁路**：
它只读磁盘上的既有真源（技能 YAML、插件清单、代码文件、制片台项目 JSON、产物台账），
不复制成第二份业务真相，也不改写任何源文件。

诚实边界（必须体现在接口返回里）
--------------------------------
- 默认向量是**本地可复现**的哈希 TF 向量（字面分布相似度），不是大模型 embedding。
  只有真正配置了 embedding provider 才会出现 `backend=hybrid-provider-v1`。
- 二进制 / 超大文件跳过并计数；探测不到媒体尺寸/时长就留空（不填 0 冒充）。
- 增量更新按 `(mtime,size) → sha256` 判定；返回的 added/updated/removed/skipped 都是真实计数。

数据布局
--------
    ~/.marguerite/index/content.sqlite3     索引库（WAL）
    ~/.marguerite/index/weights.json        可选：dev 集调出的打分权重（缺失则用默认值）
"""

from __future__ import annotations

import hashlib
import json
import math
import os
import re
import sqlite3
import struct
import time
from collections.abc import Iterable, Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

SCHEMA_VERSION = 1
VECTOR_DIM = 256
MAX_BODY_CHARS = 20_000
MAX_FILE_BYTES = 512 * 1024
CODE_HEAD_BYTES = 8 * 1024

#: 默认打分权重。dev 集可以调出另一组写进 `weights.json`；test 集只用来报泛化读数。
DEFAULT_WEIGHTS: dict[str, float] = {
    "bm25": 2.6,
    "cosine": 1.4,
    "titleExact": 2.0,
    "titlePrefix": 1.2,
    "titleToken": 0.6,
    "tag": 0.8,
    "path": 0.5,
    "typeMatch": 0.8,
    "shapeBoost": 1.0,
}

#: 查询里出现显式类型词时，对同类型文档加一点先验。
#: 它不是"猜意图"，只处理用户已经说出类型的情况（例如"插件"）。
_TYPE_HINTS: dict[str, set[str]] = {
    "skill": {"技能", "skill"},
    "plugin": {"插件", "plugin", "扩展"},
    "canvas": {"画布", "canvas", "节点", "编排"},
    "media": {"素材", "资产", "视频", "图片", "音频", "成片", "首帧", "审片", "评审"},
    "code": {"代码", "源码", "函数", "模块", "文件"},
}


#: 中英术语表：只做**查询侧**扩展（中文意图 → 代码里真实出现的英文标识符）。
#: 词条在 `content_index_glossary.json` 里，逐条可审；索引侧不注入，文档向量只反映原文。
def _load_glossary() -> dict[str, str]:
    path = Path(__file__).with_name("content_index_glossary.json")
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {}
    if not isinstance(payload, dict):
        return {}
    terms = payload.get("terms")
    if not isinstance(terms, dict):
        return {}
    return {
        str(key).strip(): str(value).strip()
        for key, value in terms.items()
        if str(key).strip() and str(value).strip()
    }


_GLOSSARY: dict[str, str] = _load_glossary()

#: 查询形态识别：id / 路径 / 代码符号 属于"已经在指认对象"，给对应类型提权；
#: 自然语言查询不触发（自然语言只走 `_TYPE_HINTS` 里用户明说的类型词）。
_ID_TOKEN_RE = re.compile(r"\b(cn|as|st|mem|doc)_[0-9a-z]{4,}\b", re.IGNORECASE)
_PATH_RE = re.compile(r"(?:^|[\s\"'(])(?:[\w.-]+/){1,}[\w.-]+")
_CODE_EXT_RE = re.compile(r"\.(?:py|rs|ts|tsx|js|mjs|vue|toml)\b", re.IGNORECASE)
_RUST_PATH_RE = re.compile(r"\b[a-z_][\w]*::")
_FN_CALL_RE = re.compile(r"\b[a-zA-Z_]\w*\(\)")
_SYMBOL_RE = re.compile(r"\b[a-z][a-z0-9]*(?:_[a-z0-9]+)+\b", re.IGNORECASE)


def query_shape_boosts(query: str) -> dict[str, float]:
    """按查询形态返回类型提权；没命中形态就返回空（自然语言不加权）。"""
    raw = query or ""
    id_match = _ID_TOKEN_RE.search(raw)
    if id_match:
        prefix = id_match.group(1).lower()
        if prefix == "cn":
            return {"canvas": 1.0}
        if prefix == "as":
            return {"media": 1.0}
        if prefix == "st":
            return {"media": 0.5, "canvas": 0.5}
        return {}
    if (
        _PATH_RE.search(raw)
        or _CODE_EXT_RE.search(raw)
        or _RUST_PATH_RE.search(raw)
        or _FN_CALL_RE.search(raw)
        or _SYMBOL_RE.search(raw)
    ):
        return {"code": 1.0}
    return {}


_BACKEND_LOCAL = "hybrid-hashed-v1"
_BACKEND_PROVIDER = "hybrid-provider-v1"

_LATIN_RE = re.compile(r"[a-z0-9]+")
_CAMEL_RE = re.compile(r"(?<=[a-z0-9])(?=[A-Z])")
_CJK_RUN_RE = re.compile(r"[\u3400-\u4dbf\u4e00-\u9fff]+")
_WS_RE = re.compile(r"\s+")

_EXCLUDED_DIR_NAMES = {
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "dist",
    "__pycache__",
    ".venv",
    "venv",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    "coverage",
    "licenses",
    "edition",
    "privacy",
}
_EXCLUDED_FILE_PATTERNS = (
    re.compile(r"^\.env(\..*)?$", re.IGNORECASE),
    re.compile(r".*\.(key|pem|p12|pfx|keystore|jks)$", re.IGNORECASE),
    re.compile(r"^(id_rsa|id_ed25519)(\.pub)?$", re.IGNORECASE),
    re.compile(r".*\.(lock|log)$", re.IGNORECASE),
)
_CODE_EXTENSIONS = {".rs", ".py", ".ts", ".tsx", ".js", ".mjs", ".vue", ".css", ".scss"}

#: 查询与正文共用的噪声词。只去掉不承载检索意图的高频词，
#: 保留领域词（如「幂等」「召回」「画布」）。
_STOP_TOKENS = {
    # 拉丁
    "the",
    "and",
    "for",
    "with",
    "what",
    "how",
    "does",
    "do",
    "is",
    "are",
    "to",
    "in",
    "on",
    "of",
    "a",
    "an",
    "please",
    "help",
    "me",
    "which",
    "that",
    "this",
    "it",
    "be",
    "can",
    "should",
    "from",
    "by",
    "as",
    "at",
    "or",
    "not",
    "you",
    "your",
    "about",
    # 中文二元组
    "怎么",
    "如何",
    "什么",
    "哪些",
    "哪个",
    "以及",
    "相关",
    "关于",
    "一下",
    "帮我",
    "给我",
    "这个",
    "那个",
    "可以",
    "需要",
    "应该",
    "进行",
    "通过",
    "使用",
    "一个",
    "我们",
    "你们",
    "他们",
    "它们",
    "的是",
    "是否",
    "有没",
    "没有",
    "就是",
    "还是",
    "或者",
    "并且",
    "而且",
    "因为",
    "所以",
    "如果",
    "那么",
    "这样",
    "那样",
    "时候",
    "现在",
    "已经",
    "只是",
    "不能",
    "不会",
    "可能",
    "方式",
    "内容",
    "东西",
    "地方",
    "用于",
    "中的",
    "上的",
    "里地",
}


def marguerite_home() -> Path:
    override = os.environ.get("MARGUERITE_HOME", "").strip()
    return Path(override).expanduser() if override else Path.home() / ".marguerite"


def marguerite_data_dir() -> Path:
    """Rust 侧 `Config::data_dir()` 的同口径：`%LOCALAPPDATA%/Marguerite`。"""
    override = os.environ.get("MARGUERITE_DATA_DIR", "").strip()
    if override:
        return Path(override).expanduser()
    if os.name == "nt":
        base = os.environ.get("LOCALAPPDATA", "").strip()
        if base:
            return Path(base) / "Marguerite"
    return marguerite_home()


def repo_root() -> Path:
    """本文件位于 `<repo>/pyengine/src/opensquilla/gateway/`。"""
    return Path(__file__).resolve().parents[4]


def opensquilla_sidecar_home() -> Path:
    """侧车状态根：与 Rust 侧车 `OPENSQUILLA_HOME` / `OPENSQUILLA_STATE_DIR` 同口径。

    桌面端由 Rust 以 `OPENSQUILLA_HOME=<data_dir>/pyengine-home` 启动侧车；新库（索引、
    记忆）必须跟着侧车状态根走，否则会落到 `~/.marguerite`，既不进备份/迁移，也会
    在便携版或多 profile 下互相串库。
    """
    from opensquilla.paths import default_opensquilla_home  # noqa: PLC0415

    return default_opensquilla_home()


def index_root() -> Path:
    override = os.environ.get("MARGUERITE_INDEX_ROOT", "").strip()
    if override:
        return Path(override).expanduser()
    return opensquilla_sidecar_home() / "index"


# --------------------------------------------------------------------------- #
# 分词与向量
# --------------------------------------------------------------------------- #
def tokenize(text: str) -> list[str]:
    """拉丁词小写 + CJK 相邻二元组。

    不依赖 jieba（当前运行环境未安装）；二元组对中文查询的召回足够，
    且分词结果可复现（同一文本永远得到同一 token 序列）。
    """
    lowered = _CAMEL_RE.sub(" ", text or "").lower()
    if not lowered:
        return []
    out = _LATIN_RE.findall(lowered)
    for match in _CJK_RUN_RE.finditer(lowered):
        run = match.group(0)
        if len(run) == 1:
            out.append(run)
        else:
            out.extend(run[index : index + 2] for index in range(len(run) - 1))
    return [token for token in out if token not in _STOP_TOKENS]


def expand_query_terms(query: str, terms: list[str]) -> list[str]:
    """查询侧术语扩展：中文意图 → 代码里真实出现的英文标识符。

    只扩展查询，不扩展文档，避免把索引向量变成"术语表投影"而失真。
    """
    lowered = (query or "").lower()
    extra: list[str] = []
    for chinese, english in _GLOSSARY.items():
        if chinese in lowered:
            extra.extend(tokenize(english))
    return list(dict.fromkeys([*terms, *extra]))


def _bucket(token: str) -> tuple[int, float]:
    digest = hashlib.blake2b(token.encode("utf-8"), digest_size=8).digest()
    value = int.from_bytes(digest, "big")
    index = value % VECTOR_DIM
    sign = 1.0 if (value >> 63) & 1 else -1.0
    return index, sign


def vectorize(tokens: Iterable[str]) -> list[float]:
    """哈希 TF 向量（sublinear tf + 半程符号哈希），L2 归一化。"""
    vec = [0.0] * VECTOR_DIM
    counts: dict[str, int] = {}
    for token in tokens:
        if token:
            counts[token] = counts.get(token, 0) + 1
    for token, count in counts.items():
        index, sign = _bucket(token)
        vec[index] += sign * (1.0 + math.log(count))
    norm = math.sqrt(sum(v * v for v in vec))
    if norm <= 0:
        return vec
    return [v / norm for v in vec]


def _pack_vector(vec: list[float]) -> bytes:
    return struct.pack(f"<{VECTOR_DIM}f", *vec)


def _unpack_vector(blob: bytes | None) -> list[float]:
    if not blob or len(blob) != VECTOR_DIM * 4:
        return [0.0] * VECTOR_DIM
    return list(struct.unpack(f"<{VECTOR_DIM}f", blob))


def _cosine(a: list[float], b: list[float]) -> float:
    if not a or not b:
        return 0.0
    return float(sum(x * y for x, y in zip(a, b)))


def _short_hash(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8", "replace")).hexdigest()


# --------------------------------------------------------------------------- #
# 文档对象与来源扫描
# --------------------------------------------------------------------------- #
@dataclass
class SourceDoc:
    id: str
    type: str
    project: str
    title: str
    body: str
    path: str
    mtime: float
    size: int
    sha256: str
    meta: dict[str, Any] = field(default_factory=dict)
    tags: list[str] = field(default_factory=list)


def _stat(path: Path) -> tuple[float, int]:
    try:
        st = path.stat()
        return float(st.st_mtime), int(st.st_size)
    except OSError:
        return 0.0, 0


def _read_head(path: Path, limit: int) -> str | None:
    try:
        with path.open("rb") as fh:
            raw = fh.read(limit + 1)
    except OSError:
        return None
    if b"\x00" in raw[:1024]:
        return None
    try:
        return raw[:limit].decode("utf-8", "replace")
    except Exception:  # noqa: BLE001
        return None


def _excluded_file(name: str) -> bool:
    return any(pattern.match(name) for pattern in _EXCLUDED_FILE_PATTERNS)


def _walk_files(root: Path, *, max_files: int = 40_000) -> Iterator[Path]:
    if not root.is_dir():
        return
    count = 0
    stack = [root]
    while stack:
        current = stack.pop()
        try:
            entries = sorted(current.iterdir())
        except OSError:
            continue
        for entry in entries:
            try:
                if entry.is_dir():
                    if entry.name.lower() in _EXCLUDED_DIR_NAMES:
                        continue
                    stack.append(entry)
                    continue
                if not entry.is_file():
                    continue
            except OSError:
                continue
            count += 1
            if count > max_files:
                return
            yield entry


def _iter_skills() -> Iterator[SourceDoc]:
    roots = [marguerite_data_dir() / "skills", repo_root() / "skills"]
    for root in roots:
        if not root.is_dir():
            continue
        root_label = "user" if root == roots[0] else "repo"
        for path in _walk_files(root):
            if path.suffix.lower() not in {".yaml", ".yml"}:
                continue
            if _excluded_file(path.name):
                continue
            mtime, size = _stat(path)
            text = _read_head(path, MAX_BODY_CHARS)
            if text is None:
                continue
            data: dict[str, Any] = {}
            try:
                import yaml  # 局部导入：索引构建失败不应拖垮整个侧车

                loaded = yaml.safe_load(text)
                if isinstance(loaded, dict):
                    data = loaded
            except Exception:  # noqa: BLE001 — 坏 YAML 退化为纯文本检索
                data = {}
            name = str(data.get("name") or path.stem).strip()
            description = str(data.get("description") or "").strip()
            intent = data.get("intent") or []
            if isinstance(intent, str):
                intent = [intent]
            intent_list = [str(item) for item in intent if str(item).strip()]
            template = str(data.get("prompt_template") or data.get("prompt") or "")
            body = "\n".join(
                part for part in (description, " ".join(intent_list), template) if part
            )
            title = name or path.stem
            rel = path.relative_to(root).as_posix()
            yield SourceDoc(
                id=f"skill:{name}" if name else f"skill:{root_label}:{rel}",
                type="skill",
                project="",
                title=title,
                body=body[:MAX_BODY_CHARS],
                path=str(path),
                mtime=mtime,
                size=size,
                sha256=_short_hash(body or text),
                meta={
                    "root": root_label,
                    "relPath": rel,
                    "version": str(data.get("version") or ""),
                    "author": str(data.get("author") or ""),
                    "surface": "/skills",
                },
                tags=intent_list + [name],
            )


def _iter_plugins() -> Iterator[SourceDoc]:
    registry = marguerite_data_dir() / "plugins" / "registry.json"
    if registry.is_file():
        mtime, size = _stat(registry)
        try:
            data = json.loads(registry.read_text(encoding="utf-8", errors="replace"))
        except (OSError, json.JSONDecodeError):
            data = {}
        entries = data.get("entries") if isinstance(data, dict) else None
        if isinstance(entries, dict):
            for name, entry in entries.items():
                if not isinstance(entry, dict):
                    continue
                parts = [
                    str(entry.get("version") or ""),
                    " ".join(str(x) for x in entry.get("depends_on") or []),
                    "declarative" if entry.get("declarative") else "",
                ]
                body = " ".join(part for part in parts if part)
                yield SourceDoc(
                    id=f"plugin:{name}",
                    type="plugin",
                    project="",
                    title=str(entry.get("name") or name),
                    body=body,
                    path=str(registry),
                    mtime=mtime,
                    size=size,
                    sha256=_short_hash(json.dumps(entry, sort_keys=True, ensure_ascii=False)),
                    meta={
                        "enabled": bool(entry.get("enabled")),
                        "source": str(entry.get("source") or ""),
                        "surface": "/plugins",
                    },
                    tags=[str(name), "plugin"],
                )

    manifests = repo_root() / "plugins" / "manifests"
    if manifests.is_dir():
        for path in _walk_files(manifests):
            if not path.name.endswith(".plugin.json"):
                continue
            mtime, size = _stat(path)
            try:
                data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
            except (OSError, json.JSONDecodeError):
                continue
            if not isinstance(data, dict):
                continue
            name = str(data.get("name") or path.name.split(".")[0])
            description = str(data.get("description") or "")
            capabilities = data.get("capabilities") or []
            commands = data.get("slash_commands") or []
            command_text = " ".join(
                f"{item.get('name') or ''} {item.get('description') or ''}"
                for item in commands
                if isinstance(item, dict)
            )
            deps = " ".join(str(x) for x in data.get("dependencies") or [])
            body = " ".join(
                part
                for part in (
                    description,
                    " ".join(str(x) for x in capabilities),
                    command_text,
                    deps,
                )
                if part
            )
            yield SourceDoc(
                id=f"plugin:{name}",
                type="plugin",
                project="",
                title=name,
                body=body,
                path=str(path),
                mtime=mtime,
                size=size,
                sha256=_short_hash(json.dumps(data, sort_keys=True, ensure_ascii=False)),
                meta={
                    "version": str(data.get("version") or ""),
                    "author": str(data.get("author") or ""),
                    "surface": "/plugins",
                    "relPath": path.relative_to(manifests).as_posix(),
                },
                tags=[name, "plugin", *[str(x) for x in capabilities]],
            )


def _code_roots() -> list[Path]:
    override = os.environ.get("MARGUERITE_INDEX_CODE_ROOTS", "").strip()
    if override:
        if override.lower() in {"none", "off", "0", "-"}:
            return []
        return [Path(part).expanduser() for part in override.split(os.pathsep) if part.strip()]
    root = repo_root()
    candidates = [root / "core" / "src", root / "pyengine" / "src", root / "webui" / "src"]
    return [path for path in candidates if path.is_dir()]


def _iter_code() -> Iterator[SourceDoc]:
    for root in _code_roots():
        if not root.is_dir():
            continue
        project = root.parent.name if root.name == "src" else root.name
        for path in _walk_files(root):
            if path.suffix.lower() not in _CODE_EXTENSIONS:
                continue
            if _excluded_file(path.name):
                continue
            mtime, size = _stat(path)
            if size > MAX_FILE_BYTES:
                continue
            head = _read_head(path, CODE_HEAD_BYTES)
            if head is None:
                continue
            try:
                rel = path.relative_to(root).as_posix()
            except ValueError:
                rel = path.name
            yield SourceDoc(
                id=f"code:{project}:{rel}",
                type="code",
                project=project,
                title=rel,
                body=head,
                path=str(path),
                mtime=mtime,
                size=size,
                sha256=_short_hash(head),
                meta={
                    "language": path.suffix.lstrip("."),
                    "bytes": size,
                    "surface": "/graph",
                    "relPath": rel,
                },
                tags=[path.suffix.lstrip("."), project],
            )


def _studio_projects() -> list[Path]:
    return sorted((marguerite_home() / "studio" / "projects").glob("st_*.json"))


def _studio_project_files() -> list[tuple[Path, dict[str, Any]]]:
    out: list[tuple[Path, dict[str, Any]]] = []
    for path in _studio_projects():
        try:
            data = json.loads(path.read_text(encoding="utf-8", errors="replace"))
        except (OSError, json.JSONDecodeError):
            continue
        if isinstance(data, dict):
            out.append((path, data))
    return out


def _asset_text(project: dict[str, Any], asset: dict[str, Any]) -> str:
    lineage = asset.get("lineage") or {}
    shot = next(
        (s for s in project.get("shots") or [] if s.get("id") == lineage.get("shotId")),
        None,
    )
    scene = None
    if shot:
        scene = next(
            (sc for sc in project.get("scenes") or [] if sc.get("id") == shot.get("sceneId")),
            None,
        )
    prompt_text = ""
    if shot:
        versions = {v.get("id"): v for v in shot.get("promptVersions") or []}
        version = versions.get(lineage.get("promptVersionId"))
        prompt_text = str((version or {}).get("text") or "")
    return " ".join(
        part
        for part in (
            str(asset.get("name") or ""),
            " ".join(str(t) for t in asset.get("tags") or []),
            str(asset.get("text") or ""),
            prompt_text,
            " ".join(
                str((shot or {}).get(key) or "")
                for key in ("title", "action", "dialogue", "audioNote")
            ),
            " ".join(str((scene or {}).get(key) or "") for key in ("slug", "location", "synopsis")),
        )
        if part
    )


def _iter_media() -> Iterator[SourceDoc]:
    for project_path, project in _studio_project_files():
        project_id = str(project.get("id") or project_path.stem)
        mtime, _size = _stat(project_path)
        for asset in project.get("assets") or []:
            if not isinstance(asset, dict):
                continue
            asset_id = str(asset.get("id") or "")
            if not asset_id:
                continue
            body = _asset_text(project, asset)
            yield SourceDoc(
                id=f"media:{project_id}:{asset_id}",
                type="media",
                project=project_id,
                title=str(asset.get("name") or asset_id),
                body=body,
                path=str(project_path),
                mtime=mtime,
                size=int(asset.get("bytes") or 0),
                sha256=str(asset.get("sha256") or _short_hash(body)),
                meta={
                    "assetId": asset_id,
                    "projectId": project_id,
                    "width": asset.get("width"),
                    "height": asset.get("height"),
                    "durationSec": asset.get("durationSec"),
                    "origin": asset.get("origin"),
                    "lineage": asset.get("lineage") or {},
                    "surface": "/studio",
                    "route": f"/studio?project={project_id}&asset={asset_id}",
                },
                tags=[str(t) for t in asset.get("tags") or []]
                + [str((asset.get("lineage") or {}).get("shotId") or "")],
            )

    artifacts_root = marguerite_data_dir() / "artifacts"
    for path in _walk_files(artifacts_root, max_files=5_000):
        if path.suffix.lower() in {".db", ".sqlite", ".sqlite3"}:
            continue
        if _excluded_file(path.name):
            continue
        mtime, size = _stat(path)
        try:
            rel = path.relative_to(artifacts_root).as_posix()
        except ValueError:
            rel = path.name
        text_head = ""
        if path.suffix.lower() in {".md", ".txt", ".json", ".csv", ".py", ".yaml", ".yml", ".html"}:
            text_head = _read_head(path, CODE_HEAD_BYTES) or ""
        body = " ".join(part for part in (path.stem, rel, text_head) if part)
        yield SourceDoc(
            id=f"media:fs:{rel}",
            type="media",
            project="artifacts",
            title=path.name,
            body=body[:MAX_BODY_CHARS],
            path=str(path),
            mtime=mtime,
            size=size,
            sha256=_short_hash(body),
            meta={"surface": "/artifacts", "relPath": rel, "kind": path.suffix.lstrip(".")},
            tags=[path.suffix.lstrip(".")],
        )

    # 产物台账：每个 `<session>/<artifact>/meta.json` 就是一份 ArtifactRef。
    media_root = Path.home() / ".opensquilla" / "media"
    for meta_path in media_root.glob("**/meta.json"):
        try:
            payload = json.loads(meta_path.read_text(encoding="utf-8", errors="replace"))
        except (OSError, json.JSONDecodeError):
            continue
        if not isinstance(payload, dict) or not payload.get("id"):
            continue
        mtime, size = _stat(meta_path)
        name = str(payload.get("name") or payload.get("id"))
        body = " ".join(
            str(payload.get(key) or "") for key in ("name", "mime", "source", "session_key")
        )
        yield SourceDoc(
            id=f"media:artifact:{payload.get('id')}",
            type="media",
            project=str(payload.get("session_key") or "artifacts"),
            title=name,
            body=body.strip(),
            path=str(meta_path),
            mtime=mtime,
            size=int(payload.get("size") or size),
            sha256=str(payload.get("sha256") or _short_hash(body)),
            meta={
                "surface": "/artifacts",
                "mime": payload.get("mime"),
                "sessionKey": payload.get("session_key"),
            },
            tags=[str(payload.get("mime") or "")],
        )


def _iter_canvas() -> Iterator[SourceDoc]:
    for project_path, project in _studio_project_files():
        project_id = str(project.get("id") or project_path.stem)
        mtime, _size = _stat(project_path)
        shots = {str(s.get("id")): s for s in project.get("shots") or [] if isinstance(s, dict)}
        assets = {str(a.get("id")): a for a in project.get("assets") or [] if isinstance(a, dict)}
        nodes = (project.get("canvas") or {}).get("nodes") or []
        for node in nodes:
            if not isinstance(node, dict):
                continue
            node_id = str(node.get("id") or "")
            if not node_id:
                continue
            kind = str(node.get("kind") or "")
            ref_id = str(node.get("refId") or "")
            ref_bits: list[str] = []
            if kind == "shot" and ref_id in shots:
                shot = shots[ref_id]
                ref_bits = [
                    str(shot.get(key) or "") for key in ("title", "action", "dialogue", "audioNote")
                ]
            elif kind == "asset" and ref_id in assets:
                ref_bits = [
                    str(assets[ref_id].get("name") or ""),
                    str(assets[ref_id].get("text") or ""),
                ]
            node_title = f"{kind}:{ref_id or node_id}"
            body = " ".join(
                part
                for part in [
                    node_id,
                    node_title,
                    kind,
                    ref_id,
                    *ref_bits,
                    str(node.get("text") or ""),
                ]
                if part
            )
            yield SourceDoc(
                id=f"canvas:{project_id}:{node_id}",
                type="canvas",
                project=project_id,
                title=node_title,
                body=body,
                path=str(project_path),
                mtime=mtime,
                size=0,
                sha256=_short_hash(body),
                meta={
                    "nodeId": node_id,
                    "kind": kind,
                    "refId": ref_id,
                    "x": node.get("x"),
                    "y": node.get("y"),
                    "surface": "/studio",
                    "route": f"/studio?project={project_id}&node={node_id}",
                },
                tags=[kind, project_id],
            )

    # 项目图谱（/graph）：沿用同一份 ProjectGraph schema，节点也进统一索引。
    data_dir = Path(os.environ.get("MARGUERITE_DATA_DIR", "").strip() or marguerite_data_dir())
    graphs_dir = data_dir / "project_graphs"
    if graphs_dir.is_dir():
        for path in sorted(graphs_dir.glob("*.json")):
            try:
                graph = json.loads(path.read_text(encoding="utf-8", errors="replace"))
            except (OSError, json.JSONDecodeError):
                continue
            if not isinstance(graph, dict):
                continue
            project = str(graph.get("project") or path.stem)
            mtime, size = _stat(path)
            for node in graph.get("nodes") or []:
                if not isinstance(node, dict):
                    continue
                node_id = str(node.get("id") or "")
                if not node_id:
                    continue
                kind = str(node.get("kind") or "")
                label = str(node.get("label") or "")
                # 节点 id 与标题进正文：用户按 `cn_...`/`as_...` 查时能直接命中。
                node_title = f"{kind}:{label or node_id}"
                body = " ".join(
                    part for part in (node_id, node_title, kind, label, project) if part
                )
                yield SourceDoc(
                    id=f"canvas:graph:{path.stem}:{node_id}",
                    type="canvas",
                    project=project,
                    title=node_title,
                    body=body,
                    path=str(path),
                    mtime=mtime,
                    size=size,
                    sha256=_short_hash(body),
                    meta={
                        "graphNodeId": node_id,
                        "kind": kind,
                        "surface": "/graph",
                        "graphProject": project,
                    },
                    tags=[kind, "graph"],
                )


def iter_source_docs() -> Iterator[SourceDoc]:
    """所有来源；同 id 合并成一条（用户技能/插件注册表优先，仓库清单补充描述）。"""
    merged: dict[str, SourceDoc] = {}
    for source in (_iter_skills, _iter_plugins, _iter_code, _iter_media, _iter_canvas):
        try:
            for doc in source():
                previous = merged.get(doc.id)
                if previous is None:
                    merged[doc.id] = doc
                    continue
                if doc.body and doc.body not in previous.body:
                    previous.body = (previous.body + "\n" + doc.body)[:MAX_BODY_CHARS]
                previous.tags = list(dict.fromkeys([*previous.tags, *doc.tags]))
                if doc.mtime > previous.mtime:
                    previous.mtime = doc.mtime
                    previous.size = max(previous.size, doc.size)
                previous.meta = {**doc.meta, **previous.meta}
                previous.sha256 = _short_hash(previous.body)
        except Exception:  # noqa: BLE001 — 单一来源坏掉不拖垮其它来源
            continue
    yield from merged.values()


# --------------------------------------------------------------------------- #
# 索引库
# --------------------------------------------------------------------------- #
class ContentIndex:
    def __init__(
        self,
        root: Path | None = None,
        *,
        weights: dict[str, float] | None = None,
        embedder: Any | None = None,
    ) -> None:
        self.root = Path(root) if root is not None else index_root()
        self.root.mkdir(parents=True, exist_ok=True)
        self.db_path = self.root / "content.sqlite3"
        self.weights_path = self.root / "weights.json"
        self.weights = dict(DEFAULT_WEIGHTS)
        self.weights.update(self._load_weights())
        if weights:
            self.weights.update(weights)
        self.embedder = embedder
        self._conn: sqlite3.Connection | None = None
        self._memory: list[dict[str, Any]] | None = None
        self._memory_vectors: dict[str, list[float]] = {}
        self._generation = 0

    # -- 连接与建表 --------------------------------------------------------
    def connect(self) -> sqlite3.Connection:
        if self._conn is not None:
            return self._conn
        conn = sqlite3.connect(self.db_path, timeout=5.0, check_same_thread=False)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA journal_mode=WAL")
        conn.execute("PRAGMA busy_timeout=5000")
        conn.execute("PRAGMA synchronous=NORMAL")
        conn.execute(
            """
            CREATE TABLE IF NOT EXISTS meta(
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            )
            """
        )
        conn.execute(
            """
            CREATE TABLE IF NOT EXISTS document(
                rowid INTEGER PRIMARY KEY AUTOINCREMENT,
                id TEXT NOT NULL UNIQUE,
                type TEXT NOT NULL,
                project TEXT NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                path TEXT NOT NULL,
                mtime REAL NOT NULL,
                size INTEGER NOT NULL,
                sha256 TEXT NOT NULL,
                meta TEXT NOT NULL,
                tags TEXT NOT NULL,
                tokens TEXT NOT NULL,
                vector BLOB,
                updated_at REAL NOT NULL
            )
            """
        )
        conn.execute("CREATE INDEX IF NOT EXISTS document_type ON document(type)")
        conn.execute("CREATE INDEX IF NOT EXISTS document_project ON document(project)")
        conn.execute("CREATE INDEX IF NOT EXISTS document_mtime ON document(mtime)")
        try:
            conn.execute(
                """
                CREATE VIRTUAL TABLE IF NOT EXISTS document_fts
                USING fts5(tokens, title, tokenize='unicode61')
                """
            )
            self._fts = True
        except sqlite3.OperationalError:
            self._fts = False
        conn.commit()
        self._conn = conn
        return conn

    def close(self) -> None:
        if self._conn is not None:
            self._conn.close()
            self._conn = None

    def _load_weights(self) -> dict[str, float]:
        try:
            raw = json.loads(self.weights_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            return {}
        if not isinstance(raw, dict):
            return {}
        out: dict[str, float] = {}
        for key in DEFAULT_WEIGHTS:
            value = raw.get(key)
            if isinstance(value, (int, float)) and not isinstance(value, bool):
                out[key] = float(value)
        return out

    # -- 构建 --------------------------------------------------------------
    def build(
        self, *, full: bool = False, docs: Iterable[SourceDoc] | None = None
    ) -> dict[str, Any]:
        started = time.perf_counter()
        conn = self.connect()
        existing = {
            row["id"]: row
            for row in conn.execute("SELECT id, mtime, size, sha256 FROM document").fetchall()
        }
        collected = list(docs if docs is not None else iter_source_docs())
        added = updated = skipped = removed = 0
        seen: set[str] = set()
        for doc in collected:
            seen.add(doc.id)
            old = existing.get(doc.id)
            if (
                not full
                and old is not None
                and abs(float(old["mtime"]) - doc.mtime) < 1e-6
                and int(old["size"]) == doc.size
            ):
                skipped += 1
                continue
            if not full and old is not None and old["sha256"] == doc.sha256:
                conn.execute(
                    "UPDATE document SET mtime = ?, size = ?, updated_at = ? WHERE id = ?",
                    (doc.mtime, doc.size, time.time(), doc.id),
                )
                skipped += 1
                continue
            title_tokens = " ".join(tokenize(doc.title))
            body_tokens = " ".join(tokenize(doc.body))
            vector = vectorize(tokenize(f"{doc.title} {doc.body} {' '.join(doc.tags)}"))
            payload = (
                doc.type,
                doc.project,
                doc.title,
                doc.body[:MAX_BODY_CHARS],
                doc.path,
                doc.mtime,
                doc.size,
                doc.sha256,
                json.dumps(doc.meta, ensure_ascii=False, sort_keys=True),
                json.dumps(doc.tags, ensure_ascii=False),
                f"{title_tokens} {body_tokens}".strip(),
                _pack_vector(vector),
                time.time(),
            )
            if old is None:
                cursor = conn.execute(
                    """
                    INSERT INTO document(
                        id, type, project, title, body, path, mtime, size, sha256,
                        meta, tags, tokens, vector, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    """,
                    (doc.id, *payload),
                )
                if self._fts:
                    conn.execute(
                        "INSERT INTO document_fts(rowid, tokens, title) VALUES (?, ?, ?)",
                        (cursor.lastrowid, f"{title_tokens} {body_tokens}".strip(), title_tokens),
                    )
                added += 1
            else:
                conn.execute(
                    """
                    UPDATE document SET type = ?, project = ?, title = ?, body = ?, path = ?,
                        mtime = ?, size = ?, sha256 = ?, meta = ?, tags = ?, tokens = ?,
                        vector = ?, updated_at = ?
                    WHERE id = ?
                    """,
                    (*payload, doc.id),
                )
                if self._fts:
                    row = conn.execute(
                        "SELECT rowid FROM document WHERE id = ?", (doc.id,)
                    ).fetchone()
                    if row is not None:
                        conn.execute("DELETE FROM document_fts WHERE rowid = ?", (row["rowid"],))
                        conn.execute(
                            "INSERT INTO document_fts(rowid, tokens, title) VALUES (?, ?, ?)",
                            (row["rowid"], f"{title_tokens} {body_tokens}".strip(), title_tokens),
                        )
                updated += 1

        stale = [doc_id for doc_id in existing if doc_id not in seen]
        for doc_id in stale:
            if self._fts:
                row = conn.execute("SELECT rowid FROM document WHERE id = ?", (doc_id,)).fetchone()
                if row is not None:
                    conn.execute("DELETE FROM document_fts WHERE rowid = ?", (row["rowid"],))
            conn.execute("DELETE FROM document WHERE id = ?", (doc_id,))
            removed += 1

        elapsed_ms = round((time.perf_counter() - started) * 1000, 1)
        stats = {
            "docs": conn.execute("SELECT COUNT(*) AS n FROM document").fetchone()["n"],
            "added": added,
            "updated": updated,
            "removed": removed,
            "skipped": skipped,
            "elapsedMs": elapsed_ms,
            "full": bool(full),
            "builtAt": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        }
        conn.execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES ('last_build', ?)",
            (json.dumps(stats, ensure_ascii=False),),
        )
        conn.commit()
        try:
            conn.execute("PRAGMA wal_checkpoint(TRUNCATE)")
        except sqlite3.OperationalError:
            pass
        self._memory = None
        self._memory_vectors = {}
        self._generation += 1
        return stats

    def _ensure_memory(self) -> list[dict[str, Any]]:
        if self._memory is not None:
            return self._memory
        conn = self.connect()
        rows = conn.execute(
            """
            SELECT id, type, project, title, body, path, mtime, size, meta, tags, vector, updated_at
            FROM document
            """
        ).fetchall()
        docs: list[dict[str, Any]] = []
        vectors: dict[str, list[float]] = {}
        for row in rows:
            meta: dict[str, Any] = {}
            try:
                meta = json.loads(row["meta"]) or {}
            except json.JSONDecodeError:
                meta = {}
            try:
                tags = json.loads(row["tags"]) or []
            except json.JSONDecodeError:
                tags = []
            doc = {
                "id": row["id"],
                "type": row["type"],
                "project": row["project"],
                "title": row["title"],
                "body": row["body"],
                "path": row["path"],
                "mtime": row["mtime"],
                "size": row["size"],
                "meta": meta,
                "tags": tags,
                "updatedAt": row["updated_at"],
            }
            docs.append(doc)
            vectors[doc["id"]] = _unpack_vector(row["vector"])
        self._memory = docs
        self._memory_vectors = vectors
        return docs

    # -- 查询 --------------------------------------------------------------
    def stats(self) -> dict[str, Any]:
        conn = self.connect()
        by_type = {
            row["type"]: row["n"]
            for row in conn.execute(
                "SELECT type, COUNT(*) AS n FROM document GROUP BY type"
            ).fetchall()
        }
        by_project = {
            row["project"]: row["n"]
            for row in conn.execute(
                "SELECT project, COUNT(*) AS n FROM document GROUP BY project"
            ).fetchall()
        }
        meta_raw = conn.execute("SELECT value FROM meta WHERE key = 'last_build'").fetchone()
        last_build: dict[str, Any] = {}
        if meta_raw:
            try:
                last_build = json.loads(meta_raw["value"])
            except json.JSONDecodeError:
                last_build = {}
        total = sum(by_type.values())
        return {
            "ok": True,
            "docs": total,
            "byType": by_type,
            "byProject": by_project,
            "indexBytes": self._index_bytes(),
            "dbPath": str(self.db_path),
            "fts": self._fts,
            "backend": _BACKEND_PROVIDER if self.embedder is not None else _BACKEND_LOCAL,
            "weights": self.weights,
            "glossaryTerms": len(_GLOSSARY),
            "glossary": _GLOSSARY,
            "lastBuild": last_build,
        }

    def _index_bytes(self) -> int:
        total = 0
        for suffix in ("", "-wal", "-shm"):
            path = Path(str(self.db_path) + suffix)
            try:
                total += path.stat().st_size
            except OSError:
                continue
        return total

    def _filtered(
        self, types: set[str] | None, project: str | None, since: float | None, until: float | None
    ) -> list[dict[str, Any]]:
        docs = self._ensure_memory()
        out = []
        for doc in docs:
            if types and doc["type"] not in types:
                continue
            if project and doc["project"] != project:
                continue
            if since is not None and float(doc["mtime"]) < since:
                continue
            if until is not None and float(doc["mtime"]) > until:
                continue
            out.append(doc)
        return out

    def _fts_ranks(self, terms: list[str], limit: int = 4000) -> dict[str, float]:
        if not self._fts or not terms:
            return {}
        expression = " OR ".join(f'"{term}"' for term in dict.fromkeys(terms) if term)
        if not expression:
            return {}
        conn = self.connect()
        try:
            rows = conn.execute(
                """
                SELECT d.id AS id, bm25(document_fts) AS rank
                FROM document_fts
                JOIN document d ON d.rowid = document_fts.rowid
                WHERE document_fts MATCH ?
                ORDER BY rank
                LIMIT ?
                """,
                (expression, limit),
            ).fetchall()
        except sqlite3.OperationalError:
            return {}
        return {row["id"]: float(-row["rank"]) for row in rows if row["rank"] is not None}

    def _field_flags(
        self, doc: dict[str, Any], query: str, terms: list[str]
    ) -> tuple[dict[str, float], list[str]]:
        """返回字段命中**标志**（0/1），权重由调用方决定，便于离线调权。"""
        flags = {"titleExact": 0.0, "titlePrefix": 0.0, "titleToken": 0.0, "tag": 0.0, "path": 0.0}
        matched: list[str] = []
        title_lower = doc["title"].lower()
        query_lower = query.lower().strip()
        if query_lower and title_lower == query_lower:
            flags["titleExact"] = 1.0
            matched.append("title")
        elif query_lower and (query_lower in title_lower or title_lower.startswith(query_lower)):
            flags["titlePrefix"] = 1.0
            matched.append("title")
        title_tokens = set(tokenize(doc["title"]))
        if any(term in title_tokens for term in terms):
            flags["titleToken"] = 1.0
            if "title" not in matched:
                matched.append("title")
        body_lower = doc["body"].lower()
        if any(term in body_lower for term in terms):
            matched.append("body")
        tag_text = " ".join(str(tag) for tag in doc["tags"]).lower()
        if any(term and term in tag_text for term in terms[:6]):
            flags["tag"] = 1.0
            matched.append("tag")
        rel_path = str((doc.get("meta") or {}).get("relPath") or "")
        path_source = rel_path or doc["path"]
        path_tokens = set(tokenize(path_source))
        if any(term in path_tokens for term in terms):
            flags["path"] = 1.0
            matched.append("path")
        return flags, matched

    @staticmethod
    def _snippet(body: str, query: str, terms: list[str], width: int = 90) -> str:
        if not body:
            return ""
        haystack = body.lower()
        index = -1
        for probe in [query.strip().lower(), *terms]:
            if probe and probe in haystack:
                index = haystack.find(probe)
                break
        if index < 0:
            return body[: width * 2].replace("\n", " ")
        start = max(0, index - width)
        end = min(len(body), index + len(query or terms[0]) + width)
        prefix = "…" if start > 0 else ""
        suffix = "…" if end < len(body) else ""
        return prefix + body[start:end].replace("\n", " ") + suffix

    def components(
        self,
        query: str,
        *,
        types: Iterable[str] | None = None,
        project: str | None = None,
        since: float | None = None,
        until: float | None = None,
    ) -> list[dict[str, Any]]:
        """把打分拆成可复用的原始成分，供检索与离线调权共用同一套召回。

        调权只改权重、不改召回集合，避免「调参脚本与线上走两条代码路径」。
        """
        type_set = {t for t in (types or []) if t}
        docs = self._filtered(type_set or None, project or None, since, until)
        query = (query or "").strip()
        terms = expand_query_terms(query, tokenize(query))
        if not query or not terms:
            return []
        ranks = self._fts_ranks(terms)
        query_vector = vectorize(terms)
        if self.embedder is not None:
            try:
                query_vector = list(self.embedder(query))
            except Exception:  # noqa: BLE001 — provider 失败退回本地向量，不假装成功
                query_vector = vectorize(terms)
        lowered_query = query.lower()
        intent_types = {
            doc_type
            for doc_type, hints in _TYPE_HINTS.items()
            if any(hint in lowered_query for hint in hints)
        }
        shape_boosts = query_shape_boosts(query)

        raw: list[dict[str, Any]] = []
        for doc in docs:
            rank = ranks.get(doc["id"])
            cosine = _cosine(query_vector, self._memory_vectors.get(doc["id"], []))
            if rank is None and cosine < 0.15:
                continue
            flags, matched = self._field_flags(doc, query, terms)
            raw.append(
                {
                    "doc": doc,
                    "rank": rank or 0.0,
                    "cosine": max(0.0, cosine),
                    "flags": flags,
                    "matched": matched,
                    "typeMatch": 1.0 if doc["type"] in intent_types else 0.0,
                    "shapeBoost": shape_boosts.get(doc["type"], 0.0),
                }
            )
        max_rank = max((item["rank"] for item in raw), default=0.0)
        for item in raw:
            item["bm25"] = item["rank"] / max_rank if max_rank > 0 else 0.0
        return raw

    @staticmethod
    def rank_with_weights(
        raw: list[dict[str, Any]], weights: dict[str, float]
    ) -> list[tuple[dict[str, Any], float]]:
        scored = [
            (
                item,
                weights.get("bm25", 2.6) * item["bm25"]
                + weights.get("cosine", 1.4) * item["cosine"]
                + weights.get("titleExact", 2.0) * item["flags"]["titleExact"]
                + weights.get("titlePrefix", 1.2) * item["flags"]["titlePrefix"]
                + weights.get("titleToken", 0.6) * item["flags"]["titleToken"]
                + weights.get("tag", 0.8) * item["flags"]["tag"]
                + weights.get("path", 0.5) * item["flags"]["path"]
                + weights.get("typeMatch", 0.8) * item.get("typeMatch", 0.0)
                + weights.get("shapeBoost", 1.0) * item.get("shapeBoost", 0.0),
            )
            for item in raw
        ]
        scored.sort(key=lambda pair: (-pair[1], pair[0]["doc"]["title"]))
        return scored

    def search(
        self,
        query: str,
        *,
        types: Iterable[str] | None = None,
        project: str | None = None,
        since: float | None = None,
        until: float | None = None,
        limit: int = 20,
        offset: int = 0,
        weights: dict[str, float] | None = None,
    ) -> dict[str, Any]:
        started = time.perf_counter()
        active = dict(self.weights)
        if weights:
            active.update(weights)
        query = (query or "").strip()
        terms = tokenize(query)
        if not query:
            type_set = {t for t in (types or []) if t}
            docs = self._filtered(type_set or None, project or None, since, until)
            docs.sort(key=lambda item: float(item["mtime"]), reverse=True)
            return self._page(docs, [], [], limit, offset, query, terms, started, vector_only=False)

        raw = self.components(query, types=types, project=project, since=since, until=until)
        scored = self.rank_with_weights(raw, active)
        return self._page(
            [item["doc"] for item, _score in scored],
            [score for _item, score in scored],
            [item["matched"] for item, _score in scored],
            limit,
            offset,
            query,
            terms,
            started,
            vector_only=False,
        )

    def _page(
        self,
        docs: list[dict[str, Any]],
        scores: list[float],
        matched: list[list[str]],
        limit: int,
        offset: int,
        query: str,
        terms: list[str],
        started: float,
        *,
        vector_only: bool,
    ) -> dict[str, Any]:
        total = len(docs)
        limit = max(1, min(int(limit or 20), 100))
        offset = max(0, int(offset or 0))
        window = docs[offset : offset + limit]
        items = []
        for index, doc in enumerate(window):
            absolute = offset + index
            score = scores[absolute] if absolute < len(scores) else 0.0
            fields = matched[absolute] if absolute < len(matched) else []
            items.append(
                {
                    "id": doc["id"],
                    "type": doc["type"],
                    "project": doc["project"],
                    "title": doc["title"],
                    "path": doc["path"],
                    "score": round(float(score), 4),
                    "matchedFields": fields,
                    "snippet": self._snippet(doc["body"], query, terms),
                    "meta": doc["meta"],
                    "updatedAt": doc["updatedAt"],
                }
            )
        return {
            "ok": True,
            "query": query,
            "total": total,
            "limit": limit,
            "offset": offset,
            "items": items,
            "tookMs": round((time.perf_counter() - started) * 1000, 1),
            "backend": _BACKEND_PROVIDER if self.embedder is not None else _BACKEND_LOCAL,
        }


__all__ = [
    "ContentIndex",
    "DEFAULT_WEIGHTS",
    "SourceDoc",
    "iter_source_docs",
    "query_shape_boosts",
    "tokenize",
    "vectorize",
    "index_root",
    "marguerite_home",
    "marguerite_data_dir",
]
