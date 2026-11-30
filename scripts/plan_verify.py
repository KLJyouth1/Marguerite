"""Run scoped plan checks. Run from the repository root; see kickoff contract R2."""
import argparse
import errno
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess
import sys
import uuid


def git(*args):
    return subprocess.check_output(['git', *args])


def digest(data):
    return hashlib.sha256(data).hexdigest()


def snapshot(plan):
    scope = ['--', '.', ':(exclude)artifacts/**']
    names = set(git('diff', '--name-only', '--no-renames', '-z', 'HEAD', *scope).split(b'\0'))
    names.update(git('ls-files', '--others', '--exclude-standard', '-z', *scope).split(b'\0'))
    files = {}
    for name in sorted(filter(None, names)):
        path = Path(os.fsdecode(name))
        files[path.as_posix()] = digest(path.read_bytes()) if path.is_file() else 'deleted'
    base = (git('rev-parse', 'HEAD').decode().strip(), digest(plan.read_bytes()),
            digest(Path(__file__).read_bytes()), digest(Path('scripts/verify.sh').read_bytes()))
    return base, files


AXES = {'core', 'gui', 'webui', 'website', 'server', 'workbench', 'pyengine'}

# Product gates have cross-module checks (e.g. core checks gui and website
# version slots). Only omit known independent inputs; new paths stay shared.
SITE_ONLY = {'website/404.html', 'website/works/greenhouse.html',
             'website/works/mist-island.html', 'website/works/quartz.html'}


# Only these gates have a bounded module read-set. Broad repository guards
# (especially --core) keep other module inputs unless explicitly site-only.
MODULE_INPUTS = {
    'website': AXES,  # publish surface, platform sync and server tier consistency
    'server': AXES - {'workbench'},
    'webui': AXES - {'workbench'},
    'gui': AXES - {'workbench'},
    'workflow': set(),  # isolated fixture; scripts and contracts are shared
}


def fingerprint(snap, mode=None):
    base, files = snap
    if mode:
        modules = MODULE_INPUTS.get(mode, AXES)
        files = {p: h for p, h in files.items()
                 if (axis(p) not in AXES or axis(p) in modules)
                 and (mode == 'website' or p not in SITE_ONLY)}
    return digest(json.dumps(['plan-verify-v2', mode, base, files], sort_keys=True).encode())


def axis(path):
    module = path.split('/')[0]
    if module in AXES:
        return module
    if path in {'scripts/plan_verify.py', 'scripts/test_plan_verify.py', 'docs/agents/08-kickoff-contract.md'}:
        return 'workflow'
    return None


