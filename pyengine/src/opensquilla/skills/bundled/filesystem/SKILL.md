---
name: filesystem
description: Filesystem workflows in the current workspace - listing, glob/regex search, batch rename/copy/analyze via host tools. Use when the task spans many files or needs directory-level statistics, not a single read.
when_to_use: "search and batch-process local files"
description_zh: "当前工作区内的文件系统流程——列举、glob/正则搜索、批量改名/复制/统计，一律走宿主工具。适用于跨多文件或需要目录级统计的任务，不用于单文件读取。"
homepage: https://clawhub.ai/gtrusler/clawdbot-filesystem
provenance:
  origin: clawhub-mit
  license: MIT
  upstream_url: https://clawhub.ai/gtrusler/clawdbot-filesystem
  maintained_by: OpenSquilla
metadata:
  clawdbot:
    emoji: "📁"
    requires:
      bins: [node]
  opensquilla:
    risk: medium
    capabilities: [filesystem-read, filesystem-write, command-exec]
    requires:
      bins: []
      env: []
---

# 📁 Filesystem Management

Host-tool playbook for listing, searching, batch-editing, and analyzing files in the
current workspace.

## Host tool mapping

There is no `filesystem` executable in this runtime. Every operation maps to a host
tool; call the tool instead of trying to install or run the upstream CLI.

| Task | Host tool | Notes |
|---|---|---|
| List a directory | `list_dir` | Type and size per entry; one level per call |
| Find files by name | `glob_search` | Glob patterns, repo-wide |
| Search file contents | `grep_search` | Regex, optional `include` filter, paginated |
| Read a file | `read_file` | `offset`/`limit` for long files |
| Read CSV/TSV/XLSX | `read_spreadsheet` | Never do row math by eye |
| Create a file | `write_file` (new) / `apply_patch` (multi-hunk) | Read first when editing |
| Batch rename/move/copy/statistics | `execute_code` | Python in a subprocess; safe dry-run first |
| Shell-only inspection | `exec_command` | Not the primary edit path |

## Batch processing

- Preview first: run the same script with a `dry_run=True` branch and print the
  planned paths before touching anything.
- Keep bulk output out of chat: print counts, a few sample paths, and failures.
- Never delete recursively without listing the exact matches first.

## Directory analysis

Answer "how big / what types / what changed" with `execute_code`, not by reading many
files one at a time. Report the query, the file count, and the timestamp of the scan.

## AwesomeWebpageMetaSkill local packaging

For `AwesomeWebpageMetaSkill` local packaging:

- Use only the `config.awesome_webpage.output_dir` supplied by the caller.
- Create or verify exactly:
  - `project/index.html`
  - `project/style.css`
  - `project/script.js`
  - `project/assets/images`
  - `project/assets/audio`
  - `project/assets/video`
- Keep all paths inside the current OpenSquilla workspace or the supplied
  output directory.
- If generation did not produce files, return `PACKAGING_BLOCKED` with the
  missing paths; do not try to discover unrelated config files.

## Boundaries

- Do not install `clawdbot-filesystem`, do not call ClawHub, and do not assume a
  standalone `filesystem` binary exists.
- Respect workspace write deny rules; scratch writes belong in `write_scratch`.
- Path validation and permission checks are enforced by the host tools, so prefer
  them over shell redirection.
