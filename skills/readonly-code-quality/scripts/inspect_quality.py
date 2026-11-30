import argparse
import ast
import hashlib
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
from pathlib import Path, PureWindowsPath


def read_input(name, suffix):
    parts = re.split(r'[/\\]', name)
    if (not name.lower().endswith(suffix) or any(
        not re.fullmatch(r'[\w .-]+', p) or p.endswith(('.', ' '))
        or PureWindowsPath(p).stem.upper().split('.')[0] in
        {'CON', 'AUX', 'PRN', 'NUL', *(f'{prefix}{i}' for prefix in ('LPT', 'COM') for i in '123456789¹²³')}
        for p in parts
    )):
        raise ValueError('invalid local path')
    path = Path.cwd()
    for part in parts:
        path /= part
        meta = path.lstat()
        if stat.S_ISLNK(meta.st_mode) or getattr(meta, 'st_file_attributes', 0) & 1024:
            raise ValueError('linked input')
    if not stat.S_ISREG(meta.st_mode):
        raise ValueError('not a regular file')
    with path.open('rb') as stream:
        data = stream.read(2 * 1024 * 1024 + 1)
    if len(data) > 2 * 1024 * 1024:
        raise ValueError('input exceeds 2 MiB')
    return data.decode('utf-8-sig'), {'path': name, 'sha256': hashlib.sha256(data).hexdigest()}


def complexity(body):
    pending = list(body)
    score = 1
    while pending:
        node = pending.pop()
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.Lambda)):
            continue
        if isinstance(node, (ast.If, ast.IfExp, ast.For, ast.AsyncFor, ast.While, ast.ExceptHandler, ast.match_case)):
            score += 1
        elif isinstance(node, ast.BoolOp):
            score += len(node.values) - 1
        elif isinstance(node, ast.comprehension):
            score += 1 + len(node.ifs)
        pending.extend(ast.iter_child_nodes(node))
    return score


def source(args):
    text, evidence = read_input(args.path, '.py')
    tree = ast.parse(text)
    functions = (ast.FunctionDef, ast.AsyncFunctionDef)
    nodes = list(ast.walk(tree))
    spans = [n.end_lineno - n.lineno + 1 for n in nodes if isinstance(n, functions)]
    result = {'source': evidence, 'metrics': {'lines': len(text.splitlines()),
              'functions': len(spans), 'max_function_lines': max(spans, default=0)}}
    scopes = [{'scope': '<module>', 'line': 1, 'score': complexity(tree.body)}]
    for node in nodes:
        if isinstance(node, (*functions, ast.ClassDef)):
            scopes.append({'scope': node.name, 'line': node.lineno, 'score': complexity(node.body)})
    result['complexity'] = {'max': max(s['score'] for s in scopes), 'scopes': scopes}
    matched = True
    if args.api:
        lines = [n.lineno for n in tree.body if isinstance(n, (*functions, ast.ClassDef)) and n.name == args.api]
        result['api'] = {'name': args.api, 'definition_lines': lines}
        matched = bool(lines)
    if args.dependency:
        manifest, ref = read_input(args.requirements, '.txt')
        imports = set()
        for node in nodes:
            if isinstance(node, ast.Import):
                names = [item.name for item in node.names]
            elif isinstance(node, ast.ImportFrom) and not node.level and node.module:
                names = [node.module]
            else:
                continue
            if args.dependency in [name.split('.')[0] for name in names]:
                imports.add(node.lineno)
        pattern = re.compile(re.escape(args.dependency).replace('_', '[-_.]') + r'(?:\[[\w.,-]+\])?\s*(?:[~<>=!].*)?', re.I)
        declarations = [i for i, line in enumerate(manifest.splitlines(), 1)
                        if pattern.fullmatch(line.partition('#')[0].strip())]
        result['dependency'] = {'name': args.dependency, 'import_lines': sorted(imports),
                                'manifest': ref, 'declaration_lines': declarations}
        matched = matched and bool(imports and declarations)
    return result, 0 if matched else 1


