import httpx
import pytest
from fastapi.testclient import TestClient

from marguerite_workbench.api import app
from marguerite_workbench import research_sources as sources


@pytest.fixture
def client(_isolated_env):
    with TestClient(app) as client:
        yield client


def test_layered_partial(client, monkeypatch):
    paths = []

    def respond(req):
        assert req.method == "GET"
        paths.append(req.url.path)
        if req.url.path.endswith("esearch.fcgi"):
            return httpx.Response(200, json={"esearchresult": {"idlist": ["123"]}})
        if req.url.path.endswith("efetch.fcgi"):
            assert req.url.params["id"] == "123"
            return httpx.Response(200, text="<PubmedArticleSet><PubmedArticle><MedlineCitation><PMID>123</PMID>"
                                  "<Article><ArticleTitle>Measured title</ArticleTitle></Article></MedlineCitation>"
                                  "</PubmedArticle></PubmedArticleSet>")
        if req.url.path == "/api/query":
            return httpx.Response(200, text='<feed xmlns="http://www.w3.org/2005/Atom"/>')
        return httpx.Response(429)

    with httpx.Client(transport=httpx.MockTransport(respond)) as upstream:
        monkeypatch.setattr(httpx, "get", upstream.get)
        res = client.post("/api/research", json={"query": "a & b", "mode": "layered"})
    assert len(paths) == 4
    assert res.status_code == 200
    data = res.json()
    assert data["status"] == "partial"
    reports = {s["source"]: s for s in data["sources"]}
    assert reports["arxiv"]["status"] == "empty"
    assert reports["github"]["http_status"] == 429
    assert reports["github"]["status"] == "failed"
    assert data["results"] == [{"title": "Measured title", "url": "https://pubmed.ncbi.nlm.nih.gov/123/",
                                "snippet": "", "source": "pubmed", "layer": "literature", "content_kind": "index",
                                "origin_key": "pmid:123", "pmid": "123", "doi": None,
                                "publication_flags": [], "evidence_kind": "metadata",
                                # research_quality.screen 给每条结果编号并贴质量判定；
                                # 只有索引/摘要的条目只能当线索，不能当实证。
                                "reference_id": "R1",
                                "quality": {"decision": "lead", "reason": "索引、摘要或元数据仅供查找原文。"}}]
    assert data["portals"][0]["access"] == "official_portal"


def test_offline_keeps_original_local(client, monkeypatch):
    monkeypatch.setenv("SERPER_API_KEY", "unused")
    monkeypatch.setattr(httpx.Client, "send", httpx.Client.send)
    monkeypatch.setattr(httpx, "get", lambda *a, **kw: pytest.fail("unexpected network GET"))
    monkeypatch.setattr(httpx, "post", lambda *a, **kw: pytest.fail("unexpected network POST"))
    monkeypatch.setattr(app.state.wb.kb, "search", lambda q, k: [{"source": "paper.txt", "text": "imported passage", "title": "Paper",
                                 "chunk_id": "c1", "doc_id": "paper.txt"}])
    data = client.post("/api/research", json={"query": "paper", "mode": "offline"}).json()
    assert data["status"] == "offline"
    assert data["results"][0]["content_kind"] == "original_excerpt"
    assert data["results"][0]["snippet"] == "imported passage"


def test_legacy_upstream_failure(client, monkeypatch):
    monkeypatch.setenv("SERPER_API_KEY", "unused")

    def timeout(*args, **kwargs):
        raise httpx.ReadTimeout("timeout")

    monkeypatch.setattr(httpx, "post", timeout)
    data = client.post("/api/research", json={"query": "paper"}).json()
    assert data["status"] == "failed"
    assert data["sources"][0]["error"] == "ReadTimeout"
    assert data["sources"][1]["status"] == "empty"


@pytest.mark.parametrize("query,relation,ptype,flag", [
    ("PMID: 123", "RetractionIn", "Retracted Publication", "retracted"),
    ("123", "RetractionOf", "Retraction of Publication", "retraction_notice"),
    ("https://doi.org/10.1234/FOO", "ErratumIn", "Journal Article", "corrected"),
    ("10.1234/foo", "ErratumFor", "Published Erratum", "correction_notice"),
    ("https://pubmed.ncbi.nlm.nih.gov/123/", "", "Published Erratum", "correction_notice"),
])
def test_pubmed_record(monkeypatch, query, relation, ptype, flag):
    calls = []

    def fetch(url, **params):
        calls.append(url.rsplit("/", 1)[1])
        if url.endswith("esearch.fcgi"):
            assert params["term"] == '"10.1234/foo"[doi]'
            return httpx.Response(200, json={"esearchresult": {"idlist": ["123"]}})
        assert params["id"] == "123"
        return httpx.Response(200, text=f'''<PubmedArticleSet><PubmedArticle><MedlineCitation><PMID>123</PMID>
            <Article><ArticleTitle>Title</ArticleTitle><Abstract><AbstractText>First <i>part</i>.</AbstractText>
            <AbstractText>Second.</AbstractText></Abstract><PublicationTypeList><PublicationType>{ptype}</PublicationType>
            </PublicationTypeList></Article><CommentsCorrectionsList><CommentsCorrections RefType="{relation}">
            <PMID>456</PMID></CommentsCorrections></CommentsCorrectionsList></MedlineCitation><PubmedData>
            <ArticleIdList><ArticleId IdType="doi">10.1234/Foo</ArticleId></ArticleIdList></PubmedData>
            </PubmedArticle></PubmedArticleSet>''')

    monkeypatch.setattr(sources, "_get", fetch)
    row, = sources.pubmed(query)
    assert calls == (["esearch.fcgi"] if "10.1234" in query else []) + ["efetch.fcgi"]
    assert (row["pmid"], row["doi"], row["origin_key"]) == ("123", "10.1234/foo", "doi:10.1234/foo")
    assert row["publication_flags"] == [flag]
    assert (row["evidence_kind"], row["snippet"]) == ("abstract", "First part. Second.")


def test_arxiv_versions(monkeypatch):
    entries = ''.join(f'<entry><id>http://arxiv.org/abs/hep-th/9901001{version}</id><title>T</title>'
                      f'<summary>{summary}</summary></entry>' for version, summary in [("v1", ""), ("v12", "abstract"), ("", " ")])
    monkeypatch.setattr(sources, "_get", lambda *a, **kw: httpx.Response(200, text=
                        f'<feed xmlns="http://www.w3.org/2005/Atom">{entries}</feed>'))
    rows = sources.arxiv("test")
    assert [r["version"] for r in rows] == [1, 12, None]
    assert rows[1]["url"].endswith("9901001v12")
    assert {r["origin_key"] for r in rows} == {"arxiv:hep-th/9901001"}
    assert {r["record_type"] for r in rows} == {"preprint"}
    assert [r["evidence_kind"] for r in rows] == ["metadata", "abstract", "metadata"]


def test_github_activity_and_portals(monkeypatch):
    monkeypatch.setattr(sources, "_get", lambda *a, **kw: httpx.Response(200, json={"items": [
        {"full_name": "Org/Repo", "stargazers_count": 900, "forks_count": 0}]}))
    row, = sources.github("test")
    assert row["activity"] == {"stargazers_count": 900, "forks_count": 0, "pushed_at": None}
    assert row["evidence_kind"] == "metadata" and row["quality_assessed"] is False
    assert row["origin_key"] == "github:org/repo"
    assert {(p["source"], httpx.URL(p["url"]).host, p["access"]) for p in sources.official_portals()} == {
        ("cnki", "kns.cnki.net", "official_portal"), ("wos", "www.webofscience.com", "official_portal")}
