'use strict';
// Build a baseline (path/size/mtime/sha256) and a read-only snapshot copy.
// Usage: node scripts/harness-watch-baseline.cjs [--no-snapshot] [--root <id>]
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');
const {
  ROOT_DEFS,
  walk,
  sha256File,
  humanBytes,
  tsCompact,
  tsIso,
} = require('./harness-watch-lib.cjs');

const ART = 'D:/Downloads/Marguerite/artifacts/harness-watch';
const SNAP_BASE = path.join(ART, 'snapshots');
const args = process.argv.slice(2);
const noSnapshot = args.includes('--no-snapshot');
const rootFilter = args.includes('--root') ? args[args.indexOf('--root') + 1] : null;

function gitInfo(p) {
  const info = { managed: false, ownRepo: false, toplevel: null, remote: null, head: null };
  try {
    const top = execFileSync('git', ['-C', p, 'rev-parse', '--show-toplevel'], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    }).trim();
    info.managed = true;
    info.toplevel = top.replace(/\\/g, '/');
    info.ownRepo = info.toplevel.toLowerCase() === p.replace(/\\/g, '/').toLowerCase();
    try {
      info.remote = execFileSync('git', ['-C', p, 'remote', 'get-url', 'origin'], {
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
      }).trim();
    } catch (_) {}
    try {
      info.head = execFileSync('git', ['-C', p, 'rev-parse', 'HEAD'], {
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'ignore'],
      }).trim();
    } catch (_) {}
  } catch (_) {}
  return info;
}

async function main() {
  const now = new Date();
  const stamp = tsCompact(now);
  const snapshotDir = path.join(SNAP_BASE, stamp);
  if (!noSnapshot) fs.mkdirSync(snapshotDir, { recursive: true });

  const baseline = {
    version: 1,
    createdAt: tsIso(now),
    snapshotDir: noSnapshot ? null : snapshotDir.replace(/\\/g, '/'),
    tool: 'scripts/harness-watch-baseline.cjs',
    roots: [],
  };

  for (const def of ROOT_DEFS) {
    if (rootFilter && def.id !== rootFilter) continue;
    const rootAbs = def.path;
    if (!fs.existsSync(rootAbs)) {
      console.log(`[SKIP] ${def.id} -> 不存在: ${rootAbs}`);
      baseline.roots.push({
        id: def.id,
        label: def.label,
        path: rootAbs,
        exists: false,
        owner: def.owner,
        group: def.group,
        excludes: def.excludes,
        allows: def.allows,
        files: {},
        stats: { files: 0, bytes: 0, errors: [], copyFailures: [] },
      });
      continue;
    }

    console.log(`[WALK] ${def.id} ${rootAbs}`);
    const errors = [];
    const files = walk(rootAbs, def.excludes, def.allows, errors);
    let bytes = 0;
    const map = {};
    let n = 0;
    for (const f of files) {
      n++;
      if (n % 5000 === 0) console.log(`  hash ${n}/${files.length}`);
      if (f.symlink) {
        map[f.rel] = { s: 0, m: 0, h: 'symlink:' + f.link };
        continue;
      }
      try {
        const h = await sha256File(f.abs);
        map[f.rel] = { s: f.size, m: Math.round(f.mtimeMs), h };
        bytes += f.size;
      } catch (e) {
        errors.push({ rel: f.rel, error: 'hash: ' + e.message });
      }
    }

    // read-only snapshot copy (new directory only; never touches the source)
    const copyFailures = [];
    let copied = 0;
    let copiedBytes = 0;
    if (!noSnapshot) {
      const destRoot = path.join(snapshotDir, def.id);
      fs.mkdirSync(destRoot, { recursive: true });
      for (const f of files) {
        const dest = path.join(destRoot, ...f.rel.split('/'));
        try {
          fs.mkdirSync(path.dirname(dest), { recursive: true });
          if (f.symlink) {
            fs.symlinkSync(f.link, dest);
          } else {
            fs.copyFileSync(f.abs, dest);
            const st = fs.statSync(f.abs);
            fs.utimesSync(dest, st.atime, st.mtime);
          }
          copied++;
          copiedBytes += f.size || 0;
        } catch (e) {
          copyFailures.push({ rel: f.rel, error: e.message });
        }
      }
    }

    const node = {
      id: def.id,
      label: def.label,
      path: rootAbs,
      exists: true,
      owner: def.owner,
      group: def.group,
      excludes: def.excludes,
      allows: def.allows,
      git: gitInfo(rootAbs),
      stats: {
        files: Object.keys(map).length,
        bytes,
        errors,
        copied,
        copiedBytes,
        copyFailures,
      },
      files: map,
    };
    baseline.roots.push(node);
    console.log(
      `[DONE] ${def.id}: files=${node.stats.files} bytes=${humanBytes(bytes)} ` +
        `copied=${copied} copyFailures=${copyFailures.length} errors=${errors.length}`
    );
  }

  fs.mkdirSync(ART, { recursive: true });
  const out = path.join(ART, `baseline-${stamp}.json`);
  fs.writeFileSync(out, JSON.stringify(baseline));

  if (!noSnapshot) {
    const manifest = {
      createdAt: baseline.createdAt,
      baseline: out.replace(/\\/g, '/'),
      snapshotDir: snapshotDir.replace(/\\/g, '/'),
      roots: baseline.roots.map((r) => ({
        id: r.id,
        path: r.path,
        files: r.stats.files,
        bytes: r.stats.bytes,
        copied: r.stats.copied,
        copiedBytes: r.stats.copiedBytes,
        copyFailures: r.stats.copyFailures,
      })),
      totalFiles: baseline.roots.reduce((a, r) => a + r.stats.files, 0),
      totalBytes: baseline.roots.reduce((a, r) => a + r.stats.bytes, 0),
      totalCopied: baseline.roots.reduce((a, r) => a + (r.stats.copied || 0), 0),
      totalCopiedBytes: baseline.roots.reduce((a, r) => a + (r.stats.copiedBytes || 0), 0),
      totalCopyFailures: baseline.roots.reduce((a, r) => a + r.stats.copyFailures.length, 0),
    };
    fs.writeFileSync(path.join(snapshotDir, 'snapshot-manifest.json'), JSON.stringify(manifest, null, 2));
    console.log(
      `[SNAPSHOT] ${snapshotDir} files=${manifest.totalCopied} bytes=${humanBytes(
        manifest.totalCopiedBytes
      )} failures=${manifest.totalCopyFailures}`
    );
  }

  console.log(`[BASELINE] ${out}`);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