def report(args):
    if not args.path:
        return {'tool': args.tool, 'status': 'unavailable'}, 2
    text, evidence = read_input(args.path, '.json')
    doc = json.loads(text)
    semgrep = args.tool == 'semgrep'
    rows = doc['results' if semgrep else 'issues']
    key = 'check_id' if semgrep else 'rule'
    if not isinstance(rows, list) or not all(isinstance(r, dict) and isinstance(r.get(key), str) and r[key] for r in rows):
        raise ValueError('invalid finding list')
    result = {'tool': args.tool, 'report': evidence, 'records': len(rows)}
    if semgrep:
        errors = doc['errors']
        if not isinstance(errors, list):
            raise ValueError('invalid errors')
        result['errors'] = len(errors)
        partial = bool(errors)
    else:
        total = doc.get('total', doc.get('paging', {}).get('total'))
        if type(total) is not int or total < len(rows):
            raise ValueError('invalid total')
        result['total'] = total
        partial = total != len(rows)
    result['status'] = 'partial' if partial else 'read'
    return result, 2 if partial else 0


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def coverage(doc, source_path, lines):
    require(isinstance(doc['meta']['version'], str), 'invalid coverage metadata')
    row = doc['files'][source_path.replace('\\', '/')]
    sets = []
    for key in ('executed_lines', 'missing_lines', 'excluded_lines'):
        items = row[key]
        require(isinstance(items, list) and all(type(i) is int and 1 <= i <= lines for i in items), 'invalid coverage lines')
        values = set(items)
        require(len(values) == len(items), 'duplicate coverage lines')
        sets.append(values)
    executed, missing, excluded = sets
    executed -= excluded
    require(not (missing & (executed | excluded)), 'overlapping coverage lines')
    total = len(executed) + len(missing)
    summary = row['summary']
    for key, value in [('num_statements', total), ('covered_lines', len(executed)), ('missing_lines', len(missing))]:
        require(type(summary[key]) is int and summary[key] == value, 'inconsistent coverage summary')
    require(total > 0, 'no measured statements')
    return {'covered': len(executed), 'statements': total, 'percent': 100 * len(executed) / total}


def audit(doc, requirements):
    packages = {}
    findings = []
    rows = doc['dependencies']
    require(isinstance(rows, list), 'invalid pip-audit dependencies')
    for row in rows:
        name = re.sub(r'[-_.]+', '-', row['name'].lower())
        require(name and name not in packages and not row.get('skip_reason'), 'duplicate or skipped dependency')
        require(isinstance(row['version'], str) and row['version'] and isinstance(row['vulns'], list), 'invalid dependency evidence')
        packages[name] = row['version']
        for vuln in row['vulns']:
            require(isinstance(vuln['id'], str) and vuln['id'], 'invalid advisory')
            findings.append({'package': name, 'version': row['version'], 'id': vuln['id']})
    pins = 0
    for line in requirements.splitlines():
        line = line.partition('#')[0].strip()
        if not line:
            continue
        pin = re.fullmatch(r'([\w.-]+)==([\w.+!-]+)', line, re.ASCII)
        require(pin is not None, 'expected simple pinned requirements')
        require(packages.get(re.sub(r'[-_.]+', '-', pin[1].lower())) == pin[2], 'pin absent from audit')
        pins += 1
    return {'pins': pins, 'packages': len(packages), 'advisories': findings}


def local_scan(binary, text):
    path = Path(binary)
    require(path.is_absolute() and not path.drive.startswith('\\\\'), 'expected absolute local Semgrep')
    path = path.resolve(strict=True)
    require(not path.is_relative_to(Path.cwd()) and path.name in ('semgrep', 'semgrep.exe'), 'expected trusted external Semgrep')
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        require(not root.resolve().is_relative_to(Path.cwd()), 'temporary directory inside snapshot')
        (root / 'target.py').write_bytes(text.encode('utf-8'))
        env = {k: os.environ[k] for k in ('SYSTEMROOT', 'WINDIR') if k in os.environ}
        env.update(PATH=str(path.parent) + os.pathsep + os.defpath, HOME=directory, USERPROFILE=directory,
                   SEMGREP_SETTINGS_FILE=str(root / 'settings.yml'), PYTHONSAFEPATH='1', PYTHONNOUSERSITE='1')
        proc = subprocess.run([str(path), 'scan', '--oss-only', '--json', '--metrics=off', '--disable-version-check',
                               '--no-git-ignore', '--disable-nosem', '-l', 'python', '-e', 'eval(...)', 'target.py'],
                              cwd=root, env=env, capture_output=True, timeout=60, stdin=subprocess.DEVNULL)
        require(proc.returncode == 0, 'Semgrep process failed')
        doc = json.loads(proc.stdout)
        require(doc['errors'] == [] and doc['paths']['scanned'] == ['target.py'], 'incomplete Semgrep scan')
        require(isinstance(doc['results'], list), 'invalid Semgrep results')
        return {'pattern': 'eval(...)', 'records': len(doc['results']), 'version': doc['version']}


