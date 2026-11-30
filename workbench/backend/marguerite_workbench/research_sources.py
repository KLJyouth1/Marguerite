import re
from xml.etree import ElementTree

import httpx


def _get(url, **params):
    response = httpx.get(url, params=params, timeout=10, headers={"User-Agent": "Marguerite-Workbench"})
    response.raise_for_status()
    return response


def _row(title, url, snippet, *, source, origin_key, evidence_kind, **fields):
    if not isinstance(title, str) or not title.strip():
        raise ValueError("missing title")
    return {"title": " ".join(title.split()), "url": url, "snippet": " ".join(snippet.split())[:280],
            "source": source, "origin_key": origin_key, "evidence_kind": evidence_kind, **fields}


def _text(node):
    return "" if node is None else "".join(node.itertext()).strip()


def _doi(value):
    value = re.sub(r"^(?:https?://(?:dx\.)?doi\.org/|doi:\s*)", "", value.strip(), flags=re.I)
    return value.lower() if re.fullmatch(r"10\.[0-9]{4,9}/\S+", value) else None


def _pubmed_row(record):
    book = record.tag == "PubmedBookArticle"
    citation = record.find("BookDocument" if book else "MedlineCitation")
    article = citation if book else citation.find("Article")
    pmid = citation.findtext("PMID", "")
    doi_nodes = record.findall(("PubmedBookData" if book else "PubmedData") + "/ArticleIdList/ArticleId[@IdType='doi']")
    doi_nodes.extend(article.findall("ELocationID[@EIdType='doi']"))
    doi = next((v for n in doi_nodes if n.get("ValidYN") != "N" and (v := _doi(_text(n)))), None)
    types = {"Retracted Publication": "retracted", "Retraction of Publication": "retraction_notice",
             "Published Erratum": "correction_notice"}
    directions = {"RetractionIn": "retracted", "RetractionOf": "retraction_notice",
                  "ErratumIn": "corrected", "ErratumFor": "correction_notice"}
    flags = {types[_text(n)] for n in article.findall("PublicationTypeList/PublicationType") if _text(n) in types}
    for relation in citation.findall("CommentsCorrectionsList/CommentsCorrections"):
        if relation.get("RefType") in directions:
            flags.add(directions[relation.get("RefType")])
    abstract = " ".join(filter(None, (_text(n) for n in article.findall("Abstract/AbstractText"))))
    title = _text(article.find("ArticleTitle")) or _text(article.find("Book/BookTitle"))
    return _row(title, f"https://pubmed.ncbi.nlm.nih.gov/{pmid}/",
                abstract or _text(article.find("Journal/Title")), source="pubmed",
                origin_key=f"doi:{doi}" if doi else f"pmid:{pmid}", pmid=pmid, doi=doi,
                evidence_kind="abstract" if abstract else "metadata", publication_flags=sorted(flags))


def pubmed(query):
    base = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/"
    pmid = re.fullmatch(r"(?:PMID:\s*|https?://pubmed\.ncbi\.nlm\.nih\.gov/)?([1-9][0-9]*)/?", query.strip(), re.I)
    if pmid:
        ids = [pmid[1]]
    else:
        doi = _doi(query)
        term = f'"{doi}"[doi]' if doi else query
        search = _get(base + "esearch.fcgi", db="pubmed", term=term, retmax=5, retmode="json").json()
        ids = search["esearchresult"]["idlist"]
    if not isinstance(ids, list) or not all(isinstance(i, str) and i.isdigit() for i in ids):
        raise ValueError("invalid PMID list")
    if not ids:
        return []
    root = ElementTree.fromstring(_get(base + "efetch.fcgi", db="pubmed", id=",".join(ids), retmode="xml").content)
    if root.tag != "PubmedArticleSet" or root.find("ERROR") is not None:
        raise ValueError("invalid PubMed article set")
    rows = [_pubmed_row(n) for n in root if n.tag in {"PubmedArticle", "PubmedBookArticle"}]
    by_id = {row["pmid"]: row for row in rows}
    return [by_id[i] for i in ids if i in by_id]


def arxiv(query):
    root = ElementTree.fromstring(_get("https://export.arxiv.org/api/query", search_query="all:" + query, max_results=5).content)
    atom = "{http://www.w3.org/2005/Atom}"
    if root.tag != atom + "feed":
        raise ValueError("invalid Atom feed")
    rows = []
    for entry in root.findall(atom + "entry"):
        match = re.fullmatch(r"https?://arxiv\.org/abs/([0-9]{4}\.[0-9]{4,5}|[a-zA-Z.-]+/[0-9]{7})(?:v([1-9][0-9]*))?", entry.findtext(atom + "id", ""))
        if not match:
            raise ValueError("invalid arXiv entry")
        summary = entry.findtext(atom + "summary", "").strip()
        doi = _doi(entry.findtext("{http://arxiv.org/schemas/atom}doi", ""))
        rows.append(_row(entry.findtext(atom + "title"), match[0].replace("http://", "https://"), summary,
                         source="arxiv", origin_key=f"arxiv:{match[1]}", arxiv_id=match[1],
                         version=int(match[2]) if match[2] else None, doi=doi, record_type="preprint",
                         evidence_kind="abstract" if summary else "metadata"))
    return rows


def github(query):
    items = _get("https://api.github.com/search/repositories", q=query, per_page=5).json()["items"]
    if not isinstance(items, list):
        raise ValueError("invalid repository list")
    return [_row(item["full_name"], "https://github.com/" + item["full_name"], item.get("description") or "",
                 source="github", origin_key="github:" + item["full_name"].lower(), evidence_kind="metadata",
                 activity={key: item.get(key) for key in ("pushed_at", "stargazers_count", "forks_count")},
                 quality_assessed=False) for item in items]


def official_portals():
    return [{"source": source, "title": title, "url": url, "access": "official_portal"}
            for source, title, url in (("cnki", "中国知网", "https://kns.cnki.net/"),
                                       ("wos", "Web of Science", "https://www.webofscience.com/wos/woscc/basic-search"))]
