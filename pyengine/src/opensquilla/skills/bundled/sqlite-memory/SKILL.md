---
name: sqlite-memory
description: "Store, search, update, export, and delete durable local agent memory in an explicit SQLite database with parameterized queries and source metadata. Use for SQLite Memory本地记忆、离线记忆库和可审计记忆管理."
when_to_use: "durable local memory in SQLite"
provenance:
  origin: opensquilla-original
  license: Apache-2.0
  upstream_url: "https://sqlite.org/"
  maintained_by: OpenSquilla
metadata:
  opensquilla:
    risk: high
    capabilities: [filesystem-read, filesystem-write, subprocess]
---

# SQLite Local Memory

Use an explicit user-approved database path. This skill is a local store, not a
cloud sync service and not a replacement for OpenSquilla's curated `memory`
skill.

## Rules

- Use **parameterized** SQL values for every memory, query, tag, and identifier;
  never interpolate user content into SQL statements.
- Store text, optional tags/source, creation/update timestamps, and a stable
  random ID. Do not store credentials, tokens, private keys, or unrelated
  conversation content.
- Keep all access local with no network listener or telemetry. Set restrictive
  file permissions where the platform supports them; Windows ACLs require an
  explicit platform mechanism, not a claim based on `chmod`.
- Use transactions and parameterized lexical `LIKE` queries. Escape `%`, `_`,
  and the escape character so user queries remain literal text. Never call
  lexical matching semantic/vector recall.
- Confirm writes by reading the record back. Export only to an approved local
  path; deletion must identify the exact record and verify it is gone.
- Back up with SQLite's backup API rather than copying a live database file.

## Minimal CLI

```bash
python {baseDir}/scripts/memory_store.py add --db ./memory.db --text " prefers local memory" --source user --tags '["preference"]'
python {baseDir}/scripts/memory_store.py search --db ./memory.db --query "local"
python {baseDir}/scripts/memory_store.py update --db ./memory.db --id <id> --text " updated fact"
python {baseDir}/scripts/memory_store.py export --db ./memory.db --out ./memory-export.json
python {baseDir}/scripts/memory_store.py delete --db ./memory.db --id <id>
```

The CLI uses only Python's standard library. JSON output reports real rows;
missing IDs exit 1 and invalid/credential-shaped input exits 2.

For curated Markdown memory and existing `memory_search`/`memory_get` tools,
use bundled `memory`. Do not create a second silently competing memory source;
if both are used, disclose which store answered the query.