def assess(args):
    result, _ = source(args)
    snapshot, ref = read_input(args.snapshot, '.json')
    bindings = json.loads(snapshot)
    result['snapshot'] = ref
    refs = {'source': result['source']}
    inputs = {}
    for key, suffix in [('coverage', '.json'), ('audit', '.json'), ('requirements', '.txt')]:
        inputs[key], refs[key] = read_input(getattr(args, key), suffix)
    for key, actual in refs.items():
        require(bindings[key] == actual, key + ' snapshot mismatch')
    result['evidence'] = refs
    result['coverage'] = coverage(json.loads(inputs['coverage']), args.path, result['metrics']['lines'])
    result['audit'] = audit(json.loads(inputs['audit']), inputs['requirements'])
    checks = []

    def check(metric, value, policy, decision):
        checks.append(dict(metric=metric, value=value, policy=policy, decision=decision))

    cc = result['complexity']['max']
    pct = result['coverage']['percent']
    findings = len(result['audit']['advisories'])
    check('complexity', cc, '<=10 accept, >20 exclude', 'exclude' if cc > 20 else 'review' if cc > 10 else 'accept')
    check('line_coverage', pct, '>=80 accept, <50 exclude', 'exclude' if pct < 50 else 'review' if pct < 80 else 'accept')
    check('advisories', findings, '>0 exclude', 'exclude' if findings else 'accept')
    if args.semgrep:
        text, actual = read_input(args.path, '.py')
        require(actual == refs['source'], 'source changed before scan')
        result['semgrep'] = local_scan(args.semgrep, text)
        count = result['semgrep']['records']
        check('semgrep', count, '>0 review', 'review' if count else 'accept')
    decisions = ('accept', 'review', 'exclude')
    result['checks'] = checks
    result['decision'] = max((c['decision'] for c in checks), key=decisions.index)
    return result, int(result['decision'] != 'accept')


def main():
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest='command', required=True)
    src = commands.add_parser('source')
    src.add_argument('path')
    src.add_argument('--api', type=identifier)
    src.add_argument('--dependency', type=identifier)
    src.add_argument('--requirements')
    rep = commands.add_parser('report')
    rep.add_argument('tool', choices=('semgrep', 'sonar'))
    rep.add_argument('path', nargs='?')
    gate = commands.add_parser('assess')
    gate.add_argument('path')
    gate.set_defaults(api=None, dependency=None)
    for name in ('coverage', 'audit', 'requirements', 'snapshot', 'semgrep'):
        gate.add_argument('--' + name)
    args = parser.parse_args()
    try:
        if args.command == 'source' and bool(args.dependency) != bool(args.requirements):
            parser.error('--dependency and --requirements must be provided together')
        if args.command == 'assess':
            for name in ('coverage', 'audit', 'requirements', 'snapshot'):
                if not getattr(args, name):
                    raise FileNotFoundError('missing --' + name)
        result, code = {'assess': assess, 'source': source, 'report': report}[args.command](args)
    except (OSError, ValueError, TypeError, KeyError, AttributeError, SyntaxError, RecursionError, subprocess.TimeoutExpired) as error:
        result, code = {'status': 'unavailable' if isinstance(error, FileNotFoundError) else 'invalid',
                        'error': type(error).__name__}, 2
        if args.command == 'assess':
            result.update(decision='review', reason=str(error)[:300])
    print(json.dumps(result, allow_nan=False))
    return code


def identifier(value):
    if not value.isidentifier():
        raise argparse.ArgumentTypeError('expected identifier')
    return value


if __name__ == '__main__':
    sys.exit(main())
