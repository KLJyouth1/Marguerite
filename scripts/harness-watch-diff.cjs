'use strict';
// Diff current state against a baseline; append to diff-log.md; severities per rules.
// Usage: node scripts/harness-watch-diff.cjs [--baseline <file>] [--full-hash] [--no-process] [--no-log]
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');
const {
  walk,
  sha256File,
  humanBytes,
  tsIso,
  norm,
} = require('./harness-watch-lib.cjs');

const ART = 'D:/Downloads/Marguerite/artifacts/harness-watch';
const args = process.argv.slice(2);
const getArg = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : null);
const fullHash = args.includes('--full-hash');
const noProcess = args.includes('--no-process');
const noLog = args.includes('--no-log');
const noAlert = args.includes('--no-alert');

function pickBaseline() {
  const given = getArg('--baseline');
  if (given) return given;
  const files = fs
    .readdirSync(ART)
    .filter((f) => /^baseline-.*\.json$/.test(f))
    .map((f) => ({ f, t: fs.statSync(path.join(ART, f)).mtimeMs }))
    .sort((a, b) => b.t - a.t);
  if (!files.length) throw new Error('no baseline-*.json found in ' + ART);
  return path.join(ART, files[0].f);
}

function severePath(rel, group) {
  if (/(^|\/)\.git\//.test(rel)) return 'git-metadata';
  if (/(^|\/)(patches|vendor|upstream)\//i.test(rel)) return 'patched/vendored-surface';
  if (/(^|\/)(LICENSE|NOTICE|COPYING|THIRD_PARTY_NOTICES)(\.[^/]*)?$/i.test(rel))
    return 'license/notice';
  if (group === 'E') {
    if (/(^|\/)(release|staged|canary)(\/|$)/i.test(rel)) return 'release/canary-dir';
    if (/(^|\/)(release|staged|canary|channel|gray|grayscale)[^/]*\.(json|ya?ml|toml|ini|conf|txt)$/i.test(rel))
      return 'release/canary-config';
    const baseName = rel.slice(rel.lastIndexOf('/') + 1);
    if (
      /(灰度|gray|grayscale|canary|staged|release)/i.test(baseName) &&
      /\.(bat|cmd|ps1|vbs|json|ya?ml|toml|ini|conf|txt|env)$/i.test(baseName)
    )
      return 'release/canary-config';
  }
  return null;
}

function isDoc(rel) {
  return /\.(md|txt|rst|adoc)$/i.test(rel) || /(^|\/)(docs|artifacts|reports)\//i.test(rel);
}

function queryProcesses() {
  if (noProcess) return [];
  try {
    const out = execFileSync(
      'powershell.exe',
      [
        '-NoProfile',
        '-NonInteractive',
        '-Command',
        'Get-CimInstance Win32_Process | Select-Object ProcessId,Name,CommandLine | ConvertTo-Json -Compress',
      ],
      { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, timeout: 45000, stdio: ['ignore', 'pipe', 'ignore'] }
    );
    const arr = JSON.parse(out);
    return (Array.isArray(arr) ? arr : [arr]).filter((x) => x && x.CommandLine);
  } catch (_) {
    return [];
  }
}

function matchProcesses(procs, rootPath, group) {
  const needle = norm(rootPath).toLowerCase();
  const hits = [];
  for (const p of procs) {
    const cmd = norm(String(p.CommandLine)).toLowerCase();
    let hit = cmd.includes(needle);
    if (!hit && group === 'E') hit = cmd.includes('@deepseek-ai/dsh') || cmd.includes('dsh-canary');
    if (hit) hits.push(p);
  }
  return hits;
}

async function main() {
  const baselinePath = pickBaseline();
  const base = JSON.parse(fs.readFileSync(baselinePath, 'utf8'));
  const procs = queryProcesses();
  const now = new Date();

  const result = {
    at: tsIso(now),
    baseline: norm(baselinePath),
    roots: [],
    severe: [],
    suspicious: [],
    totals: { added: 0, modified: 0, deleted: 0, renamed: 0, touched: 0 },
    groups: {},
  };

  for (const r of base.roots) {
    const entry = {
      id: r.id,
      path: r.path,
      group: r.group,
      owner: r.owner || null,
      exists: fs.existsSync(r.path),
      added: [],
      modified: [],
      deleted: [],
      renamed: [],
      touched: [],
      errors: [],
      writer: { attribution: 'unknown', evidence: [] },
    };

    const hits = entry.exists ? matchProcesses(procs, r.path, r.group) : [];
    entry.writer.evidence = hits.map((p) => ({
      pid: p.ProcessId,
      name: p.Name,
      cmd: String(p.CommandLine).slice(0, 180),
    }));
    // Attribution: declared owner + live process evidence => self; otherwise unknown.
    entry.writer.attribution = r.owner && hits.length ? 'self' : 'unknown';

    if (!entry.exists) {
      entry.deleted.push({ rel: '.', whole_root: true, backup: false });
      result.roots.push(entry);
      result.severe.push({ type: 'ROOT-MISSING', root: r.id, path: r.path });
      continue;
    }

    const oldFiles = r.files || {};
    const curr = walk(r.path, r.excludes || [], r.allows || [], entry.errors);
    const cmap = new Map(curr.map((f) => [f.rel, f]));

    for (const [rel, meta] of Object.entries(oldFiles)) {
      const c = cmap.get(rel);
      if (!c) {
        entry.deleted.push({ rel, oldSize: meta.s, oldMtime: meta.m });
        continue;
      }
      if (c.symlink) {
        const want = 'symlink:' + c.link;
        if (want !== meta.h) entry.modified.push({ rel, kind: 'symlink', backup: !!base.snapshotDir });
        continue;
      }
      const sizeChanged = c.size !== meta.s;
      const mtimeChanged = Math.abs(Math.round(c.mtimeMs) - meta.m) > 1;
      if (!sizeChanged && !mtimeChanged && !fullHash) continue;
      let h = null;
      try {
        h = await sha256File(c.abs);
      } catch (e) {
        entry.errors.push({ rel, error: 'hash: ' + e.message });
        continue;
      }
      if (h !== meta.h) {
        entry.modified.push({
          rel,
          oldSize: meta.s,
          newSize: c.size,
          oldMtime: meta.m,
          newMtime: Math.round(c.mtimeMs),
        });
      } else {
        entry.touched.push({ rel, mtime: Math.round(c.mtimeMs) });
      }
    }

    const added = curr.filter((f) => !Object.prototype.hasOwnProperty.call(oldFiles, f.rel));
    // Rename detection: same byte size + same sha as a deleted file.
    const delBySize = new Map();
    for (const d of entry.deleted) {
      if (!delBySize.has(d.oldSize)) delBySize.set(d.oldSize, []);
      delBySize.get(d.oldSize).push(d);
    }
    const stillAdded = [];
    for (const a of added) {
      if (a.symlink || !delBySize.has(a.size)) {
        stillAdded.push(a);
        continue;
      }
      let h = null;
      try {
        h = await sha256File(a.abs);
      } catch (_) {
        stillAdded.push(a);
        continue;
      }
      const bucket = delBySize.get(a.size) || [];
      const idx = bucket.findIndex((d) => oldFiles[d.rel] && oldFiles[d.rel].h === h);
      if (idx >= 0) {
        const d = bucket.splice(idx, 1)[0];
        entry.renamed.push({ from: d.rel, to: a.rel, size: a.size, sha: h });
        entry.deleted = entry.deleted.filter((x) => x.rel !== d.rel);
      } else {
        stillAdded.push(a);
      }
    }
    entry.added = stillAdded.map((a) => ({ rel: a.rel, size: a.size, mtime: Math.round(a.mtimeMs || 0) }));

    // Backup presence for deletions.
    for (const d of entry.deleted) {
      const p = base.snapshotDir ? path.join(base.snapshotDir, r.id, ...d.rel.split('/')) : null;
      d.backup = !!(p && fs.existsSync(p));
    }

    // Severity classification.
    for (const d of entry.deleted) {
      result.severe.push({
        type: 'DELETED',
        root: r.id,
        rel: d.rel,
        size: d.oldSize,
        mtime: d.oldMtime,
        backup: d.backup,
        writer: entry.writer.attribution,
      });
    }
    for (const m of entry.modified) {
      const why = severePath(m.rel, r.group);
      if (why) {
        // Owning line's own release/canary config edits are expected, not anomalies:
        // keep them visible but do not raise a severe alert. Deletions and
        // LICENSE/NOTICE/.git edits stay severe regardless of owner.
        if (r.group === 'E' && entry.writer.attribution === 'self' && why === 'release/canary-config') {
          entry.selfReleaseTouched = entry.selfReleaseTouched || [];
          entry.selfReleaseTouched.push(m.rel);
          continue;
        }
        result.severe.push({
          type: 'MODIFIED-' + why,
          root: r.id,
          rel: m.rel,
          oldSize: m.oldSize,
          newSize: m.newSize,
          oldMtime: m.oldMtime,
          newMtime: m.newMtime,
          writer: entry.writer.attribution,
        });
      }
    }
    // >20 modified files in one directory = suspicious
    const byDir = new Map();
    for (const m of entry.modified) {
      const dir = m.rel.includes('/') ? m.rel.slice(0, m.rel.lastIndexOf('/')) : '.';
      byDir.set(dir, (byDir.get(dir) || 0) + 1);
    }
    for (const [dir, n] of byDir) {
      if (n > 20) result.suspicious.push({ type: 'BULK-MODIFY', root: r.id, dir, count: n });
    }
    if (entry.renamed.length) {
      result.suspicious.push({ type: 'RENAME', root: r.id, count: entry.renamed.length });
    }
    const nonDocAdds = entry.added.filter((a) => !isDoc(a.rel));
    if (nonDocAdds.length > 20) {
      result.suspicious.push({ type: 'BULK-ADD-NON-DOC', root: r.id, count: nonDocAdds.length });
    }

    entry.stats = {
      added: entry.added.length,
      modified: entry.modified.length,
      deleted: entry.deleted.length,
      renamed: entry.renamed.length,
      touched: entry.touched.length,
      errors: entry.errors.length,
    };
    result.GeneratedBy = 'scripts/harness-watch-diff.cjs';
    result.roots.push(entry);
    result.totals.added += entry.stats.added;
    result.totals.modified += entry.stats.modified;
    result.totals.deleted += entry.stats.deleted;
    result.totals.renamed += entry.stats.renamed;
    result.totals.touched += entry.stats.touched;
  }

  // Group status lines.
  for (const r of result.roots) {
    const g = r.group || 'other';
    if (!result.groups[g]) {
      result.groups[g] = { added: 0, modified: 0, deleted: 0, renamed: 0, self: 0, unknown: 0 };
    }
    const G = result.groups[g];
    G.added += r.stats ? r.stats.added : r.added.length;
    G.modified += r.stats ? r.stats.modified : r.modified.length;
    G.deleted += r.stats ? r.stats.deleted : r.deleted.length;
    G.renamed += r.stats ? r.stats.renamed : r.renamed.length;
    if (r.owner) {
      const n = (r.stats ? r.stats.added + r.stats.modified + r.stats.deleted : r.added.length + r.modified.length + r.deleted.length);
      if (r.writer.attribution === 'self') G.self += n;
      else G.unknown += n;
    }
  }

  const repo = result.groups['repo-harness'] || { added: 0, modified: 0, deleted: 0 };
  const ed = result.groups['E'] || { added: 0, modified: 0, deleted: 0, self: 0, unknown: 0 };
  const statusLines = [
    `repo-harness: +${repo.added} ~${repo.modified} -${repo.deleted}`,
    `E:\\DeepSeek: +${ed.added} ~${ed.modified} -${ed.deleted}(self ${ed.self}/unknown ${ed.unknown})`,
  ];

  const severe = result.severe.length;
  const suspicious = result.suspicious.length;
  const verdict = severe ? `SEVERE(${severe})` : suspicious ? `SUSPICIOUS(${suspicious})` : 'NO_CHANGE';

  // Console output.
  console.log(`[${result.at}] baseline=${result.baseline}`);
  for (const l of statusLines) console.log(l);
  console.log(`verdict=${verdict}`);
  for (const r of result.roots) {
    const s = r.stats || { added: r.added.length, modified: r.modified.length, deleted: r.deleted.length };
    console.log(
      `  - ${r.id}: +${s.added} ~${s.modified} -${s.deleted} (owner=${r.owner || 'external'} writer=${r.writer.attribution})`
    );
    for (const e of r.writer.evidence.slice(0, 5)) console.log(`      pid=${e.pid} ${e.name} :: ${e.cmd}`);
  }

  if (!noLog) {
    const lines = [];
    lines.push('');
    lines.push(`## ${result.at}`);
    lines.push('');
    lines.push(`- baseline: \`${path.basename(result.baseline)}\``);
    for (const l of statusLines) lines.push(`- ${l}`);
    lines.push(`- verdict: **${verdict}**`);
    lines.push(
      `- totals: added=${result.totals.added} modified=${result.totals.modified} deleted=${result.totals.deleted} renamed=${result.totals.renamed} touched=${result.totals.touched}`
    );
    for (const r of result.roots) {
      const s = r.stats || { added: r.added.length, modified: r.modified.length, deleted: r.deleted.length, renamed: r.renamed.length };
      lines.push(
        `- 根 \`${r.id}\`（${r.path}）: +${s.added} ~${s.modified} -${s.deleted} rename=${s.renamed} | owner=${r.owner || 'external'} | 写入方判定=${r.writer.attribution}` +
          (r.writer.evidence.length ? ` | 进程=${r.writer.evidence.map((e) => e.pid).join(',')}` : ' | 进程=查不到')
      );
    }
    for (const r of result.roots) {
      if (r.selfReleaseTouched && r.selfReleaseTouched.length) {
        lines.push(
          `- 自有灰度/发布配置改动（已识别为 self，不升级为严重）: ` +
            r.selfReleaseTouched.map((x) => '`' + x + '`').join(', ')
        );
      }
    }
    if (result.severe.length) {
      lines.push('');
      lines.push('### 严重');
      for (const s of result.severe.slice(0, 200)) {
        if (s.type === 'DELETED') {
          lines.push(
            `- **删除** \`${s.root}/${s.rel}\` size=${s.size} oldMtime=${s.mtime} 备份中${s.backup ? '有' : '没有'} 写入方=${s.writer}`
          );
        } else if (s.type === 'ROOT-MISSING') {
          lines.push(`- **整根不存在** \`${s.path}\``);
        } else {
          lines.push(
            `- **修改(${s.type})** \`${s.root}/${s.rel}\` ${s.oldSize}→${s.newSize} bytes, mtime ${s.oldMtime}→${s.newMtime} 写入方=${s.writer}`
          );
        }
      }
      if (result.severe.length > 200) lines.push(`- …还有 ${result.severe.length - 200} 条`);
    }
    if (result.suspicious.length) {
      lines.push('');
      lines.push('### 可疑');
      for (const s of result.suspicious.slice(0, 100)) {
        lines.push(`- ${s.type} root=\`${s.root}\` ${s.dir ? 'dir=`' + s.dir + '` ' : ''}count=${s.count}`);
      }
    }
    const detailRoots = result.roots.filter(
      (r) => r.added.length || r.modified.length || r.deleted.length || r.renamed.length
    );
    if (detailRoots.length) {
      lines.push('');
      lines.push('### 明细');
      for (const r of detailRoots) {
        for (const a of r.added.slice(0, 50)) lines.push(`- + \`${r.id}/${a.rel}\` ${a.size}B`);
        for (const m of r.modified.slice(0, 50)) {
          lines.push(`- ~ \`${r.id}/${m.rel}\` ${m.oldSize}→${m.newSize}B mtime ${m.oldMtime}→${m.newMtime}`);
        }
        for (const d of r.deleted.slice(0, 50)) {
          lines.push(`- - \`${r.id}/${d.rel}\` ${d.oldSize}B 备份${d.backup ? '有' : '没有'}`);
        }
        for (const n of r.renamed.slice(0, 50)) lines.push(`- R \`${r.id}\`: \`${n.from}\` -> \`${n.to}\``);
      }
    }
    fs.appendFileSync(path.join(ART, 'diff-log.md'), lines.join('\n') + '\n');
  }

  if (severe && !noAlert) {
    const alert = [];
    alert.push('');
    alert.push(`## ${result.at} SEVERE`);
    alert.push('');
    alert.push(`- baseline: \`${path.basename(result.baseline)}\``);
    for (const l of statusLines) alert.push(`- ${l}`);
    for (const s of result.severe.slice(0, 200)) {
      if (s.type === 'DELETED') {
        alert.push(
          `- 删除 \`${s.root}/${s.rel}\`（${s.size}B，旧 mtime=${s.mtime}），备份中${s.backup ? '有' : '**没有**'}，写入方=${s.writer}`
        );
      } else if (s.type === 'ROOT-MISSING') {
        alert.push(`- 整根消失 \`${s.path}\``);
      } else {
        alert.push(
          `- 修改(${s.type}) \`${s.root}/${s.rel}\` ${s.oldSize}→${s.newSize}B，mtime ${s.oldMtime}→${s.newMtime}，写入方=${s.writer}`
        );
      }
    }
    fs.appendFileSync(path.join(ART, 'ALERTS.md'), alert.join('\n') + '\n');
  }

  fs.writeFileSync(path.join(ART, 'last-diff.json'), JSON.stringify(result, null, 2));
  process.exit(severe ? 2 : 0);
}

main().catch((e) => {
  console.error(e);
  try {
    fs.appendFileSync(path.join(ART, 'diff-log.md'), `\n## ${tsIso(new Date())}\n\n- **ERROR** ${e.message}\n`);
  } catch (_) {}
  process.exit(1);
});
