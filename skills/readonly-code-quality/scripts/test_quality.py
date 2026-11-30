import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


TOOL = Path(__file__).with_name('inspect_quality.py').resolve()


class QualityCLI(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.sample = self.root / 'sample.py'
        self.sample.write_bytes(b"raise RuntimeError('must never execute')\nimport demo\ndef api():\n    pass\n")
        (self.root / 'requirements.txt').write_bytes(b'demo==1.2\n')

    def call(self, code, *args):
        proc = subprocess.run([sys.executable, '-I', '-S', '-B', str(TOOL), *args],
                              cwd=self.root, capture_output=True, timeout=10)
        self.assertEqual(proc.returncode, code, (args, proc.stdout, proc.stderr))
        return json.loads(proc.stdout)

    def test_source_read_only(self):
        before = {p.name: p.read_bytes() for p in self.root.iterdir()}
        result = self.call(0, 'source', 'sample.py', '--api', 'api', '--dependency', 'demo',
                           '--requirements', 'requirements.txt')
        self.assertEqual(result['metrics'], {'lines': 4, 'functions': 1, 'max_function_lines': 2})
        self.assertEqual(result['api']['definition_lines'], [3])
        self.assertEqual(result['dependency']['import_lines'], [2])
        self.assertEqual(result['dependency']['declaration_lines'], [1])
        self.assertEqual(result['source']['sha256'], hashlib.sha256(before['sample.py']).hexdigest())
        self.assertEqual(before, {p.name: p.read_bytes() for p in self.root.iterdir()})

    def test_missing_api_and_dependency(self):
        self.assertEqual(self.call(1, 'source', 'sample.py', '--api', 'absent')['api']['definition_lines'], [])
        (self.root / 'requirements.txt').write_bytes(b'demonstration==1.2\n')
        result = self.call(1, 'source', 'sample.py', '--dependency', 'demo', '--requirements', 'requirements.txt')
        self.assertEqual(result['dependency']['declaration_lines'], [])

    def test_refuse_paths(self):
        for path in ('../sample.py', 'https://example.invalid/x.py', '//host/share/x.py', 'NUL.py'):
            self.assertEqual(self.call(2, 'source', path)['status'], 'invalid')

    def test_reports(self):
        for tool, data, code, state in (
            ('semgrep', {'results': [{'check_id': 'example'}], 'errors': []}, 0, 'read'),
            ('sonar', {'issues': [{'rule': 'example'}], 'paging': {'total': 1}}, 0, 'read'),
            ('semgrep', {'results': [], 'errors': [{}]}, 2, 'partial'),
            ('sonar', {'issues': [], 'total': 1}, 2, 'partial'),
            ('semgrep', {'results': [{}], 'errors': []}, 2, 'invalid'),
            ('sonar', {'results': []}, 2, 'invalid'),
        ):
            with self.subTest(tool=tool, data=data):
                (self.root / 'report.json').write_text(json.dumps(data), encoding='utf-8')
                result = self.call(code, 'report', tool, 'report.json')
                self.assertEqual(result['status'], state)
                if code == 0:
                    self.assertEqual(result['records'], 1)
        self.assertEqual(self.call(2, 'report', 'semgrep', 'missing.json')['status'], 'unavailable')


    def bundle(self, covered=4, vulns=()):
        self.sample.write_bytes(b"a=1\nb=2\nc=3\nraise RuntimeError('never import')\n")
        row = dict(executed_lines=list(range(1, covered + 1)), missing_lines=list(range(covered + 1, 5)),
                   excluded_lines=[], summary=dict(num_statements=4, covered_lines=covered, missing_lines=4-covered))
        (self.root / 'cov.json').write_text(json.dumps(dict(meta={'version': '7'}, files={'sample.py': row})))
        dep = dict(name='demo', version='1.2', vulns=list(vulns))
        (self.root / 'audit.json').write_text(json.dumps(dict(dependencies=[dep])))
        return self.bind()

    def bind(self):
        files = dict(source='sample.py', coverage='cov.json', requirements='requirements.txt', audit='audit.json')
        refs = {key: dict(path=name, sha256=hashlib.sha256((self.root / name).read_bytes()).hexdigest())
                for key, name in files.items()}
        (self.root / 'snapshot.json').write_text(json.dumps(refs))
        return ('assess', 'sample.py', '--snapshot', 'snapshot.json', '--coverage', 'cov.json',
                '--requirements', 'requirements.txt', '--audit', 'audit.json')

    def test_policy_and_binding(self):
        for covered, vulns, decision in [(4, [], 'accept'), (2, [], 'review'), (1, [], 'exclude'),
                                          (4, [{'id': 'TEST-1'}], 'exclude')]:
            args = self.bundle(covered, vulns)
            self.assertEqual(self.call(int(decision != 'accept'), *args)['decision'], decision)
        for path in ('sample.py', 'audit.json', 'cov.json', 'requirements.txt'):
            args = self.bundle()
            with (self.root / path).open('ab') as stream:
                stream.write(b'\n')
            self.assertIn('snapshot mismatch', self.call(2, *args)['reason'])
        args = self.bundle()
        (self.root / 'requirements.txt').write_bytes(b'demo==1.3')
        self.assertIn('pin absent', self.call(2, *self.bind())['reason'])
        self.assertEqual(self.call(2, *args[:-2])['decision'], 'review')
        (self.root / 'cov.json').unlink()
        self.assertEqual(self.call(2, *args)['status'], 'unavailable')

    def test_complexity_scopes(self):
        self.sample.write_text('def f(a,b):\n    def g():\n        return [x for x in a if x]\n    if a and b:\n        return g()\n')
        scopes = self.call(0, 'source', 'sample.py')['complexity']['scopes']
        self.assertEqual({s['scope']: s['score'] for s in scopes}, {'<module>': 1, 'f': 3, 'g': 3})

    def test_real_coverage_export(self):
        self.bundle()
        runner = self.root / 'trusted_driver.py'
        runner.write_text('pass\n')
        for args in [('run', '--source=.', runner.name), ('json', '-o', 'cov.json')]:
            subprocess.run([sys.executable, '-I', '-B', '-m', 'coverage', *args], cwd=self.root,
                           capture_output=True, check=True, timeout=20)
        result = self.call(1, *self.bind())
        self.assertEqual(result['decision'], 'exclude')
        self.assertEqual(result['coverage'], {'covered': 0, 'statements': 4, 'percent': 0})

    def test_untrusted_scanner(self):
        args = self.bundle()
        scanner = self.root / 'semgrep.exe'
        scanner.write_bytes(b'not trusted')
        self.assertIn('trusted external', self.call(2, *args, '--semgrep', str(scanner))['reason'])


if __name__ == '__main__':
    unittest.main(verbosity=2)