def try_claim(handle):
    # Keep the lock file in place: unlinking it could give contenders different locks.
    try:
        if os.name == 'nt':
            import msvcrt
            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError as exc:
        if exc.errno not in (errno.EACCES, errno.EAGAIN):
            raise
        return False
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['status', 'stage', 'milestone', 'final'])
    parser.add_argument('--plan', required=True, type=Path)
    parser.add_argument('--task', type=int)
    parser.add_argument('--path', action='append', default=[])
    parser.add_argument('--coordinator', action='store_true')
    a = parser.parse_args()
    plan = a.plan.resolve().relative_to(Path.cwd())
    tasks = dict(re.findall(r'^(\d+)\. \*\*(.+?)\*\*', plan.read_text(encoding='utf-8'), re.M))
    if not tasks or (a.action == 'stage' and str(a.task) not in tasks):
        parser.error('use the numbered task ID in the original plan')
    snap = snapshot(plan)
    base, files = snap
    key = fingerprint(snap)
    home = Path(os.fsdecode(git('rev-parse', '--absolute-git-dir').strip())) / 'plan-verify'
    home.mkdir(exist_ok=True)
    db = sqlite3.connect(home / 'ledger.sqlite', isolation_level=None, timeout=1)
    db.execute('CREATE TABLE IF NOT EXISTS history(plan, sha, inputs, task, axis, result, detail, time DEFAULT CURRENT_TIMESTAMP)')
    name = plan.as_posix()
    sha = base[1]
    stage_keys = {mode: fingerprint(snap, mode) for mode in AXES | {'workflow'}}

    def evidence_key(task, mode):
        return stage_keys.get(mode, key) if task else key

    def record(task, mode, state, data):
        db.execute('INSERT INTO history(plan,sha,inputs,task,axis,result,detail) VALUES(?,?,?,?,?,?,?)',
                   (name, sha, evidence_key(task, mode), task, mode, state, json.dumps(data, ensure_ascii=False)))

    def latest(task, mode):
        row = db.execute('SELECT result FROM history WHERE plan=? AND inputs=? AND task=? AND axis=? ORDER BY rowid DESC LIMIT 1',
                         (name, evidence_key(task, mode), task, mode)).fetchone()
        return row[0] if row else None

    db.execute('BEGIN IMMEDIATE')
    if latest('', 'binding') is None:
        stamp = Path('artifacts/verify-stamp.json')
        record('', 'binding', 'unverified', {'tasks': tasks, 'changes': files,
               'previous_stamp': json.loads(stamp.read_bytes()) if stamp.exists() else None})
    if a.action == 'status':
        rows = db.execute('SELECT task,axis,result FROM history WHERE plan=? AND inputs=? ORDER BY rowid', (name, key))
        states = {(task, mode): state for task, mode, state in rows}
        for t in tasks:
            for mode in stage_keys:
                state = latest(t, mode)
                if state is not None:
                    states[t, mode] = state
        debt = [p for p in files if not any(states.get((t, axis(p))) == 'pass' for t in tasks)]
        record('', 'debt', 'unverified', debt)
        db.commit()
        print(json.dumps({'plan': name, 'sha256': sha, 'inputs': key, 'tasks': tasks, 'debt': debt,
                          'states': [[*k,v] for k,v in states.items()], 'ledger': str(home)}, ensure_ascii=False))
        return 0
    if a.action == 'stage':
        if not a.path or any(p not in files for p in a.path):
            parser.error('--path must name changed inputs')
        modes = sorted({axis(p) for p in a.path if axis(p)})
        uncovered = [p for p in a.path if not axis(p)]
        record(str(a.task), 'scope', 'unverified', {'paths': a.path, 'debt': uncovered})
        task = str(a.task)
    else:
        modes = sorted({axis(p) for p in files if axis(p)})
        task = ''
        for mode in modes:
            if not any(latest(t, mode) == 'pass' for t in tasks) or any(latest(t, mode) in {'failed','running'} for t in tasks):
                parser.error('missing fresh stage evidence: ' + mode)
        if len(modes) < 2:
            parser.error('milestone requires two impacted modules')
        if a.action == 'final':
            if not a.coordinator or any(latest('', m) != 'pass' for m in modes):
                parser.error('final requires coordinator and current milestone')
            modes = ['full']
    db.commit()

    def run_claimed(mode):
        # Persist intent before launching. A stale scoped run may be retried once
        # its lock is free; an uncertain full run still requires reconciliation.
        db.execute('BEGIN IMMEDIATE')
        previous = latest(task, mode)
        if previous == 'pass':
            db.commit()
            return True
        if mode == 'full' and previous == 'running':
            parser.error('interrupted full run: reconcile original log before retry')
        run = uuid.uuid4().hex
        log = home / (run + '.log')
        record(task, mode, 'running', {'log': log.name})
        db.commit()
        stamp = Path('artifacts/verify-stamp.json')
        env = os.environ.copy()
        if mode != 'full':
            stamp = home / (run + '.json')
            env['MARGUERITE_VERIFY_STAMP'] = stamp.as_posix()
        else:
            env.pop('MARGUERITE_VERIFY_STAMP', None)
        before = stamp.stat().st_mtime_ns if stamp.exists() else None
        if mode == 'workflow':
            command = [sys.executable, 'scripts/test_plan_verify.py']
        else:
            bash = shutil.which('bash') or str(Path(shutil.which('git')).resolve().parents[1] / 'bin/bash.exe')
            command = [bash, 'scripts/verify.sh', *(['--clean','--all'] if mode == 'full' else ['--' + mode])]
        with log.open('xb') as output:
            result = subprocess.run(command, stdout=output, stderr=subprocess.STDOUT, env=env)
        ok = result.returncode == 0
        proof = None
        if mode != 'workflow':
            proof = json.loads(stamp.read_bytes()) if stamp.exists() and stamp.stat().st_mtime_ns != before else {}
            checks = proof.get('checks', [])
            ok = ok and proof.get('mode') == ('all +clean' if mode == 'full' else mode) and bool(checks) and all(c.get('status') == 'pass' and c.get('rc') == 0 for c in checks)
        ok = ok and fingerprint(snapshot(plan), mode if task else None) == evidence_key(task, mode)
        record(task, mode, 'pass' if ok else 'failed', {'argv': command, 'rc': result.returncode, 'log': log.name, 'stamp': proof})
        print(mode, 'PASS' if ok else 'BLOCKED', log)
        return ok

    for mode in modes:
        # Full runs write one canonical stamp, including across plans and snapshots.
        item = 'full' if mode == 'full' else digest(json.dumps([name, evidence_key(task, mode), task, mode]).encode())
        with (home / (item + '.lock')).open('a+b') as claim:
            if not try_claim(claim):
                parser.error('already running: ' + mode)
            if fingerprint(snapshot(plan), mode if task else None) != evidence_key(task, mode):
                parser.error('inputs changed before run: ' + mode)
            if not run_claimed(mode):
                return 1
    return 0 if modes else 1


if __name__ == '__main__':
    sys.stdout.reconfigure(encoding='utf-8')
    sys.exit(main())
