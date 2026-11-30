"""Exercise the runner in a private repository with a recording gate."""
import json
import os
from pathlib import Path
import hashlib
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest


RUNNER = Path(__file__).with_name('plan_verify.py').resolve()


class PlanWorkflow(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith('GIT_')}
        self.env.update(HOME=tmp.name, USERPROFILE=tmp.name, GIT_CONFIG_NOSYSTEM='1')
        for folder in ['core', 'server', 'scripts', 'artifacts']:
            (self.root / folder).mkdir()
        (self.root / 'plan.md').write_text('1. **engine**\n2. **service**\n')
        (self.root / 'scripts/verify.sh').write_bytes(b'''set -eu
mode=${1#--}
if [ "$*" = '--clean --all' ]; then mode='all +clean'; fi
echo "$mode" >> artifacts/calls
printf '%s' "${MARGUERITE_VERIFY_STAMP:-artifacts/verify-stamp.json}" > "artifacts/path-$mode"
while [ -f "artifacts/hold-$mode" ]; do sleep .05; done
if [ -f artifacts/block ]; then sleep 2; exit 1; fi
if [ -f artifacts/red ]; then exit 7; fi
status=pass
if [ -f artifacts/skip ]; then status=skip; fi
printf '{"mode":"%s","checks":[{"status":"%s","rc":0}]}' "$mode" "$status" > "${MARGUERITE_VERIFY_STAMP:-artifacts/verify-stamp.json}"
''')
        for args in [('init','-q'), ('add','.'), ('-c','user.name=fixture','-c','user.email=a@example.invalid','commit','-qm','fixture')]:
            subprocess.run(['git', *args], cwd=self.root, env=self.env, check=True)
        for path in ['core/x', 'server/y', 'unknown']:
            (self.root / path).write_text('changed')

    def process(self, *args):
        return subprocess.Popen([sys.executable, str(RUNNER), *args, '--plan','plan.md'], cwd=self.root,
                                env=self.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

    def invoke(self, *args, rc=0):
        proc = self.process(*args)
        output = proc.communicate(timeout=30)[0].decode('utf-8', errors='replace')
        self.assertEqual(proc.returncode, rc, output)
        return output

    def hold_gate(self, mode, *args):
        artifacts = self.root / 'artifacts'
        hold = artifacts / ('hold-' + mode)
        hold.touch()
        proc = self.process(*args)
        self.addCleanup(proc.communicate, timeout=30)
        self.addCleanup(hold.unlink, missing_ok=True)
        for _ in range(500):
            if (artifacts / ('path-' + mode)).exists():
                return proc, hold
            time.sleep(.01)
        self.fail('gate did not start: ' + mode)

    def test_module_reuse_and_shared_invalidation(self):
        args = ('stage', '--task', '1', '--path', 'core/x')
        website = self.root / 'website'
        website.mkdir()
        page = website / '404.html'
        page.write_text('first')
        self.invoke(*args)
        self.invoke('stage', '--task', '2', '--path', 'website/404.html', '--path', 'server/y')
        self.invoke('milestone')
        calls = self.root / 'artifacts/calls'
        baseline = calls.read_text()
        page.write_text('second')
        self.invoke(*args)
        self.assertEqual(calls.read_text(), baseline)
        states = json.loads(self.invoke('status'))['states']
        self.assertIn(['1', 'core', 'pass'], states)
        self.assertNotIn(['', 'core', 'pass'], states)
        self.invoke('stage', '--task', '2', '--path', 'website/404.html')
        self.invoke('final', '--coordinator', rc=2)
        for path in ('website/index.html', 'Cargo.toml', 'unknown', 'gui/src.rs'):
            with self.subTest(path=path):
                target = self.root / path
                target.parent.mkdir(exist_ok=True)
                target.write_text('new input')
                baseline = calls.read_text()
                self.invoke(*args)
                self.assertEqual(calls.read_text(), baseline + 'core\n')

    def test_legacy_pass_is_retained_but_not_current(self):
        status = json.loads(self.invoke('status'))
        files = {p: hashlib.sha256((self.root / p).read_bytes()).hexdigest()
                 for p in ('core/x', 'server/y', 'unknown')}
        head = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=self.root, env=self.env).decode().strip()
        legacy = [head, status['sha256'], files, hashlib.sha256(RUNNER.read_bytes()).hexdigest(),
                  hashlib.sha256((self.root / 'scripts/verify.sh').read_bytes()).hexdigest()]
        key = hashlib.sha256(json.dumps(legacy, sort_keys=True).encode()).hexdigest()
        with sqlite3.connect(Path(status['ledger']) / 'ledger.sqlite') as db:
            db.execute('INSERT INTO history(plan,sha,inputs,task,axis,result) VALUES(?,?,?,?,?,?)',
                       ('plan.md', status['sha256'], key, '1', 'core', 'pass'))
            db.commit()
            self.assertNotIn(['1', 'core', 'pass'], json.loads(self.invoke('status'))['states'])
            self.invoke('stage', '--task', '1', '--path', 'core/x')
            self.assertEqual(db.execute('SELECT result FROM history WHERE inputs=?', (key,)).fetchall(), [('pass',)])
        db.close()
        self.assertEqual((self.root / 'artifacts/calls').read_text().splitlines(), ['core'])

    def test_stage_drift_before_second_mode_and_after_execution(self):
        args = ('stage', '--task', '1', '--path', 'core/x', '--path', 'website/404.html')
        (self.root / 'website').mkdir()
        page = self.root / 'website/404.html'
        page.write_text('first')
        proc, hold = self.hold_gate('core', *args)
        page.write_text('second')
        hold.unlink()
        self.assertNotEqual(proc.wait(timeout=30), 0)
        self.assertIn(['1', 'core', 'pass'], json.loads(self.invoke('status'))['states'])
        self.assertEqual((self.root / 'artifacts/calls').read_text().splitlines(), ['core'])
        proc, hold = self.hold_gate('website', *args)
        page.write_text('third')
        hold.unlink()
        self.assertEqual(proc.wait(timeout=30), 1)
        page.write_text('second')
        self.assertIn(['1', 'website', 'failed'], json.loads(self.invoke('status'))['states'])

    def test_parallel_stages_and_live_status(self):
        args = ('stage', '--task', '1', '--path', 'core/x')
        proc, hold = self.hold_gate('core', *args)
        self.assertIn(['1', 'core', 'running'], json.loads(self.invoke('status'))['states'])
        self.assertIn('already running', self.invoke(*args, rc=2))
        self.invoke('stage', '--task', '2', '--path', 'server/y')
        artifacts = self.root / 'artifacts'
        self.assertNotEqual((artifacts / 'path-core').read_text(), (artifacts / 'path-server').read_text())
        self.assertFalse((artifacts / 'verify-stamp.json').exists())
        hold.unlink()
        self.assertEqual(proc.wait(timeout=30), 0)
        self.assertEqual((artifacts / 'calls').read_text().splitlines(), ['core', 'server'])

    def test_interrupted_full_requires_reconciliation(self):
        self.invoke('stage', '--task', '1', '--path', 'core/x', '--path', 'server/y')
        self.invoke('milestone')
        args = ('final', '--coordinator')
        proc, hold = self.hold_gate('all +clean', *args)
        proc.kill()
        proc.wait(timeout=30)
        hold.unlink()
        self.assertIn('interrupted full run', self.invoke(*args, rc=2))
        self.assertEqual((self.root / 'artifacts/calls').read_text().splitlines().count('all +clean'), 1)

    def test_resume_milestone_and_final(self):
        self.invoke('stage','--task','1','--path','core/x')
        self.invoke('milestone', rc=2)
        args = ('stage','--task','2','--path','server/y')
        block = self.root / 'artifacts/block'
        block.touch()
        proc = self.process(*args)
        calls = self.root / 'artifacts/calls'
        for _ in range(500):
            if 'server' in calls.read_text():
                break
            time.sleep(.01)
        self.assertIn('server', calls.read_text())
        proc.kill()
        proc.communicate()
        block.unlink()
        self.invoke(*args)
        skip = self.root / 'artifacts/skip'
        skip.touch()
        self.invoke('milestone', rc=1)
        self.invoke('final','--coordinator', rc=2)
        skip.unlink()
        self.invoke('milestone')
        self.invoke('final', rc=2)
        contenders = [self.process('final','--coordinator') for _ in range(2)]
        for contender in contenders:
            contender.communicate(timeout=30)
        self.assertIn(0, [p.returncode for p in contenders])
        self.invoke('final','--coordinator')
        self.assertEqual(calls.read_text().splitlines().count('all +clean'), 1)
        status = json.loads(self.invoke('status'))
        self.assertEqual(status['debt'], ['unknown'])
        (self.root / 'core/x').write_text('updated')
        self.invoke('final','--coordinator', rc=2)
        self.assertNotEqual(json.loads(self.invoke('status'))['inputs'], status['inputs'])
        (self.root / 'artifacts/red').touch()
        self.invoke('stage','--task','1','--path','core/x', rc=1)
        self.invoke('milestone', rc=2)


if __name__ == '__main__':
    unittest.main(verbosity=2)
